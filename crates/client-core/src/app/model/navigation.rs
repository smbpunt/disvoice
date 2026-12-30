//! Navigation (F164 to F166): the displayed screen (home, "Your servers"
//! or a server), the top bar tabs, the house and the
//! return to the call view from the call bar; within a server, the
//! chat of a room or the call view (F181, F184).

use disvoice_protocol::ChannelId;

use super::super::command::Command;
use super::super::form::FormStage;
use super::super::states::ServerStates;
use super::{AppModel, Slot};
use crate::servers::{ServerId, VoiceStatus};

/// Displayed screen. The client opens on the home (F164).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Screen {
    /// "Home" tab, or the invitation to add a server if there
    /// are none.
    #[default]
    Home,
    /// Onglet « Vos serveurs ».
    Servers,
    /// A server, alone on screen, without the top bar (F165).
    Server(ServerId),
}

/// What the centre of a server shows when its displayed channel is the
/// voice one is in (F181, F184). On any other channel, it is its chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Pane {
    /// The channel chat: a clicked text room, or the chat of a voice
    /// room opened through its link or the call view button.
    #[default]
    Chat,
    /// The call view: the voice room clicked, joined, or found again through the
    /// call bar.
    Call,
}

impl Slot {
    /// Displays `channel` on this server, as chat or call view.
    pub(crate) fn show(&mut self, channel: ChannelId, pane: Pane) {
        self.channel = Some(channel);
        self.pane = pane;
    }
}

impl AppModel {
    /// Does the centre show the call view (F181)? Yes when the displayed
    /// server is on the voice room one is in (or joining),
    /// unless its chat was opened (F184). The hidden chat is then not
    /// marked as read.
    pub(crate) fn call_shown(&self, states: &dyn ServerStates) -> bool {
        let Some(slot) = self.selected().and_then(|id| self.slot(id)) else {
            return false;
        };
        let Some(channel) = slot.channel else {
            return false;
        };
        let joining = self.voice_links.get(&slot.id) == Some(&VoiceStatus::Joining(channel));
        slot.pane == Pane::Call && (states.active_voice() == Some((slot.id, channel)) || joining)
    }

    /// After each change, the call view follows the voice: moved by
    /// an admin (F110), it shows the new room without marking anything read;
    /// outside the server's voice (departure, refusal, exclusion, voice elsewhere),
    /// the server goes back to the chat, refreshed and marked read if displayed.
    pub(super) fn follow_voice(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let active = states.active_voice();
        let selected = self.selected();
        let mut back = false;
        for slot in &mut self.slots {
            let Some(channel) = slot.channel.filter(|_| slot.pane == Pane::Call) else {
                continue;
            };
            if self.voice_links.get(&slot.id) == Some(&VoiceStatus::Joining(channel)) {
                continue;
            }
            match active.filter(|(server, _)| *server == slot.id) {
                Some((_, now)) => slot.show(now, Pane::Call),
                None => {
                    slot.pane = Pane::Chat;
                    back |= selected == Some(slot.id);
                }
            }
        }
        if back {
            self.refresh_current(states)
        } else {
            Vec::new()
        }
    }

    /// Displayed server, if there is one.
    pub(crate) fn selected(&self) -> Option<ServerId> {
        match self.screen {
            Screen::Server(id) => Some(id),
            Screen::Home | Screen::Servers => None,
        }
    }

    /// Displayed server and its displayed channel.
    pub(crate) fn current(&self) -> Option<(ServerId, ChannelId)> {
        let slot = self.slot(self.selected()?)?;
        Some((slot.id, slot.channel?))
    }

    /// "Home" tab, or the house of a server (F164, F589).
    pub(super) fn open_home(&mut self) -> Vec<Command> {
        self.screen = Screen::Home;
        self.home.expanded = false;
        self.friends.expanded.clear();
        Vec::new()
    }

    /// Onglet « Vos serveurs » (F164).
    pub(super) fn open_servers(&mut self) -> Vec<Command> {
        self.screen = Screen::Servers;
        Vec::new()
    }

    /// Click on the call bar's room (F166): the voice's server
    /// is displayed, on the call view of its voice room.
    pub(super) fn open_call(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = states.active_voice() else {
            return Vec::new();
        };
        let Some(slot) = self.slot_mut(server) else {
            return Vec::new();
        };
        slot.show(channel, Pane::Call);
        self.select_server(server, states)
    }

    /// After an action or an event: if the displayed channel changed, its
    /// draft is kept and that of the new channel taken back.
    pub(super) fn shown_changed(&mut self, before: Option<(ServerId, ChannelId)>) {
        let after = self.current();
        if before == after {
            return;
        }
        self.reacting.forget();
        self.direct.notices.clear();
        let parked = self.composer.park(&mut self.revisions);
        if let Some(before) = before
            && !parked.is_empty()
            && self.slot(before.0).is_some()
        {
            self.drafts.insert(before, parked);
        }
        let restored = after.and_then(|after| self.drafts.remove(&after));
        self.composer
            .unpark(restored.as_deref().unwrap_or_default(), &mut self.revisions);
    }
}

impl AppModel {
    /// Server being added through the form.
    pub(super) fn form_server(&self) -> Option<ServerId> {
        match &self.form.as_ref()?.stage {
            FormStage::Connecting(server, _) => Some(*server),
            FormStage::Editing | FormStage::Submitted => None,
        }
    }
}
