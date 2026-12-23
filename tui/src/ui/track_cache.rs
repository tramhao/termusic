use std::{
    collections::{HashMap, hash_map::Entry},
    num::NonZeroUsize,
    sync::Arc,
};

use lru::LruCache;
use parking_lot::RwLock;
use termusiclib::track::{Track, TrackId};
use tokio::sync::mpsc::error::SendError;

use crate::ui::{
    server_req_actor::TuiCmdSenderWeak,
    tui_cmd::{LibraryCmd, TrackLoadRequest, TuiCmd},
};

/// The minimal amount of pinned tracks remaining before the current track in the playlist before fetching more data.
/// This is always less than [`PINNED_TRACKS_LOAD`].
pub const PINNED_TRACKS_MIN: NonZeroUsize = NonZeroUsize::new(5).expect("Const number");
/// The amount of tracks to load for pinned once below [`PINNED_TRACKS_MIN`].
pub const PINNED_TRACKS_LOAD: NonZeroUsize = NonZeroUsize::new(10).expect("Const number");

pub type SharedTrackCache = Arc<RwLock<TrackCache>>;

/// An entry for the in-flight cache.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InFlightEntry {
    /// Determines whether a [`Msg::ForceRedraw`](crate::ui::msg::Msg::ForceRedraw) or [`PLMsg::TrackNotify`](crate::ui::msg::PLMsg::TrackNotify) will be sent.
    pub notify: bool,
}

/// Cache for [`Track`]s, with the key being [`TrackId`].
///
/// It has `pinned` tracks, which are likely to be required very soon (like next track) and less important tracks.
#[derive(Debug, Clone)]
pub struct TrackCache {
    pinned: HashMap<TrackId, Arc<Track>>,

    lru: LruCache<TrackId, Arc<Track>>,

    /// Sender for commands to load tracks from the server.
    /// This needs to be weak, as otherwise there is a circular reference and will keep the TUI from exiting.
    tx: TuiCmdSenderWeak,

    /// Cache to track in-flight requests for tracks that are currently being fetched from the server.
    /// To reduce channel and RPC spam.
    in_flight: HashMap<TrackId, InFlightEntry>,
}

impl TrackCache {
    /// The minimal Cache size for the base cache
    pub const MIN_CACHE_SIZE: NonZeroUsize = NonZeroUsize::new(300).expect("Const number");
    /// The size of the pinend track cache.
    const PINNED_TRACKS_SIZE: NonZeroUsize = NonZeroUsize::new(20).expect("Const number");

    /// Create a new Cache for tracks, based on [`TrackId`] being the key, and [`Track`] being the value.
    pub fn new(tx: TuiCmdSenderWeak) -> Self {
        let pinned = HashMap::with_capacity(Self::PINNED_TRACKS_SIZE.get());
        let lru = LruCache::new(Self::MIN_CACHE_SIZE);
        let in_flight = HashMap::new();

        Self {
            pinned,
            lru,
            tx,
            in_flight,
        }
    }

    /// Create a new Cache which can be shared.
    pub fn new_shared(tx: TuiCmdSenderWeak) -> SharedTrackCache {
        Arc::new(RwLock::new(Self::new(tx)))
    }

    /// Update the non-pinned cache size.
    ///
    /// This size should always be higher than the last viewport's size.
    pub fn update_capacity(&mut self, new_capacity: NonZeroUsize) {
        self.lru.resize(new_capacity);
    }

    /// Get the current capacity of the main LRU.
    pub fn capacity(&self) -> NonZeroUsize {
        self.lru.cap()
    }

    /// Try to send a command to the server.
    ///
    /// Returns [`Err`] if the server command channel has been dropped.
    fn try_send(&self, cmd: TuiCmd) -> Result<(), SendError<TuiCmd>> {
        if let Some(tx) = self.tx.upgrade() {
            tx.send(cmd)
        } else {
            Err(SendError(cmd))
        }
    }

    /// Try to get a cached track for the given [`TrackId`].
    /// If none exists, [`None`] is returned, and the actor will fetch it in the background.
    ///
    /// This function de-duplicates requests and does not send another request while that [`TrackId`] is still in-flight.
    ///
    /// Once fetched, depending on `notify`, a [`Msg::ForceRedraw`](crate::ui::msg::Msg::ForceRedraw) or [`PLMsg::TrackNotify`](crate::ui::msg::PLMsg::TrackNotify) will be sent.
    fn try_get_track_internal(&mut self, id: &TrackId, notify: bool) -> Option<Arc<Track>> {
        if let Some(val) = self.try_get_cached(id) {
            return Some(val);
        }

        // Only send a new request if this track is not already in-flight.
        match self.in_flight.entry(id.clone()) {
            Entry::Occupied(mut entry) => {
                entry.get_mut().notify |= notify;
            }
            Entry::Vacant(entry) => {
                entry.insert(InFlightEntry { notify });

                let _ = self.try_send(TuiCmd::Library(LibraryCmd::GetTracks(
                    TrackLoadRequest::Track(id.clone()),
                )));
            }
        }

        None
    }

