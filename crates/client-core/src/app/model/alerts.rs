//! Events → sounds and banner (F134 to F138), pure rule: for a
//! server message and what I know (myself, my voice channel), which sound
//! to play and which text to put in the red banner. What targets me
//! (target) gives a sound and a banner, wherever I am; what happens to
//! another participant of my voice channel (witness) gives the same sound, without
//! a banner; nothing for the rest. A specific sound replaces the arrival or
//! departure one. Texts: table of § 2 of `docs/v1.3/spec.md`, word for word.

mod link_preview;
mod message;
mod playback;
mod profile;
mod video;

use std::collections::HashMap;

pub(crate) use message::{Addressing, MessagePlace, message_cue};
pub(crate) use playback::{HeardPlayback, Told};

use disvoice_protocol::{
    ChannelId, ChannelInfo, RoleEvent, ServerMessage, ServerMute, Status, UserId, VoiceJoinReason,
    VoiceLeaveReason,
};

use crate::state::Role;

use super::super::time::TimeZoneChoice;
use crate::audio::{CueKind, CueSwitches, MuteState};
use crate::i18n::AlertText;
use crate::servers::{ServerId, StopReason};
use crate::state::ServerState;

/// What an event gives: a sound, a banner text, both or
/// nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Alert {
    pub(crate) cue: Option<CueKind>,
    /// Banner text, rendered in the interface language at display time.
    pub(crate) banner: Option<AlertText>,
}

impl Alert {
    /// Sound only: a witness sees nothing (F136).
    fn cue(kind: CueKind) -> Self {
        Self {
            cue: Some(kind),
            banner: None,
        }
    }

    /// Sound and banner: an admin action that targets me (F134, F135).
    fn target(kind: CueKind, banner: AlertText) -> Self {
        Self {
            cue: Some(kind),
            banner: Some(banner),
        }
    }
}

/// What the model keeps between two messages for the banners (F134).
#[derive(Debug, Clone, Default)]
pub(crate) struct AlertMemory {
    /// Last voice channel I was in, and its name.
    pub(crate) room: Option<(ServerId, ChannelId, String)>,
    /// Channel displayed after the last event or action, and its name, which
    /// leaves the state with the channel (F607).
    pub(crate) shown: Option<(ServerId, ChannelId, String)>,
    /// Server where my admin token is sent, no answer yet.
    pub(crate) redeeming: Option<ServerId>,
    /// Moved to a channel whose name I do not yet know (member
    /// invited to a reserved channel, F110): the banner waits for the refreshed
    /// view that shows it.
    pub(crate) pending_move: Option<(ServerId, ChannelId)>,
    /// My known role on each server, before the current message: the
    /// server also announces what does not change it.
    pub(crate) roles: HashMap<ServerId, Role>,
    /// The videos of my voice channel, as told since I came (F554).
    pub(crate) playback: HeardPlayback,
}

impl AlertMemory {
    /// Forgets the pending "moved" banner on this server: I am no longer
    /// in voice there, or no longer connected.
    pub(crate) fn drop_move(&mut self, server: ServerId) {
        if self.pending_move.is_some_and(|(at, _)| at == server) {
            self.pending_move = None;
        }
    }

    /// Forgets everything about a server removed from the list.
    pub(crate) fn forget(&mut self, server: ServerId) {
        self.drop_move(server);
        self.roles.remove(&server);
        self.playback.forget(server);
        if self.room.as_ref().is_some_and(|(at, ..)| *at == server) {
            self.room = None;
        }
        if self.redeeming == Some(server) {
            self.redeeming = None;
        }
    }
}

/// What I know at the time of a message, the server state already
/// updated by the message.
pub(crate) struct Known<'a> {
    pub(crate) state: &'a ServerState,
    /// My voice channel on this server, if there is one.
    pub(crate) my_channel: Option<ChannelId>,
    /// Last voice channel I was in on this server and its name: a channel
    /// made reserved has already disappeared from the state when I leave it.
    pub(crate) last_room: Option<(ChannelId, &'a str)>,
    /// I am waiting for the answer to my own admin token on this server.
    pub(crate) redeeming: bool,
    /// My role before this message, if known.
    pub(crate) previous_role: Option<Role>,
    /// What my voice channel played of the videos before this message (F554).
    pub(crate) played: Told,
}

impl Known<'_> {
    fn me(&self) -> UserId {
        self.state.user_id()
    }

    fn server(&self) -> String {
        self.state.name().to_string()
    }

    /// Someone other than me, in my voice channel of this server?
    fn witnessed(&self, user: UserId, channel: Option<ChannelId>) -> bool {
        user != self.me() && channel.is_some() && channel == self.my_channel
    }

    /// Name of a channel: that of the state, otherwise the kept one.
    fn channel_name(&self, channel: ChannelId) -> Option<String> {
        match (channel_info(self.state, channel), self.last_room) {
            (Some(info), _) => Some(info.name.to_string()),
            (None, Some((room, name))) if room == channel => Some(name.to_owned()),
            (None, _) => None,
        }
    }
}

