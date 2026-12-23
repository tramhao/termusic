#![allow(clippy::unnecessary_debug_formatting)] // for logging we want all paths's characters to be escaped

use std::{fmt::Debug, path::Path, sync::Arc, time::Duration};

use anyhow::{Context, Result};
use parking_lot::{Mutex, MutexGuard};
use rusqlite::{Connection, OptionalExtension};
use tokio::{runtime::Handle, sync::Semaphore};
use track_insert::TrackInsertable;
use walkdir::DirEntry;

use crate::{
    config::{ServerOverlay, v2::server::ScanDepth},
    new_database::{
        album_ops::delete_all_unreferenced_albums, artist_ops::delete_all_unreferenced_artists,
    },
    sqlite::configure_connection,
    track::{MetadataOptions, parse_metadata_from_file},
    utils::{filetype_supported, get_app_new_database_path},
};

/// Sqlite / rusqlite integer type alias.
///
/// This alias exists to keep it in one place and because rusqlite does not export such a type.
pub type Integer = i64;

mod album_insert;
pub mod album_ops;
mod artist_insert;
pub mod artist_ops;
mod migrate;
mod track_insert;
pub mod track_ops;

#[allow(clippy::doc_markdown)]
/// The SQLite Database interface.
///
/// This *can* be shared between threads via `clone`, **but** only one operation may occur at a time.
#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
    /// Limit how many scanners are active at a time
    semaphore: Arc<Semaphore>,
}

impl Debug for Database {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataBase")
            .field("conn", &"<unavailable>")
            .finish()
    }
}

impl Database {
    /// Create a new database at the given `path`, with all migrations applied
    ///
    /// # Panics
    ///
    /// - if database creation fails
    /// - if database migration fails
    pub fn new(path: &Path) -> Result<Self> {
        let conn = Connection::open(path).context("open/create database")?;

        Self::new_from_connection(conn)
    }

    /// Create a new database at the default app config path.
    ///
    /// # Panics
    ///
    /// see [`new`](Self::new).
    pub fn new_default_path() -> Result<Self> {
        Self::new(&get_app_new_database_path()?)
    }

    /// Get a lock to the underlying connection to start operations.
    pub fn get_connection(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock()
    }

    /// Prepare the given Connection for usage.
    fn new_from_connection(mut conn: Connection) -> Result<Self> {
        conn.busy_timeout(Duration::from_secs(5))
            .context("configure library database busy timeout")?;
        configure_connection(&conn).context("enable library database foreign keys")?;
        migrate::migrate(&mut conn).context("Database migration (library)")?;

        let conn = Arc::new(Mutex::new(conn));
        // for now limit to one worker at a time
        let semaphore = Arc::new(Semaphore::new(1));
        Ok(Self { conn, semaphore })
    }

    /// Scan the given path recursively, limited to [`ServerOverlay::get_library_scan_depth`].
    ///
    /// If `replace_metadata` is `false`, only fill newly introduced tags for existing tracks.
    ///
    /// Waits for a permit before starting another worker.
    pub fn scan_path(
        &self,
        path: &Path,
        config: &ServerOverlay,
        replace_metadata: bool,
    ) -> Result<()> {
        let path = path
            .canonicalize()
            .with_context(|| path.display().to_string())?;

        let walker = {
            let mut walker = walkdir::WalkDir::new(&path).follow_links(true);

            if let ScanDepth::Limited(limit) = config.get_metadata_scan_depth() {
                walker = walker.max_depth(usize::try_from(limit).unwrap_or(usize::MAX));
            }

            walker
                .into_iter()
                .filter_map(Result::ok)
                // only process files which we support
                .filter(|v| v.file_type().is_file())
                .filter(|v| filetype_supported(v.path()))
        };

        let separators = config.settings.metadata.artist_separators.clone();

        self.spawn_worker(move |db| {
            let separators: Vec<&str> = separators.iter().map(String::as_str).collect();
            Self::process_iter(walker, &db, &path, replace_metadata, &separators);
        });

        Ok(())
    }

    /// Spawn a database worker, for work in the background.
    ///
    /// Will first spawn a task to await for a permit, then spawn a blocking task with the actual function.
    fn spawn_worker<F>(&self, fun: F)
    where
        F: FnOnce(Self) + Send + 'static,
    {
        let handle = Handle::current();
        let handle_1 = handle.clone();

        let db = self.clone();

        // first spawn a task to acquire a permit, then spawn a blocking task as WalkDir and rusqlite are sync-only.
        handle.spawn(async move {
            let Ok(permit) = db.semaphore.clone().acquire_owned().await else {
                error!("Failed to acquite permit for scanner!");
                return;
            };

            handle_1.spawn_blocking(move || {
                // this keeps the permit for the duration of this block / function
                let _permit = permit;
                fun(db);
            });
        });
    }

