use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
    time::Duration,
};

use anyhow::Result;
use termusiclib::{
    player::{
        playlist_helpers::PlaylistRemoveTrackType,
        protobuf::library::search_database_request::QueryBy,
    },
    taskpool::TaskPool,
    track::{Track, TrackId},
};
use tokio::{
    sync::mpsc::{UnboundedReceiver, UnboundedSender, WeakUnboundedSender},
    task::JoinHandle,
};
use tonic::transport::Channel;

use crate::{
    clients::{
        LibraryConsumer, PlayerControlConsumer, QueueControlConsumer, ServerControlConsumer,
    },
    ui::{
        model::TxToMain,
        msg::{GSMsg, Msg, PLMsg, SearchCriteria, ServerReqResponse},
        track_cache::{SharedTrackCache, TrackCache},
        tui_cmd::{LibraryCmd, PlaylistCmd, TrackLoadRequest, TuiCmd},
    },
};

pub type TuiCmdSender = UnboundedSender<TuiCmd>;
pub type TuiCmdReciever = UnboundedReceiver<TuiCmd>;
pub type TuiCmdSenderWeak = WeakUnboundedSender<TuiCmd>;

/// Split a single [`TrackLoadRequest::Durations`] request into smaller parts and update the title progressively.
const DURATIONS_CHUNK_SIZE: usize = 200;
/// The max number of commands to batch together before processing.
const MAX_BATCH_SIZE: usize = 100;
/// The max number of non-consecutive commands to process before yielding.
const MAX_NON_CONSECUTIVE: usize = 10;
/// The max number of parallel tasks to be requested from the server.
const TASKPOOL_SIZE: usize = 4;

/// Actor that handles all requests to the Server via GRPC.
///
/// This actor can be given commands via [`TuiCmd`] and responds on [`TxToMain`].
pub struct ServerRequestActor {
    server_client: ServerControlConsumer,
    player_client: PlayerControlConsumer,
    queue_client: QueueControlConsumer,
    library_client: LibraryConsumer,

    rx_cmd: TuiCmdReciever,
    tx_main: TxToMain,
    track_cache: SharedTrackCache,

    /// Cached commands that were skipped for batch processing.
    /// The commands are FIFO. The newested is pushed at the back, and the oldest is popped from the front.
    cmds: VecDeque<TuiCmd>,
    /// Taskpool for parallel requests.
    taskpool: TaskPool,
}

impl ServerRequestActor {
    /// Create and start a new [`ServerRequestActor`].
    ///
    /// To shutdown this actor, close `rx_cmd` channel.
    pub fn start_actor(
        raw_client: Channel,
        rx_cmd: TuiCmdReciever,
        tx_main: TxToMain,
        track_cache: SharedTrackCache,
    ) -> JoinHandle<()> {
        let server_client = ServerControlConsumer::new(raw_client.clone());
        let player_client = PlayerControlConsumer::new(raw_client.clone());
        let queue_client = QueueControlConsumer::new(raw_client.clone());
        let library_client = LibraryConsumer::new(raw_client);

        let obj = Self {
            server_client,
            player_client,
            queue_client,
            library_client,

            rx_cmd,
            tx_main,
            track_cache,

            cmds: VecDeque::with_capacity(MAX_NON_CONSECUTIVE),
            taskpool: TaskPool::new(TASKPOOL_SIZE),
        };

        tokio::spawn(Self::run(obj))
    }

    /// The actor loop.
    async fn run(mut actor: Self) {
        loop {
            let cmd = match actor.cmds.pop_front() {
                Some(v) => v,
                None => match actor.rx_cmd.recv().await {
                    Some(v) => v,
                    None => break,
                },
            };

            trace!(
                "Requests waiting to process: {} Cached: {}",
                actor.rx_cmd.len(),
                actor.cmds.len()
            );

            if let Err(err) = actor.handle_cmd(cmd).await {
                error!("Error processing command to server: {err:#?}");
            }
        }
    }

