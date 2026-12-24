use std::{
    borrow::Cow,
    cell::RefCell,
    num::NonZeroUsize,
    path::{Path, PathBuf},
    str::FromStr,
    sync::Arc,
    time::{Duration, SystemTime},
};

use anyhow::{Context, Result, bail};
use id3::frame::Lyrics as Id3Lyrics;
use lofty::{file::FileType, picture::Picture};
use lru::LruCache;

use crate::{
    player::playlist_helpers::PlaylistTrackSource,
    podcast::episode::Episode,
    songtag::lrc::Lyric,
    track::{
        DurationFmtShort, MetadataOptions, TrackId, TrackMetadata, parse_metadata_from_file,
        read_metadata::get_picture_for_music_track,
    },
};

/// A simple no-value representation of [`MediaTypes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaTypesSimple {
    Music,
    Podcast,
    LiveRadio,
}

#[derive(Debug, Clone)]
pub struct PodcastTrackData {
    /// The Podcast url, used as the sole identifier for equality
    pub(crate) url: String,

    pub(crate) description: Option<String>,
    pub(crate) downloaded: bool,
    pub(crate) localfile: Option<PathBuf>,
    pub(crate) image_url: Option<String>,
}

impl PartialEq for PodcastTrackData {
    fn eq(&self, other: &Self) -> bool {
        self.url == other.url
    }
}

impl PodcastTrackData {
    /// Get the Podcast URL identifier
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Get the local file path for the downloaded podcast
    #[must_use]
    pub fn localfile(&self) -> Option<&Path> {
        self.localfile.as_deref()
    }

    #[must_use]
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// Check if this track has a local file attached.
    #[must_use]
    pub fn has_localfile(&self) -> bool {
        self.localfile.is_some()
    }

    #[must_use]
    pub(crate) fn downloaded(&self) -> bool {
        self.downloaded
    }

    #[must_use]
    pub fn image_url(&self) -> Option<&str> {
        self.image_url.as_deref()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RadioTrackData {
    /// The Radio url, used as the sole identifier for equality
    pub(crate) url: String,
}

impl RadioTrackData {
    /// Get the url for for the radio
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }
}

#[derive(Debug, Clone)]
pub struct TrackData {
    /// The Track file path, used as the sole identifier for equality
    pub(crate) path: PathBuf,

    pub(crate) album: Option<String>,
    pub(crate) genre: Option<String>,
    pub(crate) disc_number: Option<u32>,
    pub(crate) track_number: Option<u32>,

    pub(crate) added_at: Option<SystemTime>,
    pub(crate) last_played_at: Option<SystemTime>,

    pub(crate) file_type: Option<FileType>,
}

impl PartialEq for TrackData {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}

impl TrackData {
    /// Get the path the track is stored at
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    #[must_use]
    pub fn album(&self) -> Option<&str> {
        self.album.as_deref()
    }

    #[must_use]
    pub fn disc_number(&self) -> Option<u32> {
        self.disc_number
    }

    #[must_use]
    pub fn track_number(&self) -> Option<u32> {
        self.track_number
    }

    #[must_use]
    pub(crate) fn genre(&self) -> Option<&str> {
        self.genre.as_deref()
    }

    #[must_use]
    pub(crate) fn added_at(&self) -> Option<SystemTime> {
        self.added_at
    }

    #[must_use]
    pub(crate) fn last_played_at(&self) -> Option<SystemTime> {
        self.last_played_at
    }

    /// The lofty File-Type; may not exist if lofty could not parse the file.
    ///
    /// Note that if lofty cannot parse the file, that **does not** mean that symphonia cannot play it.
    #[must_use]
    pub fn file_type(&self) -> Option<FileType> {
        self.file_type
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum MediaTypes {
    Track(TrackData),
    Radio(RadioTrackData),
    Podcast(PodcastTrackData),
}

/// Stores the Lyric data for the cache.
///
/// Invariant: `parsed_lyrics` needs to be present at struct creation time if there is going to be one.
#[derive(Debug, Clone, PartialEq)]
pub struct LyricData {
    pub raw_lyrics: Vec<Id3Lyrics>,
    pub parsed_lyrics: Option<Lyric>,
}

impl LyricData {
    /// Checks if `parsed_lyrics` is empty or not and if the parsed lyrics is empty.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.parsed_lyrics.as_ref().is_none_or(Lyric::is_empty)
    }
}

type PictureCache = LruCache<PathBuf, Arc<Picture>>;
type LyricCache = LruCache<PathBuf, Arc<LyricData>>;

// NOTE: thread_locals are like "LazyLock"s, they only get initialized on first access.
std::thread_local! {
    static PICTURE_CACHE: RefCell<PictureCache> = RefCell::new(PictureCache::new(NonZeroUsize::new(5).unwrap()));
    static LYRIC_CACHE: RefCell<LyricCache> = RefCell::new(LyricCache::new(NonZeroUsize::new(5).unwrap()));
}

#[derive(Debug, Clone)]
pub struct Track {
    pub(crate) inner: MediaTypes,

