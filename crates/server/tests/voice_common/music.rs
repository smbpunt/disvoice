//! Music of a channel, as a participant of these tests receives it.

use std::time::Instant;

use disvoice_client_core::MusicFrame;
use disvoice_protocol::{ServerMessage, TrackSource};

/// Frame of music, as it was received.
#[derive(Debug, Clone)]
pub struct MusicHeard {
    pub at: Instant,
    pub rtp_time: u64,
    pub payload: Vec<u8>,
}

impl MusicHeard {
    /// This frame, received now.
    pub fn now(frame: &MusicFrame) -> Self {
        Self {
            at: Instant::now(),
            rtp_time: frame.rtp_time,
            payload: frame.payload.to_vec(),
        }
    }
}

/// Does this message announce the track of the music?
pub fn is_music_track(message: &ServerMessage) -> bool {
    let source = TrackSource::Music;
    matches!(message, ServerMessage::VoiceTrack { source: one, .. } if *one == source)
}
