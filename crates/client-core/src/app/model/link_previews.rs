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

use disvoice_protocol::{ChatMessage, FeatureState, LinkPreview, MessageId};
use disvoice_text::first_link;

use super::super::command::Command;
use super::super::intent::LinkPreviewIntent;
use super::super::interface_prefs::LinkPreviews;
use super::super::modal::{Modal, PendingLink};
use super::super::states::ServerStates;
use super::AppModel;
use super::bodies::{Kept, Place, spoilers};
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

    /// Actions on the link previews.
    pub(super) fn link_preview_intent(
        &mut self,
        action: LinkPreviewIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            LinkPreviewIntent::Ask(message) => self.ask_preview_link(message, states),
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
        }
    }

    /// Click on a card: the warning opens with the address of the preview
    /// shown under this message of the displayed chat, never with one
    /// given by the interface (F387). A message that is gone, or whose
    /// preview no longer shows, asks nothing.
    fn ask_preview_link(&mut self, message: MessageId, states: &dyn ServerStates) -> Vec<Command> {
        self.sync_bodies(states);
        let Some((server, channel)) = self.chat_shown(states) else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let Some(formatting) = state.place(channel).map(PlaceInfo::formatting) else {
            return Vec::new();
        };
        let address = state
            .loaded_message(channel, message)
            .and_then(|loaded| self.shown_preview(state, loaded, (server, channel, formatting)))
            .map(|preview| preview.address().clone());
        if let Some(address) = address {
            self.modals
                .push(Modal::OpenLink(PendingLink { server, address }));
        }
        Vec::new()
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
