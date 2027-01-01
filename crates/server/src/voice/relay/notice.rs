//! What the relay asks to send on the WebSocket, and to whom.

use disvoice_protocol::{ChannelId, ServerMessage, UserId};

use super::Relay;
use crate::hub::Person;
use crate::music::sound::Supply;
use crate::rights::SessionKey;
use crate::voice::music::SoundReport;
use crate::voice::screen::VoiceEvent;

/// Signaling message to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Notice {
    /// To the connected users who see this channel (F12, F74).
    Channel(ChannelId, ServerMessage),
    /// Departure from voice of this user: to the connected users who see this
    /// channel, and to them once even if they no longer see it (F136).
    Departure(ChannelId, UserId, ServerMessage),
    /// To these sessions, seated in this voice channel: who speaks there, with
    /// priority or not (F171, F440).
    Present {
        channel: ChannelId,
        sessions: Vec<SessionKey>,
        message: ServerMessage,
    },
    /// Who watches a share (F460): to its sharer and to the admins who see the
    /// channel, or to `reader` alone if they are among them.
    Watchers {
        channel: ChannelId,
        sharer: UserId,
        reader: Option<UserId>,
        message: ServerMessage,
    },
    /// To a single user.
    To(UserId, ServerMessage),
    /// About this user and where they sit: to those who see them (F602).
    Seen(Person, ServerMessage),
    /// This user was just moved into a reserved channel, where they
    /// are invited (F110): before the messages of this channel.
    GuestEntered(UserId, ChannelId),
    /// This user left the reserved channel where they were invited (F110).
    GuestLeft(UserId, ChannelId),
    /// This user is now seated in this channel (before their `voice_joined`) or
    /// no longer in voice (`None`, after their `voice_left`): an invisible user,
    /// or a stranger for a visitor, is seen by the others only there (F286,
    /// F602).
    InVoice(UserId, Option<ChannelId>),
    /// Seat taken or left, for the playback task: it comes after the messages
    /// that tell the registry what this user sees from there (F110), for its
    /// own to be filtered accordingly.
    Seat(VoiceEvent),
    /// What happens to the music of a channel, for the playback task.
    Sound(SoundReport),
    /// What the music program can give from now on, for the playback task.
    Supply(Supply),
}

impl Relay {
    /// Tells `message` to all those seated in `channel`.
    pub(super) fn tell_channel(&mut self, channel: ChannelId, message: ServerMessage) {
        let sessions = self.presence.sessions(channel);
        self.notices.push(Notice::Present {
            channel,
            sessions,
            message,
        });
    }

    /// Tells `message` to `user` alone, seated in `channel`.
    pub(super) fn tell_seated(&mut self, user: UserId, channel: ChannelId, message: ServerMessage) {
        self.notices.push(Notice::Present {
            channel,
            sessions: self.presence.session_of(user).into_iter().collect(),
            message,
        });
    }
}