    /// Handle all commands to the server and their responses.
    async fn handle_cmd(&mut self, cmd: TuiCmd) -> Result<()> {
        match cmd {
            TuiCmd::TogglePause => {
                // result will be populated back via UpdateStream
                let _ = self.player_client.toggle_pause().await?;
            }
            TuiCmd::RestartTrack => {
                // result will be populated back via UpdateStream
                let () = self.player_client.restart_track().await?;
            }
            TuiCmd::SeekForward => {
                // result will be populated back via UpdateStream
                let () = self.player_client.seek_forward().await?;
            }
            TuiCmd::SeekBackward => {
                // result will be populated back via UpdateStream
                let () = self.player_client.seek_backward().await?;
            }
            TuiCmd::VolumeUp => {
                // result will be populated back via UpdateStream
                let _ = self.player_client.volume_up().await?;
            }
            TuiCmd::VolumeDown => {
                // result will be populated back via UpdateStream
                let _ = self.player_client.volume_down().await?;
            }
            TuiCmd::SpeedUp => {
                // result will be populated back via UpdateStream
                let _ = self.player_client.speed_up().await?;
            }
            TuiCmd::SpeedDown => {
                // result will be populated back via UpdateStream
                let _ = self.player_client.speed_down().await?;
            }
            TuiCmd::SkipNext => {
                // result will be populated back via UpdateStream
                self.player_client.skip_next().await?;
            }
            TuiCmd::SkipPrevious => {
                // result will be populated back via UpdateStream
                self.player_client.skip_previous().await?;
            }
            TuiCmd::ToggleGapless => {
                // result will be populated back via UpdateStream
                let _ = self.player_client.toggle_gapless().await?;
            }
            TuiCmd::CycleLoop => {
                // result will be populated back via UpdateStream
                let _ = self.queue_client.cycle_loop().await?;
            }
            TuiCmd::GetProgress => {
                let res = self.player_client.get_progress().await?;

                self.send_response(Msg::ServerReqResponse(ServerReqResponse::GetProgress(res)));
            }
            TuiCmd::ReloadConfig => {
                self.server_client.reload_config().await?;
            }
            TuiCmd::Playlist(playlist_cmd) => self.handle_playlist_cmd(playlist_cmd).await?,
            TuiCmd::Library(library_cmd) => self.handle_library_cmd(library_cmd).await?,
            TuiCmd::CheckVersion => {
                let res = self.server_client.info().await?;

                // This check is a strict check, as termusic does not adhere to semantic versioning, at least as of 0.13.2+some commits.
                if res.version != env!("TERMUSIC_VERSION") {
                    // This is only a warning, as it compares the version strictly, meaning even a single commit difference makes it trigger
                    // which can be annoying when developing only the TUI.
                    warn!(
                        "Mismatches Server and TUI version, this is potentially incompatible! TUI: \"{}\"; Server: \"{}\"",
                        env!("TERMUSIC_VERSION"),
                        res.version
                    );
                }
            }
            TuiCmd::QuitServer => {
                let () = self.server_client.quit_server().await?;
            }
        }

        Ok(())
    }

