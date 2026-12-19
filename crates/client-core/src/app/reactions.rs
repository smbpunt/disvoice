//! Emoji picker and "who reacted" tooltip, in pure logic
//! (F203, F206, F208, F209).
//!
//! The picker shows only one category at a time, or the bounded
//! results of its search (fallback from T56: memory follows the number of
//! distinct emojis drawn); nothing is built while it is
//! closed. The tooltip is open as long as the cursor is on the pill
//! or on it: two facts held apart, because GPUI announces entry into
//! the tooltip before exit from the pill. It asks who reacted
//! only on opening, one request at a time, and keeps the answer
//! as long as no reaction changes this emoji; after a failure, a new
//! hover asks again.

use disvoice_protocol::{ChannelId, Emoji, MessageId, Reactor};

use super::emoji::{EmojiCategory, Entry, MAX_FOUND, find, in_category};
use super::field_text::{FieldText, Revisions};
use super::intent::{HoverSpot, PointerMove};
use crate::servers::{ConnectionStatus, ServerId};

/// Where the chosen emoji goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PickerTarget {
    /// Into the draft, at the cursor place (F203).
    Draft,
    /// As a reaction to this message (F206).
    Message(MessageId),
}

/// Picker open on a channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picker {
    pub(crate) place: (ServerId, ChannelId),
    pub(crate) target: PickerTarget,
    category: EmojiCategory,
    /// "GIF" tab shown, in place of the emojis (F250).
    gifs: bool,
    search: FieldText,
    /// Number of this opening: focus returns to the search at
    /// each opening, even on the same field.
    opened: u64,
}

impl Picker {
    /// Picker open on the first category, empty search.
    pub(crate) fn new(
        place: (ServerId, ChannelId),
        target: PickerTarget,
        revisions: &mut Revisions,
    ) -> Self {
        let search = FieldText::written("", revisions);
        Self {
            place,
            target,
            category: EmojiCategory::Smileys,
            gifs: false,
            opened: search.revision(),
            search,
        }
    }

    /// Number of this opening.
    pub(crate) fn opened(&self) -> u64 {
        self.opened
    }

    /// Category displayed when nothing is searched.
    pub(crate) fn category(&self) -> EmojiCategory {
        self.category
    }

    /// Text of the search.
    pub(crate) fn search(&self) -> &FieldText {
        &self.search
    }

    /// Is a search in progress?
    pub(crate) fn searching(&self) -> bool {
        !self.search.text().trim().is_empty()
    }

    /// Tab chosen: the search is cleared.
    pub(crate) fn show(&mut self, category: EmojiCategory, revisions: &mut Revisions) {
        self.category = category;
        self.gifs = false;
        self.clear_search(revisions);
    }

    /// "GIF" tab chosen (F250): the search is cleared, and from now on
    /// searches GIFs.
    pub(crate) fn show_gifs(&mut self, revisions: &mut Revisions) {
        self.gifs = true;
        self.clear_search(revisions);
    }

    /// The "GIF" tab may no longer be shown: back to the emojis.
    pub(crate) fn show_emojis(&mut self) {
        self.gifs = false;
    }

    /// Is the "GIF" tab shown?
    pub(crate) fn gifs(&self) -> bool {
        self.gifs
    }

    fn clear_search(&mut self, revisions: &mut Revisions) {
        if !self.search.text().is_empty() {
            self.search.write("", revisions);
        }
    }

    /// Keystroke in the search.
    pub(crate) fn searched(&mut self, text: String) {
        self.search.edited(text);
    }

    /// Emojis shown: the search results, [`MAX_FOUND`] at
    /// most, or the displayed category.
    pub(crate) fn shown(&self) -> Vec<Entry> {
        if self.searching() {
            find(self.search.text(), MAX_FOUND)
        } else {
            in_category(self.category)
        }
    }
}

/// Pill hovered: server, message and emoji.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TipKey {
    pub(crate) server: ServerId,
    pub(crate) message: MessageId,
    pub(crate) emoji: Emoji,
}

impl TipKey {
    pub(crate) fn new(server: ServerId, message: MessageId, emoji: Emoji) -> Self {
        Self {
            server,
            message,
            emoji,
        }
    }
}

/// Who reacted, according to the server: 50 people at most and the total.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reactors {
    pub(crate) people: Vec<Reactor>,
    pub(crate) total: u32,
}

/// Server response for a tooltip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Answer {
    /// Request on its way; `again`: a reaction changed in the meantime, the
    /// awaited response will already be old, we will ask again on its arrival.
    Asked { again: bool },
    /// Response arrived.
    Known(Reactors),
    /// Request refused: a new hover asks again.
    Failed,
}

/// Tooltip of a pill, open or kept closed with its response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tip {
    pub(crate) key: TipKey,
    on_chip: bool,
    on_tip: bool,
    pub(crate) answer: Answer,
}

impl Tip {
    /// Open: the cursor is on the pill or on the tooltip.
    pub(crate) fn open(&self) -> bool {
        self.on_chip || self.on_tip
    }
}