    /// The actual function to walk the iterator of files for [`Self::scan_path`].
    ///
    /// Expects `path` to be absolute.
    fn process_iter(
        walker: impl Iterator<Item = DirEntry>,
        db: &Self,
        path: &Path,
        replace_metadata: bool,
        separators: &[&str],
    ) {
        // keep the permit for the entirety of this function
        info!("Scanning {path:#?}");

        let mut created_updated: usize = 0;

        // assumptions in this function:
        // - "walker" iterator is already filtered to only contain files
        // - "walker" iterator is already filtered to only our supported file types
        for record in walker {
            let path = record.path();

            if !replace_metadata {
                let state = track_ops::track_scan_state(&db.conn.lock(), path);
                match state {
                    Ok(Some((_, true))) => continue,
                    Ok(Some((id, false))) => {
                        let options = MetadataOptions {
                            disc_number: true,
                            track_number: true,
                            ..Default::default()
                        };
                        let result = parse_metadata_from_file(path, options).and_then(|tags| {
                            track_ops::backfill_track_numbers(
                                &db.conn.lock(),
                                id,
                                tags.disc_number,
                                tags.track_number,
                            )
                        });
                        match result {
                            Ok(()) => created_updated += 1,
                            Err(err) => {
                                warn!("Error filling track numbers for {path:#?}: {err:#?}");
                            }
                        }
                        continue;
                    }
                    Err(err) => {
                        warn!("Error checking if {path:#?} exists: {err:#?}");
                        continue;
                    }
                    Ok(None) => (),
                }
            }

            let track_metadata = match parse_metadata_from_file(
                path,
                MetadataOptions {
                    album: true,
                    album_artist: true,
                    album_artists: true,
                    artist: true,
                    artists: true,
                    artist_separators: separators,
                    title: true,
                    duration: true,
                    genre: true,
                    disc_number: true,
                    track_number: true,
                    ..Default::default()
                },
            ) {
                Ok(v) => v,
                Err(err) => {
                    warn!("Error scanning path {path:#?}: {err:#?}");
                    continue;
                }
            };

            let db_track = match TrackInsertable::try_from_track(path, &track_metadata) {
                Ok(v) => v,
                Err(err) => {
                    warn!("Error converting to database track {path:#?}: {err:#?}");
                    continue;
                }
            };

            let _id = match db_track.try_insert_or_update(&db.conn.lock()) {
                Ok(v) => v,
                Err(err) => {
                    warn!("Error inserting or updating {path:#?}: {err:#?}");
                    continue;
                }
            };

            created_updated += 1;
        }

        info!("Finished Scanning {path:#?} with {created_updated} created or updated");
    }

    /// Spawn a worker to cleanup the database.
    ///
    /// This includes removing unreferenced albums and artists.
    // TODO: also add option to check for all tracks to actually exist on disk
    pub fn run_cleanup(&self) {
        self.spawn_worker(move |db| {
            if let Err(err) = Self::process_cleanup(&db) {
                warn!("Error processing database cleanup: {err:#?}");
            }
        });
    }

    /// The actual function for work from [`run_cleanup`](Self::run_cleanup).
    fn process_cleanup(db: &Self) -> Result<()> {
        let conn = db.get_connection();

        info!("Starting Database cleanup");

        // note that albums have to be deleted first, as otherwise artists would not count
        // as unreferenced if there is still a album, even if that is unreferenced itself.
        let affected_albums = delete_all_unreferenced_albums(&conn)?;

        info!("Deleted {affected_albums} Albums");

        let affected_artists = delete_all_unreferenced_artists(&conn)?;

        info!("Deleted {affected_artists} Artists");

        // finally run optimize to reclaim freed space
        exec_optimize(&conn)?;

        info!("Finished Database cleanup");

        Ok(())
    }
}

/// Run SQLite operation `PRAGMA optimize`.
fn exec_optimize(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare("PRAGMA optimize;")?;

    // "PRAGMA optimize;" does not return any rows
    let _ = stmt.execute([]).optional()?.unwrap_or_default();

    Ok(())
}

#[cfg(test)]
mod test_utils {
    use std::path::{Path, PathBuf};

    use rusqlite::Connection;

    use super::Database;

    /// Open a new In-Memory sqlite database
    pub fn gen_database_raw() -> Connection {
        Connection::open_in_memory().expect("open db failed")
    }

    /// Open a new In-Memory database that is fully prepared
    pub fn gen_database() -> Database {
        Database::new_from_connection(gen_database_raw()).expect("db creation failed")
    }

    /// Unix / DOS path handling, because depending on the system paths would otherwise not be absolute
    pub fn test_path(path: &Path) -> PathBuf {
        if cfg!(windows) {
            let mut pathbuf = PathBuf::from("C:\\");
            pathbuf.push(path);

            pathbuf
        } else {
            path.to_path_buf()
        }
    }

    #[test]
    #[cfg(unix)]
    fn test_path_absolute_unix() {
        let path = test_path(Path::new("/somewhere/else"));
        assert!(path.is_absolute());

        assert_eq!(path, Path::new("/somewhere/else"));
    }

    #[test]
    #[cfg(windows)]
    fn test_path_absolute_windows() {
        let path = test_path(Path::new("/somewhere/else"));
        assert!(path.is_absolute());

        assert_eq!(path, Path::new("C:\\somewhere\\else"));
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::Database;

    #[test]
    fn should_enable_foreign_keys() {
        let conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", false).unwrap();

        let db = Database::new_from_connection(conn).unwrap();
        let foreign_keys: bool = db
            .get_connection()
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .unwrap();

        assert!(foreign_keys);
    }
}