    /// Handle track requests.
    #[allow(clippy::too_many_lines)]
    async fn handle_library_cmd(&mut self, cmd: LibraryCmd) -> Result<()> {
        match cmd {
            LibraryCmd::GetTracks(cmd) => self.handle_library_gettracks(cmd).await?,
            LibraryCmd::GetRandomTracks(selection) => {
                let tracks = self.library_client.get_random_tracks(selection).await?;
                self.send_response(Msg::ServerReqResponse(ServerReqResponse::RandomTracks(
                    tracks,
                )));
            }
            LibraryCmd::ScanPath(cmd) => {
                self.library_client.scan_path_database(cmd).await?;
            }
            LibraryCmd::SearchArtists(name) => {
                let results = self.library_client.search_artists_database(name).await?;
                self.send_response(Msg::ServerReqResponse(
                    ServerReqResponse::DatabaseSearchResults(SearchCriteria::Artist, results),
                ));
            }
            LibraryCmd::SearchAlbums(name) => {
                let results = self.library_client.search_albums_database(name).await?;
                self.send_response(Msg::ServerReqResponse(
                    ServerReqResponse::DatabaseSearchResults(SearchCriteria::Album, results),
                ));
            }
            LibraryCmd::SearchGenres(name) => {
                let results = self.library_client.search_genres_database(name).await?;
                self.send_response(Msg::ServerReqResponse(
                    ServerReqResponse::DatabaseSearchResults(SearchCriteria::Genre, results),
                ));
            }
            LibraryCmd::SearchPlaylists(path) => {
                let results = self.library_client.search_playlists_database(path).await?;
                self.send_response(Msg::ServerReqResponse(
                    ServerReqResponse::DatabaseSearchResults(SearchCriteria::Playlist, results),
                ));
            }
            LibraryCmd::SearchDirectories(path) => {
                let results = self
                    .library_client
                    .search_directories_database(path)
                    .await?;
                self.send_response(Msg::ServerReqResponse(
                    ServerReqResponse::DatabaseSearchResults(SearchCriteria::Directory, results),
                ));
            }
            LibraryCmd::SearchAllTracks {
                request_id,
                cancellation_token,
                text,
            } => {
                let Some(tracks) = self
                    .library_client
                    .search_tracks_database(QueryBy::Text(text), &cancellation_token)
                    .await?
                else {
                    return Ok(());
                };
                self.send_response(Msg::ServerReqResponse(
                    ServerReqResponse::DatabaseGlobalSearchResults { request_id, tracks },
                ));
            }
            LibraryCmd::SearchTracks {
                request_id,
                cancellation_token,
                criteria,
                values,
                action,
            } => {
                let mut tracks = Vec::new();
                let mut unique = HashSet::new();
                for value in values {
                    let query = match criteria {
                        SearchCriteria::Artist => QueryBy::Artist(value),
                        SearchCriteria::Album => QueryBy::Album(value),
                        SearchCriteria::Genre => QueryBy::Genre(value),
                        SearchCriteria::Playlist => QueryBy::Playlist(value),
                        SearchCriteria::Directory => QueryBy::Directory(value),
                    };
                    let Some(found_tracks) = self
                        .library_client
                        .search_tracks_database(query, &cancellation_token)
                        .await?
                    else {
                        return Ok(());
                    };
                    for track in found_tracks {
                        if unique.insert(track.as_trackid()) {
                            tracks.push(track);
                        }
                    }
                }
                self.send_response(Msg::ServerReqResponse(
                    ServerReqResponse::DatabaseTrackSearchResults {
                        request_id,
                        criteria,
                        action,
                        tracks,
                    },
                ));
            }
        }

        Ok(())
    }

    /// Get a new command for batching, if pre-conditions allow.
    ///
    /// No command is taken if the pre-conditions for batching are not met.
    ///
    /// This is mainly to de-duplicate implementations of this across various commands.
    fn batcher(&mut self, current_batch_len: usize) -> Option<TuiCmd> {
        if current_batch_len >= MAX_BATCH_SIZE || self.cmds.len() >= MAX_NON_CONSECUTIVE {
            None
        } else {
            self.rx_cmd.try_recv().ok()
        }
    }

    /// Handle and batch [`TrackLoadRequest::Track`].
    fn handle_library_single_track(&mut self, id: TrackId) {
        let mut ids = HashSet::from([id]);

        // Try to batch together multiple Track load requests to reduce the number of gRPC calls.
        while let Some(cmd) = self.batcher(ids.len()) {
            match cmd {
                TuiCmd::Library(LibraryCmd::GetTracks(TrackLoadRequest::Track(id))) => {
                    ids.insert(id);
                }
                v => {
                    self.cmds.push_back(v);
                }
            }
        }

        debug!(
            "Batched {} Track loads together. Cached {} non-consecutive commands.",
            ids.len(),
            self.cmds.len()
        );

        // Ask cache again, as this message might get triggered a bunch on startup for each track draw in the
        // playlist component, as pinned track cache might only happen later.
        let (existing, missing) = self.take_cached_or_missing(ids);

        let mut library_client = self.library_client.clone();
        let track_cache = self.track_cache.clone();
        let tx_main = self.tx_main.clone();

        self.taskpool.execute(async move {
            let response = match Self::fetch_tracks(&mut library_client, missing.clone()).await {
                Ok(v) => v,
                Err(err) => {
                    let mut track_cache = track_cache.write();

                    for track in missing {
                        track_cache.mark_failed(&track);
                    }

                    Self::single_track_process_iter(
                        existing.into_iter(),
                        &mut track_cache,
                        &tx_main,
                    );
                    error!("Error loading tracks from server: {err:#}");
                    return;
                }
            };

            let tracks = response.into_iter().map(Arc::new);
            let mut track_cache = track_cache.write();
            let mut unresolved = missing;
            let mut count = 0;
            let iter = existing.into_iter().chain(tracks).inspect(|track| {
                unresolved.remove(&track.as_trackid());
                count += 1;
            });

            Self::single_track_process_iter(iter, &mut track_cache, &tx_main);

            for track in unresolved {
                track_cache.mark_failed(&track);
            }

            debug!("Finished loading tracks, processed {count} tracks");
        });
    }

