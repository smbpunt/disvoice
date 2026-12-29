//! Voice session of a connection: open, established, or waiting to be
//! reopened after a loss (closure by the server, ICE dropped).

use disvoice_protocol::{ChannelId, SelfVoice};
use tokio::sync::watch;
use tokio::time::Instant;

use crate::servers::events::VoiceStatus;
use crate::voice::{VoiceFrame, VoiceSession};

/// Consecutive failures of the voice session, connection alive, from
/// which audio is judged unreachable.
const UNREACHABLE_AFTER: u32 = 3;

/// After `failures` consecutive failures, is audio judged unreachable?
pub(super) fn is_unreachable(failures: u32) -> bool {
    failures >= UNREACHABLE_AFTER
}

/// State announced after the `failures`-th consecutive failure of the session.
pub(super) fn lost_status(channel: ChannelId, failures: u32) -> VoiceStatus {
    if is_unreachable(failures) {
        VoiceStatus::Unreachable(channel)
    } else {
        VoiceStatus::Interrupted(channel)
    }
}

/// Where voice stands on this server.
pub(super) enum VoiceLeg {
    /// Out of voice.
    Idle,
    /// Session WebRTC ouverte vers `channel`.
    Live(LiveSession),
    /// Session lost: `channel` will be rejoined at `until`.
    Waiting { channel: ChannelId, until: Instant },
}

/// Session WebRTC en cours.
pub(super) struct LiveSession {
    pub(super) channel: ChannelId,
    pub(super) session: VoiceSession,
    state: watch::Receiver<bool>,
    /// ICE and DTLS established: audio flows.
    pub(super) connected: bool,
}

/// What happens to voice.
pub(super) enum LegEvent {
    /// Frame from another participant, or of the music.
    Frame(VoiceFrame),
    /// The session has just been established.
    Connected(ChannelId),
    /// The session has closed.
    Ended,
    /// The wait is over: join this channel.
    RejoinDue(ChannelId),
}

/// User's place in voice, as seen by the server: distinguishes a
/// `voice_left` caused by our own request (`join_voice` first makes us
/// leave the old place, even in the same channel) from a removal
/// decided by the server. The request's `ack` may arrive before this
/// `voice_left`: it is not enough to tell them apart. Also keeps the
/// last microphone/headset state the server announced for us (F140).
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Seat {
    /// Channel where we are seated and our microphone/headset state known to the server.
    place: Option<(ChannelId, SelfVoice)>,
    expected_departures: u32,
}

impl Seat {
    /// Place from `welcome`.
    pub(super) fn new(place: Option<(ChannelId, SelfVoice)>) -> Self {
        Self {
            place,
            expected_departures: 0,
        }
    }

    /// We send `join_voice` or `leave_voice`: if we are seated, the
    /// server will announce our departure.
    pub(super) fn will_move(&mut self) {
        if self.place.is_some() {
            self.expected_departures += 1;
        }
    }

    /// Our microphone/headset state as the server last announced it;
    /// `None` if we are not seated.
    pub(super) fn known_self_voice(&self) -> Option<SelfVoice> {
        self.place.map(|(_, state)| state)
    }

    /// `voice_joined` nous concernant.
    pub(super) fn joined(&mut self, channel: ChannelId, state: SelfVoice) {
        self.place = Some((channel, state));
    }

    /// `self_voice_changed` concerning us: ignored if we are no longer
    /// seated (announcement of a place already left).
    pub(super) fn self_voice_changed(&mut self, state: SelfVoice) {
        if let Some((_, known)) = self.place.as_mut() {
            *known = state;
        }
    }

    /// `voice_left` concerning us; `true` if it is the server that
    /// removed us.
    pub(super) fn left(&mut self) -> bool {
        self.place = None;
        if self.expected_departures > 0 {
            self.expected_departures -= 1;
            false
        } else {
            true
        }
    }
}

impl LiveSession {
    pub(super) fn new(channel: ChannelId, session: VoiceSession) -> Self {
        let state = session.connection_state();
        Self {
            channel,
            session,
            state,
            connected: false,
        }
    }
}

impl VoiceLeg {
    /// Next voice event; never ends outside voice.
    pub(super) async fn next_event(&mut self) -> LegEvent {
        match self {
            Self::Idle => std::future::pending().await,
            Self::Waiting { channel, until } => {
                tokio::time::sleep_until(*until).await;
                LegEvent::RejoinDue(*channel)
            }
            Self::Live(live) => {
                let channel = live.channel;
                tokio::select! {
                    frame = live.session.next_frame() => match frame {
                        Some(frame) => LegEvent::Frame(frame),
                        None => LegEvent::Ended,
                    },
                    up = live.state.wait_for(|connected| *connected), if !live.connected => {
                        match up {
                            Ok(_) => LegEvent::Connected(channel),
                            Err(_) => LegEvent::Ended,
                        }
                    }
                }
            }
        }
    }

    /// Established session, to whom to give the frames to send.
    pub(super) fn connected_session(&self) -> Option<&VoiceSession> {
        match self {
            Self::Live(live) if live.connected => Some(&live.session),
            Self::Live(_) | Self::Idle | Self::Waiting { .. } => None,
        }
    }

    /// Open session, established or not (for signalling).
    pub(super) fn session(&self) -> Option<&VoiceSession> {
        match self {
            Self::Live(live) => Some(&live.session),
            Self::Idle | Self::Waiting { .. } => None,
        }
    }

    /// Channel targeted by the open or waiting session.
    pub(super) fn channel(&self) -> Option<ChannelId> {
        match self {
            Self::Idle => None,
            Self::Live(live) => Some(live.channel),
            Self::Waiting { channel, .. } => Some(*channel),
        }
    }

    /// Notes that the session is established.
    pub(super) fn mark_connected(&mut self) {
        if let Self::Live(live) = self {
            live.connected = true;
        }
    }

    /// Closes the possible session and replaces the state with `next`.
    pub(super) async fn replace(&mut self, next: VoiceLeg) {
        if let Self::Live(live) = std::mem::replace(self, next) {
            live.session.close().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(id: u64) -> ChannelId {
        ChannelId::new(id).unwrap()
    }

    #[test]
    fn own_moves_are_not_removals() {
        let mut seat = Seat::new(None);
        seat.will_move();
        seat.joined(channel(1), SelfVoice::Open);
        // Joining the same channel: the server first announces the departure.
        seat.will_move();
        assert!(!seat.left());
        seat.joined(channel(1), SelfVoice::Open);
        // Then the channel is deleted: removal decided by the server.
        assert!(seat.left());
    }

    #[test]
    fn repeated_failures_make_audio_unreachable() {
        let salon = channel(1);
        assert_eq!(lost_status(salon, 1), VoiceStatus::Interrupted(salon));
        assert_eq!(lost_status(salon, 2), VoiceStatus::Interrupted(salon));
        assert_eq!(lost_status(salon, 3), VoiceStatus::Unreachable(salon));
        assert_eq!(lost_status(salon, 10), VoiceStatus::Unreachable(salon));
        assert!(!is_unreachable(0) && is_unreachable(UNREACHABLE_AFTER));
    }

    #[test]
    fn seat_from_welcome_counts_the_next_move() {
        let mut seat = Seat::new(Some((channel(2), SelfVoice::Muted)));
        seat.will_move();
        assert!(!seat.left());
        assert_eq!(seat, Seat::new(None));
    }
}
