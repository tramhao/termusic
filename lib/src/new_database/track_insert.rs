use std::{borrow::Cow, ffi::OsStr, path::Path, time::Duration};

use anyhow::{Context, Result, bail};
use either::Either;
use indoc::indoc;
use rusqlite::{Connection, named_params};

use crate::{
    new_database::{
        Integer, album_insert::AlbumInsertable, artist_insert::ArtistInsertable,
        track_ops::delete_tracks_artists_mapping_for,
    },
    track::TrackMetadata,
};

#[derive(Debug, Clone)]
pub struct TrackInsertable<'a> {
    // Track identifier
    pub(super) file_dir: &'a Path,
    pub(super) file_stem: &'a OsStr,
    pub(super) file_ext: &'a OsStr,

    // Direct data on `tracks`
    pub(super) duration: Option<Duration>,
    pub(super) last_position: Option<Duration>,
    /// Either a reference to a insertable to look-up or a direct integer to use as reference into `albums`.
    pub(super) album: Option<Either<Cow<'a, AlbumInsertable<'a>>, Integer>>,

    // Data on `tracks_metadata`
    pub(super) title: Option<&'a str>,
    pub(super) genre: Option<&'a str>,
    pub(super) disc_number: Option<u32>,
    pub(super) track_number: Option<u32>,
    pub(super) artist_display: Option<&'a str>,

    // mapped metadata
    pub(super) artists: Vec<Either<Cow<'a, ArtistInsertable<'a>>, Integer>>,
}