    pub(crate) duration: Option<Duration>,
    pub(crate) title: Option<String>,
    pub(crate) artist_display: Option<String>,
    pub(crate) artist_list: Option<Vec<String>>,
}

impl PartialEq for Track {
    fn eq(&self, other: &Self) -> bool {
        self.inner == other.inner
    }
}

impl Track {
    /// Create a new Track instance from a Podcast Episode from the database
    pub fn from_podcast_episode(ep: &Episode) -> Result<Self> {
        let localfile = ep.path.as_ref().take_if(|v| v.exists()).cloned();

        let ep_url = ep.url.clone();
        TrackId::check_podcast_url(&ep_url)?;

        let podcast_data = PodcastTrackData {
            url: ep_url,
            description: Some(ep.description.clone()),
            downloaded: localfile.is_some(),
            localfile,
            image_url: ep.image_url.clone(),
        };

        let duration = ep
            .duration
            .map(u64::try_from)
            .transpose()
            .ok()
            .flatten()
            .map(Duration::from_secs);

        Ok(Self {
            inner: MediaTypes::Podcast(podcast_data),
            duration,
            title: Some(ep.title.clone()),
            artist_display: None,
            artist_list: None,
        })
    }

    /// Create a new Track from a radio url
    pub fn new_radio<U: Into<String>>(url: U) -> Result<Self> {
        let url = url.into();
        TrackId::check_url(&url)?;

        let radio_data = RadioTrackData { url };

        Ok(Self {
            inner: MediaTypes::Radio(radio_data),
            duration: None,
            // will be fetched later, maybe consider storing a cache in the database?
            title: None,
            artist_display: None,
            artist_list: None,
        })
    }

    /// Create a new Track from a local file, populated with the most important tags
    pub fn read_track_from_path<P: Into<PathBuf>>(path: P) -> Result<Self> {
        let path: PathBuf = path.into();
        TrackId::check_path(&path)?;

        let metadata = match parse_metadata_from_file(
            &path,
            MetadataOptions {
                album: true,
                artist: true,
                title: true,
                duration: true,
                disc_number: true,
                track_number: true,
                ..Default::default()
            },
        ) {
            Ok(v) => v,
            Err(err) => {
                // not being able to read metadata is not fatal, we will just have less information about it
                warn!(
                    "Failed to read metadata from \"{}\": {}",
                    path.display(),
                    err
                );
                TrackMetadata::default()
            }
        };

        Ok(Self::from_track_metadata(path, metadata))
    }

    /// Create a Track instance from the given Track Metadata.
    ///
    /// This is mainly meant to be used for creating dummy tracks for testing.
    ///
    /// # Panics
    ///
    /// Panics if the given path is not valid according to [`TrackId::check_path`].
    fn from_track_metadata<P: Into<PathBuf>>(path: P, metadata: TrackMetadata) -> Self {
        let path = path.into();
        // using a panic here, as all callers should have already validated the path.
        TrackId::check_path(&path).expect("Expected Path to be valid!");

        let track_data = TrackData {
            path,
            album: metadata.album,
            genre: metadata.genre,
            disc_number: metadata.disc_number,
            track_number: metadata.track_number,

            added_at: None,
            last_played_at: None,

            file_type: metadata.file_type,
        };

        Self {
            inner: MediaTypes::Track(track_data),
            duration: metadata.duration,
            title: metadata.title,
            artist_display: metadata.artist,
            artist_list: metadata.artists,
        }
    }

    /// Get the [`TrackId`] of the current track.
    ///
    /// This is possible as the IDs are shared and validated the same way.
    ///
    /// # Panics
    ///
    /// Shouldnt ever panic, but uses checked functions internally to ensure validity.
    #[must_use]
    pub fn as_trackid(&self) -> TrackId {
        // using the checked function anyway to ensure the TrackId is valid according to the track source.
        TrackId::from_track_source(self.as_track_source()).expect("Invariant mismatch!")
    }

    #[must_use]
    pub fn artist(&self) -> Option<&str> {
        self.artist_display.as_deref()
    }

    #[must_use]
    pub(crate) fn artist_list(&self) -> Option<&[String]> {
        self.artist_list.as_deref()
    }