/// Channel of the server, as I see it.
pub(crate) fn channel_info(state: &ServerState, channel: ChannelId) -> Option<&ChannelInfo> {
    state.channels().iter().find(|info| info.id == channel)
}

/// Is a sound played? The only rule of the interface sounds: "Interface
/// sounds" ticked, its category and its own switch on (F358), "Do not
/// disturb" not chosen (F291, every sound), and headset open, except for
/// "Headset muted" itself (F138). "Listen" does not go through here (F359).
pub(crate) fn cue_allowed(
    kind: CueKind,
    switches: &CueSwitches,
    mute: MuteState,
    chosen: Status,
) -> bool {
    switches.allows(kind) && chosen != Status::DoNotDisturb && kind.heard_with(mute)
}

/// Sound and banner of a server message (F134 to F136).
pub(crate) fn alert(message: &ServerMessage, known: &Known) -> Alert {
    match message {
        ServerMessage::VoiceJoined {
            user_id,
            channel_id,
            reason,
            ..
        } => joined(*user_id, *channel_id, *reason, known),
        ServerMessage::VoiceLeft {
            user_id,
            channel_id,
            reason,
        } => left(*user_id, *channel_id, *reason, known),
        ServerMessage::VoiceMoved { channel_id } => moved(*channel_id, known),
        ServerMessage::ServerMuteChanged { user_id, state } => mute(*user_id, *state, known),
        ServerMessage::ShareStarted { share } => video::share_started(share, known),
        ServerMessage::ShareStopped {
            user_id,
            channel_id,
            reason,
        } => video::share_stopped(*user_id, *channel_id, *reason, known),
        ServerMessage::Roles(RoleEvent::RolesChanged { roles }) => {
            role_changed(Role::mine(roles), known)
        }
        ServerMessage::Video(event) => video::alert(event, known),
        ServerMessage::Playback(event) => playback::alert(event, known),
        ServerMessage::Profile(event) => profile::alert(event, known),
        ServerMessage::LinkPreview(event) => link_preview::alert(event),
        ServerMessage::Hello { .. }
        | ServerMessage::Welcome { .. }
        | ServerMessage::Ack { .. }
        | ServerMessage::Error { .. }
        | ServerMessage::Disconnected { .. }
        | ServerMessage::UserConnected { .. }
        | ServerMessage::UserDisconnected { .. }
        | ServerMessage::Roles(RoleEvent::MemberRolesChanged { .. })
        | ServerMessage::ServerRenamed { .. }
        | ServerMessage::ServerAccessChanged { .. }
        | ServerMessage::Settings(_)
        | ServerMessage::ViewRefreshed { .. }
        | ServerMessage::LayoutChanged { .. }
        | ServerMessage::MessageCreated { .. }
        | ServerMessage::MessageEdited { .. }
        | ServerMessage::MessageDeleted { .. }
        | ServerMessage::History(_)
        | ServerMessage::ReactionChanged { .. }
        | ServerMessage::ReactionCleared { .. }
        | ServerMessage::Reactors { .. }
        | ServerMessage::MessagePinned { .. }
        | ServerMessage::MessageUnpinned { .. }
        | ServerMessage::Pins { .. }
        | ServerMessage::SearchResults { .. }
        | ServerMessage::SelfVoiceChanged { .. }
        | ServerMessage::SpeechRightChanged { .. }
        | ServerMessage::SpeakingChanged { .. }
        | ServerMessage::SdpOffer { .. }
        | ServerMessage::SdpAnswer { .. }
        | ServerMessage::IceCandidate { .. }
        | ServerMessage::VoiceTrack { .. }
        | ServerMessage::Config(_)
        // Protocol 6 (files, GIFs, storage): not followed yet.
        | ServerMessage::UploadReady { .. }
        | ServerMessage::Gifs { .. }
        | ServerMessage::FileLimitsChanged { .. }
        | ServerMessage::GifLibraryChanged { .. }
        | ServerMessage::Storage { .. }
        | ServerMessage::CleanupPlan { .. }
        | ServerMessage::CleanupApplied { .. }
        | ServerMessage::HistoryReset { .. }
        | ServerMessage::StorageAlert { .. }
        // Protocol 9 (direct messages): not followed yet.
        | ServerMessage::Direct(_)
        // Protocol 11: no sound announces a priority speaker (F439).
        | ServerMessage::Priority(_)
        // Protocol 13: the new colors are enough.
        | ServerMessage::Theme(_)
        // Protocol 16: `user_disconnected` already says it.
        | ServerMessage::Members(_) => Alert::default(),
    }
}

/// End of session announced by the server: kicked or banned (F134). The
/// "offline" page does not change, the banner is added to it.
pub(crate) fn stop_alert(server: &str, reason: &StopReason, zone: TimeZoneChoice) -> Alert {
    match reason {
        StopReason::Kicked => Alert::target(CueKind::Kicked, AlertText::Kicked(server.to_owned())),
        StopReason::Banned(expiry) => Alert::target(
            CueKind::Banned,
            AlertText::Banned(server.to_owned(), *expiry, zone),
        ),
        StopReason::Removed
        | StopReason::SessionReplaced
        | StopReason::Refused(_)
        | StopReason::CertificateChanged { .. }
        | StopReason::UnsupportedVersion { .. }
        | StopReason::UnknownCause
        | StopReason::Unusable(_) => Alert::default(),
    }
}

