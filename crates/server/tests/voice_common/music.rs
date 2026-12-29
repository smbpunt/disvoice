//! Music of a channel, as a participant of these tests receives it: the client
//! does not hear it yet (T224), and its track is passed off as that of a
//! member who does not exist.

use std::time::Instant;

use disvoice_client_core::IncomingFrame;
use disvoice_protocol::{ServerMessage, TrackSource, UserId};

/// Number that it takes in the voice session.
const MUSIC: u64 = 1 << 40;

/// Frame of music, as it was received.
#[derive(Debug, Clone)]
pub struct MusicHeard {
    pub at: Instant,
    pub rtp_time: u64,
    pub payload: Vec<u8>,
}

impl MusicHeard {
    /// This frame, received now; `None`: it is the voice of someone.
    pub fn of(frame: &IncomingFrame) -> Option<Self> {
        (frame.user_id.get() == MUSIC).then(|| Self {
            at: Instant::now(),
            rtp_time: frame.rtp_time,
            payload: frame.payload.to_vec(),
        })
    }
}

/// Does this message announce the track of the music?
pub fn is_music_track(message: &ServerMessage) -> bool {
    let source = TrackSource::Music;
    matches!(message, ServerMessage::VoiceTrack { source: one, .. } if *one == source)
}

/// The same message, the track of the music being that of [`MUSIC`].
pub fn with_music(mut message: ServerMessage) -> ServerMessage {
    if is_music_track(&message)
        && let ServerMessage::VoiceTrack { source, .. } = &mut message
    {
        let user_id = UserId::new(MUSIC).unwrap();
        *source = TrackSource::Member { user_id };
    }
    message
}
