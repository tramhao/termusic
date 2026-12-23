use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Result, bail};
use either::Either;
use indoc::{formatdoc, indoc};
use rusqlite::{Connection, OptionalExtension, Row, ToSql, named_params};

use crate::{
    new_database::{
        artist_ops::{ArtistRead, common_row_to_artistread},
        track_insert::{path_to_db_comp, validate_path},
    },
    player::playlist_helpers::PlaylistTrackSource,
    track::TrackId,
};

use super::Integer;

/// Count all rows currently in the `tracks` database
pub fn count_all_tracks(conn: &Connection) -> Result<Integer> {
    let count = conn.query_row("SELECT COUNT(id) FROM tracks;", [], |v| v.get(0))?;

    Ok(count)
}

/// Count all rows currently in the `tracks_metadata` database
pub fn count_all_track_metadata(conn: &Connection) -> Result<Integer> {
    let count = conn.query_row("SELECT COUNT(track) FROM tracks_metadata;", [], |v| {
        v.get(0)
    })?;

    Ok(count)
}

/// Count all rows currently in the `tracks_artists` database
#[cfg(test)]
pub(super) fn count_all_track_artist_mapping(conn: &Connection) -> Result<Integer> {
    let count = conn.query_row("SELECT COUNT(track) FROM tracks_artists;", [], |v| v.get(0))?;

    Ok(count)
}

/// The lowest information required for a [`TrackRead`] to identify a Album.
#[derive(Debug, Clone, PartialEq)]
pub struct AlbumRead {
    pub id: Integer,

    pub title: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackRead {
    pub id: Integer,

    // Track identifier
    pub file_dir: PathBuf,
    pub file_stem: OsString,
    pub file_ext: OsString,

    // Direct data on `tracks`
    pub duration: Option<Duration>,
    pub last_position: Option<Duration>,
    /// Total number of times this track has been started (incremented once per start).
    pub total_play_count: u64,
    /// Unix epoch seconds of the last time this track was started, or `None` if never played.
    pub last_played_at: Option<u64>,
    /// Unix epoch seconds of when this track was added to the library, or `None`.
    pub added_at: Option<u64>,
    /// Either a reference to a insertable to look-up or a direct integer to use as reference into `albums`.
    pub album: Option<AlbumRead>,

    // Data on `tracks_metadata`
    pub title: Option<String>,
    pub disc_number: Option<u32>,
    pub track_number: Option<u32>,
    pub genre: Option<String>,
    pub artist_display: Option<String>,

    // mapped metadata
    pub artists: Vec<ArtistRead>,
}

impl TrackRead {
    /// Convert all the `file_` values to a single path.
    #[must_use]
    pub fn as_pathbuf(&self) -> PathBuf {
        let mut path = self.file_dir.clone();
        let mut file_name = self.file_stem.clone();
        file_name.reserve_exact(self.file_ext.len() + 1);
        file_name.push(".");
        file_name.push(&self.file_ext);
        path.push(file_name);

        path
    }

