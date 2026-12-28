//! Jump to a message, return to the latest messages and newer pages
//! (F214, F32): what the thread of the displayed chat asks of the server. The
//! message window is that of the server state; the thread
//! ([`Thread`](super::super::thread::Thread)) says where one stands.

use disvoice_protocol::{ChannelId, ErrorCode, HistoryAnchor, MessageId};

use super::super::command::{Command, Purpose};
use super::super::states::ServerStates;
use super::{AppModel, Pane};
use crate::i18n::{ChatText, ConnectionText, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::WindowPlace;

impl AppModel {
    /// Jumps to a message of a channel of the displayed server (F214): already
    /// loaded, the thread scrolls to it; otherwise the page around it is
    /// requested, and the thread stays where it is until it arrives.
    pub(super) fn jump_to_message(
        &mut self,
        channel: ChannelId,
        message: MessageId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(server) = self.selected() else {
            return Vec::new();
        };
        let Some(state) = states
            .state(server)
            .filter(|state| state.has_place(channel))
        else {
            return Vec::new();
        };
        // A pending jump is replaced by another request: its page,
        // late, must not replace the window under the new jump.
        let loaded = state.is_loaded(channel, message) && self.thread.awaiting().is_none();
        let Some(slot) = self.slot_mut(server) else {
            return Vec::new();
        };
        if !loaded && !slot.is_online() {
            return Vec::new();
        }
        if slot.channel != Some(channel) || slot.pane != Pane::Chat {
            slot.show(channel, Pane::Chat);
        }
        if !loaded {
            // The page around the message stands in for the first page; an
            // older or newer page in flight will be ignored.
            slot.fetched.insert(channel);
            slot.loading.remove(&channel);
            // The window will be replaced: the pin lines (F219)
            // do not go with it.
            self.side.pins.thread_changed();
        }
        let mut commands = self.settle_thread(states);
        if loaded {
            self.thread.show(message);
        } else {
            self.thread.await_target(message);
            let anchor = HistoryAnchor::Around {
                message_id: message,
            };
            commands.push(fetch(server, channel, anchor));
        }
        commands
    }

    /// "Back to the latest messages" (F214).
    pub(super) fn back_to_latest(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        match self.current() {
            Some((server, channel)) => self.return_to_latest(server, channel, states),
            None => Vec::new(),
        }
    }

    /// The thread goes back to the bottom, without highlight: button or sent
    /// message (F214). A detached window, or one waiting for the page of a
    /// jump, requests the latest messages again; otherwise what is displayed
    /// is read.
    pub(super) fn return_to_latest(
        &mut self,
        server: ServerId,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let awaiting = self.thread.awaiting().is_some();
        self.thread.back_to_latest();
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        if awaiting || state.window_place(channel) == WindowPlace::Detached {
            return self.refetch_latest(server, channel).into_iter().collect();
        }
        self.mark_current_read(server, channel, states)
    }

    /// Next page of a detached window (F32, F214).
    pub(super) fn load_newer(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = self.current() else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let jumping = self.thread.awaiting().is_some();
        let Some(slot) = self.slot_mut(server) else {
            return Vec::new();
        };
        let busy = jumping || slot.loading.contains(&channel) || !slot.is_online();
        let newest = state.newest_loaded(channel);
        match newest {
            Some(message_id) if !busy && state.window_place(channel) == WindowPlace::Detached => {
                slot.loading.insert(channel);
                self.thread.newer_requested(message_id);
                vec![fetch(server, channel, HistoryAnchor::After { message_id })]
            }
            Some(_) | None => Vec::new(),
        }
    }

    /// A history page arrived: loading ends, unless
    /// the window is still waiting for the requested page (this one, late,
    /// was ignored); the thread settles on the awaited message, or on the
    /// start of a newer page; the seen messages are read (F35).
    pub(super) fn history_arrived(
        &mut self,
        server: ServerId,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let awaited = state.awaited_history(channel);
        if let Some(slot) = self.slot_mut(server)
            && awaited.is_none()
        {
            slot.loading.remove(&channel);
        }
        if self.thread.channel() == Some((server, channel)) {
            self.thread
                .page_arrived(|message| state.is_loaded(channel, message));
            if let Some(from) = self.thread.newer_from()
                && awaited != Some(HistoryAnchor::After { message_id: from })
            {
                self.thread
                    .newer_arrived(state.first_loaded_after(channel, from));
            }
        }
        self.mark_current_read(server, channel, states)
    }

    /// Request refused, outside screen share: a jump (F214) here, the
    /// pinned in `pins_refused`, a reply in `reply_failed`, the
    /// rest in [`Self::request_failed`].
    pub(super) fn request_refused(
        &mut self,
        server: ServerId,
        purpose: Purpose,
        error: &RequestError,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if let Purpose::Jump(channel, message) = purpose {
            let mut commands = self.jump_refused(server, (channel, message), error, states);
            // A vanished pinned message does not stay in the open list, nor does a
            // search result that became unreadable (F224).
            if unreadable(error) {
                commands.extend(self.pins_outdated(server, channel));
                self.search_result_gone(server, message);
            }
            return commands;
        }
        if let Purpose::Reply(sent) = purpose {
            self.reply_failed(server, sent, error, states);
            return Vec::new();
        }
        if let Purpose::Pin(_) | Purpose::Pins(..) = purpose {
            return self.pins_refused(server, &purpose, error);
        }
        if let Purpose::Search(ticket) = purpose {
            return self.search_refused(ticket, error);
        }
        self.request_failed(server, purpose, error);
        Vec::new()
    }

    /// Jump refused: the thread stays where it is, a short message says so
    /// (F214). A channel opened by this jump, without history, receives its
    /// latest messages.
    fn jump_refused(
        &mut self,
        server: ServerId,
        (channel, message): (ChannelId, MessageId),
        error: &RequestError,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if self.thread.channel() == Some((server, channel)) {
            self.thread.jump_failed(message);
        }
        let zone = self.zone;
        self.notice = Some(match error {
            unread if unreadable(unread) => {
                Translated::new(|lang| ChatText::JumpUnavailable.text(lang))
            }
            other => {
                let error = other.clone();
                Translated::new(move |lang| {
                    let reason = ConnectionText::Request(error.clone(), zone).text(lang);
                    ChatText::HistoryFailed(reason).text(lang)
                })
            }
        });
        let paged = states
            .state(server)
            .is_some_and(|state| state.history_paged(channel));
        if !paged && self.current() == Some((server, channel)) {
            self.refetch_latest(server, channel).into_iter().collect()
        } else {
            Vec::new()
        }
    }

    /// Many messages or files of a channel were removed
    /// (`history_reset`): its window, emptied by the state, is requested
    /// again if it is displayed; otherwise when it is opened.
    pub(super) fn history_reset(&mut self, server: ServerId, channel: ChannelId) -> Vec<Command> {
        if let Some(slot) = self.slot_mut(server) {
            slot.fetched.remove(&channel);
            slot.loading.remove(&channel);
        }
        if self.current() != Some((server, channel)) {
            return Vec::new();
        }
        self.thread.back_to_latest();
        self.refetch_latest(server, channel).into_iter().collect()
    }

    /// The state dropped the window of the channels whose history setting
    /// changed (F55): as after a `history_reset`.
    pub(super) fn reload_dropped(
        &mut self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let (Some(slot), Some(state)) = (self.slot(server), states.state(server)) else {
            return Vec::new();
        };
        let dropped: Vec<ChannelId> = slot
            .fetched
            .iter()
            .copied()
            .filter(|channel| state.history_dropped(*channel))
            .collect();
        dropped
            .into_iter()
            .flat_map(|channel| self.history_reset(server, channel))
            .collect()
    }

    /// The latest messages of a channel, in place of its window.
    pub(super) fn refetch_latest(
        &mut self,
        server: ServerId,
        channel: ChannelId,
    ) -> Option<Command> {
        let slot = self.slot_mut(server)?;
        if !slot.is_online() {
            return None;
        }
        slot.loading.insert(channel);
        slot.fetched.insert(channel);
        self.side.pins.thread_changed();
        Some(fetch(server, channel, HistoryAnchor::Latest))
    }
}

/// Refusal of a jump whose message is no longer readable: deleted, or
/// channel made reserved (F224).
fn unreadable(error: &RequestError) -> bool {
    matches!(
        error,
        RequestError::Rejected(ErrorCode::NotFound | ErrorCode::Forbidden)
    )
}

/// Request of a history page placed by `anchor`.
pub(super) fn fetch(server: ServerId, channel: ChannelId, anchor: HistoryAnchor) -> Command {
    Command::FetchHistory {
        server,
        channel,
        anchor,
    }
}