    #[must_use]
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    #[must_use]
    pub fn duration(&self) -> Option<Duration> {
        self.duration
    }

    /// Format the Track's duration to a short-form.
    ///
    /// see [`DurationFmtShort`] for formatting.
    #[must_use]
    pub fn duration_str_short(&self) -> Option<DurationFmtShort> {
        let dur = self.duration?;

        Some(DurationFmtShort(dur))
    }

    /// Get the main URL-identifier of the current track, if it is a type that has one.
    ///
    /// Only [`MediaTypes::Track`] does not have a URL at the moment.
    #[must_use]
    pub fn url(&self) -> Option<&str> {
        match &self.inner {
            MediaTypes::Track(_track_data) => None,
            MediaTypes::Radio(radio_track_data) => Some(radio_track_data.url()),
            MediaTypes::Podcast(podcast_track_data) => Some(podcast_track_data.url()),
        }
    }

    /// Get the main Path-identifier of the current track, if it is a type that has one.
    ///
    /// Only [`MediaTypes::Track`] currently has a main Path-identifier.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        if let MediaTypes::Track(track_data) = &self.inner {
            Some(track_data.path())
        } else {
            None
        }
    }

    #[must_use]
    pub fn as_track(&self) -> Option<&TrackData> {
        if let MediaTypes::Track(track_data) = &self.inner {
            Some(track_data)
        } else {
            None
        }
    }

    #[must_use]
    pub fn as_radio(&self) -> Option<&RadioTrackData> {
        if let MediaTypes::Radio(radio_data) = &self.inner {
            Some(radio_data)
        } else {
            None
        }
    }

    #[must_use]
    pub fn as_podcast(&self) -> Option<&PodcastTrackData> {
        if let MediaTypes::Podcast(podcast_data) = &self.inner {
            Some(podcast_data)
        } else {
            None
        }
    }

    #[must_use]
    pub fn inner(&self) -> &MediaTypes {
        &self.inner
    }

    /// Get a Enum without values to check against types.
    ///
    /// Mainly for not having to change too many functions yet.
    #[must_use]
    pub fn media_type(&self) -> MediaTypesSimple {
        match &self.inner {
            MediaTypes::Track(_) => MediaTypesSimple::Music,
            MediaTypes::Radio(_) => MediaTypesSimple::LiveRadio,
            MediaTypes::Podcast(_) => MediaTypesSimple::Podcast,
        }
    }

    /// Create a [`PlaylistTrackSource`] from the current track identifier for GRPC.
    #[must_use]
    pub fn as_track_source(&self) -> PlaylistTrackSource {
        match &self.inner {
            MediaTypes::Track(track_data) => {
                PlaylistTrackSource::Path(track_data.path.to_string_lossy().to_string())
            }
            MediaTypes::Radio(radio_track_data) => {
                PlaylistTrackSource::Url(radio_track_data.url.clone())
            }
            MediaTypes::Podcast(podcast_track_data) => {
                PlaylistTrackSource::PodcastUrl(podcast_track_data.url.clone())
            }
        }
    }

    /// Get a cover / picture for the current track.
    ///
    /// Returns `Ok(None)` if there was no error, but also no picture could be found.
    ///
    /// This is currently **only** implemented for Music Tracks.
    ///
    /// # Errors
    ///
    /// - if reading the file fails
    /// - if parsing the file fails
    /// - if there is no parent in the given path
    /// - reading the directory fails
    /// - reading the file fails
    /// - parsing the file as a picture fails
    pub fn get_picture(&self) -> Result<Option<Arc<Picture>>> {
        match &self.inner {
            MediaTypes::Track(track_data) => {
                let path_key = track_data.path().to_owned();

                // TODO: option to disable getting with folder cover for tag editor?
                let res = PICTURE_CACHE.with_borrow_mut(|cache| {
                    cache
                        .try_get_or_insert(path_key, || {
                            let picture =
                                get_picture_for_music_track(track_data.path()).map_err(Some)?;

                            let Some(picture) = picture else {
                                return Err(None);
                            };

                            Ok(Arc::new(picture))
                        })
                        .cloned()
                });

                // this has to be done as LruCache::try_get_or_insert enforces that the Ok result is the value itself, no mapping can be done.
                match res {
                    Ok(v) => return Ok(Some(v)),
                    Err(None) => return Ok(None),
                    Err(Some(err)) => return Err(err),
                }
            }
            MediaTypes::Radio(_radio_track_data) => trace!("Unimplemented: radio picture"),
            MediaTypes::Podcast(_podcast_track_data) => trace!("Unimplemented: podcast picture"),
        }

        Ok(None)
    }