    /// Try to convert the current instance to a [`TrackId`].
    /// This may not always work as old data may be stored in the database.
    pub fn as_trackid(&self) -> Result<TrackId> {
        let as_source = PlaylistTrackSource::Path(self.as_pathbuf().to_string_lossy().into_owned());
        TrackId::from_track_source(as_source)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowOrdering {
    IdAsc,
    IdDesc,
    AddedAsc,
    AddedDesc,
}

impl RowOrdering {
    /// Represent it as the data for a `ORDER BY` clause.
    fn as_sql(self) -> &'static str {
        match self {
            RowOrdering::IdAsc => "tracks.id ASC",
            RowOrdering::IdDesc => "tracks.id DESC",
            RowOrdering::AddedAsc => "tracks.added_at ASC",
            RowOrdering::AddedDesc => "tracks.added_at DESC",
        }
    }
}

/// Get all the Tracks currently stored in the database with all the important data.
///
/// # Panics
///
/// If the database schema does not match what is expected.
pub fn get_all_tracks(conn: &Connection, order: RowOrdering) -> Result<Vec<TrackRead>> {
    let stmt = formatdoc! {"
        SELECT 
            tracks.id AS track_id, tracks.file_dir, tracks.file_stem, tracks.file_ext, tracks.duration, tracks.last_position,
            tracks.added_at,
            tracks.total_play_count, tracks.last_played_at,
            tracks_metadata.title AS track_title, tracks_metadata.artist_display, tracks_metadata.genre,
            tracks_metadata.disc_number, tracks_metadata.track_number,
            albums.id AS album_id, albums.title AS album_title
        FROM tracks
        LEFT JOIN tracks_metadata ON tracks.id = tracks_metadata.track
        LEFT JOIN albums ON tracks.album = albums.id
        ORDER BY {};
        ",
        order.as_sql()
    };
    let mut stmt = conn.prepare(&stmt)?;

    let result: Vec<TrackRead> = stmt
        .query_map(named_params! {}, |row| {
            let trackread = common_row_to_trackread(conn, row);

            Ok(trackread)
        })?
        .collect::<Result<Vec<_>, rusqlite::Error>>()?;

    Ok(result)
}

/// Get all the artists for a given track.
///
/// # Panics
///
/// If the database schema does not match what is expected.
// maybe this should be in "artist_ops" instead?
pub fn get_all_artists_for_track(conn: &Connection, track_id: Integer) -> Result<Vec<ArtistRead>> {
    let mut stmt = conn.prepare(indoc! {"
        SELECT artists.id AS artist_id, artists.artist FROM artists
        INNER JOIN tracks_artists ON tracks_artists.track=:track_id
        WHERE artists.id=tracks_artists.artist;
    "})?;

    let result: Vec<ArtistRead> = stmt
        .query_map(named_params! {":track_id": track_id}, |row| {
            let artist_read = common_row_to_artistread(row);

            Ok(artist_read)
        })?
        .collect::<Result<Vec<_>, rusqlite::Error>>()?;

    Ok(result)
}

/// Get the `last_position` for the given `track`.
///
/// # Panics
///
/// If the database schema does not match what is expected.
pub fn get_last_position(conn: &Connection, track: &Path) -> Result<Option<Duration>> {
    let (file_dir, file_stem, file_ext) = path_to_db_comp(track)?;
    let file_dir = file_dir.to_string_lossy();
    let file_stem = file_stem.to_string_lossy();
    let file_ext = file_ext.to_string_lossy();

    let mut stmt = conn.prepare_cached(indoc!{"
        SELECT last_position FROM tracks
        WHERE tracks.file_dir=:file_dir AND tracks.file_stem=:file_stem AND tracks.file_ext=:file_ext;
    "})?;

    let result: Option<Integer> = stmt.query_row(
        named_params! {":file_dir": file_dir, ":file_stem": file_stem, ":file_ext": file_ext},
        |row| row.get(0),
    )?;

    let last_position = result.map(|v: Integer| {
        let int = u64::try_from(v.max(0)).unwrap();
        Duration::from_secs(int)
    });

    Ok(last_position)
}

/// Set the `last_positon` for the given `track`.
pub fn set_last_position(conn: &Connection, track: &Path, to: Option<Duration>) -> Result<()> {
    let (file_dir, file_stem, file_ext) = path_to_db_comp(track)?;
    let file_dir = file_dir.to_string_lossy();
    let file_stem = file_stem.to_string_lossy();
    let file_ext = file_ext.to_string_lossy();

    let last_position = to.map(|v| v.as_secs().cast_signed());

    let mut stmt = conn.prepare_cached(indoc!{"
        UPDATE tracks SET last_position=:last_position
        WHERE tracks.file_dir=:file_dir AND tracks.file_stem=:file_stem AND tracks.file_ext=:file_ext;
    "})?;

    let affected = stmt.execute(named_params! {":file_dir": file_dir, ":file_stem": file_stem, ":file_ext": file_ext, ":last_position": last_position})?;

    // update would otherwise fail silently
    if affected == 0 {
        bail!("Track not found");
    }

    Ok(())
}

/// Get all tracks associated with the given album.
///
/// # Panics
///
/// If the database schema does not match what is expected.
pub fn get_tracks_from_album(
    conn: &Connection,
    album_title: &str,
    album_artist: &str,
    order: RowOrdering,
) -> Result<Vec<TrackRead>> {
    let stmt = formatdoc! {"
        SELECT 
            tracks.id AS track_id, tracks.file_dir, tracks.file_stem, tracks.file_ext, tracks.duration, tracks.last_position,
            tracks.added_at,
            tracks.total_play_count, tracks.last_played_at,
            tracks_metadata.title AS track_title, tracks_metadata.artist_display, tracks_metadata.genre,
            tracks_metadata.disc_number, tracks_metadata.track_number,
            albums.id AS album_id, albums.title AS album_title
        FROM tracks
        LEFT JOIN tracks_metadata ON tracks.id=tracks_metadata.track
        LEFT JOIN albums ON tracks.album = albums.id
        WHERE albums.title=:album_title AND albums.artist_display=:album_artist
        ORDER BY {};
        ",
        order.as_sql()
    };
    let mut stmt = conn.prepare_cached(&stmt)?;

    let result: Vec<TrackRead> = stmt
        .query_map(
            named_params! {":album_title": album_title, ":album_artist": album_artist},
            |row| {
                let trackread = common_row_to_trackread(conn, row);

                Ok(trackread)
            },
        )?
        .collect::<Result<Vec<_>, rusqlite::Error>>()?;

    Ok(result)
}

/// Return one album in disc and track order. Missing disc tags mean disc one;
/// unnumbered tracks follow numbered tracks on the same disc.
pub fn get_album_tracks_in_play_order(
    conn: &Connection,
    album_title: &str,
    album_artist: &str,
) -> Result<Vec<TrackRead>> {
    let mut tracks = get_tracks_from_album(conn, album_title, album_artist, RowOrdering::IdAsc)?;
    let position = |t: &TrackRead| {
        (
            t.disc_number.unwrap_or(1),
            t.track_number.is_none(),
            t.track_number,
        )
    };
    tracks.sort_by(|a, b| {
        position(a)
            .cmp(&position(b))
            .then_with(|| alphanumeric_sort::compare_path(a.as_pathbuf(), b.as_pathbuf()))
    });
    Ok(tracks)
}

/// Get all tracks associated with the given artist.
///
/// # Panics
///
/// If the database schema does not match what is expected.
pub fn get_tracks_from_artist(
    conn: &Connection,
    artist: &str,
    order: RowOrdering,
) -> Result<Vec<TrackRead>> {
    let stmt = formatdoc! {"
        SELECT 
            tracks.id AS track_id, tracks.file_dir, tracks.file_stem, tracks.file_ext, tracks.duration, tracks.last_position,
            tracks.added_at,
            tracks.total_play_count, tracks.last_played_at,
            tracks_metadata.title AS track_title, tracks_metadata.artist_display, tracks_metadata.genre,
            tracks_metadata.disc_number, tracks_metadata.track_number,
            albums.id AS album_id, albums.title AS album_title
        FROM tracks
        LEFT JOIN tracks_metadata ON tracks.id=tracks_metadata.track
        LEFT JOIN albums ON tracks.album = albums.id
        INNER JOIN tracks_artists ON tracks.id = tracks_artists.track
        INNER JOIN artists ON artists.id=tracks_artists.artist
        WHERE artists.artist=:artist
        ORDER BY {};
        ",
        order.as_sql()
    };
    let mut stmt = conn.prepare_cached(&stmt)?;

    let result: Vec<TrackRead> = stmt
        .query_map(named_params! {":artist": artist}, |row| {
            let trackread = common_row_to_trackread(conn, row);

            Ok(trackread)
        })?
        .collect::<Result<Vec<_>, rusqlite::Error>>()?;

    Ok(result)
}

/// Get all tracks associated with a genre.
///
/// Note `None` will use `IS NULL` to find all tracks without a genre.
///
/// # Panics
///
/// If the database schema does not match what is expected.
pub fn get_tracks_from_genre(
    conn: &Connection,
    genre: Option<&str>,
    order: RowOrdering,
) -> Result<Vec<TrackRead>> {
    let (where_clause, params): (&str, &[(&str, &str)]) = if let Some(genre) = genre {
        ("tracks_metadata.genre=:genre", &[(":genre", genre)])
    } else {
        ("tracks_metadata.genre IS NULL", &[])
    };

    let stmt = formatdoc! {"
        SELECT
            tracks.id AS track_id, tracks.file_dir, tracks.file_stem, tracks.file_ext, tracks.duration, tracks.last_position,
            tracks.added_at,
            tracks.total_play_count, tracks.last_played_at,
            tracks_metadata.title AS track_title, tracks_metadata.artist_display, tracks_metadata.genre,
            tracks_metadata.disc_number, tracks_metadata.track_number,
            albums.id AS album_id, albums.title AS album_title
        FROM tracks
        INNER JOIN tracks_metadata ON tracks.id=tracks_metadata.track
        LEFT JOIN albums ON tracks.album = albums.id
        WHERE {where_clause}
        ORDER BY {};
        ",
        order.as_sql()
    };
    let mut stmt = conn.prepare(&stmt)?;

    let result: Vec<TrackRead> = stmt
        .query_map(params, |row| {
            let trackread = common_row_to_trackread(conn, row);

            Ok(trackread)
        })?
        .collect::<Result<Vec<_>, rusqlite::Error>>()?;

    Ok(result)
}

/// Get all tracks associated with the given directory.
///
/// # Panics
///
/// If the database schema does not match what is expected.
pub fn get_tracks_from_directory(
    conn: &Connection,
    dir: &Path,
    order: RowOrdering,
) -> Result<Vec<TrackRead>> {
    validate_path(dir)?;
    let dir = dir.to_string_lossy();

    let stmt = formatdoc! {"
        SELECT 
            tracks.id AS track_id, tracks.file_dir, tracks.file_stem, tracks.file_ext, tracks.duration, tracks.last_position,
            tracks.added_at,
            tracks.total_play_count, tracks.last_played_at,
            tracks_metadata.title AS track_title, tracks_metadata.artist_display, tracks_metadata.genre,
            tracks_metadata.disc_number, tracks_metadata.track_number,
            albums.id AS album_id, albums.title AS album_title
        FROM tracks
        LEFT JOIN tracks_metadata ON tracks.id = tracks_metadata.track
        LEFT JOIN albums ON tracks.album = albums.id
        WHERE tracks.file_dir=:dir
        ORDER BY {};
        ",
        order.as_sql()
    };
    let mut stmt = conn.prepare(&stmt)?;

    let result: Vec<TrackRead> = stmt
        .query_map(named_params! {":dir": dir}, |row| {
            let trackread = common_row_to_trackread(conn, row);

            Ok(trackread)
        })?
        .collect::<Result<Vec<_>, rusqlite::Error>>()?;

    Ok(result)
}

/// Get all tracks that match a genre `like`.
///
/// # Panics
///
/// If the database schema does not match what is expected.
pub fn get_tracks_from_genre_like(
    conn: &Connection,
    genre_like: &str,
    order: RowOrdering,
) -> Result<Vec<TrackRead>> {
    let stmt = formatdoc! {"
        SELECT
            tracks.id AS track_id, tracks.file_dir, tracks.file_stem, tracks.file_ext, tracks.duration, tracks.last_position,
            tracks.added_at,
            tracks.total_play_count, tracks.last_played_at,
            tracks_metadata.title AS track_title, tracks_metadata.artist_display, tracks_metadata.genre,
            tracks_metadata.disc_number, tracks_metadata.track_number,
            albums.id AS album_id, albums.title AS album_title
        FROM tracks
        INNER JOIN tracks_metadata ON tracks.id = tracks_metadata.track
        LEFT JOIN albums ON tracks.album = albums.id
        WHERE tracks_metadata.genre LIKE :genre_like
        ORDER BY {};
        ",
        order.as_sql()
    };
    let mut stmt = conn.prepare(&stmt)?;

    let result: Vec<TrackRead> = stmt
        .query_map(named_params! {":genre_like": genre_like}, |row| {
            let trackread = common_row_to_trackread(conn, row);

            Ok(trackread)
        })?
        .collect::<Result<Vec<_>, rusqlite::Error>>()?;

    Ok(result)
}

/// Get all tracks associated with a genre.
///
/// # Panics
///
/// If the database schema does not match what is expected.
pub fn get_track_from_path(conn: &Connection, path: &Path) -> Result<TrackRead> {
    let (file_dir, file_stem, file_ext) = path_to_db_comp(path)?;
    let file_dir = file_dir.to_string_lossy();
    let file_stem = file_stem.to_string_lossy();
    let file_ext = file_ext.to_string_lossy();

    let mut stmt = conn.prepare(indoc! {"
        SELECT
            tracks.id AS track_id, tracks.file_dir, tracks.file_stem, tracks.file_ext, tracks.duration, tracks.last_position,
            tracks.added_at, tracks.total_play_count, tracks.last_played_at,
            tracks_metadata.title AS track_title, tracks_metadata.artist_display, tracks_metadata.genre,
            tracks_metadata.disc_number, tracks_metadata.track_number,
            albums.id AS album_id, albums.title AS album_title
        FROM tracks
        INNER JOIN tracks_metadata ON tracks.id=tracks_metadata.track
        LEFT JOIN albums ON tracks.album = albums.id
        WHERE tracks.file_dir=:file_dir AND tracks.file_stem=:file_stem AND tracks.file_ext=:file_ext;
        ",
    })?;

    let result: TrackRead = stmt.query_row(
        named_params! {":file_dir": file_dir, ":file_stem": file_stem, ":file_ext": file_ext},
        |row| {
            let trackread = common_row_to_trackread(conn, row);

            Ok(trackread)
        },
    )?;

    Ok(result)
}

/// Common function that converts a well-known named row to a [`TrackRead`].
///
/// For row names look at [`get_all_tracks`].
fn common_row_to_trackread(conn: &Connection, row: &Row<'_>) -> TrackRead {
    let file_dir = row
        .get("file_dir")
        .map(|v: String| PathBuf::from(v))
        .unwrap();
    let file_stem = row
        .get("file_stem")
        .map(|v: String| OsString::from(v))
        .unwrap();
    let file_ext = row
        .get("file_ext")
        .map(|v: String| OsString::from(v))
        .unwrap();
    let id = row.get("track_id").unwrap();

    let duration = row.get("duration").ok().map(|v: Integer| {
        let int = u64::try_from(v.max(0)).unwrap();
        Duration::from_secs(int)
    });
    let last_position = row.get("last_position").ok().map(|v: Integer| {
        let int = u64::try_from(v.max(0)).unwrap();
        Duration::from_secs(int)
    });
    let title = row.get("track_title").unwrap_or_default();
    let genre = row.get("genre").unwrap_or_default();
    let artist_display = row.get("artist_display").unwrap_or_default();

    let album_id = row.get("album_id").ok();
    let album_title = row.get("album_title").ok();

    let album = if let (Some(album_id), Some(album_title)) = (album_id, album_title) {
        Some(AlbumRead {
            id: album_id,
            title: album_title,
        })
    } else {
        None
    };

    let artists = match get_all_artists_for_track(conn, id) {
        Ok(v) => v,
        Err(err) => {
            warn!("Error resolving artists for a track: {err:#?}");
            Vec::new()
        }
    };

    let total_play_count: u64 = row
        .get::<_, i64>("total_play_count")
        .unwrap_or(0)
        .max(0)
        .cast_unsigned();
    let last_played_at: Option<u64> = row
        .get::<_, i64>("last_played_at")
        .ok()
        .filter(|v| *v >= 0)
        .map(i64::cast_unsigned);
    let added_at: Option<u64> = row
        .get::<_, i64>("added_at")
        .ok()
        .filter(|v| *v >= 0)
        .map(i64::cast_unsigned);

    TrackRead {
        id,
        file_dir,
        file_stem,
        file_ext,
        duration,
        last_position,
        total_play_count,
        last_played_at,
        added_at,
        album,
        title,
        genre,
        disc_number: row.get("disc_number").unwrap(),
        track_number: row.get("track_number").unwrap(),
        artist_display,
        artists,
    }
}

/// Check if an entry for the given `track` exists.
pub fn track_exists(conn: &Connection, track: &Path) -> Result<bool> {
    Ok(track_scan_state(conn, track)?.is_some())
}

/// Return the track ID and whether its disc and track tags have already been scanned.
pub(super) fn track_scan_state(conn: &Connection, track: &Path) -> Result<Option<(Integer, bool)>> {
    let (file_dir, file_stem, file_ext) = path_to_db_comp(track)?;
    let file_dir = file_dir.to_string_lossy();
    let file_stem = file_stem.to_string_lossy();
    let file_ext = file_ext.to_string_lossy();

    let mut stmt = conn.prepare_cached(indoc!{"
        SELECT tracks.id, COALESCE(tracks_metadata.numbers_scanned, 0)
        FROM tracks
        LEFT JOIN tracks_metadata ON tracks.id = tracks_metadata.track
        WHERE tracks.file_dir=:file_dir AND tracks.file_stem=:file_stem AND tracks.file_ext=:file_ext;
    "})?;

    Ok(stmt
        .query_row(
            named_params! {":file_dir": file_dir, ":file_stem": file_stem, ":file_ext": file_ext},
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

/// Fill just the new tags on an incremental scan, leaving existing metadata intact.
pub(super) fn backfill_track_numbers(
    conn: &Connection,
    id: Integer,
    disc: Option<u32>,
    track: Option<u32>,
) -> Result<()> {
    conn.execute(
        indoc! {"
            INSERT INTO tracks_metadata (track, disc_number, track_number, numbers_scanned)
            VALUES (?1, ?2, ?3, 1)
            ON CONFLICT(track) DO UPDATE SET disc_number=excluded.disc_number,
                track_number=excluded.track_number, numbers_scanned=1
            WHERE numbers_scanned=0;
        "},
        (id, disc, track),
    )?;
    Ok(())
}

/// Get all genres that are currently in the database.
/// Note that `NULL` will be mapped to `[unknown]`
///
/// # Panics
///
/// If sqlite somehow does not return what is expected.
pub fn all_distinct_genres(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(indoc! {"
        SELECT DISTINCT tracks_metadata.genre
        FROM tracks_metadata
        ",
    })?;

    let result: Vec<String> = stmt
        .query_map(named_params! {}, |row| {
            let res = row.get(0).unwrap_or_else(|_| "[unknown]".to_string());
            Ok(res)
        })?
        .collect::<Result<Vec<_>, rusqlite::Error>>()?;

    Ok(result)
}

/// Get all distinct directories.
///
/// # Panics
///
/// If sqlite somehow does not return what is expected.
pub fn all_distinct_directories(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(indoc! {"
        SELECT DISTINCT tracks.file_dir
        FROM tracks
        ",
    })?;

    let result: Vec<String> = stmt
        .query_map(named_params! {}, |row| {
            let res = row.get(0).unwrap();
            Ok(res)
        })?
        .collect::<Result<Vec<_>, rusqlite::Error>>()?;

    Ok(result)
}

/// Increment `total_play_count` for the given track by 1.
///
/// The track is identified by its file path. If the track is not found, this is a no-op.
pub fn increment_total_play_count(conn: &Connection, track: &Path) -> Result<()> {
    let (file_dir, file_stem, file_ext) = path_to_db_comp(track)?;
    let file_dir = file_dir.to_string_lossy();
    let file_stem = file_stem.to_string_lossy();
    let file_ext = file_ext.to_string_lossy();

    conn.execute(
        "UPDATE tracks SET total_play_count = total_play_count + 1
        WHERE file_dir=:file_dir AND file_stem=:file_stem AND file_ext=:file_ext;",
        named_params! {
            ":file_dir": file_dir.as_ref(),
            ":file_stem": file_stem.as_ref(),
            ":file_ext": file_ext.as_ref(),
        },
    )?;

    Ok(())
}

/// Set `last_played_at` to the given unix epoch timestamp for the given track.
///
/// The track is identified by its file path. If the track is not found, this is a no-op.
pub fn set_last_played_at(conn: &Connection, track: &Path, timestamp: u64) -> Result<()> {
    let (file_dir, file_stem, file_ext) = path_to_db_comp(track)?;
    let file_dir = file_dir.to_string_lossy();
    let file_stem = file_stem.to_string_lossy();
    let file_ext = file_ext.to_string_lossy();

    conn.execute(
        "UPDATE tracks SET last_played_at=:timestamp
        WHERE file_dir=:file_dir AND file_stem=:file_stem AND file_ext=:file_ext;",
        named_params! {
            ":timestamp": timestamp.cast_signed(),
            ":file_dir": file_dir.as_ref(),
            ":file_stem": file_stem.as_ref(),
            ":file_ext": file_ext.as_ref(),
        },
    )?;

    Ok(())
}

/// Remove all tracks-artists mappings for the given path or track id.
///
/// Returns the number of deleted rows. Will return `Ok(0)` if the query did not do anything.
///
/// # Panics
///
/// If the database schema does not match what is expected.
pub fn delete_tracks_artists_mapping_for(
    conn: &Connection,
    track: Either<&Path, Integer>,
) -> Result<usize> {
    let (where_clause, params): (&str, &[(&str, &dyn ToSql)]) = match track {
        Either::Left(path) => {
            let (file_dir, file_stem, file_ext) = path_to_db_comp(path)?;

            let where_c = indoc! {"
                (
                    SELECT tracks.id FROM tracks
                    WHERE tracks.file_dir=:file_dir AND tracks.file_stem=:file_stem AND tracks.file_ext=:file_ext
                )
            "};

            // for some reason rust does not like the following "to_str().unwrap()" to be their own binding
            (
                where_c,
                &[
                    (":file_dir", &file_dir.to_str().unwrap()),
                    (":file_stem", &file_stem.to_str().unwrap()),
                    (":file_ext", &file_ext.to_str().unwrap()),
                ],
            )
        }
        Either::Right(ref id) => (":track_id", &[(":track_id", id)]),
    };

    let stmt = formatdoc! {"
        DELETE FROM tracks_artists
        WHERE tracks_artists.track = {where_clause};
    "};

    let mut stmt = conn.prepare_cached(&stmt)?;

    let affected = stmt.execute(params).optional()?.unwrap_or_default();

    Ok(affected)
}

#[cfg(test)]
mod tests {
    use std::{
        ffi::{OsStr, OsString},
        path::{Path, PathBuf},
        time::Duration,
    };

    use either::Either;
    use pretty_assertions::assert_eq;

    use crate::{
        new_database::{
            album_insert::AlbumInsertable,
            artist_insert::ArtistInsertable,
            test_utils::{gen_database, test_path},
            track_insert::TrackInsertable,
            track_ops::{
                AlbumRead, ArtistRead, RowOrdering, TrackRead, all_distinct_directories,
                all_distinct_genres, count_all_track_artist_mapping,
                delete_tracks_artists_mapping_for, get_album_tracks_in_play_order,
                get_all_artists_for_track, get_all_tracks, get_last_position, get_track_from_path,
                get_tracks_from_album, get_tracks_from_artist, get_tracks_from_directory,
                get_tracks_from_genre, get_tracks_from_genre_like, set_last_position, track_exists,
            },
        },
        track::TrackMetadata,
    };

    #[test]
    fn artists_for_track() {
        let db = gen_database();

        let track = TrackInsertable {
            file_dir: Path::new("/somewhere"),
            file_stem: OsStr::new("file"),
            file_ext: OsStr::new("ext"),
            duration: Some(Duration::from_secs(10)),
            last_position: None,
            album: Some(Either::Left(
                AlbumInsertable {
                    title: "AlbumA",
                    artist_display: "ArtistA",
                    artists: vec![Either::Left(ArtistInsertable { artist: "ArtistA" }.into())],
                }
                .into(),
            )),
            title: Some("file test"),
            genre: None,
            disc_number: None,
            track_number: None,
            artist_display: Some("ArtistA feat. ArtistB"),
            artists: vec![
                Either::Left(ArtistInsertable { artist: "ArtistA" }.into()),
                Either::Left(ArtistInsertable { artist: "ArtistB" }.into()),
            ],
        };
        let track_id = track.try_insert_or_update(&db.get_connection()).unwrap();

        let mut all_artists: Vec<String> =
            get_all_artists_for_track(&db.get_connection(), track_id)
                .unwrap()
                .into_iter()
                .map(|v| v.name)
                .collect();
        // just making sure they are consistently ordered
        all_artists.sort();

        assert_eq!(all_artists, &["ArtistA", "ArtistB"]);
    }

    #[test]
    fn all_tracks() {
        let db = gen_database();

        let track = TrackInsertable {
            file_dir: Path::new("/somewhere"),
            file_stem: OsStr::new("file"),
            file_ext: OsStr::new("ext"),
            duration: Some(Duration::from_secs(10)),
            last_position: None,
            album: Some(Either::Left(
                AlbumInsertable {
                    title: "AlbumA",
                    artist_display: "ArtistA",
                    artists: vec![Either::Left(ArtistInsertable { artist: "ArtistA" }.into())],
                }
                .into(),
            )),
            title: Some("file test"),
            genre: None,
            disc_number: Some(2),
            track_number: Some(11),
            artist_display: Some("ArtistA"),
            artists: vec![Either::Left(ArtistInsertable { artist: "ArtistA" }.into())],
        };
        let _track_id = track.try_insert_or_update(&db.get_connection()).unwrap();

        let all_tracks = get_all_tracks(&db.get_connection(), RowOrdering::IdAsc).unwrap();

        let mut expected = all_tracks[0].clone();
        let inserted_at = expected.added_at.take();
        assert!(inserted_at.is_some(), "added_at should be set by insert");

        assert_eq!(
            expected,
            TrackRead {
                id: 1,
                file_dir: PathBuf::from("/somewhere"),
                file_stem: OsString::from("file"),
                file_ext: OsString::from("ext"),
                duration: Some(Duration::from_secs(10)),
                last_position: None,
                total_play_count: 0,
                last_played_at: None,
                added_at: None,
                album: Some(AlbumRead {
                    id: 1,
                    title: "AlbumA".to_string()
                }),
                title: Some("file test".to_string()),
                genre: None,
                disc_number: Some(2),
                track_number: Some(11),
                artist_display: Some("ArtistA".to_string()),
                artists: vec![ArtistRead {
                    id: 1,
                    name: "ArtistA".to_string()
                }]
            }
        );
    }

    #[test]
    fn last_position_some() {
        let db = gen_database();

        let track = TrackInsertable {
            file_dir: &test_path(Path::new("/somewhere")),
            file_stem: OsStr::new("file"),
            file_ext: OsStr::new("ext"),
            duration: Some(Duration::from_secs(10)),
            last_position: Some(Duration::from_secs(5)),
            album: Some(Either::Left(
                AlbumInsertable {
                    title: "AlbumA",
                    artist_display: "ArtistA",
                    artists: vec![Either::Left(ArtistInsertable { artist: "ArtistA" }.into())],
                }
                .into(),
            )),
            title: Some("file test"),
            genre: None,
            disc_number: None,
            track_number: None,
            artist_display: Some("ArtistA"),
            artists: vec![Either::Left(ArtistInsertable { artist: "ArtistA" }.into())],
        };
        let path = &test_path(Path::new("/somewhere/file.ext"));
        let _track_id = track.try_insert_or_update(&db.get_connection()).unwrap();

        let last_position = get_last_position(&db.get_connection(), path).unwrap();

        assert_eq!(last_position, Some(Duration::from_secs(5)));

        set_last_position(&db.get_connection(), path, None).unwrap();

        let last_position = get_last_position(&db.get_connection(), path).unwrap();

        assert_eq!(last_position, None);
    }

    #[test]
    fn last_position_none() {
        let db = gen_database();

        let track = TrackInsertable {
            file_dir: &test_path(Path::new("/somewhere")),
            file_stem: OsStr::new("file"),
            file_ext: OsStr::new("ext"),
            duration: Some(Duration::from_secs(10)),
            last_position: None,
            album: Some(Either::Left(
                AlbumInsertable {
                    title: "AlbumA",
                    artist_display: "ArtistA",
                    artists: vec![Either::Left(ArtistInsertable { artist: "ArtistA" }.into())],
                }
                .into(),
            )),
            title: Some("file test"),
            genre: None,
            disc_number: None,
            track_number: None,
            artist_display: Some("ArtistA"),
            artists: vec![Either::Left(ArtistInsertable { artist: "ArtistA" }.into())],
        };
        let path = &test_path(Path::new("/somewhere/file.ext"));
        let _track_id = track.try_insert_or_update(&db.get_connection()).unwrap();

        let last_position = get_last_position(&db.get_connection(), path).unwrap();

        assert_eq!(last_position, None);

        set_last_position(&db.get_connection(), path, Some(Duration::from_secs(5))).unwrap();

        let last_position = get_last_position(&db.get_connection(), path).unwrap();

        assert_eq!(last_position, Some(Duration::from_secs(5)));
    }

    #[test]
    fn last_position_not_found() {
        let db = gen_database();

        let path = &test_path(Path::new("/somewhere/file.ext"));

        // get
        let err = get_last_position(&db.get_connection(), path).unwrap_err();
        let err = err.downcast::<rusqlite::Error>().unwrap();

        assert_eq!(err, rusqlite::Error::QueryReturnedNoRows);

        // set
        let err = set_last_position(&db.get_connection(), path, None).unwrap_err();

        assert!(err.to_string().contains("Track not found"));
    }

    #[test]
    fn tracks_by_album() {
        let db = gen_database();

        let metadata = TrackMetadata {
            album: Some("AlbumA".to_string()),
            album_artist: Some("ArtistA".to_string()),
            album_artists: Some(vec!["ArtistA".to_string()]),
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileA1".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileA1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            album: Some("AlbumA".to_string()),
            album_artist: Some("ArtistA".to_string()),
            album_artists: Some(vec!["ArtistA".to_string()]),
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileA2".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileA2.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            album: Some("AlbumB".to_string()),
            album_artist: Some("ArtistA".to_string()),
            album_artists: Some(vec!["ArtistA".to_string()]),
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileB1".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileB1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let res = get_tracks_from_album(
            &db.get_connection(),
            "AlbumA",
            "ArtistA",
            RowOrdering::IdAsc,
        )
        .unwrap();
        let res: Vec<String> = res.into_iter().map(|v| v.title.unwrap()).collect();

        assert_eq!(&res, &["FileA1", "FileA2"]);
    }

    #[test]
    fn album_sort_by_disc_then_track_with_natural_path_ties() {
        let db = gen_database();
        let conn = db.get_connection();
        for (name, disc_number, track_number) in [
            ("a", Some(2), Some(1)),
            ("missing10", None, None),
            ("missing2", Some(1), None),
            ("b", None, Some(10)),
            ("z10", Some(1), Some(2)),
            ("z2", None, Some(2)),
        ] {
            let metadata = TrackMetadata {
                album: Some("Album".into()),
                album_artist: Some("Artist".into()),
                disc_number,
                track_number,
                ..Default::default()
            };
            let path = test_path(Path::new("/music")).join(format!("{name}.mp3"));
            TrackInsertable::try_from_track(&path, &metadata)
                .unwrap()
                .try_insert_or_update(&conn)
                .unwrap();
        }

        let tracks = get_album_tracks_in_play_order(&conn, "Album", "Artist").unwrap();
        let names: Vec<_> = tracks
            .iter()
            .map(|t| t.file_stem.to_str().unwrap())
            .collect();
        assert_eq!(names, ["z2", "z10", "b", "missing2", "missing10", "a"]);
    }

    #[test]
    fn library_track_round_trip_preserves_number_presence() {
        use crate::{player::protobuf::library, track::Track};
        use prost::Message;

        let db = gen_database();
        let conn = db.get_connection();
        let path = test_path(Path::new("/music/song.mp3"));
        for (disc_number, track_number) in [(Some(2), Some(11)), (None, Some(0)), (None, None)] {
            let metadata = TrackMetadata {
                disc_number,
                track_number,
                ..Default::default()
            };
            TrackInsertable::try_from_track(&path, &metadata)
                .unwrap()
                .try_insert_or_update(&conn)
                .unwrap();

            let row = get_track_from_path(&conn, &path).unwrap();
            let loaded = Track::from(row.clone());
            for message in [library::Track::from(row), library::Track::from(loaded)] {
                let wire = message.encode_to_vec();
                let decoded = library::Track::decode(wire.as_slice()).unwrap();
                let track = Track::try_from(decoded).unwrap();
                let data = track.as_track().unwrap();
                assert_eq!(data.disc_number(), disc_number);
                assert_eq!(data.track_number(), track_number);
            }
        }
    }

    #[test]
    fn tracks_by_artist() {
        let db = gen_database();

        let metadata = TrackMetadata {
            album: Some("AlbumA".to_string()),
            album_artist: Some("ArtistA".to_string()),
            album_artists: Some(vec!["ArtistA".to_string()]),
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileA1".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileA1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            album: Some("AlbumA".to_string()),
            album_artist: Some("ArtistB".to_string()),
            album_artists: Some(vec!["ArtistB".to_string()]),
            artist: Some("ArtistB".to_string()),
            artists: Some(vec!["ArtistB".to_string()]),
            title: Some("FileA2".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileA2.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            album: Some("AlbumB".to_string()),
            album_artist: Some("ArtistB".to_string()),
            album_artists: Some(vec!["ArtistB".to_string()]),
            artist: Some("ArtistB".to_string()),
            artists: Some(vec!["ArtistB".to_string()]),
            title: Some("FileB1".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileB1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let res =
            get_tracks_from_artist(&db.get_connection(), "ArtistB", RowOrdering::IdAsc).unwrap();
        let res: Vec<String> = res.into_iter().map(|v| v.title.unwrap()).collect();

        assert_eq!(&res, &["FileA2", "FileB1"]);
    }

    #[test]
    fn tracks_by_genre() {
        let db = gen_database();

        let metadata = TrackMetadata {
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileA1".to_string()),
            duration: Some(Duration::from_secs(10)),
            genre: Some("Rock".to_string()),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileA1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileA2".to_string()),
            duration: Some(Duration::from_secs(10)),
            genre: Some("Pop".to_string()),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileA2.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileB1".to_string()),
            duration: Some(Duration::from_secs(10)),
            genre: None,
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileB1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let res =
            get_tracks_from_genre(&db.get_connection(), Some("Rock"), RowOrdering::IdAsc).unwrap();
        let res: Vec<String> = res.into_iter().map(|v| v.title.unwrap()).collect();

        assert_eq!(&res, &["FileA1"]);
    }

    #[test]
    fn tracks_by_genre_like() {
        let db = gen_database();

        let metadata = TrackMetadata {
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileA1".to_string()),
            duration: Some(Duration::from_secs(10)),
            genre: Some("Rock".to_string()),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileA1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileA2".to_string()),
            duration: Some(Duration::from_secs(10)),
            genre: Some("Pop".to_string()),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileA2.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileB1".to_string()),
            duration: Some(Duration::from_secs(10)),
            genre: None,
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileB1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let res =
            get_tracks_from_genre_like(&db.get_connection(), "%pop%", RowOrdering::IdAsc).unwrap();
        let res: Vec<String> = res.into_iter().map(|v| v.title.unwrap()).collect();

        assert_eq!(&res, &["FileA2"]);
    }

    #[test]
    fn tracks_by_genre_null() {
        let db = gen_database();

        let metadata = TrackMetadata {
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileA1".to_string()),
            duration: Some(Duration::from_secs(10)),
            genre: Some("Rock".to_string()),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileA1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileA2".to_string()),
            duration: Some(Duration::from_secs(10)),
            genre: Some("Pop".to_string()),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileA2.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileB1".to_string()),
            duration: Some(Duration::from_secs(10)),
            genre: None,
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileB1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let res = get_tracks_from_genre(&db.get_connection(), None, RowOrdering::IdAsc).unwrap();
        let res: Vec<String> = res.into_iter().map(|v| v.title.unwrap()).collect();

        assert_eq!(&res, &["FileB1"]);
    }

    #[test]
    fn genre_distinct() {
        let db = gen_database();

        let metadata = TrackMetadata {
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileA1".to_string()),
            duration: Some(Duration::from_secs(10)),
            genre: Some("Rock".to_string()),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileA1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileA2".to_string()),
            duration: Some(Duration::from_secs(10)),
            genre: Some("Pop".to_string()),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileA2.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileB1".to_string()),
            duration: Some(Duration::from_secs(10)),
            genre: None,
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileB1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileB2".to_string()),
            duration: Some(Duration::from_secs(10)),
            genre: Some("Rock".to_string()),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileB2.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let res = all_distinct_genres(&db.get_connection()).unwrap();

        assert_eq!(&res, &["Rock", "Pop", "[unknown]"]);
    }

    #[test]
    fn exists() {
        let db = gen_database();

        let metadata = TrackMetadata {
            title: Some("FileA1".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileA1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let res = track_exists(&db.get_connection(), path).unwrap();

        assert!(res);

        let res = track_exists(
            &db.get_connection(),
            &test_path(Path::new("/somewhere/else.ext")),
        )
        .unwrap();

        assert!(!res);
    }

    #[test]
    fn single_track() {
        let db = gen_database();

        let metadata = TrackMetadata {
            title: Some("FileA1".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileA1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let res = get_track_from_path(&db.get_connection(), path).unwrap();

        assert_eq!(res.title, Some("FileA1".to_string()));

        let err = get_track_from_path(
            &db.get_connection(),
            &test_path(Path::new("/somewhere/else.ext")),
        )
        .unwrap_err();
        let err = err.downcast::<rusqlite::Error>().unwrap();

        assert_eq!(err, rusqlite::Error::QueryReturnedNoRows);
    }

    #[test]
    fn track_read_to_path() {
        let read = TrackRead {
            id: 0,
            file_dir: PathBuf::from("/path/to/somewhere"),
            file_stem: OsString::from("filename"),
            file_ext: OsString::from("ext"),
            duration: None,
            last_position: None,
            total_play_count: 0,
            last_played_at: None,
            added_at: None,
            album: None,
            title: None,
            genre: None,
            disc_number: None,
            track_number: None,
            artist_display: None,
            artists: Vec::new(),
        };

        assert_eq!(
            read.as_pathbuf(),
            PathBuf::from("/path/to/somewhere/filename.ext")
        );
    }

    #[test]
    fn distinct_directories() {
        let db = gen_database();

        let metadata = TrackMetadata {
            album: Some("AlbumA".to_string()),
            album_artist: Some("ArtistA".to_string()),
            album_artists: Some(vec!["ArtistA".to_string()]),
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileA1".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/dirA/fileA1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            album: Some("AlbumA".to_string()),
            album_artist: Some("ArtistA".to_string()),
            album_artists: Some(vec!["ArtistA".to_string()]),
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileA2".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/dirA/fileA2.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            album: Some("AlbumB".to_string()),
            album_artist: Some("ArtistA".to_string()),
            album_artists: Some(vec!["ArtistA".to_string()]),
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileB1".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/dirB/fileB1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let res = all_distinct_directories(&db.get_connection()).unwrap();

        assert_eq!(
            &res,
            &[
                test_path(Path::new("/somewhere/dirA")).to_string_lossy(),
                test_path(Path::new("/somewhere/dirB")).to_string_lossy()
            ]
        );
    }

    #[test]
    fn tracks_by_directory() {
        let db = gen_database();

        let metadata = TrackMetadata {
            album: Some("AlbumA".to_string()),
            album_artist: Some("ArtistA".to_string()),
            album_artists: Some(vec!["ArtistA".to_string()]),
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileA1".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/dirA/fileA1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            album: Some("AlbumA".to_string()),
            album_artist: Some("ArtistA".to_string()),
            album_artists: Some(vec!["ArtistA".to_string()]),
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileA2".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/dirA/fileA2.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            album: Some("AlbumB".to_string()),
            album_artist: Some("ArtistA".to_string()),
            album_artists: Some(vec!["ArtistA".to_string()]),
            artist: Some("ArtistA".to_string()),
            artists: Some(vec!["ArtistA".to_string()]),
            title: Some("FileB1".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/dirB/fileB1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let res = get_tracks_from_directory(
            &db.get_connection(),
            &test_path(Path::new("/somewhere/dirA")),
            RowOrdering::IdAsc,
        )
        .unwrap();
        let res: Vec<String> = res.into_iter().map(|v| v.title.unwrap()).collect();

        assert_eq!(&res, &["FileA1", "FileA2"]);
    }

    #[test]
    fn delete_tracks_artists_mapping() {
        let db = gen_database();

        let metadata = TrackMetadata {
            artist: Some("ArtistA feat. ArtistB".to_string()),
            artists: Some(vec!["ArtistA".to_string(), "ArtistB".to_string()]),
            title: Some("FileA1".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let path_a1 = &test_path(Path::new("/somewhere/fileA1.ext"));
        let insertable = TrackInsertable::try_from_track(path_a1, &metadata).unwrap();
        let _ = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let metadata = TrackMetadata {
            artist: Some("ArtistA feat. ArtistB".to_string()),
            artists: Some(vec!["ArtistA".to_string(), "ArtistB".to_string()]),
            title: Some("FileB1".to_string()),
            duration: Some(Duration::from_secs(10)),
            ..Default::default()
        };
        let path = &test_path(Path::new("/somewhere/fileB1.ext"));
        let insertable = TrackInsertable::try_from_track(path, &metadata).unwrap();
        let track2_id = insertable
            .try_insert_or_update(&db.get_connection())
            .unwrap();

        let mapping_counts = count_all_track_artist_mapping(&db.get_connection()).unwrap();

        assert_eq!(mapping_counts, 4);

        let affected =
            delete_tracks_artists_mapping_for(&db.get_connection(), Either::Left(path_a1)).unwrap();

        assert_eq!(affected, 2);

        let mapping_counts = count_all_track_artist_mapping(&db.get_connection()).unwrap();

        assert_eq!(mapping_counts, 2);

        let affected =
            delete_tracks_artists_mapping_for(&db.get_connection(), Either::Right(track2_id))
                .unwrap();

        assert_eq!(affected, 2);

        let mapping_counts = count_all_track_artist_mapping(&db.get_connection()).unwrap();

        assert_eq!(mapping_counts, 0);
    }
}
