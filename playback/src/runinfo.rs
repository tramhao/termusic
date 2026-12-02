use std::sync::Arc;

use anyhow::Result;
use termusiclib::{
    player::{RunningStatus, UpdateEvents},
    track::{MediaTypesSimple, Track, TrackId},
};

use crate::StreamTX;

#[derive(Debug, Clone, PartialEq)]
pub enum TrackType {
    Loading(TrackId),
    Present(Arc<Track>),
}

impl TrackType {
    /// Get the [`MediaTypesSimple`] type, regardless if loading or present.
    #[must_use]
    pub fn media_type(&self) -> MediaTypesSimple {
        match self {
            TrackType::Loading(track_id) => track_id.media_type(),
            TrackType::Present(track) => track.media_type(),
        }
    }

    /// Get the current value as a [`TrackId`], regardless if loading or present.
    ///
    /// # Errors
    ///
    /// If the `Track` and `TrackId` impl mismatch.
    pub fn as_track_id(&self) -> Result<TrackId> {
        match self {
            TrackType::Loading(track_id) => Ok(track_id.clone()),
            TrackType::Present(track) => TrackId::from_track(track),
        }
    }

    /// Try to get the present, loaded [`Track`].
    #[must_use]
    pub fn as_track(&self) -> Option<&Track> {
        if let Self::Present(val) = self {
            Some(val)
        } else {
            None
        }
    }
}

/// Contains all the status for the current playback, which is not backend dependent.
#[derive(Debug)]
pub struct RunInfo {
    /// The current running status that we are targeting, not fully representing what the backend is actually doing.
    status: RunningStatus,

    /// The currently playing [`Track`], if there is one.
    ///
    /// This should only be UNSET if `status == RunningStatus::Stopped`.
    ///
    /// This may or may not be present in any playlist.
    current_track: Option<TrackType>,
    /// The track that has been enqueued.
    ///
    /// This is used to know whether something had been enqueued and if something changed in-between.
    enqueued: Option<TrackId>,
}

impl Default for RunInfo {
    fn default() -> Self {
        Self {
            status: RunningStatus::Stopped,
            current_track: None,
            enqueued: None,
        }
    }
}

impl RunInfo {
    /// Set the [`RunningStatus`] of the playlist, also sends a stream event.
    fn set_status(&mut self, status: RunningStatus, tx: &StreamTX) {
        self.status = status;
        Self::send_stream_ev(
            UpdateEvents::PlayStateChanged {
                playing: status.as_u32(),
            },
            tx,
        );
    }

    /// Start playing, if not already.
    pub fn play(&mut self, tx: &StreamTX) {
        self.set_status(RunningStatus::Running, tx);
    }

    /// Pause playback.
    pub fn pause(&mut self, tx: &StreamTX) {
        self.set_status(RunningStatus::Paused, tx);
    }

    /// Stop the current playback by setting [`RunningStatus::Stopped`], preventing going to the next track
    /// and finally, stop the currently playing track.
    pub fn stop(&mut self, tx: &StreamTX) {
        self.set_status(RunningStatus::Stopped, tx);
        self.clear_current_track();
    }

    /// Get the current running status.
    #[must_use]
    pub fn status(&self) -> RunningStatus {
        self.status
    }

    /// Get whether the current running status is playing or not.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.status == RunningStatus::Running
    }

    /// Get whether the current running status is paused or not.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.status == RunningStatus::Paused
    }

    /// Get wether the current running status is stopped or not.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.status == RunningStatus::Stopped
    }

    /// Set a new currently playing track.
    pub fn set_current_track(&mut self, track: TrackType) {
        self.current_track = Some(track);
    }

    /// Get the current track, if there is one.
    #[must_use]
    pub fn current_track(&self) -> Option<&TrackType> {
        self.current_track.as_ref()
    }

    /// Clear the currently playing track.
    fn clear_current_track(&mut self) {
        let _ = self.current_track.take();
    }

    /// Set the track that has been enqueued for seamless playback
    pub fn set_enqueued(&mut self, track: TrackId) {
        self.enqueued = Some(track);
    }

    /// Get the current enqueued Track value and reset it.
    pub fn take_enqueued(&mut self) -> Option<TrackId> {
        self.enqueued.take()
    }

    /// Send stream events with consistent error handling.
    fn send_stream_ev(ev: UpdateEvents, tx: &StreamTX) {
        // there is only one error case: no receivers
        if tx.send(ev).is_err() {
            debug!("Stream Event not send: No Receivers");
        }
    }
}
