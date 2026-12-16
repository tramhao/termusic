use std::{collections::HashSet, path::Path};

use termusiclib::{
    config::SharedServerSettings,
    new_database::{
        Database, album_ops, artist_ops,
        track_ops::{self, TrackRead},
    },
    player::{
        playlist_helpers::{PlaylistTrackSource, ScanPathRequest},
        protobuf::{
            common::Empty,
            library::{
                GetTrackResponse, RandomTracksRequest, RandomTracksResponse, RequestedTracks,
                ScanPathDatabaseRequest, SearchAlbumDatabaseRequest, SearchAlbumDatabaseResponse,
                SearchArtistDatabaseRequest, SearchArtistDatabaseResponse, SearchDatabaseRequest,
                SearchDatabaseResponse, SearchDirectoryDatabaseRequest,
                SearchDirectoryDatabaseResponse, SearchGenreDatabaseRequest,
                SearchGenreDatabaseResponse, SearchPlaylistDatabaseRequest,
                SearchPlaylistDatabaseResponse, library_server::Library, random_tracks_request,
                search_album_database_request, search_artist_database_request,
                search_database_request, search_directory_database_request,
                search_genre_database_request, search_playlist_database_request,
            },
        },
    },
    track::TrackId,
    utils::{is_playlist, playlist_get_vec, take_random},
};
use termusicplayback::{
    TrackLoadActorSender, UncachedCallbackSender,
    player_cmd::{PlayerCmd, PlayerCmdSender},
};
use tokio_util::sync::CancellationToken;
use tonic::{Request, Response, Status};

/// Just a safety limit. We may be able to increase or remove this in the future if necessary.
const MAX_RANDOM_TRACKS: usize = 100_000;

#[derive(Debug)]
pub struct LibraryService {
    cmd_tx: PlayerCmdSender,

    track_loader: TrackLoadActorSender,
    db: Database,
    config: SharedServerSettings,
}

