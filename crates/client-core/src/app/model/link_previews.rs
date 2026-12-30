//! Link previews of the displayed chat, as the model decides them: which
//! preview shows (F393, F396, F399), and the warning before opening one
//! (F387). The preview itself lives with its message in the server state.
//!
//! A preview shows unless "Hide link previews" is ticked, the server
//! disables them, or a spoiler hides it. The client decides alone on its
//! own document (F393): the first link of the message, if it is the
//! preview's, hides it while its spoiler is not revealed; a preview whose
//! link is not found there is hidden while the message has a spoiler not
//! revealed (A11). Without formatting there is no spoiler (A8).
//!
//! The entry of the menu of a message that removes a preview is offered to its author and to an
//! admin of the server, for any message he reads, in a channel as in a
//! conversation he is in: the right is read in his role on the server, not
//! in `Authority::Participant`, which an admin has too and which moderates
//! nothing there (F394, F395). The server checks it again.

use disvoice_protocol::{
    ChatMessage, ClientMessage, FeatureState, LinkPreview, LinkPreviewRequest, MessageContent,
    MessageId, PreviewAddress, Role,
};
use disvoice_text::first_link;

use super::super::command::{Command, Purpose};
use super::super::intent::LinkPreviewIntent;
use super::super::interface_prefs::LinkPreviews;
use super::super::modal::{Modal, PendingLink};
use super::super::playback::note_address;
use super::super::states::ServerStates;
use super::AppModel;
use super::bodies::{Kept, Place, spoilers};
use crate::servers::ServerId;
use crate::state::{PlaceInfo, ServerState};

impl AppModel {
    /// The preview of a message of the displayed chat `place`, if it shows;
    /// `None` when it has none or when it is hidden.
    pub(crate) fn shown_preview<'a>(
        &self,
        state: &ServerState,
        message: &'a ChatMessage,
        place: Place,
    ) -> Option<&'a LinkPreview> {
        let preview = message.link_preview.as_ref()?;
        match self.interface.link_previews {
            LinkPreviews::Hidden => return None,
            LinkPreviews::Shown => {}
        }
        match state.features().link_previews {
            FeatureState::Disabled => return None,
            FeatureState::Enabled => {}
        }
        // A message the engine has not parsed yet: nothing can say
        // whether a spoiler hides its preview.
        let kept = self.bodies.shown(place, message)?;
        (!hidden_by_spoiler(kept, preview)).then_some(preview)
    }

    /// May I remove the preview of this message (F394, F395)? Its author
    /// may, and an admin of the server.
    pub(crate) fn may_remove_preview(state: &ServerState, message: &ChatMessage) -> bool {
        message.author_id == state.user_id()
            || match state.role() {
                Role::Admin => true,
                Role::Member => false,
            }
    }

    /// Actions on the link previews.
    pub(super) fn link_preview_intent(
        &mut self,
        action: LinkPreviewIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            LinkPreviewIntent::Ask(message) => self.ask_preview_link(message, states),
            LinkPreviewIntent::Remove(message) => self.remove_preview(message, states),
            LinkPreviewIntent::WatchTogether(message) => self.watch_together(message, states),
            LinkPreviewIntent::Opened => {
                if let Some(Modal::OpenLink(_)) = self.modals.front() {
                    self.modals.pop();
                }
                Vec::new()
            }
            LinkPreviewIntent::ToggleHidden => {
                self.interface.link_previews = self.interface.link_previews.toggled();
                vec![Command::SaveInterface(self.interface.clone())]
            }
            admin @ (LinkPreviewIntent::SetEnabled(_)
            | LinkPreviewIntent::AddDomain(_)
            | LinkPreviewIntent::RemoveDomain(..)) => self.preview_settings_intent(admin, states),
        }
    }

    /// Click on a card: the warning opens with the address of the preview
    /// shown under this message of the displayed chat, never with one
    /// given by the interface (F387). A message that is gone, or whose
    /// preview no longer shows, asks nothing. The note of a playback has no
    /// preview: its address is that of what was launched (F539).
    fn ask_preview_link(&mut self, message: MessageId, states: &dyn ServerStates) -> Vec<Command> {
        let clicked = self.clicked_preview(message, states);
        let address = clicked.map(|(server, preview, _)| (server, preview.address().clone()));
        let address = address.or_else(|| self.clicked_note(message, states));
        if let Some((server, address)) = address {
            self.modals
                .push(Modal::OpenLink(PendingLink { server, address }));
        }
        Vec::new()
    }

    /// Second press on « Retirer ? » in the menu of a message. A message that is gone, whose preview no longer
    /// shows or is not mine to remove sends nothing. The preview goes when
    /// `link_preview_removed` comes back, a refusal is said in the banner.
    fn remove_preview(&mut self, message: MessageId, states: &dyn ServerStates) -> Vec<Command> {
        match self.clicked_preview(message, states) {
            Some((server, _, true)) => vec![Command::Request {
                server,
                message: ClientMessage::LinkPreview(LinkPreviewRequest::RemoveLinkPreview {
                    message_id: message,
                }),
                purpose: Purpose::RemovePreview,
            }],
            Some((_, _, false)) | None => Vec::new(),
        }
    }

    /// The address of the note of a playback of the displayed chat.
    fn clicked_note(
        &self,
        message: MessageId,
        states: &dyn ServerStates,
    ) -> Option<(ServerId, PreviewAddress)> {
        let (server, channel) = self.chat_shown(states)?;
        let loaded = states.state(server)?.loaded_message(channel, message)?;
        match &loaded.content {
            MessageContent::Playback(note) => {
                let address = PreviewAddress::new(note_address(note)).ok()?;
                Some((server, address))
            }
            MessageContent::Text(_) => None,
        }
    }

    /// The preview shown under this message of the displayed chat, with its
    /// server and whether I may remove it.
    pub(super) fn clicked_preview(
        &mut self,
        message: MessageId,
        states: &dyn ServerStates,
    ) -> Option<(ServerId, LinkPreview, bool)> {
        self.sync_bodies(states);
        self.preview_there(message, states)
    }

    /// Does the menu of this message of the displayed chat remove a preview?
    pub(super) fn offers_preview_removal(
        &self,
        message: MessageId,
        states: &dyn ServerStates,
    ) -> bool {
        let shown = self.preview_there(message, states);
        shown.is_some_and(|(_, _, mine)| mine)
    }

    fn preview_there(
        &self,
        message: MessageId,
        states: &dyn ServerStates,
    ) -> Option<(ServerId, LinkPreview, bool)> {
        let (server, channel) = self.chat_shown(states)?;
        let state = states.state(server)?;
        let formatting = state.place(channel).map(PlaceInfo::formatting)?;
        let loaded = state.loaded_message(channel, message)?;
        let preview = self.shown_preview(state, loaded, (server, channel, formatting))?;
        Some((
            server,
            preview.clone(),
            Self::may_remove_preview(state, loaded),
        ))
    }
}

/// Does a spoiler not revealed hide this preview (F393)?
fn hidden_by_spoiler(kept: Kept<'_>, preview: &LinkPreview) -> bool {
    let unrevealed = |rank: usize| !kept.revealed.contains(&rank);
    match first_link(kept.document) {
        Some(link) if link.url == preview.url().as_str() => link.spoiler.is_some_and(unrevealed),
        Some(_) | None => (0..spoilers(kept.document)).any(unrevealed),
    }
}