    /// Try to get a cached track for the given [`TrackId`].
    /// If none exists, [`None`] is returned, and the actor will fetch it in the background.
    /// Once fetched, a [`Msg::ForceRedraw`](crate::ui::msg::Msg::ForceRedraw) will be send.
    pub fn try_get_track(&mut self, id: &TrackId) -> Option<Arc<Track>> {
        self.try_get_track_internal(id, false)
    }

    /// Try to get a cached track for the given [`TrackId`].
    /// If none exists, [`None`] is returned, and the actor will fetch it in the background.
    /// Once fetched, a [`Msg::Playlist`](crate::ui::msg::Msg::Playlist) with [`PLMsg::TrackNotify`](crate::ui::msg::PLMsg::TrackNotify) will be send.
    pub fn try_get_track_notify(&mut self, id: &TrackId) -> Option<Arc<Track>> {
        self.try_get_track_internal(id, true)
    }

    /// Try to get a cached track for the given [`TrackId`].
    ///
    /// Unlike [`try_get_track`](Self::try_get_track), this function does **not** request a load.
    pub fn try_get_cached(&mut self, id: &TrackId) -> Option<Arc<Track>> {
        if let Some(pinned) = self.pinned.get(id) {
            // Update last used time
            let _ = self.lru.promote(id);

            return Some(pinned.clone());
        }

        if let Some(cache) = self.lru.get(id) {
            return Some(cache.clone());
        }

        None
    }

    /// Unset a specific track from all caches.
    ///
    /// For example after a tag editor edit, or the file has been deleted.
    #[allow(dead_code)] // "expect" does not work here due to usage in tests
    pub fn unset(&mut self, id: &TrackId) {
        let _ = self.lru.pop(id);
        let _ = self.pinned.remove(id);
    }

    /// Inserts a new track into the cache.
    ///
    /// Clears the in-flight status for the given track ID.
    pub fn insert_new<T: Into<Arc<Track>>>(
        &mut self,
        track: T,
    ) -> (&Arc<Track>, Option<InFlightEntry>) {
        let track = track.into();
        let id = track.as_trackid();

        let in_flight_data = self.in_flight.remove(&id);

        // dont overwrite existing value, if it already exists
        (self.lru.get_or_insert(id, || track), in_flight_data)
    }

    /// Inserts a new track into the pinned cache.
    ///
    /// Does *not* clear the in-flight status for the given track ID.
    pub fn insert_new_pinned<T: Into<Arc<Track>>>(&mut self, track: T) -> &Arc<Track> {
        let track = track.into();
        let id = track.as_trackid();
        // dont overwrite existing value, if it already exists
        self.pinned.entry(id).or_insert_with(|| track)
    }

    /// Clear the `pinned` [`HashMap`] for overwriting with new pinned tracks, without increasing capacity.
    pub fn clear_pinned(&mut self) {
        self.pinned.clear();
    }

    /// Mark a in-flight track as failed, removing it from the in-flight cache.
    pub fn mark_failed(&mut self, id: &TrackId) {
        self.in_flight.remove(id);
    }
}

#[cfg(test)]
mod test {
    use std::{path::PathBuf, sync::Arc};

    use pretty_assertions::assert_eq;
    use tokio::sync::mpsc::unbounded_channel;

    use crate::ui::{
        server_req_actor::{TuiCmdReciever, TuiCmdSender},
        track_cache::{InFlightEntry, PINNED_TRACKS_LOAD, PINNED_TRACKS_MIN},
        tui_cmd::{LibraryCmd, TrackLoadRequest, TuiCmd},
    };

    use super::{Track, TrackCache, TrackId};

    fn new_cache() -> (TuiCmdReciever, TrackCache, TuiCmdSender) {
        let (tx, rx) = unbounded_channel();
        let cache = TrackCache::new(tx.downgrade());
        (rx, cache, tx)
    }

    fn ensured_track(url: &str) -> Track {
        Track::new_radio(url).expect("Failed to create radio track")
    }

    // Invariant: we expect PINNED_TRACKS_MIN to always be less than PINNED_TRACKS_LOAD!
    #[test]
    fn const_pinned_min_should_be_less_than_pinned_load() {
        assert!(PINNED_TRACKS_MIN.get() < PINNED_TRACKS_LOAD.get());
    }

    #[test]
    fn should_send_message_to_fetch_tracks_normal_notify() {
        let (mut rx, mut cache, _tx) = new_cache();

        assert_eq!(
            cache.try_get_track(&TrackId::Track(PathBuf::from("/test"))),
            None
        );
        assert_eq!(rx.len(), 1);
        assert_eq!(
            rx.blocking_recv(),
            Some(TuiCmd::Library(LibraryCmd::GetTracks(
                TrackLoadRequest::Track(TrackId::Track(PathBuf::from("/test")))
            )))
        );
    }

