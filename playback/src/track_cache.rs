use std::{collections::HashMap, num::NonZeroUsize, sync::Arc};

use anyhow::{Result, bail};
use lru::LruCache;
use parking_lot::RwLock;
use termusiclib::track::{Track, TrackId};

use super::server_trackloader::{ServerTrackLoadMsg, TrackLoadActorSender};

// /// The minimal amount of pinned tracks remaining before the current track in the playlist before fetching more data.
// pub const PINNED_TRACKS_MIN: NonZeroUsize = NonZeroUsize::new(5).expect("Const number");
// /// The amount of tracks to load for pinned once below [`PINNED_TRACKS_MIN`].
// pub const PINNED_TRACKS_LOAD: NonZeroUsize = NonZeroUsize::new(10).expect("Const number");

pub type SharedTrackCache = Arc<RwLock<TrackCache>>;

/// Cache for [`Track`]s, with the key being [`TrackId`].
///
/// It has `pinned` tracks, which are likely to be required very soon (like next track) and less important tracks.
#[derive(Debug, Clone)]
#[must_use]
pub struct TrackCache {
    pinned: HashMap<TrackId, Arc<Track>>,

    lru: LruCache<TrackId, Arc<Track>>,

    tx: TrackLoadActorSender,
}

impl TrackCache {
    /// The minimal Cache size for the base cache
    pub const MIN_CACHE_SIZE: NonZeroUsize = NonZeroUsize::new(300).expect("Const number");
    /// The size of the pinend track cache.
    const PINNED_TRACKS_SIZE: NonZeroUsize = NonZeroUsize::new(20).expect("Const number");

    /// Create a new Cache for tracks, based on [`TrackId`] being the key, and [`Track`] being the value.
    pub fn new(tx: TrackLoadActorSender) -> Self {
        let pinned = HashMap::with_capacity(Self::PINNED_TRACKS_SIZE.get());
        let lru = LruCache::new(Self::MIN_CACHE_SIZE);

        Self { pinned, lru, tx }
    }

    /// Create a new Cache which can be shared.
    #[must_use]
    pub fn new_shared(tx: TrackLoadActorSender) -> SharedTrackCache {
        Arc::new(RwLock::new(Self::new(tx)))
    }

    // /// Update the non-pinned cache size.
    // ///
    // /// This size should always be higher than the last viewport's size.
    // pub fn update_capacity(&mut self, new_capacity: NonZeroUsize) {
    //     self.lru.resize(new_capacity);
    // }

    // /// Get the current capacity of the main LRU.
    // pub fn capacity(&self) -> NonZeroUsize {
    //     self.lru.cap()
    // }

    /// Try to get a cached track for the given [`TrackId`].
    /// If none exists, [`None`] is returned, and the actor will fetch it in the background.
    /// Once fetched, a [`PlayerCmd::TrackDataReady`](crate::player_cmd::PlayerCmd::TrackDataReady) will be send.
    pub fn try_get_track(&mut self, id: &TrackId) -> Option<Arc<Track>> {
        if let Some(val) = self.try_get_cached(id) {
            return Some(val);
        }

        let _ = self.tx.send(ServerTrackLoadMsg::Track(id.clone()));

        None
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

    /// Insert new values to be cached.
    ///
    /// # Errors
    ///
    /// If `Track` and `TrackId` impls mismatch.
    pub fn insert_new<T: Into<Arc<Track>>>(&mut self, track: T) -> Result<&Arc<Track>> {
        let track = track.into();
        let id = match TrackId::from_track(&track) {
            Ok(v) => v,
            Err(err) => {
                // TODO: "Track" should also have the same invariants so that we can remove this
                error!("Failed to convert to proper track for {track:#?}: {err:#?}");
                bail!("Failed to convert to proper track for {track:#?}: {err:#?}")
            }
        };
        // dont overwrite existing value, if it already exists
        Ok(self.lru.get_or_insert(id, || track))
    }

    /// Insert new values to be pinned.
    ///
    /// # Errors
    ///
    /// If `Track` and `TrackId` impls mismatch.
    pub fn insert_new_pinned<T: Into<Arc<Track>>>(&mut self, track: T) -> Result<&Arc<Track>> {
        let track = track.into();
        let id = match TrackId::from_track(&track) {
            Ok(v) => v,
            Err(err) => {
                error!("Failed to convert to proper track for {track:#?}: {err:#?}");
                bail!("Failed to convert to proper track for {track:#?}: {err:#?}")
            }
        };
        // dont overwrite existing value, if it already exists
        Ok(self.pinned.entry(id).or_insert_with(|| track))
    }

    /// Clear the `pinned` [`HashMap`] for overwriting with new pinned tracks, without increasing capacity.
    pub fn clear_pinned(&mut self) {
        self.pinned.clear();
    }
}

#[cfg(test)]
mod test {
    use std::{path::PathBuf, sync::Arc};

    use pretty_assertions::assert_eq;
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

    use super::super::server_trackloader::ServerTrackLoadMsg;

    use super::{Track, TrackCache, TrackId};

    fn new_cache() -> (UnboundedReceiver<ServerTrackLoadMsg>, TrackCache) {
        let (tx, rx) = unbounded_channel();
        let cache = TrackCache::new(tx);
        (rx, cache)
    }

    fn ensured_track(url: &str) -> Track {
        Track::new_radio(url).expect("Failed to create radio track")
    }

    #[test]
    fn should_send_message_to_fetch_tracks_normal_notify() {
        let (mut rx, mut cache) = new_cache();

        assert_eq!(
            cache.try_get_track(&TrackId::Track(PathBuf::from("/test"))),
            None
        );
        assert_eq!(rx.len(), 1);
        assert_eq!(
            rx.blocking_recv(),
            Some(ServerTrackLoadMsg::Track(TrackId::Track(PathBuf::from(
                "/test"
            )),))
        );
    }

    #[test]
    fn should_get_from_cache() {
        let (rx, mut cache) = new_cache();

        let url1 = "https://example.com";

        assert_eq!(
            cache.insert_new(ensured_track(url1)).unwrap(),
            &Arc::new(ensured_track(url1))
        );

        assert_eq!(
            cache.try_get_track(&TrackId::Radio(url1.to_string())),
            Some(Arc::new(ensured_track(url1)))
        );
        assert_eq!(rx.len(), 0);

        let url2 = "https://example2.com";

        assert_eq!(
            cache.insert_new_pinned(ensured_track(url2)).unwrap(),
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
        let (rx, mut cache) = new_cache();

        let url1 = "https://example.com";

        // setup
        assert_eq!(
            cache.insert_new(ensured_track(url1)).unwrap(),
            &Arc::new(ensured_track(url1))
        );
        assert_eq!(
            cache.insert_new_pinned(ensured_track(url1)).unwrap(),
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
}