impl LibraryService {
    pub fn new(
        cmd_tx: PlayerCmdSender,
        track_loader: TrackLoadActorSender,
        db: Database,
        config: SharedServerSettings,
    ) -> Self {
        Self {
            cmd_tx,
            track_loader,
            db,
            config,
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

    /// Run a synchronous database query without blocking the gRPC runtime.
    async fn query_database<T, F>(&self, operation: F) -> Result<T, Status>
    where
        T: Send + 'static,
        F: FnOnce(&Database) -> anyhow::Result<T> + Send + 'static,
    {
        let db = self.db.clone();

        tokio::task::spawn_blocking(move || operation(&db))
            .await
            .map_err(|err| {
                error!("Database query task failed: {err}");
                Status::internal("Database query task failed")
            })?
            .map_err(|err| {
                error!("Database query failed: {err}");
                Status::internal("Database query failed")
            })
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

    /// Select unique random tracks, or complete random albums, from the database.
    async fn get_random_tracks(
        &self,
        request: Request<RandomTracksRequest>,
    ) -> Result<Response<RandomTracksResponse>, Status> {
        let request = request.into_inner();
        let selection = request
            .selection
            .ok_or_else(|| Status::invalid_argument("Missing random track selection"))?;

        debug!("Selecting random tracks for request: {selection:?}");

        let quantity = match &selection {
            random_tracks_request::Selection::Tracks(tracks) => tracks.quantity,
            random_tracks_request::Selection::Album(album) => album.total_tracks,
        };
        let quantity = usize::try_from(quantity).unwrap_or(usize::MAX);
        if quantity > MAX_RANDOM_TRACKS {
            return Err(Status::invalid_argument(format!(
                "Quantity exceeds the maximum of {MAX_RANDOM_TRACKS}"
            )));
        }

        let tracks = self
            .query_database(move |db| {
                let conn = db.get_connection();

                let selected = match selection {
                    random_tracks_request::Selection::Tracks(selection) => {
                        let candidates =
                            track_ops::get_all_tracks(&conn, track_ops::RowOrdering::IdAsc)?;

                        let mut candidates = candidates
                            .iter()
                            .map(TrackRead::as_trackid)
                            .filter_map(Result::ok)
                            .map(|track| track.as_track_source().into())
                            .collect();

                        take_random(
                            &mut candidates,
                            usize::try_from(selection.quantity).unwrap_or(usize::MAX),
                        )
                    }
                    random_tracks_request::Selection::Album(selection) => {
                        let mut candidates =
                            album_ops::get_all_albums(&conn, album_ops::RowOrdering::IdAsc)?;
                        let total_tracks =
                            usize::try_from(selection.total_tracks).unwrap_or(usize::MAX);
                        let mut selected = Vec::new();

                        while selected.len() < total_tracks && !candidates.is_empty() {
                            let album = take_random(&mut candidates, 1)
                                .pop()
                                .expect("candidates is not empty");
                            let tracks = track_ops::get_tracks_from_album(
                                &conn,
                                &album.title,
                                &album.artist_display,
                                track_ops::RowOrdering::IdAsc,
                            )?;

                            selected.extend(
                                tracks
                                    .iter()
                                    .map(TrackRead::as_trackid)
                                    .filter_map(Result::ok)
                                    .map(|track| track.as_track_source().into()),
                            );
                        }

                        selected
                    }
                };

                Ok(selected)
            })
            .await?;

        Ok(Response::new(RandomTracksResponse { tracks }))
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

    async fn search_artist_database(
        &self,
        request: Request<SearchArtistDatabaseRequest>,
    ) -> Result<Response<SearchArtistDatabaseResponse>, Status> {
        let query_by = request
            .into_inner()
            .query_by
            .ok_or_else(|| Status::invalid_argument("Missing artist search query"))?;

        debug!("Searching artists with query: {query_by:?}");

        let artists = self
            .query_database(move |db| {
                let conn = db.get_connection();
                let artists = match query_by {
                    search_artist_database_request::QueryBy::All(_) => {
                        artist_ops::get_all_artists(&conn, artist_ops::RowOrdering::IdAsc)?
                    }
                    search_artist_database_request::QueryBy::Name(name) => {
                        artist_ops::get_all_artists_like(
                            &conn,
                            &format!("%{name}%"),
                            artist_ops::RowOrdering::IdAsc,
                        )?
                    }
                };

                Ok(artists.into_iter().map(|artist| artist.name).collect())
            })
            .await?;

        Ok(Response::new(SearchArtistDatabaseResponse { artists }))
    }

    async fn search_album_database(
        &self,
        request: Request<SearchAlbumDatabaseRequest>,
    ) -> Result<Response<SearchAlbumDatabaseResponse>, Status> {
        let query_by = request
            .into_inner()
            .query_by
            .ok_or_else(|| Status::invalid_argument("Missing album search query"))?;

        debug!("Searching albums with query: {query_by:?}");

        let albums = self
            .query_database(move |db| {
                let conn = db.get_connection();
                let albums = match query_by {
                    search_album_database_request::QueryBy::All(_) => {
                        album_ops::get_all_albums(&conn, album_ops::RowOrdering::IdAsc)?
                    }
                    search_album_database_request::QueryBy::Name(name) => {
                        album_ops::get_all_albums_like(
                            &conn,
                            &format!("%{name}%"),
                            album_ops::RowOrdering::IdAsc,
                        )?
                    }
                };

                Ok(albums.into_iter().map(|album| album.title).collect())
            })
            .await?;

        Ok(Response::new(SearchAlbumDatabaseResponse { albums }))
    }

    async fn search_genre_database(
        &self,
        request: Request<SearchGenreDatabaseRequest>,
    ) -> Result<Response<SearchGenreDatabaseResponse>, Status> {
        let query_by = request
            .into_inner()
            .query_by
            .ok_or_else(|| Status::invalid_argument("Missing genre search query"))?;

        debug!("Searching genres with query: {query_by:?}");

        let genres = self
            .query_database(move |db| {
                let conn = db.get_connection();
                let mut genres = track_ops::all_distinct_genres(&conn)?;

                if let search_genre_database_request::QueryBy::Name(name) = query_by {
                    let name = name.to_lowercase();
                    genres.retain(|genre| genre.to_lowercase().contains(&name));
                }

                Ok(genres)
            })
            .await?;

        Ok(Response::new(SearchGenreDatabaseResponse { genres }))
    }

    async fn search_tracks_database(
        &self,
        request: Request<SearchDatabaseRequest>,
    ) -> Result<Response<SearchDatabaseResponse>, Status> {
        let request = request.into_inner();
        let query_by = request
            .query_by
            .ok_or_else(|| Status::invalid_argument("Missing track search query"))?;

        debug!("Searching tracks with query: {query_by:?}");

        let tracks = self
            .query_database(move |db| {
                let conn = db.get_connection();
                let tracks = match query_by {
                    search_database_request::QueryBy::All(_) => {
                        track_ops::get_all_tracks(&conn, track_ops::RowOrdering::IdAsc)?
                    }
                    search_database_request::QueryBy::Artist(artist) => {
                        track_ops::get_tracks_from_artist(
                            &conn,
                            &artist,
                            track_ops::RowOrdering::IdAsc,
                        )?
                    }
                    search_database_request::QueryBy::Album(album) => {
                        let albums = album_ops::get_albums_by_name(
                            &conn,
                            &album,
                            album_ops::RowOrdering::IdAsc,
                        )?;
                        let mut tracks = Vec::new();
                        for album in albums {
                            tracks.extend(track_ops::get_tracks_from_album(
                                &conn,
                                &album.title,
                                &album.artist_display,
                                track_ops::RowOrdering::IdAsc,
                            )?);
                        }
                        tracks
                    }
                    search_database_request::QueryBy::Genre(genre) => {
                        let genre = (genre != "[unknown]").then_some(genre.as_str());
                        track_ops::get_tracks_from_genre(
                            &conn,
                            genre,
                            track_ops::RowOrdering::IdAsc,
                        )?
                    }
                    search_database_request::QueryBy::Playlist(playlist) => {
                        let mut tracks = Vec::new();
                        for item in playlist_get_vec(Path::new(&playlist))? {
                            if let Ok(track) =
                                track_ops::get_track_from_path(&conn, Path::new(&item))
                            {
                                tracks.push(track);
                            }
                        }
                        tracks
                    }
                    search_database_request::QueryBy::Directory(directory) => {
                        track_ops::get_tracks_from_directory(
                            &conn,
                            Path::new(&directory),
                            track_ops::RowOrdering::IdAsc,
                        )?
                    }
                    search_database_request::QueryBy::Text(text) => {
                        let text = text.to_lowercase();
                        let mut tracks =
                            track_ops::get_all_tracks(&conn, track_ops::RowOrdering::IdAsc)?;
                        if !text.is_empty() && text != "*" {
                            tracks.retain(|track| {
                                [
                                    track.title.as_deref(),
                                    track.album.as_ref().map(|album| album.title.as_str()),
                                    track.artist_display.as_deref(),
                                ]
                                .into_iter()
                                .flatten()
                                .any(|value| value.to_lowercase().contains(&text))
                            });
                        }
                        tracks
                    }
                };

                Ok(tracks.into_iter().map(Into::into).collect())
            })
            .await?;

        Ok(Response::new(SearchDatabaseResponse { tracks }))
    }

    async fn search_playlist_database(
        &self,
        request: Request<SearchPlaylistDatabaseRequest>,
    ) -> Result<Response<SearchPlaylistDatabaseResponse>, Status> {
        let query_by = request
            .into_inner()
            .query_by
            .ok_or_else(|| Status::invalid_argument("Missing playlist search query"))?;
        let config = self.config.clone();

        debug!("Searching for playlists with query: {query_by:?}");

        let playlists = tokio::task::spawn_blocking(move || {
            let music_dirs = config.read().settings.player.music_dirs.clone();
            let query = match query_by {
                search_playlist_database_request::QueryBy::All(_) => None,
                search_playlist_database_request::QueryBy::Path(path) => Some(path.to_lowercase()),
            };

            music_dirs
                .iter()
                .flat_map(|dir| {
                    walkdir::WalkDir::new(shellexpand::path::tilde(dir)).follow_links(true)
                })
                .filter_map(Result::ok)
                .filter(|entry| is_playlist(entry.path()))
                .map(|entry| entry.path().to_string_lossy().into_owned())
                .filter(|path| {
                    query
                        .as_ref()
                        .is_none_or(|query| path.to_lowercase().contains(query))
                })
                .collect::<Vec<_>>()
        })
        .await
        .map_err(|err| {
            error!("Playlist search task failed: {err}");
            Status::internal("Playlist search task failed")
        })?;

        Ok(Response::new(SearchPlaylistDatabaseResponse { playlists }))
    }

    async fn search_directory_database(
        &self,
        request: Request<SearchDirectoryDatabaseRequest>,
    ) -> Result<Response<SearchDirectoryDatabaseResponse>, Status> {
        let query_by = request
            .into_inner()
            .query_by
            .ok_or_else(|| Status::invalid_argument("Missing directory search query"))?;

        debug!("Searching directories with query: {query_by:?}");

        let directories = self
            .query_database(move |db| {
                let conn = db.get_connection();
                let mut directories = track_ops::all_distinct_directories(&conn)?;

                if let search_directory_database_request::QueryBy::Path(path) = query_by {
                    let path = path.to_lowercase();
                    directories.retain(|directory| directory.to_lowercase().contains(&path));
                }

                Ok(directories)
            })
            .await?;

        Ok(Response::new(SearchDirectoryDatabaseResponse {
            directories,
        }))
    }
}