    #[test]
    fn should_send_message_to_fetch_tracks_with_special_notify() {
        let (mut rx, mut cache, _tx) = new_cache();

        assert_eq!(
            cache.try_get_track_notify(&TrackId::Track(PathBuf::from("/test"))),
            None
        );
        assert_eq!(rx.len(), 1);
        assert_eq!(
            rx.blocking_recv(),
            Some(TuiCmd::Library(LibraryCmd::GetTracks(
                TrackLoadRequest::Track(TrackId::Track(PathBuf::from("/test")))
            )))
        );
    }

    #[test]
    fn should_get_from_cache() {
        let (rx, mut cache, _tx) = new_cache();

        let url1 = "https://example.com";

        assert_eq!(
            cache.insert_new(ensured_track(url1)),
            (&Arc::new(ensured_track(url1)), None)
        );

        assert_eq!(
            cache.try_get_track(&TrackId::Radio(url1.to_string())),
            Some(Arc::new(ensured_track(url1)))
        );
        assert_eq!(rx.len(), 0);

        let url2 = "https://example2.com";

        assert_eq!(
            cache.insert_new_pinned(ensured_track(url2)),
            &Arc::new(ensured_track(url2))
        );

        assert_eq!(
            cache.try_get_track(&TrackId::Radio(url2.to_string())),
            Some(Arc::new(ensured_track(url2)))
        );
        assert_eq!(rx.len(), 0);
    }

    #[test]
    fn should_properly_unset() {
        let (rx, mut cache, _tx) = new_cache();

        let url1 = "https://example.com";

        // setup
        assert_eq!(
            cache.insert_new(ensured_track(url1)),
            (&Arc::new(ensured_track(url1)), None)
        );
        assert_eq!(
            cache.insert_new_pinned(ensured_track(url1)),
            &Arc::new(ensured_track(url1))
        );

        assert_eq!(
            cache.try_get_track(&TrackId::Radio(url1.to_string())),
            Some(Arc::new(ensured_track(url1)))
        );
        assert_eq!(rx.len(), 0);

        // verify
        cache.unset(&TrackId::Radio(url1.to_string()));

        assert_eq!(cache.try_get_track(&TrackId::Radio(url1.to_string())), None);
        assert_eq!(rx.len(), 1);
    }

    #[test]
    fn should_not_send_duplicate_track_requests_while_in_flight() {
        let (rx, mut cache, _tx) = new_cache();

        let track1 = "https://example.com";
        let track_id1 = TrackId::Radio(track1.to_string());

        assert_eq!(cache.try_get_track(&track_id1), None);
        assert_eq!(cache.try_get_track(&track_id1), None);

        // there should be no duplicated requests while in-flight
        assert_eq!(rx.len(), 1);
        assert_eq!(
            cache.in_flight.get(&track_id1),
            Some(&InFlightEntry { notify: false })
        );

        assert_eq!(
            cache.insert_new(ensured_track(track1)),
            (
                &Arc::new(ensured_track(track1)),
                Some(InFlightEntry { notify: false })
            )
        );

        assert_eq!(cache.in_flight.len(), 0);
    }

    #[test]
    fn should_upgrade_notify_while_in_flight() {
        let (rx, mut cache, _tx) = new_cache();

        let track1 = "https://example.com";
        let track_id1 = TrackId::Radio(track1.to_string());

        assert_eq!(cache.try_get_track(&track_id1), None);
        assert_eq!(
            cache.in_flight.get(&track_id1),
            Some(&InFlightEntry { notify: false })
        );
        assert_eq!(rx.len(), 1);

        assert_eq!(cache.try_get_track_notify(&track_id1), None);
        assert_eq!(rx.len(), 1);
        assert_eq!(
            cache.in_flight.get(&track_id1),
            Some(&InFlightEntry { notify: true })
        );

        assert_eq!(
            cache.insert_new(ensured_track(track1)),
            (
                &Arc::new(ensured_track(track1)),
                Some(InFlightEntry { notify: true })
            )
        );

        assert_eq!(cache.in_flight.len(), 0);
    }

    #[test]
    fn should_not_clear_in_flight_from_pinned() {
        let (rx, mut cache, _tx) = new_cache();

        let track1 = "https://example.com";
        let track_id1 = TrackId::Radio(track1.to_string());

        assert_eq!(cache.try_get_track(&track_id1), None);
        assert_eq!(
            cache.in_flight.get(&track_id1),
            Some(&InFlightEntry { notify: false })
        );
        assert_eq!(rx.len(), 1);

        assert_eq!(
            cache.insert_new_pinned(ensured_track(track1)),
            &Arc::new(ensured_track(track1)),
        );

        assert_eq!(cache.in_flight.len(), 1);
    }
}