// TODO: proper errors?
impl<'a> TrackInsertable<'a> {
    /// Try to create a insertable from the given options.
    ///
    /// # Errors
    ///
    /// - if the given `path` is not UTF-8 compatible
    /// - if the given `path` is not absolute
    /// - if the given `path` does not have components: parent, stem, ext
    ///
    /// Any other potential errors (like empty artist string) will be silently ignored.
    pub fn try_from_track(path: &'a Path, metadata: &'a TrackMetadata) -> Result<Self> {
        let (file_dir, file_stem, file_ext) = path_to_db_comp(path)?;

        let title = metadata
            .title
            .as_ref()
            .filter(|v| !v.is_empty())
            .map(String::as_str);
        let genre = metadata
            .genre
            .as_ref()
            .filter(|v| !v.is_empty())
            .map(String::as_str);
        let artist_display = metadata
            .artist
            .as_ref()
            .filter(|v| !v.is_empty())
            .map(String::as_str);
        let album_title = metadata
            .album
            .as_ref()
            .filter(|v| !v.is_empty())
            .map(String::as_str);
        let album_artist_display = metadata
            .album_artist
            .as_ref()
            .filter(|v| !v.is_empty())
            .map(String::as_str);
        let album_artists = metadata.album_artists.as_ref();

        let album = if let (Some(album_title), Some(album_artist_display)) =
            (album_title, album_artist_display)
        {
            let album_artists = album_artists
                .map(|v| {
                    v.iter()
                        .filter(|v| !v.is_empty())
                        .map(|v| Either::Left(Cow::Owned(ArtistInsertable { artist: v.as_str() })))
                        .collect()
                })
                .unwrap_or_default();
            Some(Either::Left(Cow::Owned(AlbumInsertable {
                title: album_title,
                artist_display: album_artist_display,
                artists: album_artists,
            })))
        } else {
            None
        };

        let artists = metadata
            .artists
            .as_ref()
            .map(|v| {
                v.iter()
                    .filter(|v| !v.is_empty())
                    .map(|v| Either::Left(Cow::Owned(ArtistInsertable { artist: v.as_str() })))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        Ok(Self {
            file_dir,
            file_stem,
            file_ext,

            duration: metadata.duration,
            last_position: None,
            album,

            title,
            genre,
            disc_number: metadata.disc_number,
            track_number: metadata.track_number,
            artist_display,

            artists,
        })
    }

    /// Try to insert or update the current track's data.
    ///
    /// This will also insert all metadata, album and artists.
    /// Note that this function will remove old mapping data for the given track, if it exists.
    pub fn try_insert_or_update(&self, conn: &Connection) -> Result<Integer> {
        let album = if let Some(album) = &self.album {
            let ret = match album {
                Either::Left(insertable) => {
                    insertable.try_insert_or_update(conn).context("album")?
                }
                Either::Right(v) => *v,
            };

            Some(ret)
        } else {
            None
        };

        let insert_track = InsertTrack {
            file_dir: &self.file_dir.to_string_lossy(),
            file_stem: &self.file_stem.to_string_lossy(),
            file_ext: &self.file_ext.to_string_lossy(),
            duration: self.duration,
            last_position: self.last_position,
            album,
        };

        let id = insert_track.upsert(conn).context("tracks")?;

        let insert_metadata = InsertTrackMetadata {
            track: id,
            title: self.title,
            genre: self.genre,
            disc_number: self.disc_number,
            track_number: self.track_number,
            artist_display: self.artist_display,
        };

        let _ = insert_metadata.upsert(conn).context("tracks_metadata")?;

        // delete all mappings for the current file, to wipe out old artist mappings, in case it is now referencing different ones
        let _ = delete_tracks_artists_mapping_for(conn, Either::Right(id))?;

        for artist in &self.artists {
            let artist = match artist {
                Either::Left(insertable) => {
                    insertable.try_insert_or_update(conn).context("artists")?
                }
                Either::Right(v) => *v,
            };

            let insert_mapping = InsertTrackArtistMapping { track: id, artist };

            insert_mapping.upsert(conn).context("tracks_artist")?;
        }

        Ok(id)
    }
}

/// Validate that the given `path` is UTF-8 compatible and is absolute.
pub(super) fn validate_path(path: &Path) -> Result<()> {
    // we could use "to_str_lossy", but then reconstructing (and probing) the path would not result in the same one
    // we could also store the path components as binary, but realistically, all paths are UTF-8 compatible nowadays
    if path.to_str().is_none() {
        bail!("Given path is not UTF-8 compatible!");
    }

    if !path.is_absolute() {
        bail!("Given path is not absolute!");
    }

    Ok(())
}

/// Convert a given `path` to the `(dir, stem, ext)` components.
///
/// # Errors
///
/// - if the given `path` is not UTF-8 compatible
/// - if the given `path` is not absolute
/// - if the given `path` does not have components: parent, stem, ext
pub(super) fn path_to_db_comp(path: &Path) -> Result<(&Path, &OsStr, &OsStr)> {
    validate_path(path)?;

    let Some(file_dir) = path.parent() else {
        bail!("Given path does not have a parent!");
    };

    let Some(file_stem) = path.file_stem() else {
        bail!("Given path does not have a stem!");
    };

    let Some(file_ext) = path.extension() else {
        bail!("Given path does not have a extension!");
    };

    Ok((file_dir, file_stem, file_ext))
}

/// Stores references for insertion into `tracks` directly
#[derive(Debug, PartialEq)]
struct InsertTrack<'a> {
    // Track identifier
    file_dir: &'a str,
    file_stem: &'a str,
    file_ext: &'a str,

    // Direct data on `tracks`
    duration: Option<Duration>,
    last_position: Option<Duration>,
    /// Either NULL or a id to the actual album
    album: Option<Integer>,
}

impl InsertTrack<'_> {
    /// Insert or update the current data with the file paths as identifiers.
    fn upsert(&self, conn: &Connection) -> Result<Integer> {
        let mut stmt = conn.prepare_cached(indoc!{"
            INSERT INTO tracks (file_dir, file_stem, file_ext, duration, last_position, added_at, album)
            VALUES (:file_dir, :file_stem, :file_ext, :duration, :last_position, :added_at, :album)
            ON CONFLICT(file_dir, file_stem, file_ext) DO UPDATE SET 
                duration=excluded.duration, album=excluded.album
            RETURNING id;
        "})?;

        let now = chrono::Utc::now().timestamp();
        let duration = self.duration.map(|v| v.as_secs().cast_signed());
        let last_position = self.last_position.map(|v| v.as_secs().cast_signed());

        let id = stmt.query_row(
            named_params! {
                ":file_dir": self.file_dir,
                ":file_stem": self.file_stem,
                ":file_ext": self.file_ext,
                ":duration": duration,
                ":last_position": last_position,
                ":added_at": &now,
                ":album": self.album
            },
            |row| row.get(0),
        )?;

        Ok(id)
    }
}

/// Stores references for insertion into `tracks_metadata` directly
#[derive(Debug, PartialEq)]
struct InsertTrackMetadata<'a> {
    // Track identifier
    track: Integer,

    // Direct data on `tracks_metadata`
    title: Option<&'a str>,
    genre: Option<&'a str>,
    disc_number: Option<u32>,
    track_number: Option<u32>,
    artist_display: Option<&'a str>,
}

impl InsertTrackMetadata<'_> {
    /// Insert or update the current data with the file as identifier.
    fn upsert(&self, conn: &Connection) -> Result<Integer> {
        let mut stmt = conn.prepare_cached(indoc! {"
            INSERT INTO tracks_metadata (track, title, genre, artist_display, disc_number, track_number, numbers_scanned)
            VALUES (:track, :title, :genre, :artist_display, :disc_number, :track_number, 1)
            ON CONFLICT(track) DO UPDATE SET
                title=excluded.title, disc_number=excluded.disc_number, track_number=excluded.track_number,
                genre=excluded.genre, artist_display=excluded.artist_display, numbers_scanned=1
            RETURNING track;
        "})?;

        let id = stmt.query_row(
            named_params! {
                ":track": self.track,
                ":title": self.title,
                ":genre": self.genre,
                ":disc_number": self.disc_number,
                ":track_number": self.track_number,
                ":artist_display": self.artist_display,
            },
            |row| row.get(0),
        )?;

        Ok(id)
    }
}

/// Stores references for insertion into `tracks_artists` directly
#[derive(Debug, PartialEq)]
struct InsertTrackArtistMapping {
    track: Integer,
    artist: Integer,
}

impl InsertTrackArtistMapping {
    /// Insert the current data, not caring about the id that was inserted
    fn upsert(&self, conn: &Connection) -> Result<()> {
        let mut stmt = conn.prepare_cached(indoc! {"
            INSERT INTO tracks_artists (track, artist)
            VALUES (:track, :artist)
            ON CONFLICT(track, artist) DO NOTHING;
        "})?;

        stmt.execute(named_params! {
            ":track": self.track,
            ":artist": self.artist,
        })?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::{path::Path, time::Duration};

    use crate::{
        new_database::{
            artist_insert::ArtistInsertable,
            test_utils::{gen_database, test_path},
            track_insert::{InsertTrackArtistMapping, InsertTrackMetadata, TrackInsertable},
            track_ops::{
                count_all_track_artist_mapping, count_all_track_metadata, count_all_tracks,
                get_all_artists_for_track,
            },
        },
        track::TrackMetadata,
    };

    use super::InsertTrack;

    /// Simple test that [`InsertTrack::upsert`] works correctly
    /// both with insertion and updating.
    #[test]
    fn should_insert_track_simple() {
        let db = gen_database();

        let data = InsertTrack {
            file_dir: "/somewhere",
            file_stem: "some file",
            file_ext: "mp3",
            duration: Some(Duration::from_secs(10)),
            last_position: None,
            album: None,
        };

        let db = db.conn.lock();

        let id = data.upsert(&db).unwrap();

        assert_eq!(id, 1);

        let new_id = data.upsert(&db).unwrap();

        // check that insertion and upsertion(update) return the same id
        assert_eq!(new_id, id);

        let count = count_all_tracks(&db).unwrap();

        assert_eq!(count, 1);
    }

    /// Simple test that [`InsertTrackMetadata::upsert`] works correctly
    /// both with insertion and updating.
    #[test]
    fn should_insert_metadata_simple() {
        let db = gen_database();

        let data = InsertTrack {
            file_dir: "/somewhere",
            file_stem: "some file",
            file_ext: "mp3",
            duration: Some(Duration::from_secs(10)),
            last_position: None,
            album: None,
        };

        let db = db.conn.lock();
        let id = data.upsert(&db).unwrap();
        assert_eq!(id, 1);

        let metadata = InsertTrackMetadata {
            track: id,
            title: Some("test"),
            genre: Some("rock"),
            disc_number: None,
            track_number: None,
            artist_display: Some("ArtistA"),
        };

        let id = metadata.upsert(&db).unwrap();

        assert_eq!(id, 1);

        let new_id = metadata.upsert(&db).unwrap();

        assert_eq!(new_id, id);

        let count = count_all_track_metadata(&db).unwrap();

        assert_eq!(count, 1);
    }

    /// Simple test that [`InsertTrackArtistMapping::upsert`] works correctly
    /// both with insertion and updating.
    #[test]
    fn should_insert_artist_mapping_simple() {
        let db = gen_database();

        let data = InsertTrack {
            file_dir: "/somewhere",
            file_stem: "some file",
            file_ext: "mp3",
            duration: Some(Duration::from_secs(10)),
            last_position: None,
            album: None,
        };

        let db = db.conn.lock();
        let track_id = data.upsert(&db).unwrap();
        assert_eq!(track_id, 1);

        let artist = ArtistInsertable { artist: "ArtistA" };

        let artist_id = artist.try_insert_or_update(&db).unwrap();
        assert_eq!(artist_id, 1);

        let mapping = InsertTrackArtistMapping {
            track: track_id,
            artist: artist_id,
        };

        mapping.upsert(&db).unwrap();

        mapping.upsert(&db).unwrap();

        let count = count_all_track_artist_mapping(&db).unwrap();

        assert_eq!(count, 1);
    }

    #[test]
    fn should_delete_old_mapping_data() {
        let db = gen_database();

        let metadata = TrackMetadata {
            artist: Some("ArtistA feat. ArtistB".to_string()),
            artists: Some(vec!["ArtistA".to_string(), "ArtistB".to_string()]),
            title: Some("FileA1".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileA1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let track_id = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let mapping_counts = count_all_track_artist_mapping(&db.get_connection()).unwrap();

        assert_eq!(mapping_counts, 2);

        let all_artists: Vec<String> = get_all_artists_for_track(&db.get_connection(), track_id)
            .unwrap()
            .into_iter()
            .map(|v| v.name)
            .collect();

        assert_eq!(all_artists, &["ArtistA", "ArtistB"]);

        let metadata = TrackMetadata {
            artist: Some("ArtistC feat. ArtistB".to_string()),
            artists: Some(vec!["ArtistC".to_string(), "ArtistB".to_string()]),
            title: Some("FileA1".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let track_id = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let mapping_counts = count_all_track_artist_mapping(&db.get_connection()).unwrap();

        assert_eq!(mapping_counts, 2);

        let all_artists: Vec<String> = get_all_artists_for_track(&db.get_connection(), track_id)
            .unwrap()
            .into_iter()
            .map(|v| v.name)
            .collect();

        assert_eq!(all_artists, &["ArtistB", "ArtistC"]);
    }
}
