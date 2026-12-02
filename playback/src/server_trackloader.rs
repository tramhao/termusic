use std::collections::HashMap;
use std::{collections::HashSet, sync::Arc};

use crate::player_cmd::{PlayerCmd, PlayerCmdSender};
use anyhow::{Context, Result};
use termusiclib::podcast::db::Database as DBPod;
use termusiclib::track::{Track, TrackId};
use tokio::select;
use tokio::sync::oneshot;
use tokio::{
    sync::mpsc::{UnboundedReceiver, UnboundedSender},
    task::{JoinHandle, JoinSet},
};
use tokio_util::sync::CancellationToken;

use super::track_cache::SharedTrackCache;

pub type TrackLoadActorSender = UnboundedSender<ServerTrackLoadMsg>;
type UncachedCallbackReceiver = oneshot::Receiver<Result<HashMap<TrackId, Arc<Track>>>>;

#[derive(Debug)]
pub struct UncachedCallbackSender(oneshot::Sender<Result<HashMap<TrackId, Arc<Track>>>>);

impl PartialEq for UncachedCallbackSender {
    fn eq(&self, other: &Self) -> bool {
        // TODO: use official channel compare, if it becomes available.
        // Compare the inner oneshot sender pointers for equality
        std::ptr::eq(&raw const self.0, &raw const other.0)
    }
}

impl UncachedCallbackSender {
    /// Create a new [`UncachedCallbackSender`] and its corresponding receiver.
    pub fn new() -> (Self, UncachedCallbackReceiver) {
        let (tx, rx) = oneshot::channel();
        (Self(tx), rx)
    }

    /// Send the result through the inner oneshot sender, not caring if the channel closed.
    pub fn send(self, res: Result<HashMap<TrackId, Arc<Track>>>) {
        let _ = self.0.send(res);
    }
}

// TODO: allow specifying what metadata to load for uncached
// TODO: try to search database before hitting disk

#[derive(Debug, PartialEq)]
pub enum ServerTrackLoadMsg {
    /// Load a specific track.
    /// Notified via [`PlayerCmd::TrackDataReady`].
    Track(TrackId),
    PinnedVec(HashSet<TrackId>),

    /// Load data from cache, or request from source, but never cache the new data.
    /// Used for example for sorting or replying via grpc.
    LoadUncached(HashSet<TrackId>, CancellationToken, UncachedCallbackSender),
}

/// Actor that handles all requests to load tracks.
///
/// This actor can be given commands via [`ServerTrackLoadMsg`] and responds on [`PlayerCmdSender`].
pub struct TrackLoadActor {
    rx_cmd: UnboundedReceiver<ServerTrackLoadMsg>,
    tx_main: PlayerCmdSender,

    cache: SharedTrackCache,
    db_pod: DBPod,
}

impl TrackLoadActor {
    /// Create and start a new [`TrackLoadActor`].
    ///
    /// To shutdown this actor, close `rx_cmd` channel.
    pub fn start_actor(
        rx_cmd: UnboundedReceiver<ServerTrackLoadMsg>,
        tx_main: PlayerCmdSender,
        cache: SharedTrackCache,
        db_pod: DBPod,
        global_cancel: CancellationToken,
    ) -> JoinHandle<()> {
        let obj = Self {
            rx_cmd,
            tx_main,

            cache,
            db_pod,
        };

        tokio::spawn(Self::run(obj, global_cancel))
    }

    /// The actor loop.
    async fn run(mut actor: Self, global_cancel: CancellationToken) {
        while let Some(cmd) = actor.rx_cmd.recv().await {
            select! {
                () = global_cancel.cancelled() => {
                    warn!("Cancelled Track loading due to global cancel!");
                    break;
                },
                res = actor.handle_cmd(cmd) => {
                    if let Err(err) = res {
                        error!("Error processing command to fetch track data: {err:#?}");
                    }
                }
            }
        }
    }