    /// Get a display-able identifier
    ///
    /// # Panics
    ///
    /// If somehow a [`MediaTypes::Track`] does not have a `file_name`.
    #[must_use]
    pub fn id_str(&self) -> Cow<'_, str> {
        match &self.inner {
            // A music track will always have a file_name (and not terminate in "..")
            MediaTypes::Track(track_data) => track_data
                .path()
                .file_name()
                .map(|v| v.to_string_lossy())
                .unwrap(),
            MediaTypes::Radio(radio_track_data) => radio_track_data.url().into(),
            MediaTypes::Podcast(podcast_track_data) => podcast_track_data.url().into(),
        }
    }

    /// Get the lyrics data for the current Track.
    ///
    /// Only works for Music Tracks.
    ///
    /// This returns a empty [`LyricData`] object if there are no lyrics found.
    ///
    /// To force a re-fetch from disk, unset the path in the cache first with [`Self::unset_cache_for_path`].
    ///
    /// # Errors
    ///
    /// Returns `Err` if and only if the track has some kind of read error, for example, but not limited to:
    /// - If the current track is not a Music track
    /// - If [`parse_metadata_from_file`] returns a error
    pub fn get_lyrics(&self) -> Result<Arc<LyricData>> {
        let Some(track_data) = self.as_track() else {
            bail!("Track is not a Music Track!");
        };

        let path_key = track_data.path();

        LYRIC_CACHE.with_borrow_mut(|cache| {
            cache
                .try_get_or_insert(path_key.to_owned(), || fetch_lyrics(path_key))
                .cloned()
        })
    }

    /// Remove the given path from the Lyric parse cache, forcing a reload upon next access.
    ///
    /// If the key does not exist, it will not fail.
    pub fn unset_cache_for_path(path: &Path) {
        LYRIC_CACHE.with_borrow_mut(|cache| {
            cache.pop(path);
        });
    }
}

/// Fetch the lyrics data for the given Track path.
///
/// This returns a empty [`LyricData`] object if there are no Lyrics found.
///
/// # Errors
///
/// Returns `Err` if and only if the track has some kind of read error, for example, but not limited to:
/// - If [`parse_metadata_from_file`] returns a error
fn fetch_lyrics(path: &Path) -> Result<Arc<LyricData>> {
    let lyric_frames = parse_metadata_from_file(
        path,
        MetadataOptions {
            lyrics: true,
            ..Default::default()
        },
    )?;
    let lyric_frames = lyric_frames.lyric_frames.unwrap_or_default();

    let lyric_frames = if lyric_frames.is_empty()
        && let lrc_path = path.with_extension("lrc")
        && lrc_path.is_file()
    {
        // Try to load lyric from .lrc file named same as track file
        #[expect(clippy::unnecessary_debug_formatting)] // we want the path to be escaped here
        let lyric = std::fs::read_to_string(&lrc_path)
            .with_context(|| format!("Reading lyric file {lrc_path:#?}"))?;
        vec![Id3Lyrics {
            text: lyric,
            // we dont need to give extra metadata, as only the text is relevant below
            lang: String::new(),
            description: String::new(),
        }]
    } else {
        lyric_frames
    };

    let parsed_lyric = lyric_frames
        .first()
        .and_then(|frame| Lyric::from_str(&frame.text).ok());

    Ok(Arc::new(LyricData {
        raw_lyrics: lyric_frames,
        parsed_lyrics: parsed_lyric,
    }))
}

impl PartialEq<PlaylistTrackSource> for &Track {
    fn eq(&self, other: &PlaylistTrackSource) -> bool {
        match other {
            PlaylistTrackSource::Path(path) => self
                .as_track()
                .is_some_and(|v| v.path().to_string_lossy() == path.as_str()),
            PlaylistTrackSource::Url(url) => self.as_radio().is_some_and(|v| v.url() == url),
            PlaylistTrackSource::PodcastUrl(url) => {
                self.as_podcast().is_some_and(|v| v.url() == url)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Track, TrackMetadata};

    #[test]
    fn from_track_metadata_populates_disc_and_track_numbers() {
        let metadata = TrackMetadata {
            album: Some("Album".to_string()),
            disc_number: Some(2),
            track_number: Some(5),
            ..Default::default()
        };

        let track = Track::from_track_metadata("/music/song.mp3", metadata);
        let track_data = track.as_track().expect("expected music track data");

        assert_eq!(track_data.album(), Some("Album"));
        assert_eq!(track_data.disc_number(), Some(2));
        assert_eq!(track_data.track_number(), Some(5));
    }
}