    /// Insert into cache and send the appropriate notifications.
    fn single_track_process_iter(
        iter: impl Iterator<Item = Arc<Track>>,
        track_cache: &mut TrackCache,
        tx_main: &TxToMain,
    ) {
        let mut send_redraw = false;

        for track in iter {
            let (track, in_flight) = track_cache.insert_new(track);

            if in_flight.is_some_and(|v| v.notify) {
                let _ = tx_main.send(Msg::Playlist(PLMsg::TrackNotify(track.clone())));
            } else {
                send_redraw = true;
            }
        }

        // Send a single message instead of one per track.
        if send_redraw {
            let _ = tx_main.send(Msg::ForceRedraw);
        }
    }

    /// Load tracks via [`LibraryCmd::GetTracks`] grpc, according to [`TrackLoadRequest`].
    async fn handle_library_gettracks(&mut self, cmd: TrackLoadRequest) -> Result<()> {
        match cmd {
            TrackLoadRequest::Track(id) => {
                self.handle_library_single_track(id);
            }
            TrackLoadRequest::Pinned(ids) => {
                let (existing, missing) = self.take_cached_or_missing(ids);
                let fetched = Self::fetch_tracks(&mut self.library_client, missing).await?;

                let mut cache = self.track_cache.write();
                cache.clear_pinned();
                for track in existing {
                    let _ = cache.insert_new_pinned(track);
                }
                for track in fetched {
                    let _ = cache.insert_new_pinned(track);
                }
                drop(cache);

                self.send_response(Msg::ForceRedraw);
            }
            TrackLoadRequest::Uncached(ids, cancel) => {
                let (mut tracks, missing) = self.take_cached_or_missing(ids);
                let Some(fetched) = cancel
                    .run_until_cancelled(Self::fetch_tracks(&mut self.library_client, missing))
                    .await
                else {
                    return Ok(());
                };

                tracks.extend(fetched?.into_iter().map(Arc::new));
                self.send_response(Msg::GeneralSearch(GSMsg::PlaylistDataReady(tracks)));
            }
            TrackLoadRequest::Durations(ids, cancellation_token) => {
                self.handle_library_durations(ids, cancellation_token);
            }
        }

        Ok(())
    }

    /// Handle and batch [`TrackLoadRequest::Durations`].
    fn handle_library_durations(
        &mut self,
        ids: HashSet<TrackId>,
        cancellation_token: tokio_util::sync::CancellationToken,
    ) {
        if cancellation_token.is_cancelled() {
            return;
        }

        let total = ids.len();
        let (cached, missing) = self.take_cached_or_missing(ids);
        debug!(
            "Durations request: {total} tracks ({} cached, {} to fetch)",
            cached.len(),
            missing.len()
        );

        let from_cache: HashMap<TrackId, Option<Duration>> = cached
            .iter()
            .map(|track| (track.as_trackid(), track.duration()))
            .collect();

        // Send already loaded durations instead of keeping them until later.
        if !from_cache.is_empty() {
            self.send_response(Msg::Playlist(PLMsg::DurationsLoaded(from_cache)));
        }

        let missing: Vec<TrackId> = missing.into_iter().collect();
        if missing.is_empty() {
            return;
        }

        let mut library_client = self.library_client.clone();
        let tx_main = self.tx_main.clone();

        // Execute all chunks on one task, as having a task for each chunk could block other tasks from running.
        // Also, at least currently, running multiple chunks in parallel is actually slower than sequential
        // execution due to the server loading from disk instead of from database.
        // TODO: determine validity of comment when server loads from database
        self.taskpool.execute(async move {
            // A whole duration request uses one pool slot and stops at the next cancellation point
            // when the playlist generation that requested it is replaced.
            let _ = cancellation_token
                .run_until_cancelled(async {
                    for chunk in missing.chunks(DURATIONS_CHUNK_SIZE) {
                        let start = std::time::Instant::now();

                        // Every requested id gets an answer, so none stays "pending" forever.
                        let mut durations: HashMap<TrackId, Option<Duration>> =
                            chunk.iter().cloned().map(|id| (id, None)).collect();

                        match Self::fetch_tracks(
                            &mut library_client,
                            chunk.iter().cloned().collect(),
                        )
                        .await
                        {
                            Ok(tracks) => {
                                for track in tracks {
                                    durations.insert(track.as_trackid(), track.duration());
                                }
                            }
                            Err(err) => warn!("Failed to load track durations: {err:#}"),
                        }

                        debug!(
                            "Fetched durations for chunk of {} tracks in {:?}",
                            chunk.len(),
                            start.elapsed()
                        );

                        let _ = tx_main.send(Msg::Playlist(PLMsg::DurationsLoaded(durations)));
                    }
                })
                .await;
        });
    }

