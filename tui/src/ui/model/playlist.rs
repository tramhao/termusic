use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::ops::Range;
use std::path::Path;
use std::time::Duration;

use anyhow::{Result, bail};
use pathdiff::diff_paths;
use termusiclib::config::v2::server::LoopMode;
use termusiclib::player::PlaylistRemoveTrackInfo;
use termusiclib::player::playlist_helpers::{PlaylistAddTrack, PlaylistTrackSource};
use termusiclib::utils::get_parent_folder;
use tokio::sync::mpsc::error::SendError;
use tokio_util::sync::CancellationToken;

use crate::ui::server_req_actor::TuiCmdSender;
use crate::ui::track_cache::{PINNED_TRACKS_LOAD, PINNED_TRACKS_MIN};
use crate::ui::tui_cmd::{LibraryCmd, TrackLoadRequest, TuiCmd};
use termusiclib::track::TrackId;

/// A Playlist with all the tracks and options
#[derive(Debug, Clone)]
pub struct TUIPlaylist {
    tracks: Vec<TrackId>,
    /// Index into `tracks`, if set
    current_track_idx: Option<usize>,
    loop_mode: LoopMode,

    /// The last window requested for predictive caching, not a guarantee of loaded tracks.
    last_requested_range: Option<Range<usize>>,

    cache_tx: TuiCmdSender,

    duration: PlaylistDuration,
    track_durations: HashMap<TrackId, Option<Duration>>,
    pending_track_durations: HashSet<TrackId>,
    /// Cancels duration requests belonging to an obsolete playlist generation.
    duration_request_cancel: CancellationToken,
}

/// Summed duration of a playlist.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlaylistDuration {
    /// Sum of all tracks with a known duration.
    pub known: Duration,
    /// Tracks whose duration is unknown (not loaded yet, not available, or a radio stream).
    pub unknown: usize,
}

