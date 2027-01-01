//! Server events that touch the search (F222, F224): the
//! open results follow deletions and edits; they are
//! requested again when what the reader can read may have changed (channel lost,
//! history setting changed, refreshed view, reconnection). The client
//! never itself sorts what it has the right to read: it relaunches the
//! search and shows what the server returns.

use disvoice_protocol::{ChatMessage, MessageId, SearchScope, ServerMessage};

use super::super::super::command::Command;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::super::side::Side;
use super::layout;
use crate::servers::{ServerEvent, ServerEventKind, ServerId};
use crate::state::search::SearchList;

impl AppModel {
    /// Server event, after the rest of the model (the server state
    /// is already up to date). A lost connection will not get the pages it
    /// was awaiting; synchronized, it relaunches the open search.
    pub(in super::super) fn search_event(
        &mut self,
        event: &ServerEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let server = event.server;
        match &event.kind {
            // `Connected` follows synchronization: the relaunch done then
            // is on its way, it is not forgotten.
            ServerEventKind::Status(status) if status.without_session() => {
                self.results_lost(server)
            }
            ServerEventKind::Status(_) => Vec::new(),
            ServerEventKind::Synchronized => self.relaunch_search(server, states),
            ServerEventKind::Message(message) => self.search_message(server, message, states),
            ServerEventKind::Voice(_) => Vec::new(),
        }
    }

    /// Server message: each message that touches the search has its
    /// function; the others do not touch it.
    fn search_message(
        &mut self,
        server: ServerId,
        message: &ServerMessage,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        use ServerMessage as M;
        match message {
            M::SearchResults { messages, state } => {
                self.results_arrived(server, (messages, *state))
            }
            M::MessageDeleted { message_id, .. } => {
                self.result_deleted(server, *message_id);
                Vec::new()
            }
            M::MessageEdited { message } => {
                self.result_edited(server, message);
                Vec::new()
            }
            M::LayoutChanged { .. } => self.layout_moved(server, states),
            // A reset (many messages or files removed) reloads it too.
            M::ViewRefreshed { .. } | M::HistoryReset { .. } => {
                self.relaunch_search(server, states)
            }
            M::Hello { .. } | M::Welcome { .. } | M::Ack { .. } | M::Error { .. } => Vec::new(),
            M::Disconnected { .. } | M::UserConnected { .. } => Vec::new(),
            M::UserDisconnected { .. } | M::Roles(_) => Vec::new(),
            M::ServerRenamed { .. } | M::ServerAccessChanged { .. } => Vec::new(),
            M::Settings(_) | M::VoiceJoined { .. } => Vec::new(),
            M::VoiceLeft { .. }
            | M::SelfVoiceChanged { .. }
            | M::SpeechRightChanged { .. }
            | M::SdpOffer { .. } => Vec::new(),
            M::SdpAnswer { .. } | M::IceCandidate { .. } | M::VoiceTrack { .. } => Vec::new(),
            M::SpeakingChanged { .. } | M::ServerMuteChanged { .. } => Vec::new(),
            M::VoiceMoved { .. } | M::ShareStarted { .. } | M::ShareStopped { .. } => Vec::new(),
            M::Video(_) | M::History { .. } | M::Reactors { .. } => Vec::new(),
            M::ReactionChanged { .. } | M::ReactionCleared { .. } => Vec::new(),
            M::MessagePinned { .. } | M::MessageUnpinned { .. } | M::Pins { .. } => Vec::new(),
            M::Config(_) => Vec::new(),
            // Protocol 6 (files, GIFs, storage): not followed yet.
            M::UploadReady { .. } | M::Gifs { .. } | M::FileLimitsChanged { .. } => Vec::new(),
            M::GifLibraryChanged { .. } | M::Storage { .. } | M::CleanupPlan { .. } => Vec::new(),
            M::CleanupApplied { .. } | M::StorageAlert { .. } => Vec::new(),
            // Protocol 8 (profile): a renamed author is shown with the
            // nickname the server state holds (`view/search.rs`).
            M::Profile(_) => Vec::new(),
            // Protocol 9 (direct messages): not followed yet.
            M::Direct(_) => Vec::new(),
            // Protocol 10 (link previews): never shown in the results (F383).
            M::LinkPreview(_) => Vec::new(),
            // Protocol 11 (priority speaker): nothing to do with messages.
            M::Priority(_) => Vec::new(),
            // Protocol 13 (theme of the server): nothing to do with messages.
            M::Theme(_) => Vec::new(),
            // Protocol 14 (music and videos): nothing to do with messages.
            M::Playback(_) => Vec::new(),
            // Offline members and bans: no message in them.
            M::Members(_) => Vec::new(),
            // A new message does not enter results already
            // displayed: a new search will find it.
            M::MessageCreated { .. } => Vec::new(),
        }
    }

    /// Deleted: it disappears from the displayed results (F224).
    fn result_deleted(&mut self, server: ServerId, id: MessageId) {
        if let Some(running) = self.running_on(server) {
            running.list.removed(id);
        }
    }

    /// Edited: the result shows the new text if it still matches,
    /// and disappears otherwise (F224).
    fn result_edited(&mut self, server: ServerId, message: &ChatMessage) {
        if let Some(running) = self.running_on(server) {
            running.list.edited(message, &running.words);
        }
    }

    /// New layout: a lost channel, or one whose history setting
    /// changed (F53), may have results I can no longer read
    /// (F224). The search is then relaunched: only the server
    /// says what is readable.
    fn layout_moved(&mut self, server: ServerId, states: &dyn ServerStates) -> Vec<Command> {
        let now = states.state(server).map(layout).unwrap_or_default();
        match self.running_on(server) {
            Some(running) if running.layout != now => self.relaunch_search(server, states),
            Some(_) | None => Vec::new(),
        }
    }

    /// What the session can read may have changed (reconnection, refreshed
    /// view, layout): the search open on this server
    /// restarts from its first page, and its old results are removed.
    /// A page still on its way for it will be ignored. Searched in a
    /// channel that is no longer in my layout at all, it can no longer
    /// be requested: the results close.
    fn relaunch_search(&mut self, server: ServerId, states: &dyn ServerStates) -> Vec<Command> {
        let search = self.side.search.searches + 1;
        let state = states.state(server);
        let Some(scope) = self.running_on(server).map(|running| running.scope) else {
            return Vec::new();
        };
        let gone = match scope {
            SearchScope::Channel { channel_id } => {
                state.is_some_and(|state| !state.has_place(channel_id))
            }
            SearchScope::Server => false,
        };
        if gone {
            self.show_side(Side::Members);
            return Vec::new();
        }
        let Some(running) = self.running_on(server) else {
            return Vec::new();
        };
        running.search = search;
        running.layout = state.map(layout).unwrap_or_default();
        running.list = SearchList::default();
        self.side.search.searches = search;
        self.side.search.requests.drop_queued();
        self.request_results(None)
    }
}
