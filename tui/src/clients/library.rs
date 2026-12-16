use std::collections::HashSet;

use anyhow::Result;
use termusiclib::{
    player::{
        playlist_helpers::ScanPathRequest,
        protobuf::library::{
            GetTrackResponse, RandomTracksRequest, RequestedTracks, SearchAlbumDatabaseRequest,
            SearchArtistDatabaseRequest, SearchDatabaseRequest, SearchDirectoryDatabaseRequest,
            SearchGenreDatabaseRequest, SearchPlaylistDatabaseRequest,
            library_client::LibraryClient, random_tracks_request, search_album_database_request,
            search_artist_database_request, search_database_request,
            search_directory_database_request, search_genre_database_request,
            search_playlist_database_request,
        },
    },
    track::{Track, TrackId},
};
use tokio_util::sync::CancellationToken;
use tonic::{Request, transport::Channel};

/// Handle TUI Requests to the server.
#[derive(Debug)]
pub struct LibraryConsumer {
    client: LibraryClient<Channel>,
}

impl LibraryConsumer {
    pub fn new(raw_client: Channel) -> Self {
        let client = LibraryClient::new(raw_client);
        Self { client }
    }

    pub async fn get_tracks(&mut self, tracks: HashSet<TrackId>) -> Result<GetTrackResponse> {
        let tracks = tracks
            .into_iter()
            .map(|v| v.as_track_source().into())
            .collect::<Vec<_>>();
        let request = Request::new(RequestedTracks { tracks });
        let response = self.client.get_tracks(request).await?;
        info!("Got response from server: {response:?}");

        Ok(response.into_inner())
    }

    /// Request random track IDs from the library server.
    pub async fn get_random_tracks(
        &mut self,
        selection: random_tracks_request::Selection,
    ) -> Result<Vec<TrackId>> {
        let response = self
            .client
            .get_random_tracks(Request::new(RandomTracksRequest {
                selection: Some(selection),
            }))
            .await?;

        response
            .into_inner()
            .tracks
            .into_iter()
            .map(|track| {
                let source = track.try_into()?;
                TrackId::from_track_source(source)
            })
            .collect()
    }

    pub async fn scan_path_database(&mut self, req: ScanPathRequest) -> Result<()> {
        let request = Request::new(req.into());
        self.client.scan_path_database(request).await?;
        Ok(())
    }

    pub async fn search_artists_database(&mut self, name: Option<String>) -> Result<Vec<String>> {
        let query_by = match name {
            Some(name) => search_artist_database_request::QueryBy::Name(name),
            None => search_artist_database_request::QueryBy::All(true),
        };
        let request = Request::new(SearchArtistDatabaseRequest {
            query_by: Some(query_by),
        });
        let response = self.client.search_artist_database(request).await?;

        Ok(response.into_inner().artists)
    }

    pub async fn search_albums_database(&mut self, name: Option<String>) -> Result<Vec<String>> {
        let query_by = match name {
            Some(name) => search_album_database_request::QueryBy::Name(name),
            None => search_album_database_request::QueryBy::All(true),
        };
        let request = Request::new(SearchAlbumDatabaseRequest {
            query_by: Some(query_by),
        });
        let response = self.client.search_album_database(request).await?;

        Ok(response.into_inner().albums)
    }

    pub async fn search_genres_database(&mut self, name: Option<String>) -> Result<Vec<String>> {
        let query_by = match name {
            Some(name) => search_genre_database_request::QueryBy::Name(name),
            None => search_genre_database_request::QueryBy::All(true),
        };
        let request = Request::new(SearchGenreDatabaseRequest {
            query_by: Some(query_by),
        });
        let response = self.client.search_genre_database(request).await?;

        Ok(response.into_inner().genres)
    }

    pub async fn search_playlists_database(&mut self, path: Option<String>) -> Result<Vec<String>> {
        let query_by = match path {
            Some(path) => search_playlist_database_request::QueryBy::Path(path),
            None => search_playlist_database_request::QueryBy::All(true),
        };
        let request = Request::new(SearchPlaylistDatabaseRequest {
            query_by: Some(query_by),
        });
        let response = self.client.search_playlist_database(request).await?;

        Ok(response.into_inner().playlists)
    }

    pub async fn search_directories_database(
        &mut self,
        path: Option<String>,
    ) -> Result<Vec<String>> {
        let query_by = match path {
            Some(path) => search_directory_database_request::QueryBy::Path(path),
            None => search_directory_database_request::QueryBy::All(true),
        };
        let request = Request::new(SearchDirectoryDatabaseRequest {
            query_by: Some(query_by),
        });
        let response = self.client.search_directory_database(request).await?;

        Ok(response.into_inner().directories)
    }

    /// Search track metadata and return the echoed request identifier with the tracks.
    pub async fn search_tracks_database(
        &mut self,
        request_id: u64,
        query_by: search_database_request::QueryBy,
        cancellation_token: &CancellationToken,
    ) -> Result<Option<(u64, Vec<Track>)>> {
        let request = self
            .client
            .search_tracks_database(Request::new(SearchDatabaseRequest {
                request_id,
                query_by: Some(query_by),
            }));
        let response = tokio::select! {
            response = request => response?,
            () = cancellation_token.cancelled() => return Ok(None),
        }
        .into_inner();

        let tracks = response
            .tracks
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<_, _>>()?;
        Ok(Some((response.request_id, tracks)))
    }
}