/// Picker and tooltip of the displayed channel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ReactUi {
    pub(crate) picker: Option<Picker>,
    pub(crate) tip: Option<Tip>,
}

impl ReactUi {
    /// Tooltip open, if it is that of this pill.
    pub(crate) fn open_tip(&self, key: TipKey) -> Option<&Tip> {
        self.tip.as_ref().filter(|tip| tip.open() && tip.key == key)
    }

    /// Closes the open tooltip, its answer kept: a card opened from it
    /// covers the pointer, which leaves it unseen (F308).
    pub(crate) fn hide_tip(&mut self) {
        if let Some(tip) = self.tip.as_mut() {
            tip.on_chip = false;
            tip.on_tip = false;
        }
    }

    /// The cursor enters a pill or its tooltip, or leaves it;
    /// returns `true` if who reacted must be requested. Only entry onto a
    /// pill creates a tooltip; an announcement for another tooltip
    /// than the kept one is ignored.
    pub(crate) fn pointer(&mut self, key: TipKey, spot: HoverSpot, moved: PointerMove) -> bool {
        let inside = moved == PointerMove::Entered;
        let Some(tip) = self.tip.as_mut().filter(|tip| tip.key == key) else {
            if spot == HoverSpot::Chip && inside {
                self.tip = Some(Tip {
                    key,
                    on_chip: true,
                    on_tip: false,
                    answer: Answer::Asked { again: false },
                });
                return true;
            }
            return false;
        };
        let was_open = tip.open();
        match spot {
            HoverSpot::Chip => tip.on_chip = inside,
            HoverSpot::Tip => tip.on_tip = inside,
        }
        if !was_open && tip.open() && tip.answer == Answer::Failed {
            tip.answer = Answer::Asked { again: false };
            return true;
        }
        false
    }

    /// Response `reactors`: kept if it answers the tooltip of this
    /// pill, ignored otherwise (late for another emoji); returns
    /// `true` if it must be asked again, a reaction having changed in the meantime.
    pub(crate) fn reactors_arrived(&mut self, key: TipKey, reactors: Reactors) -> bool {
        let Some(tip) = self.tip.as_mut().filter(|tip| tip.key == key) else {
            return false;
        };
        if tip.answer == (Answer::Asked { again: true }) && tip.open() {
            tip.answer = Answer::Asked { again: false };
            return true;
        }
        tip.answer = Answer::Known(reactors);
        false
    }

    /// The request for this pill failed.
    pub(crate) fn reactors_failed(&mut self, key: TipKey) {
        if let Some(tip) = self.tip.as_mut().filter(|tip| tip.key == key) {
            tip.answer = Answer::Failed;
        }
    }

    /// The reactions of this pill changed: returns `true` if
    /// who reacted must be asked again (tooltip open on a pill that stays,
    /// without a request on its way). A closed tooltip, or one whose pill
    /// disappears, is forgotten.
    pub(crate) fn reactions_changed(&mut self, key: TipKey, gone: bool) -> bool {
        let Some(tip) = self.tip.as_mut().filter(|tip| tip.key == key) else {
            return false;
        };
        if !tip.open() || gone {
            self.tip = None;
            return false;
        }
        match tip.answer {
            Answer::Asked { .. } => {
                tip.answer = Answer::Asked { again: true };
                false
            }
            Answer::Known(_) | Answer::Failed => {
                tip.answer = Answer::Asked { again: false };
                true
            }
        }
    }

    /// The link of this server changed status. "Connected" follows the
    /// welcome, which already started the session afresh: a picker opened
    /// since then stays; any other status forgets.
    pub(crate) fn status_changed(&mut self, server: ServerId, status: &ConnectionStatus) {
        if *status != ConnectionStatus::Connected {
            self.forget_server(server);
        }
    }

    /// This server disconnects or refreshes: its tooltip and its
    /// picker are forgotten, their nicknames and state no longer being sure.
    pub(crate) fn forget_server(&mut self, server: ServerId) {
        if self
            .tip
            .as_ref()
            .is_some_and(|tip| tip.key.server == server)
        {
            self.tip = None;
        }
        if self
            .picker
            .as_ref()
            .is_some_and(|picker| picker.place.0 == server)
        {
            self.picker = None;
        }
    }

    /// Message deleted: its tooltip and its picker close.
    pub(crate) fn message_gone(&mut self, server: ServerId, message: MessageId) {
        let key = self.tip.as_ref().map(|tip| tip.key);
        if key.is_some_and(|key| key.server == server && key.message == message) {
            self.tip = None;
        }
        let target = self
            .picker
            .as_ref()
            .map(|picker| (picker.place.0, picker.target));
        if target == Some((server, PickerTarget::Message(message))) {
            self.picker = None;
        }
    }

    /// Closes the picker; `false` if it was closed.
    pub(crate) fn close_picker(&mut self) -> bool {
        self.picker.take().is_some()
    }

    /// The current channel changes: picker and tooltip close.
    pub(crate) fn forget(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests;
