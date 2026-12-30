//! The thread follows the chat actually displayed (F214, F35): another chat, or
//! the same one reopened (after the call view, the home or a reconnection),
//! starts again at the bottom on its latest messages; the thread's position comes from what
//! the interface reports.

use disvoice_protocol::ChannelId;

use super::super::command::Command;
use super::super::states::ServerStates;
use super::super::thread::ScrollReport;
use super::{AppModel, Slot};
use crate::servers::ServerId;
use crate::state::{ServerState, WindowPlace};

impl AppModel {
    /// Displayed chat: the chosen channel of the displayed server, except behind the
    /// call view (same rule as the view) or the settings page (I2).
    pub(super) fn chat_shown(&self, states: &dyn ServerStates) -> Option<(ServerId, ChannelId)> {
        let (server, channel) = self.current()?;
        let in_call = states.active_voice().is_some_and(|(at, _)| at == server);
        if (in_call && self.call_shown(states)) || self.page_over_the_chat() {
            None
        } else {
            Some((server, channel))
        }
    }

    /// Is a page that hides the chat open (I2)?
    pub(super) fn page_over_the_chat(&self) -> bool {
        self.panel.as_ref().is_some_and(super::Panel::covers_chat)
    }

    /// The page that hid the chat closed (`hidden`: it was open): what came
    /// behind it is in sight, so it is read (F35, F575).
    pub(super) fn read_once_uncovered(
        &self,
        hidden: bool,
        commands: &mut Vec<Command>,
        states: &dyn ServerStates,
    ) {
        let read = |command: &Command| matches!(command, Command::MarkRead { .. });
        if !hidden || commands.iter().any(read) {
            return;
        }
        if let Some((server, channel)) = self.chat_shown(states) {
            commands.extend(self.mark_current_read(server, channel, states));
        }
    }

    /// The interface says whether the thread is at the bottom (F35): on arriving there, the
    /// latest displayed messages are read. A stale report is ignored.
    pub(super) fn thread_scrolled(
        &mut self,
        report: ScrollReport,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some((server, channel)) = self.thread.channel() else {
            return Vec::new();
        };
        if self.thread.scrolled(report) {
            self.mark_current_read(server, channel, states)
        } else {
            Vec::new()
        }
    }

    /// The thread follows the displayed chat. A channel left detached, or waiting for
    /// a jump, requests its latest messages again: reopened, it always displays
    /// them (F214). The displayed chat starts again at the bottom, without
    /// highlight.
    /// The pictures of the thread follow it too (F240 to F242), and the
    /// GIFs of the picker or the admin menu what is shown (F250, F251), and
    /// the lists of the members (F584).
    pub(super) fn settle_thread(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let mut commands = self.follow_shown_chat(states);
        commands.extend(self.settle_pictures(states));
        commands.extend(self.settle_gifs(states));
        commands.extend(self.settle_member_lists(states));
        commands
    }

    fn follow_shown_chat(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        self.search_follows_server();
        let shown = self.chat_shown(states);
        if self.thread.channel() == shown {
            return Vec::new();
        }
        let commands = match self.thread.channel() {
            Some((server, channel)) => self.leave_thread(server, channel, states),
            None => None,
        };
        self.side_follows(shown);
        self.thread.reset(shown);
        commands.into_iter().collect()
    }

    fn leave_thread(
        &mut self,
        server: ServerId,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> Option<Command> {
        let state = states.state(server)?;
        let known = state.has_place(channel);
        let detached = self.thread.awaiting().is_some()
            || state.window_place(channel) == WindowPlace::Detached;
        if known && detached {
            self.refetch_latest(server, channel)
        } else {
            None
        }
    }

    /// Is what arrives in `channel` of `server` read at once (F35, F181,
    /// F214, F324)? Only when it is the displayed place, one I see, online,
    /// in the foreground, not behind the call view, at its latest messages.
    pub(super) fn reads_now(
        &self,
        server: ServerId,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> bool {
        let Some(state) = states.state(server) else {
            return false;
        };
        self.desktop.foreground
            && self.current() == Some((server, channel))
            && !self.page_over_the_chat()
            && state.has_place(channel)
            && !self.call_shown(states)
            && self.slot(server).is_some_and(Slot::is_online)
            && self.sees_latest(server, channel, state)
    }

    /// Does the displayed channel show its latest messages, thread at the bottom
    /// (F35, F214)? Only then is what arrives read. A thread not
    /// yet followed (channel just opened) is at the bottom.
    pub(super) fn sees_latest(
        &self,
        server: ServerId,
        channel: ChannelId,
        state: &ServerState,
    ) -> bool {
        let window = state.window_place(channel);
        if self.thread.channel() == Some((server, channel)) {
            self.thread.sees_latest(window)
        } else {
            window == WindowPlace::Latest
        }
    }

    /// The server state is rebuilt without its messages: those of the displayed
    /// channel are requested again, and its thread starts again at the bottom. Side effect:
    /// a role or access change also brings a detached thread
    /// back to the bottom.
    pub(super) fn view_refreshed(
        &mut self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if let Some(slot) = self.slot_mut(server) {
            slot.fetched.clear();
            slot.loading.clear();
        }
        self.forget_thread(server);
        self.layout_changed(server, states)
    }

    /// What the session sees is replaced (reconnection, refreshed view):
    /// the thread of this server starts again from the latest messages.
    pub(super) fn forget_thread(&mut self, server: ServerId) {
        self.reacting.forget_server(server);
        if self.thread.channel().is_some_and(|(at, _)| at == server) {
            self.thread.forget();
        }
    }
}
