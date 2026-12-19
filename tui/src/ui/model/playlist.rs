use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Result, bail};
use pathdiff::diff_paths;
use termusiclib::config::v2::server::LoopMode;
use termusiclib::player::PlaylistRemoveTrackInfo;
use termusiclib::player::playlist_helpers::{PlaylistAddTrack, PlaylistTrackSource};
use termusiclib::utils::get_parent_folder;
use tokio::sync::mpsc::error::SendError;

use crate::ui::model::{TMPTrackLoadMsg, TrackLoadActorSender};
use crate::ui::track_cache::{PINNED_TRACKS_LOAD, PINNED_TRACKS_MIN};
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

    cache_tx: TrackLoadActorSender,

    /// `None` = looked up, but not available.
    durations: HashMap<PathBuf, Option<Duration>>,

    /// Paths already requested from the loader, to not request twice.
    pending_durations: HashSet<PathBuf>,
    total: PlaylistDuration,
}

/// Summed duration of a playlist.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlaylistDuration {
    /// Sum of all local tracks with a known duration.
    pub known: Duration,
    /// Local tracks whose duration is unknown (not yet loaded, or not in the database).
    pub unknown: usize,
}

impl TUIPlaylist {
    pub fn new(tx: TrackLoadActorSender) -> Self {
        Self {
            tracks: Vec::new(),
            current_track_idx: None,
            last_requested_range: None,
            loop_mode: LoopMode::default(),
            cache_tx: tx,
            durations: HashMap::new(),
            pending_durations: HashSet::new(),
            total: PlaylistDuration::default(),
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

    /// Clear the current Playlist's contents.
    pub fn clear(&mut self) {
        self.tracks.clear();
        self.current_track_idx.take();
        self.last_requested_range.take();
        self.pending_durations.clear();
        self.recompute_total();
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
        self.recompute_total();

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

            self.recompute_total();
            self.check_enough_cached();
            return Ok(());
        }
        // insert tracks at position
        for (at_index, track_location) in (at_index..).zip(tracks.tracks) {
            let id = TrackId::from_track_source(track_location)?;

            self.tracks.insert(at_index, id);
        }

        self.last_requested_range.take();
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
        self.tracks = tracks;
        self.recompute_total();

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
        match self.request_data(TMPTrackLoadMsg::PinnedVec(tracks)) {
            Ok(()) => self.last_requested_range = Some(range),
            Err(err) => error!("Failed to request pinned tracks: {err}"),
        }
    }

    /// Send the given message to the Track loader.
    ///
    /// This function is meant to be temorary until the track loader is integrated via protobuf.
    pub fn request_data(&self, msg: TMPTrackLoadMsg) -> Result<(), SendError<TMPTrackLoadMsg>> {
        self.cache_tx.send(msg)
    }

    #[must_use]
    pub fn total_duration(&self) -> PlaylistDuration {
        self.total
    }

    /// Recalculate [`Self::total`] from the known durations. No IO, only hash lookups.
    ///
    /// Radio and podcast entries are ignored.
    fn recompute_total(&mut self) {
        let mut total = PlaylistDuration::default();
        for id in &self.tracks {
            let TrackId::Track(path) = id else { continue };
            match self.durations.get(path) {
                Some(Some(dur)) => total.known += *dur,
                _ => total.unknown += 1,
            }
        }
        self.total = total;
    }

    /// Get (deduplicated) local paths for which a lookup was never requested, and mark them as pending.
    pub fn take_paths_missing_duration(&mut self) -> Vec<PathBuf> {
        let mut missing = Vec::new();
        for id in &self.tracks {
            if let TrackId::Track(path) = id
                && !self.durations.contains_key(path)
                && self.pending_durations.insert(path.clone())
            {
                missing.push(path.clone());
            }
        }
        missing
    }

    /// Apply looked-up durations and refresh the total.
    pub fn apply_durations(&mut self, durations: HashMap<PathBuf, Option<Duration>>) {
        for (path, dur) in durations {
            self.pending_durations.remove(&path);
            self.durations.insert(path, dur);
        }
        self.recompute_total();
    }
}

#[cfg(test)]
mod tests {
    mod cache {
        use std::ops::Range;
        use std::{collections::HashSet, path::PathBuf};

        use tokio::sync::mpsc::{error::TryRecvError, unbounded_channel};

