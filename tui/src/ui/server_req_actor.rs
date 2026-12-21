use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};

use anyhow::Result;
use termusiclib::{
    player::{
        playlist_helpers::PlaylistRemoveTrackType,
        protobuf::library::search_database_request::QueryBy,
    },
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
        track_cache::SharedTrackCache,
        tui_cmd::{LibraryCmd, PlaylistCmd, TrackLoadRequest, TuiCmd},
    },
};

pub type TuiCmdSender = UnboundedSender<TuiCmd>;
pub type TuiCmdReciever = UnboundedReceiver<TuiCmd>;
pub type TuiCmdSenderWeak = WeakUnboundedSender<TuiCmd>;

/// Keep single responses small for huge playlists, and update the title progressively.
const CHUNK: usize = 200;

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
        };

        tokio::spawn(Self::run(obj))
    }

    /// The actor loop.
    async fn run(mut actor: Self) {
        while let Some(cmd) = actor.rx_cmd.recv().await {
            trace!("Requests waiting to process: {}", actor.rx_cmd.len());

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

    /// Handle [`TrackLoadRequest::Track`].
    async fn handle_library_single_track(&mut self, id: TrackId) -> Result<()> {
        let ids = HashSet::from([id]);

        // Ask cache again, as this message might get triggered a bunch on startup for each track draw in the
        // playlist component, as pinned track cache might only happen later.
        let (existing, missing) = self.take_cached_or_missing(ids);

        let track = if missing.is_empty() {
            existing
                .into_iter()
                .next()
                .expect("Expected a single track!")
        } else {
            let response = match self.fetch_tracks(missing.clone()).await {
                Ok(v) => v,
                Err(err) => {
                    let mut track_cache = self.track_cache.write();

                    let track = missing.iter().next().expect("Expected a single track!");

                    track_cache.mark_failed(track);

                    return Err(err);
                }
            };
            response
                .into_iter()
                .map(Arc::new)
                .next()
                .expect("Expected a single track!")
        };

        let mut track_cache = self.track_cache.write();

        let (track, in_flight) = track_cache.insert_new(track);

        if in_flight.is_some_and(|v| v.notify) {
            self.send_response(Msg::Playlist(PLMsg::TrackNotify(track.clone())));
        } else {
            self.send_response(Msg::ForceRedraw);
        }

        Ok(())
    }

    /// Load tracks via [`LibraryCmd::GetTracks`] grpc, according to [`TrackLoadRequest`].
    async fn handle_library_gettracks(&mut self, cmd: TrackLoadRequest) -> Result<()> {
        match cmd {
            TrackLoadRequest::Track(id) => {
                return self.handle_library_single_track(id).await;
            }
            TrackLoadRequest::Pinned(ids) => {
                let (existing, missing) = self.take_cached_or_missing(ids);
                let fetched = self.fetch_tracks(missing).await?;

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
                let Some(fetched) = cancel.run_until_cancelled(self.fetch_tracks(missing)).await
                else {
                    return Ok(());
                };

                tracks.extend(fetched?.into_iter().map(Arc::new));
                self.send_response(Msg::GeneralSearch(GSMsg::PlaylistDataReady(tracks)));
            }
            TrackLoadRequest::Durations(ids) => {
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
                for chunk in missing.chunks(CHUNK) {
                    let start = std::time::Instant::now();

                    // every requested id gets an answer, so none stays "pending" forever
                    let mut durations: HashMap<TrackId, Option<Duration>> =
                        chunk.iter().cloned().map(|id| (id, None)).collect();

                    match self.fetch_tracks(chunk.iter().cloned().collect()).await {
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

                    self.send_response(Msg::Playlist(PLMsg::DurationsLoaded(durations)));
                }
            }
        }

        Ok(())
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
    async fn fetch_tracks(&mut self, ids: HashSet<TrackId>) -> Result<Vec<Track>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        self.library_client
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
