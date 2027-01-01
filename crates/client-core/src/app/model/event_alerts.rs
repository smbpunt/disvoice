//! Sounds and banner of the server events (F134 to F138): the rule is in
//! [`super::alerts`], here what it reads of the model and what it changes in
//! it.

use disvoice_protocol::{ChannelId, ServerMessage};

use super::super::command::Command;
use super::super::states::ServerStates;
use super::AppModel;
use super::alerts::{Alert, Known, Told, alert, channel_info, moved_banner, stop_alert};
use crate::i18n::{AlertText, Notice};
use crate::servers::{ServerId, StopReason};
use crate::state::ServerState;
use crate::state::rights::ServerRight;

impl AppModel {
    /// Sound and banner of a message, from what I know.
    pub(super) fn message_alert(
        &mut self,
        server: ServerId,
        message: &ServerMessage,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let active = states.active_voice();
        let playback = &mut self.alerts.playback;
        playback.follow(active);
        let played = if let ServerMessage::Playback(event) = message {
            playback.hear(server, event)
        } else {
            Told::Unknown
        };
        let memory = &self.alerts;
        let known = Known {
            state,
            my_channel: active
                .filter(|(active, _)| *active == server)
                .map(|(_, channel)| channel),
            last_room: memory
                .room
                .as_ref()
                .filter(|(at, ..)| *at == server)
                .map(|(_, channel, name)| (*channel, name.as_str())),
            redeeming: memory.redeeming == Some(server),
            previous_role: memory.roles.get(&server).copied(),
            played,
        };
        let mut found = alert(message, &known);
        self.alerts.roles.insert(server, state.role());
        self.follow_alert(server, message, state, &mut found);
        self.raise(found)
    }

    /// What the model keeps of a message for what follows: the token has had
    /// its answer; the name of a channel where I was moved, still unknown,
    /// arrives with the refreshed view.
    fn follow_alert(
        &mut self,
        server: ServerId,
        message: &ServerMessage,
        state: &ServerState,
        found: &mut Alert,
    ) {
        // A change of another role comes in between, and answers nothing.
        if state.tells_my_roles(message) && state.may(ServerRight::Administer) {
            self.alerts.redeeming = None;
        }
        if let ServerMessage::VoiceMoved { channel_id } = message {
            self.alerts.pending_move = found.banner.is_none().then_some((server, *channel_id));
        }
        if matches!(
            message,
            ServerMessage::ViewRefreshed { .. } | ServerMessage::LayoutChanged { .. }
        ) && let Some(banner) = self.pending_move_banner(server, state)
        {
            found.banner = Some(banner);
        }
    }

    /// Pending "moved" banner, if the channel is now known.
    fn pending_move_banner(&mut self, server: ServerId, state: &ServerState) -> Option<AlertText> {
        let (at, channel) = self.alerts.pending_move?;
        let banner = channel_info(state, channel)
            .filter(|_| at == server)
            .map(|info| moved_banner(&state.name().to_string(), &info.name.to_string()))?;
        self.alerts.pending_move = None;
        Some(banner)
    }

    /// End of session announced: kicked or banned (F134, F135).
    pub(super) fn stopped_alert(
        &mut self,
        server: ServerId,
        reason: &StopReason,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let name = match (states.state(server), self.slot(server)) {
            (Some(state), _) => state.name().to_string(),
            (None, Some(slot)) => slot.saved.address.to_string(),
            (None, None) => return Vec::new(),
        };
        let found = stop_alert(&name, reason, self.zone);
        self.raise(found)
    }

    /// Says the text in the banner, in place of the one it makes false, and
    /// returns the sound, if it is to be played.
    fn raise(&mut self, found: Alert) -> Vec<Command> {
        if let Some(banner) = found.banner {
            if let Some(undone) = undone_by(&banner) {
                self.notices.withdraw(&Notice::new(|_| &undone));
            }
            self.say(|_| &banner);
        }
        found
            .cue
            .and_then(|kind| self.cue_command(kind))
            .into_iter()
            .collect()
    }

    /// Keeps the name of my voice channel and of the displayed one: a channel
    /// that closes to me disappears from the state before I leave it (F134,
    /// F607). A pending "moved" banner on a server where I am no longer in voice
    /// is forgotten.
    pub(super) fn remember_room(&mut self, states: &dyn ServerStates) {
        let active = states.active_voice();
        self.alerts.playback.follow(active);
        self.alerts.shown = self.current().and_then(|place| named(place, states));
        if let Some((at, _)) = self.alerts.pending_move
            && active.map(|(server, _)| server) != Some(at)
        {
            self.alerts.pending_move = None;
        }
        if let Some(room) = active.and_then(|place| named(place, states)) {
            self.alerts.room = Some(room);
        }
    }

    /// The channel `closed` of `server` is no longer mine to see: said, if it
    /// was the one on screen (F607). A conversation left is not a channel.
    pub(super) fn say_closed(
        &mut self,
        (server, closed): (ServerId, ChannelId),
        state: &ServerState,
    ) {
        if self.selected() != Some(server) {
            return;
        }
        let shown = self.alerts.shown.take();
        if let Some((_, _, channel)) =
            shown.filter(|(at, channel, _)| (*at, *channel) == (server, closed))
        {
            let server = state.name().to_string();
            self.say(|_| AlertText::ChannelClosed {
                server: server.clone(),
                channel: channel.clone(),
            });
        }
    }
}

/// A channel with its name, if it is one I see.
fn named(
    (server, channel): (ServerId, ChannelId),
    states: &dyn ServerStates,
) -> Option<(ServerId, ChannelId, String)> {
    let info = channel_info(states.state(server)?, channel)?;
    Some((server, channel, info.name.to_string()))
}

/// The text that `banner` makes false, or says better: it must not come back
/// after it (F559).
fn undone_by(banner: &AlertText) -> Option<AlertText> {
    match banner {
        AlertText::Unmuted(server) => Some(AlertText::Muted(server.clone())),
        AlertText::Promoted(server) => Some(AlertText::Demoted(server.clone())),
        // The voice departure says the channel closed too (F607).
        AlertText::Restricted { server, channel } => Some(AlertText::ChannelClosed {
            server: server.clone(),
            channel: channel.clone(),
        }),
        _ => None,
    }
}
