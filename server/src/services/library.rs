use std::collections::HashSet;

use termusiclib::{
    player::{
        playlist_helpers::{PlaylistTrackSource, ScanPathRequest},
        protobuf::{
            common::Empty,
            library::{
                GetTrackResponse, RequestedTracks, ScanPathDatabaseRequest, library_server::Library,
            },
        },
    },
    track::TrackId,
};
use termusicplayback::{
    TrackLoadActorSender, UncachedCallbackSender,
    player_cmd::{PlayerCmd, PlayerCmdSender},
};
use tokio_util::sync::CancellationToken;
use tonic::{Request, Response, Status};

#[derive(Debug)]
pub struct LibraryService {
    cmd_tx: PlayerCmdSender,

    track_loader: TrackLoadActorSender,
}

impl LibraryService {
    pub fn new(cmd_tx: PlayerCmdSender, track_loader: TrackLoadActorSender) -> Self {
        Self {
            cmd_tx,
            track_loader,
        }
    }
}

impl LibraryService {
    /// Send a command without a callback.
    fn command(&self, cmd: PlayerCmd) {
        if let Err(err) = self.cmd_tx.send(cmd) {
            error!("Sending Command failed: {err}");
        }
    }
}

#[tonic::async_trait]
impl Library for LibraryService {
    async fn get_tracks(
        &self,
        request: Request<RequestedTracks>,
    ) -> Result<Response<GetTrackResponse>, Status> {
        let request = request.into_inner();
        debug!("Fetching requested tracks. Count: {}", request.tracks.len());

        let mut hashset = HashSet::new();

        for trackid in request.tracks {
            let as_source: PlaylistTrackSource = match trackid.try_into() {
                Ok(source) => source,
                Err(err) => {
                    error!("Failed to convert track ID to source: {err}");
                    continue;
                }
            };
            let resolved = match TrackId::from_track_source(as_source) {
                Ok(track) => track,
                Err(err) => {
                    error!("Failed to resolve track: {err}");
                    continue;
                }
            };
            hashset.insert(resolved);
        }

        let (tx, rx) = UncachedCallbackSender::new();
        let cancel_token = CancellationToken::new();

        match self
            .track_loader
            .send(termusicplayback::ServerTrackLoadMsg::LoadUncached(
                hashset,
                cancel_token,
                tx,
            )) {
            Ok(tracks) => tracks,
            Err(err) => {
                error!("Failed to load tracks: {err}");
                return Err(Status::internal(format!("Failed to load tracks: {err}")));
            }
        }

        let tracks_res = match rx.await {
            Ok(tracks) => tracks,
            Err(err) => {
                error!("Failed to receive tracks: {err}");
                return Err(Status::internal(format!("Failed to receive tracks: {err}")));
            }
        };

        let tracks = match tracks_res {
            Ok(tracks) => tracks,
            Err(err) => {
                error!("Failed to load tracks: {err}");
                return Err(Status::internal(format!("Failed to load tracks: {err}")));
            }
        };

        let tracks = tracks.into_values().map(|v| (*v).clone().into()).collect();

        let reply = GetTrackResponse { tracks };

        Ok(Response::new(reply))
    }

    async fn scan_path_database(
        &self,
        request: Request<ScanPathDatabaseRequest>,
    ) -> Result<Response<Empty>, Status> {
        let req = request.into_inner();
        let req: ScanPathRequest = req.try_into().map_err(|err| {
            Status::invalid_argument(format!("Failed to convert request to proper types: {err}"))
        })?;

        debug!("Got request to scan path: {req:?}");

        self.cmd_tx
            .send(PlayerCmd::ScanPath(req))
            .map_err(|_| Status::aborted("No worker to process; likely shutting down!"))?;

        Ok(Response::new(Empty {}))
    }
}
