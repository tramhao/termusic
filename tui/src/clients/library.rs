use std::collections::HashSet;

use anyhow::Result;
use termusiclib::{
    player::protobuf::library::{GetTrackResponse, RequestedTracks, library_client::LibraryClient},
    track::TrackId,
};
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
}