impl TUIPlaylist {
    pub fn new(tx: TuiCmdSender) -> Self {
        Self {
            tracks: Vec::new(),
            current_track_idx: None,
            last_requested_range: None,
            loop_mode: LoopMode::default(),
            cache_tx: tx,
            track_durations: HashMap::new(),
            pending_track_durations: HashSet::new(),
            duration_request_cancel: CancellationToken::new(),
            duration: PlaylistDuration::default(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    #[must_use]
    pub fn tracks(&self) -> &[TrackId] {
        &self.tracks
    }

    #[must_use]
    pub fn duration(&self) -> PlaylistDuration {
        self.duration
    }

    /// Clear the current Playlist's contents.
    pub fn clear(&mut self) {
        self.tracks.clear();
        self.current_track_idx.take();
        self.last_requested_range.take();
        self.cancel_duration_requests();
        self.recompute_duration();
    }

    /// Set a specific [`LoopMode`].
    pub fn set_loop_mode(&mut self, new_mode: LoopMode) {
        if self.loop_mode != new_mode {
            self.last_requested_range.take();
        }
        self.loop_mode = new_mode;
    }

    /// Get the current [`LoopMode`].
    pub fn loop_mode(&self) -> LoopMode {
        self.loop_mode
    }

    /// Swap specific indexes.
    ///
    /// # Errors
    ///
    /// - if either index `a` or `b` are out-of-bounds
    pub fn swap(&mut self, index_a: usize, index_b: usize) -> Result<()> {
        // "swap" panics if a index is out-of-bounds
        if index_a.max(index_b) >= self.tracks.len() {
            bail!("Index {} not within tracks bounds", index_a.max(index_b));
        }

        // maintain the correct current track index after swap
        if let Some(current_track_idx) = self.current_track_idx {
            if current_track_idx == index_a {
                self.current_track_idx = Some(index_b);
            } else if current_track_idx == index_b {
                self.current_track_idx = Some(index_a);
            }
        }

        self.tracks.swap(index_a, index_b);

        self.last_requested_range.take();
        self.check_enough_cached();

        Ok(())
    }

    /// A simple `remove`.
    ///
    /// # Errors
    ///
    /// - if the index is out-of-bounds
    pub fn remove_simple(&mut self, index: usize) -> Result<()> {
        if index >= self.len() {
            bail!("Index {index} out of bound {}", self.tracks.len());
        }

        self.tracks.remove(index);
        self.recompute_duration();

        // Update the current playing track index.
        // TODO: maybe this can be improved somehow? Maybe by providing the current track idx in each message?
        if self.current_track_idx.is_some_and(|v| v == index) {
            let _ = self.current_track_idx.take();
        } else if let Some(old_current_idx) = self.current_track_idx
            && index < old_current_idx
        {
            self.current_track_idx = Some(old_current_idx.saturating_sub(1));
        }

        self.last_requested_range.take();
        self.check_enough_cached();

        Ok(())
    }

    /// Handle a `PlaylistRemove` message from the grpc interface
    ///
    /// # Errors
    ///
    /// - if the inde is out-of-bound
    /// - if same track checks fail (desync)
    pub fn handle_grpc_remove(&mut self, items: &PlaylistRemoveTrackInfo) -> Result<()> {
        let at_index = usize::try_from(items.at_index).unwrap();
        // verify that it is the track to be removed via id matching
        let Some(track_at_idx) = self.tracks().get(at_index) else {
            // this should not happen as it is verified before the loop, but just in case
            bail!("Failed to get track at index \"{at_index}\"");
        };

        Self::check_same_source(&items.trackid, track_at_idx, at_index)?;

        self.remove_simple(at_index)
    }

    /// Add Paths / Urls from the music service
    ///
    /// # Errors
    ///
    /// - When invalid inputs are given (non-existing path, etc)
    pub fn add_tracks(&mut self, tracks: PlaylistAddTrack) -> Result<()> {
        self.tracks.reserve(tracks.tracks.len());
        let at_index = usize::try_from(tracks.at_index).unwrap();
        if at_index >= self.len() {
            // insert tracks at the end
            for track_location in tracks.tracks {
                let id = TrackId::from_track_source(track_location)?;

                self.tracks.push(id);
            }

            self.recompute_duration();
            self.check_enough_cached();
            return Ok(());
        }
        // insert tracks at position
        for (at_index, track_location) in (at_index..).zip(tracks.tracks) {
            let id = TrackId::from_track_source(track_location)?;

            self.tracks.insert(at_index, id);
        }

        self.last_requested_range.take();
        self.recompute_duration();
        self.check_enough_cached();
        Ok(())
    }

    #[must_use]
    pub fn current_track_index(&self) -> Option<usize> {
        self.current_track_idx.as_ref().copied()
    }

    /// Set the current track index.
    ///
    /// # Errors
    ///
    /// - if the index is out-of-bounds
    pub fn set_current_track_index(&mut self, index: usize) -> Result<()> {
        if index >= self.tracks.len() {
            bail!("Index {index} out of bound {}", self.tracks.len());
        }

        self.current_track_idx = Some(index);

        self.check_enough_cached();

        Ok(())
    }

    /// Get the current track in the playlist, if there is one.
    pub fn current_track(&self) -> Option<&TrackId> {
        let idx = self.current_track_idx?;

        self.tracks.get(idx)
    }

    /// Completely overwrite the tracks in this playlist.
    pub fn set_tracks(&mut self, tracks: Vec<TrackId>) {
        self.cancel_duration_requests();
        self.tracks = tracks;
        self.recompute_duration();

        // remove the current index, as it is unknown if the data is the same
        self.current_track_idx.take();
        self.last_requested_range.take();
    }

    // TODO: move "save_m3u" to server-side
    /// Export the current playlist to a `.m3u` playlist file.
    ///
    /// # Errors
    ///
    /// Error could happen when writing file to local disk.
    pub fn save_m3u(&self, filename: &Path) -> Result<()> {
        if self.tracks.is_empty() {
            bail!("Unable to save since the playlist is empty.");
        }

        let parent_folder = get_parent_folder(filename);

        let m3u = self.get_m3u_file(&parent_folder);

        std::fs::write(filename, m3u)?;
        Ok(())
    }

    /// Generate the m3u's file content.
    ///
    /// All Paths are relative to the `parent_folder` directory.
    fn get_m3u_file(&self, parent_folder: &Path) -> String {
        let mut m3u = String::from("#EXTM3U\n");
        for id in &self.tracks {
            let file = match id {
                TrackId::Track(track_data) => {
                    let path_relative = diff_paths(track_data, parent_folder);

                    path_relative.map_or_else(
                        || track_data.to_string_lossy(),
                        |v| v.to_string_lossy().to_string().into(),
                    )
                }
                TrackId::Radio(radio_track_data) => radio_track_data.into(),
                TrackId::Podcast(podcast_track_data) => podcast_track_data.into(),
            };

            let _ = writeln!(m3u, "{file}");
        }
        m3u
    }

    /// Check that the given `info` track source matches the given `track_inner` types.
    ///
    /// # Errors
    ///
    /// if they dont match
    pub fn check_same_source(
        info: &PlaylistTrackSource,
        track_inner: &TrackId,
        at_index: usize,
    ) -> Result<()> {
        // Error style: "Error; expected INFO_TYPE; found PLAYLIST_TYPE"
        match (info, track_inner) {
            (PlaylistTrackSource::Path(file_url), TrackId::Track(id)) => {
                if Path::new(&file_url) != id {
                    bail!(
                        "Path mismatch, expected \"{file_url}\" at \"{at_index}\", found \"{}\"",
                        id.display()
                    );
                }
            }
            (PlaylistTrackSource::Url(file_url), TrackId::Radio(id))
            | (PlaylistTrackSource::PodcastUrl(file_url), TrackId::Podcast(id)) => {
                if file_url != id {
                    bail!(
                        "URI mismatch, expected \"{file_url}\" at \"{at_index}\", found \"{id}\"",
                    );
                }
            }
            (expected, got) => {
                bail!(
                    "Type mismatch, expected \"{expected:#?}\" at \"{at_index}\" found \"{got:#?}\""
                );
            }
        }

        Ok(())
    }

    /// Check if enough pinned entries are cached, if not, cache more.
    fn check_enough_cached(&mut self) {
        let Some(current_idx) = self.current_track_index() else {
            return;
        };
        // we dont actually know what will be next, so not much predictive caching can be done.
        if self.loop_mode == LoopMode::Random {
            return;
        }

        // NOTE: this function currently only handles predictive FORWARD playing, as we dont have a reversed direction yet.

        // If we already requested a range previously, check if the current index is within that range and still has PINNED_TRACKS_MIN tracks ahead.
        if let Some(range) = &self.last_requested_range
            && range.contains(&current_idx)
            && (range.end == self.tracks.len()
                || range.end - current_idx >= PINNED_TRACKS_MIN.get())
        {
            return;
        }

        let end = current_idx
            .saturating_add(PINNED_TRACKS_LOAD.get())
            .min(self.tracks.len());
        let range = current_idx..end;
        let tracks = HashSet::from_iter(self.tracks[range.clone()].iter().cloned());
        match self.request_data(TrackLoadRequest::Pinned(tracks)) {
            Ok(()) => self.last_requested_range = Some(range),
            Err(err) => error!("Failed to request pinned tracks: {err}"),
        }
    }

    /// Send a track-loading request to the server request actor.
    pub fn request_data(&self, msg: TrackLoadRequest) -> Result<(), SendError<TuiCmd>> {
        self.cache_tx
            .send(TuiCmd::Library(LibraryCmd::GetTracks(msg)))
    }

    /// Recalculate [`Self::duration`] from the known durations. No IO, only hash lookups.
    fn recompute_duration(&mut self) {
        let mut duration = PlaylistDuration::default();
        for id in &self.tracks {
            match id {
                TrackId::Track(_) | TrackId::Podcast(_) => match self.track_durations.get(id) {
                    Some(Some(dur)) => duration.known += *dur,
                    _ => duration.unknown += 1,
                },
                // radio streams have no duration
                TrackId::Radio(_) => duration.unknown += 1,
            }
        }
        self.duration = duration;
    }

    /// Get a token for duration requests associated with the current playlist generation.
    pub fn duration_request_token(&self) -> CancellationToken {
        self.duration_request_cancel.clone()
    }

    /// Cancel duration work and pending state from the previous playlist generation.
    fn cancel_duration_requests(&mut self) {
        self.duration_request_cancel.cancel();
        self.duration_request_cancel = CancellationToken::new();
        self.pending_track_durations.clear();
    }

    /// Get (deduplicated) tracks for which a lookup was never requested, and mark them as pending.
    pub fn take_tracks_missing_duration(&mut self) -> Vec<TrackId> {
        let mut missing = Vec::new();
        for id in &self.tracks {
            if matches!(id, TrackId::Track(_) | TrackId::Podcast(_))
                && !self.track_durations.contains_key(id)
                && self.pending_track_durations.insert(id.clone())
            {
                missing.push(id.clone());
            }
        }
        missing
    }

    /// Apply looked-up durations and refresh the total.
    pub fn apply_durations(&mut self, durations: HashMap<TrackId, Option<Duration>>) {
        for (id, dur) in durations {
            self.pending_track_durations.remove(&id);
            self.track_durations.insert(id, dur);
        }
        self.recompute_duration();
    }
}

/// Ensure that requests are cancelled when the playlist is dropped.
impl Drop for TUIPlaylist {
    fn drop(&mut self) {
        self.cancel_duration_requests();
    }
}

#[cfg(test)]
mod tests {
    mod cache {
        use std::ops::Range;
        use std::time::Duration;
        use std::{
            collections::{HashMap, HashSet},
            path::PathBuf,
        };

        use tokio::sync::mpsc::{error::TryRecvError, unbounded_channel};

        use super::super::{PlaylistDuration, TUIPlaylist};
        use crate::ui::server_req_actor::TuiCmdReciever;
        use crate::ui::track_cache::PINNED_TRACKS_LOAD;
        use crate::ui::tui_cmd::{LibraryCmd, TrackLoadRequest, TuiCmd};
        use termusiclib::config::v2::server::LoopMode;
        use termusiclib::player::playlist_helpers::{PlaylistAddTrack, PlaylistTrackSource};
        use termusiclib::track::TrackId;

        /// Create the common data for the playlist tests.
        ///
        /// Returns a tuple containing the playlist and the receiver for track load messages.
        fn create_fixture(tracks: Range<usize>) -> (TUIPlaylist, TuiCmdReciever) {
            let (tx, rx) = unbounded_channel();
            let mut playlist = TUIPlaylist::new(tx);

            let tracks: Vec<_> = tracks
                .map(|index| TrackId::Track(PathBuf::from(format!("/{index}.mp3"))))
                .collect();

            playlist.set_tracks(tracks);

            (playlist, rx)
        }

        /// Create the expected set of tracks for the given range.
        fn create_expected(expected: Range<usize>, tracks: &[TrackId]) -> HashSet<TrackId> {
            // Just a sanity check for developing
            assert!(expected.end <= tracks.len());

            HashSet::from_iter(tracks[expected].iter().cloned())
        }

        #[test]
        fn replacing_playlist_cancels_duration_requests() {
            let (mut playlist, _rx) = create_fixture(0..2);
            let old_token = playlist.duration_request_token();
            assert_ne!(playlist.take_tracks_missing_duration(), [] as [TrackId; 0]);

            let tracks = playlist.tracks().to_vec();
            playlist.set_tracks(tracks);

            assert!(old_token.is_cancelled());
            assert!(!playlist.duration_request_token().is_cancelled());
            assert_ne!(playlist.take_tracks_missing_duration(), [] as [TrackId; 0]);
        }

        #[test]
        fn clearing_playlist_cancels_duration_requests() {
            let (mut playlist, _rx) = create_fixture(0..2);
            let old_token = playlist.duration_request_token();

            playlist.clear();

            assert!(old_token.is_cancelled());
            assert!(!playlist.duration_request_token().is_cancelled());
        }

        #[test]
        fn cache_with_more_than_min_pinned_tracks() {
            let (mut playlist, mut rx) = create_fixture(0..12);
            playlist.set_current_track_index(1).unwrap();

            let expected = create_expected(1..11, playlist.tracks());
            assert_eq!(
                rx.try_recv().unwrap(),
                TuiCmd::Library(LibraryCmd::GetTracks(TrackLoadRequest::Pinned(expected)))
            );

            playlist.set_current_track_index(2).unwrap();

            assert_eq!(rx.try_recv().unwrap_err(), TryRecvError::Empty);

            playlist.set_current_track_index(3).unwrap();
            assert_eq!(rx.try_recv().unwrap_err(), TryRecvError::Empty);

            playlist.set_current_track_index(6).unwrap();
            assert_eq!(rx.try_recv().unwrap_err(), TryRecvError::Empty);

            playlist.set_current_track_index(7).unwrap();

            let expected = create_expected(7..12, playlist.tracks());
            assert_eq!(
                rx.try_recv().unwrap(),
                TuiCmd::Library(LibraryCmd::GetTracks(TrackLoadRequest::Pinned(expected)))
            );

            playlist.set_current_track_index(11).unwrap();
            assert_eq!(rx.try_recv().unwrap_err(), TryRecvError::Empty);
        }

        #[test]
        fn backward_jump_requests_a_forward_window() {
            let (mut playlist, mut rx) = create_fixture(0..25);
            playlist.set_current_track_index(12).unwrap();
            rx.try_recv().unwrap();

            playlist.set_current_track_index(11).unwrap();
            let expected = create_expected(11..21, playlist.tracks());
            assert_eq!(
                rx.try_recv().unwrap(),
                TuiCmd::Library(LibraryCmd::GetTracks(TrackLoadRequest::Pinned(expected)))
            );

            playlist.set_current_track_index(12).unwrap();
            assert_eq!(rx.try_recv().unwrap_err(), TryRecvError::Empty);

            playlist.set_current_track_index(0).unwrap();
            let expected = create_expected(0..10, playlist.tracks());
            assert_eq!(
                rx.try_recv().unwrap(),
                TuiCmd::Library(LibraryCmd::GetTracks(TrackLoadRequest::Pinned(expected)))
            );
        }

        #[test]
        fn refreshes_after_playlist_edits() {
            let (mut playlist, mut rx) = create_fixture(0..12);
            playlist.set_current_track_index(1).unwrap();
            rx.try_recv().unwrap();

            playlist.swap(2, 11).unwrap();
            let expected = create_expected(1..11, playlist.tracks());
            assert_eq!(
                rx.try_recv().unwrap(),
                TuiCmd::Library(LibraryCmd::GetTracks(TrackLoadRequest::Pinned(expected)))
            );

            playlist.remove_simple(2).unwrap();
            let expected = create_expected(1..11, playlist.tracks());
            assert_eq!(
                rx.try_recv().unwrap(),
                TuiCmd::Library(LibraryCmd::GetTracks(TrackLoadRequest::Pinned(expected)))
            );

            playlist
                .add_tracks(PlaylistAddTrack::new_single(
                    2,
                    PlaylistTrackSource::Path("/added.mp3".to_owned()),
                ))
                .unwrap();
            let expected = create_expected(1..11, playlist.tracks());
            assert_eq!(
                rx.try_recv().unwrap(),
                TuiCmd::Library(LibraryCmd::GetTracks(TrackLoadRequest::Pinned(expected)))
            );
        }

        #[test]
        fn random_mode_does_not_predict_and_mode_change_resets_window() {
            let (mut playlist, mut rx) = create_fixture(0..12);
            playlist.set_current_track_index(1).unwrap();
            rx.try_recv().unwrap();

            playlist.set_loop_mode(LoopMode::Random);
            playlist.set_current_track_index(2).unwrap();
            assert_eq!(rx.try_recv().unwrap_err(), TryRecvError::Empty);

            playlist.set_loop_mode(LoopMode::Playlist);
            playlist.set_current_track_index(2).unwrap();
            let expected = create_expected(2..12, playlist.tracks());
            assert_eq!(
                rx.try_recv().unwrap(),
                TuiCmd::Library(LibraryCmd::GetTracks(TrackLoadRequest::Pinned(expected)))
            );
        }

        #[test]
        fn wraparound_requests_a_forward_window() {
            let (mut playlist, mut rx) = create_fixture(0..12);
            playlist.set_loop_mode(LoopMode::Playlist);
            playlist.set_current_track_index(11).unwrap();
            rx.try_recv().unwrap();

            playlist.set_current_track_index(0).unwrap();
            let expected = create_expected(0..10, playlist.tracks());
            assert_eq!(
                rx.try_recv().unwrap(),
                TuiCmd::Library(LibraryCmd::GetTracks(TrackLoadRequest::Pinned(expected)))
            );

            playlist.set_current_track_index(11).unwrap();
            let expected = create_expected(11..12, playlist.tracks());
            assert_eq!(
                rx.try_recv().unwrap(),
                TuiCmd::Library(LibraryCmd::GetTracks(TrackLoadRequest::Pinned(expected)))
            );
        }

        #[test]
        fn short_playlist_does_not_repeatedly_request_the_same_window() {
            let (mut playlist, mut rx) = create_fixture(0..3);
            playlist.set_current_track_index(0).unwrap();
            rx.try_recv().unwrap();

            playlist.set_current_track_index(1).unwrap();
            playlist.set_current_track_index(2).unwrap();
            assert_eq!(rx.try_recv().unwrap_err(), TryRecvError::Empty);
        }

        #[test]
        fn jumping_outside_the_window_requests_a_new_one() {
            let load_by = PINNED_TRACKS_LOAD.get() + 5;
            let (mut playlist, mut rx) = create_fixture(0..load_by + 5);
            playlist.set_current_track_index(1).unwrap();
            rx.try_recv().unwrap();

            playlist.set_current_track_index(load_by).unwrap();
            let expected = create_expected(load_by..load_by + 5, playlist.tracks());
            assert_eq!(
                rx.try_recv().unwrap(),
                TuiCmd::Library(LibraryCmd::GetTracks(TrackLoadRequest::Pinned(expected)))
            );
        }

        #[test]
        fn mixed_track_types() {
            let (tx, _rx) = unbounded_channel();
            let mut playlist = TUIPlaylist::new(tx);
            let podcast = TrackId::Podcast("http://pod.example/ep.mp3".to_owned());
            playlist.set_tracks(vec![
                TrackId::Track(PathBuf::from("/a.mp3")),
                TrackId::Track(PathBuf::from("/b.mp3")),
                TrackId::Radio("http://radio.example".to_owned()),
                podcast.clone(),
            ]);

            // nothing looked up yet
            assert_eq!(playlist.duration().known, Duration::ZERO);
            assert_eq!(playlist.duration().unknown, 4);

            playlist.apply_durations(HashMap::from([
                (
                    TrackId::Track(PathBuf::from("/a.mp3")),
                    Some(Duration::from_secs(10)),
                ),
                (TrackId::Track(PathBuf::from("/b.mp3")), None),
                (podcast, Some(Duration::from_secs(20))),
            ]));

            assert_eq!(playlist.duration().known, Duration::from_secs(30));
            // "/b.mp3" is not in the database and the radio has no duration
            assert_eq!(playlist.duration().unknown, 2);

            playlist.clear();
            assert_eq!(playlist.duration(), PlaylistDuration::default());
        }

        #[test]
        fn add_in_the_middle_updates_duration() {
            let (tx, _rx) = unbounded_channel();
            let mut playlist = TUIPlaylist::new(tx);
            let a = TrackId::Track(PathBuf::from("/a.mp3"));
            let b = TrackId::Track(PathBuf::from("/b.mp3"));
            playlist.set_tracks(vec![a.clone(), b.clone()]);
            playlist.apply_durations(HashMap::from([
                (a, Some(Duration::from_secs(10))),
                (b, Some(Duration::from_secs(20))),
            ]));
            assert_eq!(playlist.duration().known, Duration::from_secs(30));

            // index 1 < len, so this takes the "insert at position" branch
            playlist
                .add_tracks(PlaylistAddTrack::new_single(
                    1,
                    PlaylistTrackSource::Path("/a.mp3".to_owned()),
                ))
                .unwrap();

            assert_eq!(playlist.duration().known, Duration::from_secs(40));
        }

        #[test]
        fn duplicate_tracks_are_counted_each_time() {
            let (tx, _rx) = unbounded_channel();
            let mut playlist = TUIPlaylist::new(tx);
            let a = TrackId::Track(PathBuf::from("/a.mp3"));
            playlist.set_tracks(vec![a.clone(), a.clone(), a.clone()]);

            // the same track is only requested once, and not again while pending
            assert_eq!(
                playlist.take_tracks_missing_duration(),
                std::slice::from_ref(&a)
            );
            assert_eq!(
                playlist.take_tracks_missing_duration(),
                [] as [termusiclib::track::TrackId; 0]
            );

            playlist.apply_durations(HashMap::from([(a, Some(Duration::from_secs(10)))]));

            // every entry in the playlist counts, not every distinct track
            assert_eq!(playlist.duration().known, Duration::from_secs(30));
            assert_eq!(playlist.duration().unknown, 0);

            playlist.remove_simple(1).unwrap();
            assert_eq!(playlist.duration().known, Duration::from_secs(20));
        }
    }
}
