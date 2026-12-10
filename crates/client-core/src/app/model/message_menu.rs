//! Menu of a message (F226): at most one open, on a message of the shown
//! chat. It closes on a choice (every entry sends its own action), on a
//! click outside, on Escape before anything else of the chat, and when its
//! message, its channel or its server is no longer shown. Where it is
//! drawn on screen is the interface's business.

use disvoice_protocol::{ChannelId, MessageId};

use super::super::command::Command;
use super::super::intent::{Intent, MessageMenuIntent, ReactIntent};
use super::super::states::ServerStates;
use super::{AppModel, share_viewer};
use crate::servers::ServerId;

/// Message whose menu is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Spot {
    chat: (ServerId, ChannelId),
    message: MessageId,
}

/// Menu of a message, open or not.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct MessageMenu {
    open: Option<Spot>,
}

impl MessageMenu {
    /// Is the menu open on this message of this chat?
    pub(crate) fn is_open_on(&self, chat: (ServerId, ChannelId), message: MessageId) -> bool {
        self.open == Some(Spot { chat, message })
    }

    /// Closes the menu; `true` if it was open.
    fn close(&mut self) -> bool {
        self.open.take().is_some()
    }
}

impl AppModel {
    /// Before any action: an open menu closes, except for what is not a
    /// gesture of the user (system, thread position, other windows, the
    /// pointer over a reaction) and for the opening of a menu, which
    /// replaces it. Escape that closes the menu does nothing else: it goes
    /// before the lists, the picker, the editing and the reply band (F226).
    /// `true` if the action is used up.
    pub(super) fn message_menu_takes(&mut self, intent: &Intent) -> bool {
        if keeps_menu(intent) || !self.message_menu.close() {
            return false;
        }
        *intent == Intent::Cancel
    }

    /// Right click on a message, or "…" (F226): one menu at a time, on a
    /// message of the shown chat. The emoji picker closes.
    pub(super) fn message_menu_intent(
        &mut self,
        action: MessageMenuIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            MessageMenuIntent::Open(message) => {
                if let Some(chat) = self.chat_shown(states)
                    && shows(states, chat, message)
                {
                    self.reacting.close_picker();
                    self.message_menu.open = Some(Spot { chat, message });
                }
            }
            // Already closed by `message_menu_takes`.
            MessageMenuIntent::Close => {}
        }
        Vec::new()
    }

    /// After an action or an event: the menu closes when its message is
    /// deleted or unloaded, when another channel or server is shown, or
    /// when something covers the chat.
    pub(super) fn settle_message_menu(&mut self, states: &dyn ServerStates) {
        let Some(spot) = self.message_menu.open else {
            return;
        };
        let still = self.chat_shown(states) == Some(spot.chat)
            && self.nothing_over_the_chat()
            && shows(states, spot.chat, spot.message);
        if !still {
            self.message_menu.close();
        }
    }
}

/// Is this message loaded in this chat?
fn shows(
    states: &dyn ServerStates,
    (server, channel): (ServerId, ChannelId),
    id: MessageId,
) -> bool {
    states
        .state(server)
        .is_some_and(|state| state.loaded_message(channel, id).is_some())
}

/// Actions that leave an open menu as it is.
fn keeps_menu(intent: &Intent) -> bool {
    matches!(
        intent,
        Intent::MessageMenu(MessageMenuIntent::Open(_))
            | Intent::SystemAppearance(_)
            | Intent::ThreadScrolled(_)
            | Intent::ReleaseSlider(_)
            | Intent::React(ReactIntent::Pointer(..))
    ) || share_viewer::from_viewer_windows(intent)
}