    /// Return cached tracks and the IDs that still need to be fetched.
    fn take_cached_or_missing(&self, ids: HashSet<TrackId>) -> (Vec<Arc<Track>>, HashSet<TrackId>) {
        let mut cache = self.track_cache.write();
        let mut cached = Vec::new();
        let mut missing = HashSet::new();

        for id in ids {
            if let Some(track) = cache.try_get_cached(&id) {
                cached.push(track);
            } else {
                missing.insert(id);
            }
        }

        (cached, missing)
    }

    /// Fetch and convert tracks using the server's library endpoint.
    async fn fetch_tracks(
        library_client: &mut LibraryConsumer,
        ids: HashSet<TrackId>,
    ) -> Result<Vec<Track>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        library_client
            .get_tracks(ids)
            .await?
            .tracks
            .into_iter()
            .map(Track::try_from)
            .collect::<Result<Vec<_>, _>>()
    }

    /// Handle Playlist requests.
    async fn handle_playlist_cmd(&mut self, cmd: PlaylistCmd) -> Result<()> {
        match cmd {
            PlaylistCmd::PlaySpecific(playlist_play_specific) => {
                // result will be populated back via UpdateStream
                self.queue_client
                    .play_specific(playlist_play_specific)
                    .await?;
            }
            PlaylistCmd::AddTrack(playlist_add_track) => {
                // result will be populated back via UpdateStream
                self.queue_client
                    .add_to_playlist(playlist_add_track)
                    .await?;
            }
            PlaylistCmd::RemoveTrack(playlist_remove_track_indexed) => {
                // result will be populated back via UpdateStream
                self.queue_client
                    .remove_from_playlist(PlaylistRemoveTrackType::Indexed(
                        playlist_remove_track_indexed,
                    ))
                    .await?;
            }
            PlaylistCmd::Clear => {
                // result will be populated back via UpdateStream
                self.queue_client
                    .remove_from_playlist(PlaylistRemoveTrackType::Clear)
                    .await?;
            }
            PlaylistCmd::SwapTrack(playlist_swap_track) => {
                // result will be populated back via UpdateStream
                self.queue_client.swap_tracks(playlist_swap_track).await?;
            }
            PlaylistCmd::Shuffle => {
                // result will be populated back via UpdateStream
                self.queue_client.shuffle_playlist().await?;
            }
            PlaylistCmd::Sort {
                criterion,
                direction,
            } => {
                self.queue_client
                    .sort_playlist(criterion, direction)
                    .await?;
            }
            PlaylistCmd::RemoveDeletedItems => {
                // result will be populated back via UpdateStream
                self.queue_client.remove_deleted_tracks().await?;
            }
            PlaylistCmd::SelfReloadPlaylist => {
                let tracks = self.queue_client.get_playlist().await?;

                self.send_response(Msg::ServerReqResponse(ServerReqResponse::FullPlaylist(
                    tracks,
                )));
            }
        }

        Ok(())
    }

    #[inline]
    fn send_response(&self, msg: Msg) {
        let _ = self.tx_main.send(msg);
    }
}
