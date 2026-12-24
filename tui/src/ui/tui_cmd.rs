use std::{
    collections::HashSet,
    sync::atomic::{AtomicU64, Ordering},
};

use termusiclib::player::playlist_helpers::{
    PlaylistAddTrack, PlaylistPlaySpecific, PlaylistRemoveTrackIndexed, PlaylistSwapTrack,
    ScanPathRequest,
};
use termusiclib::player::protobuf::{
    library::random_tracks_request,
    queue::{SortCriterion, SortDirection},
};
use termusiclib::track::TrackId;

use crate::ui::msg::{DatabaseTrackSearchAction, SearchCriteria};
use tokio_util::sync::CancellationToken;

/// Monotonic source for request IDs sent to the Request Actor.
static SEARCH_TRACKS_REQUEST_ID: AtomicU64 = AtomicU64::new(0);

/// Allocate a request ID for a `SearchTracksDatabase` Actor RPC call.
pub fn next_search_tracks_request_id() -> u64 {
    SEARCH_TRACKS_REQUEST_ID.fetch_add(1, Ordering::Relaxed) + 1
}

#[allow(clippy::doc_link_with_quotes)]
/// Enum for Commands to send to the Services to send to the server.
// This is completely different from playback's PlayerCmd, as the tui may need to handle stuff differently and not need all variants
#[derive(Clone, Debug, PartialEq)]
pub enum TuiCmd {
    TogglePause,
    // Play,
    // Pause,
    RestartTrack,
    SeekForward,
    SeekBackward,
    VolumeUp,
    VolumeDown,
    SpeedUp,
    SpeedDown,
    SkipNext,
    SkipPrevious,
    ToggleGapless,
    CycleLoop,

    GetProgress,
    ReloadConfig,

    CheckVersion,
    Playlist(PlaylistCmd),
    Library(LibraryCmd),
    QuitServer,
}

/// Enum for Commands to send specificly for Playlist
#[derive(Clone, Debug, PartialEq)]
pub enum PlaylistCmd {
    PlaySpecific(PlaylistPlaySpecific),
    AddTrack(PlaylistAddTrack),
    RemoveTrack(PlaylistRemoveTrackIndexed),
    Clear,
    SwapTrack(PlaylistSwapTrack),
    Shuffle,
    Sort {
        criterion: SortCriterion,
        direction: SortDirection,
    },
    RemoveDeletedItems,

    /// Re-Request the playlist tracks and state
    #[allow(dead_code)] // replace with "expect" on 1.81 upgrade
    SelfReloadPlaylist,
}

/// A request for tracks managed by [`LibraryCmd::GetTracks`].
#[derive(Clone, Debug, PartialEq)]
pub enum TrackLoadRequest {
    /// Load one track.
    /// Multiple loads may be batched together.
    /// Order with other Server Requests is not guranteed.
    ///
    /// Whether it should notify is handled by the track cache.
    Track(TrackId),
    /// Refresh the set of tracks that are pinned.
    ///
    /// Order with other Server Requests is not guranteed.
    Pinned(HashSet<TrackId>),
    /// Load tracks for search without caching newly fetched data.
    ///
    /// Cancelling the token discards the in-flight response when possible.
    /// Order with other Server Requests is not guranteed.
    Uncached(HashSet<TrackId>, CancellationToken),
    /// Look up only the durations of the given tracks, without inserting into the track cache.
    ///
    /// The token is owned by the playlist and cancels obsolete work when its contents are replaced.
    /// Answered with [`PLMsg::DurationsLoaded`](crate::ui::msg::PLMsg::DurationsLoaded).
    /// Order with other Server Requests is not guaranteed.
    Durations(HashSet<TrackId>, CancellationToken),
}

/// Enum for Commands to send specificly for Library/Database interactions
#[derive(Clone, Debug, PartialEq)]
pub enum LibraryCmd {
    /// Get fully loaded tracks from the server and route them according to the
    /// supplied [`TrackLoadRequest`].
    GetTracks(TrackLoadRequest),
    /// Select random track IDs and route them to the playlist.
    GetRandomTracks(random_tracks_request::Selection),
    /// Scan a specific path in the database for track metadata.
    /// This will not wait until the full scan has been completed.
    ScanPath(ScanPathRequest),
    /// Search artist names, or return all names when absent.
    SearchArtists(Option<String>),
    /// Search album names, or return all names when absent.
    SearchAlbums(Option<String>),
    /// Search genre names, or return all names when absent.
    SearchGenres(Option<String>),
    /// Search playlist paths, or return all paths when absent.
    SearchPlaylists(Option<String>),
    /// Search directory paths, or return all paths when absent.
    SearchDirectories(Option<String>),
    /// Search tracks for one or more values and route the combined result.
    SearchTracks {
        /// Request id to identify stale results due to asynchronous responses from the server.
        /// This ID is not send to the server and only tracked in the TUI.
        request_id: u64,
        cancellation_token: CancellationToken,
        criteria: SearchCriteria,
        values: Vec<String>,
        action: DatabaseTrackSearchAction,
    },
    /// Search all track metadata using a case-insensitive text query.
    SearchAllTracks {
        request_id: u64,
        cancellation_token: CancellationToken,
        text: String,
    },
}