/// "Moved" banner (F134).
pub(crate) fn moved_banner(server: &str, channel: &str) -> AlertText {
    AlertText::Moved {
        server: server.to_owned(),
        channel: channel.to_owned(),
    }
}

/// Moved by an admin (F110): the sound right away; the banner as soon
/// as the channel name is known (a reserved channel where I am invited
/// only arrives with the refreshed view that follows).
fn moved(channel: ChannelId, known: &Known) -> Alert {
    Alert {
        cue: Some(CueKind::MovedIn),
        banner: known
            .channel_name(channel)
            .map(|name| moved_banner(&known.server(), &name)),
    }
}

/// Arrival in a channel: only in mine, for someone other than me
/// (my arrival rings at my request, my move through `voice_moved`).
fn joined(user: UserId, channel: ChannelId, reason: VoiceJoinReason, known: &Known) -> Alert {
    if !known.witnessed(user, Some(channel)) {
        return Alert::default();
    }
    Alert::cue(match reason {
        VoiceJoinReason::Joined | VoiceJoinReason::Unknown => CueKind::Joined,
        VoiceJoinReason::Moved => CueKind::MovedIn,
    })
}

/// Departure from a channel: mine, or that of another in my channel.
fn left(user: UserId, channel: ChannelId, reason: VoiceLeaveReason, known: &Known) -> Alert {
    if user == known.me() {
        return own_departure(channel, reason, known);
    }
    if !known.witnessed(user, Some(channel)) {
        return Alert::default();
    }
    Alert::cue(match reason {
        VoiceLeaveReason::Left
        | VoiceLeaveReason::Disconnected
        | VoiceLeaveReason::Restricted
        | VoiceLeaveReason::Deleted
        | VoiceLeaveReason::Unknown => CueKind::Left,
        VoiceLeaveReason::Moved => CueKind::MovedOut,
        VoiceLeaveReason::Removed => CueKind::Removed,
        VoiceLeaveReason::Kicked => CueKind::Kicked,
        VoiceLeaveReason::Banned => CueKind::Banned,
    })
}

/// My departure announced by the server. Removed by an admin, or channel made
/// reserved: sound and banner. A still-known reserved channel is the one
/// I leave because the admin role was removed: "removed the admin
/// role" is enough. My voluntary departure has already rung; kick and
/// ban ring at the end of the session, move at
/// `voice_moved`.
fn own_departure(channel: ChannelId, reason: VoiceLeaveReason, known: &Known) -> Alert {
    let server = known.server();
    match reason {
        VoiceLeaveReason::Removed => Alert::target(CueKind::Removed, AlertText::Removed(server)),
        // Said, whatever the reason: I did not ask for it.
        VoiceLeaveReason::Unknown => Alert::target(CueKind::Removed, AlertText::LeftVoice(server)),
        VoiceLeaveReason::Restricted => {
            if channel_info(known.state, channel).is_some() {
                return Alert::default();
            }
            Alert {
                cue: Some(CueKind::Removed),
                banner: known
                    .channel_name(channel)
                    .map(|channel| AlertText::Restricted { server, channel }),
            }
        }
        VoiceLeaveReason::Left
        | VoiceLeaveReason::Moved
        | VoiceLeaveReason::Kicked
        | VoiceLeaveReason::Banned
        | VoiceLeaveReason::Disconnected
        | VoiceLeaveReason::Deleted => Alert::default(),
    }
}

/// Microphone cut or restored by an admin (F109): me, wherever I am, or a
/// participant of my channel.
fn mute(user: UserId, state: ServerMute, known: &Known) -> Alert {
    let kind = match state {
        ServerMute::Muted => CueKind::AdminMuted,
        ServerMute::Unmuted => CueKind::AdminUnmuted,
    };
    if user != known.me() {
        let channel = known.state.voice_channel_of(user);
        let witnessed = known.witnessed(user, channel);
        return Alert {
            cue: witnessed.then_some(kind),
            banner: None,
        };
    }
    let server = known.server();
    Alert::target(
        kind,
        match state {
            ServerMute::Muted => AlertText::Muted(server),
            ServerMute::Unmuted => AlertText::Unmuted(server),
        },
    )
}

/// My role changes (F134): nothing when it does not really change, nothing when
/// I become admin through my own token.
fn role_changed(role: Role, known: &Known) -> Alert {
    if known.previous_role == Some(role) {
        return Alert::default();
    }
    let server = known.server();
    match role {
        Role::Admin if known.redeeming => Alert::default(),
        Role::Admin => Alert::target(CueKind::Promoted, AlertText::Promoted(server)),
        Role::Member => Alert::target(CueKind::Demoted, AlertText::Demoted(server)),
    }
}