        use super::super::TUIPlaylist;
        use crate::ui::model::TMPTrackLoadMsg;
        use crate::ui::track_cache::PINNED_TRACKS_LOAD;
        use termusiclib::config::v2::server::LoopMode;
        use termusiclib::player::playlist_helpers::{PlaylistAddTrack, PlaylistTrackSource};
        use termusiclib::track::TrackId;

        /// Create the common data for the playlist tests.
        ///
        /// Returns a tuple containing the playlist and the receiver for track load messages.
        fn create_fixture(
            tracks: Range<usize>,
        ) -> (
            TUIPlaylist,
            tokio::sync::mpsc::UnboundedReceiver<TMPTrackLoadMsg>,
        ) {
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
        fn cache_with_more_than_min_pinned_tracks() {
            let (mut playlist, mut rx) = create_fixture(0..12);
            playlist.set_current_track_index(1).unwrap();

            let expected = create_expected(1..11, playlist.tracks());
            assert_eq!(rx.try_recv().unwrap(), TMPTrackLoadMsg::PinnedVec(expected));

            playlist.set_current_track_index(2).unwrap();

            assert_eq!(rx.try_recv().unwrap_err(), TryRecvError::Empty);

            playlist.set_current_track_index(3).unwrap();
            assert_eq!(rx.try_recv().unwrap_err(), TryRecvError::Empty);

            playlist.set_current_track_index(6).unwrap();
            assert_eq!(rx.try_recv().unwrap_err(), TryRecvError::Empty);

            playlist.set_current_track_index(7).unwrap();

            let expected = create_expected(7..12, playlist.tracks());
            assert_eq!(rx.try_recv().unwrap(), TMPTrackLoadMsg::PinnedVec(expected));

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
            assert_eq!(rx.try_recv().unwrap(), TMPTrackLoadMsg::PinnedVec(expected));

            playlist.set_current_track_index(12).unwrap();
            assert_eq!(rx.try_recv().unwrap_err(), TryRecvError::Empty);

            playlist.set_current_track_index(0).unwrap();
            let expected = create_expected(0..10, playlist.tracks());
            assert_eq!(rx.try_recv().unwrap(), TMPTrackLoadMsg::PinnedVec(expected));
        }

        #[test]
        fn refreshes_after_playlist_edits() {
            let (mut playlist, mut rx) = create_fixture(0..12);
            playlist.set_current_track_index(1).unwrap();
            rx.try_recv().unwrap();

            playlist.swap(2, 11).unwrap();
            let expected = create_expected(1..11, playlist.tracks());
            assert_eq!(rx.try_recv().unwrap(), TMPTrackLoadMsg::PinnedVec(expected));

            playlist.remove_simple(2).unwrap();
            let expected = create_expected(1..11, playlist.tracks());
            assert_eq!(rx.try_recv().unwrap(), TMPTrackLoadMsg::PinnedVec(expected));

            playlist
                .add_tracks(PlaylistAddTrack::new_single(
                    2,
                    PlaylistTrackSource::Path("/added.mp3".to_owned()),
                ))
                .unwrap();
            let expected = create_expected(1..11, playlist.tracks());
            assert_eq!(rx.try_recv().unwrap(), TMPTrackLoadMsg::PinnedVec(expected));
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
            assert_eq!(rx.try_recv().unwrap(), TMPTrackLoadMsg::PinnedVec(expected));
        }

        #[test]
        fn wraparound_requests_a_forward_window() {
            let (mut playlist, mut rx) = create_fixture(0..12);
            playlist.set_loop_mode(LoopMode::Playlist);
            playlist.set_current_track_index(11).unwrap();
            rx.try_recv().unwrap();

            playlist.set_current_track_index(0).unwrap();
            let expected = create_expected(0..10, playlist.tracks());
            assert_eq!(rx.try_recv().unwrap(), TMPTrackLoadMsg::PinnedVec(expected));

            playlist.set_current_track_index(11).unwrap();
            let expected = create_expected(11..12, playlist.tracks());
            assert_eq!(rx.try_recv().unwrap(), TMPTrackLoadMsg::PinnedVec(expected));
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
            assert_eq!(rx.try_recv().unwrap(), TMPTrackLoadMsg::PinnedVec(expected));
        }
    }
}