    /// Handle all commands to the server and their responses.
    async fn handle_cmd(&mut self, cmd: ServerTrackLoadMsg) -> Result<()> {
        match cmd {
            ServerTrackLoadMsg::Track(tuitrack_id) => {
                self.load_track(tuitrack_id).await?;
            }
            ServerTrackLoadMsg::PinnedVec(tuitrack_ids) => {
                self.load_pinned_tracks(tuitrack_ids).await?;
            }
            ServerTrackLoadMsg::LoadUncached(track_ids, cancel, cb) => {
                match cancel
                    .run_until_cancelled(self.load_uncached_tracks(track_ids))
                    .await
                {
                    Some(res) => {
                        trace!("Sending uncached track result");
                        cb.send(res);
                    }
                    None => {
                        warn!("Track Uncached load cancelled!");
                    }
                }
            }
        }

        Ok(())
    }

    /// Handle the [`Track`](ServerTrackLoadMsg::Track) message.
    ///
    /// Notified via [`PlayerCmd::TrackDataReady`].
    async fn load_track(&self, id: TrackId) -> Result<()> {
        let track = Self::load_single_track(self.db_pod.clone(), id).await?;

        let mut cache = self.cache.write();
        let track = cache
            .insert_new(track)
            .expect("Expected insert to not fail");

        self.send_response(PlayerCmd::TrackDataReady(track.clone()));

        Ok(())
    }

    /// Load a single [`Track`] from a [`TrackId`].
    async fn load_single_track(db_pod: DBPod, id: TrackId) -> Result<Track> {
        let track = match id {
            TrackId::Track(path_buf) => {
                tokio::task::spawn_blocking(move || {
                    Track::read_track_from_path(&path_buf)
                        .with_context(|| path_buf.display().to_string())
                })
                .await??
            }
            TrackId::Radio(url) => Track::new_radio(url),
            TrackId::Podcast(url) => {
                // TODO: refactor to have everything necessary send over grpc instead of having the TUI access to the database
                let ep = db_pod.get_episode_by_url(&url)?;
                Track::from_podcast_episode(&ep)
            }
        };

        Ok(track)
    }

    /// Handle the [`PinnedVec`](ServerTrackLoadMsg::PinnedVec) message.
    async fn load_pinned_tracks(&self, ids: HashSet<TrackId>) -> Result<()> {
        let mut set = JoinSet::new();

        // a simple "drop(cache)" does not satisfy clippy here, so a block is used
        {
            let mut cache = self.cache.write();

            for id in ids {
                // if it already exist, no need to fetch again
                if let Some(track) = cache.try_get_cached(&id) {
                    // We currently dont core about the Ok value, and for the error, we dont care if it did not work
                    // A log is still put out. Ultimately, TrackId and Track should share the same invariants.
                    let _ = cache.insert_new_pinned(track);
                    continue;
                }

                set.spawn(Self::load_single_track(self.db_pod.clone(), id));
            }
        }

        let res = set.join_all().await;

        let mut cache = self.cache.write();

        for res in res {
            let track = res?;

            // We currently dont core about the Ok value, and for the error, we dont care if it did not work
            // A log is still put out. Ultimately, TrackId and Track should share the same invariants.
            let _ = cache.insert_new_pinned(track);
        }

        // self.send_response(Msg::ForceRedraw);

        Ok(())
    }

    /// Handle the [`LoadUncached`](ServerTrackLoadMsg::LoadUncached) message.
    async fn load_uncached_tracks(
        &self,
        ids: HashSet<TrackId>,
    ) -> Result<HashMap<TrackId, Arc<Track>>> {
        let mut set = JoinSet::new();

        let mut tracks = HashMap::with_capacity(ids.len());

        // a simple "drop(cache)" does not satisfy clippy here, so a block is used
        {
            let mut cache = self.cache.write();

            for id in ids {
                // if it already exist, no need to fetch again
                if let Some(track) = cache.try_get_cached(&id) {
                    tracks.insert(id, track);
                    continue;
                }

                set.spawn(Self::load_single_track(self.db_pod.clone(), id));
            }
        }

        let res = set.join_all().await;

        for res in res {
            let track = res?;

            tracks.insert(
                TrackId::from_track(&track).expect("Convertion to succeed"),
                Arc::new(track),
            );
        }

        Ok(tracks)
    }

    #[inline]
    fn send_response(&self, msg: PlayerCmd) {
        let _ = self.tx_main.send(msg);
    }
}
