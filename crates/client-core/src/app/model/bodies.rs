//! Parsed text of the messages of the displayed channel and revealed spoilers
//! (F190 to F194, F200). The parsing (`crates/text`) is done once per
//! message and kept with it; it is redone only if its text or the
//! channel setting changes. Revealed spoilers (F193) are kept here,
//! on my side only, and forgotten when I change channel, when the
//! message is edited or when the channel setting changes.

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::sync::Arc;

use disvoice_protocol::{ChannelFormatting, ChannelId, MessageId};
use disvoice_text::{Block, Document, Line, Piece, code_ranges};

use crate::servers::ServerId;

pub(crate) mod excerpts;

/// Channel whose messages are kept, with its setting.
pub(crate) type Place = (ServerId, ChannelId, ChannelFormatting);

/// Kept documents of the messages of a channel.
#[derive(Debug, Clone, Default)]
pub(crate) struct Bodies {
    place: Option<Place>,
    entries: HashMap<MessageId, Entry>,
    /// Excerpts of the messages quoted by the loaded messages (F212), by
    /// identifier of the quoted message.
    pub(crate) quotes: excerpts::Excerpts,
}

#[derive(Debug, Clone)]
struct Entry {
    /// Parsed text, to recognize an edit.
    body: String,
    document: Arc<Document>,
    /// Code ranges in the raw text, read once when the channel
    /// has no formatting (mentions are not active there, F198);
    /// empty otherwise.
    raw_code: Arc<[Range<usize>]>,
    /// Ranks of the revealed spoilers.
    revealed: BTreeSet<usize>,
}

/// What the screen reads of a kept message.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Kept<'a> {
    pub(crate) document: &'a Arc<Document>,
    pub(crate) raw_code: &'a Arc<[Range<usize>]>,
    pub(crate) revealed: &'a BTreeSet<usize>,
}

impl Entry {
    fn new(body: &str, formatting: ChannelFormatting) -> Self {
        let raw_code = match formatting {
            ChannelFormatting::Enabled => Vec::new(),
            ChannelFormatting::Disabled => code_ranges(body),
        };
        Self {
            body: body.to_owned(),
            document: Arc::new(analyse(body, formatting)),
            raw_code: raw_code.into(),
            revealed: BTreeSet::new(),
        }
    }
}

/// Document of a text according to the channel setting: formatted, or raw
/// with its links (F200).
pub(crate) fn analyse(body: &str, formatting: ChannelFormatting) -> Document {
    match formatting {
        ChannelFormatting::Enabled => disvoice_text::parse(body),
        ChannelFormatting::Disabled => disvoice_text::plain(body),
    }
}

/// Number of spoilers of a document.
fn spoilers(document: &Document) -> usize {
    let in_line = |line: &Line| {
        line.pieces
            .iter()
            .filter(|piece| matches!(piece, Piece::Spoiler(_)))
            .count()
    };
    let in_lines = |lines: &[Line]| lines.iter().map(in_line).sum::<usize>();
    document
        .blocks
        .iter()
        .map(|block| match block {
            Block::Paragraph(lines) | Block::Quote(lines) | Block::BulletList(lines) => {
                in_lines(lines)
            }
            Block::NumberedList(items) => items.iter().map(|item| in_line(&item.line)).sum(),
            Block::Code(_) => 0,
        })
        .sum()
}

impl Bodies {
    /// Updates the documents for the loaded messages of the displayed channel
    /// `place`: another channel or another setting forgets everything, an
    /// edited text redoes its document and forgets its revealed spoilers, a
    /// vanished message is forgotten.
    pub(crate) fn sync<'a>(
        &mut self,
        place: Place,
        messages: impl IntoIterator<Item = (MessageId, &'a str)>,
    ) {
        if self.place != Some(place) {
            self.place = Some(place);
            self.entries.clear();
        }
        let formatting = place.2;
        let mut kept = HashMap::with_capacity(self.entries.len());
        for (id, body) in messages {
            let entry = match self.entries.remove(&id) {
                Some(entry) if entry.body == body => entry,
                Some(_) | None => Entry::new(body, formatting),
            };
            kept.insert(id, entry);
        }
        self.entries = kept;
    }

    /// Kept document of a message of `place`, raw code ranges and
    /// revealed spoilers; `None` if the message has not been seen by
    /// [`Self::sync`] with this text and this setting.
    pub(crate) fn shown(&self, place: Place, id: MessageId, body: &str) -> Option<Kept<'_>> {
        if self.place != Some(place) {
            return None;
        }
        self.entries
            .get(&id)
            .filter(|entry| entry.body == body)
            .map(|entry| Kept {
                document: &entry.document,
                raw_code: &entry.raw_code,
                revealed: &entry.revealed,
            })
    }

    /// Reveals the spoiler of rank `spoiler` of a kept message (F193); a
    /// rank that does not exist does nothing.
    pub(crate) fn reveal(&mut self, id: MessageId, spoiler: usize) {
        if let Some(entry) = self.entries.get_mut(&id)
            && spoiler < spoilers(&entry.document)
        {
            entry.revealed.insert(spoiler);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: u64) -> MessageId {
        MessageId::new(value).unwrap()
    }

    fn place(channel: u64, formatting: ChannelFormatting) -> Place {
        (ServerId(1), ChannelId::new(channel).unwrap(), formatting)
    }

    fn enabled() -> Place {
        place(1, ChannelFormatting::Enabled)
    }

    fn revealed(bodies: &Bodies, place: Place, id: u64, body: &str) -> Vec<usize> {
        bodies
            .shown(place, MessageId::new(id).unwrap(), body)
            .map(|kept| kept.revealed.iter().copied().collect())
            .unwrap_or_default()
    }

    /// The parsing is kept: a second pass returns the same document.
    #[test]
    fn a_document_is_kept_while_its_text_is_unchanged() {
        let mut bodies = Bodies::default();
        bodies.sync(enabled(), [(id(1), "**a**")]);
        let first = Arc::clone(bodies.shown(enabled(), id(1), "**a**").unwrap().document);
        bodies.sync(enabled(), [(id(1), "**a**")]);
        let second = bodies.shown(enabled(), id(1), "**a**").unwrap().document;
        assert!(Arc::ptr_eq(&first, second));
        // A text that has not been seen is not served.
        assert!(bodies.shown(enabled(), id(1), "**b**").is_none());
    }

    /// F198: without formatting, the raw code ranges are read once
    /// and kept with the document; with it, there are none.
    #[test]
    fn raw_code_ranges_are_kept_without_formatting() {
        let body = "a `@bob` b";
        let disabled = place(1, ChannelFormatting::Disabled);
        let mut bodies = Bodies::default();
        bodies.sync(disabled, [(id(1), body)]);
        let first = Arc::clone(bodies.shown(disabled, id(1), body).unwrap().raw_code);
        assert_eq!(first.first(), Some(&(2..8)));
        assert_eq!(first.len(), 1);
        bodies.sync(disabled, [(id(1), body)]);
        let second = bodies.shown(disabled, id(1), body).unwrap().raw_code;
        assert!(Arc::ptr_eq(&first, second));
        bodies.sync(enabled(), [(id(1), body)]);
        assert!(
            bodies
                .shown(enabled(), id(1), body)
                .unwrap()
                .raw_code
                .is_empty()
        );
    }

    /// F193: a click reveals only one spoiler; changing channel,
    /// editing and changing the setting mask them again.
    #[test]
    fn revealed_spoilers_are_forgotten() {
        let body = "||un|| et ||deux||";
        let mut bodies = Bodies::default();
        bodies.sync(enabled(), [(id(1), body), (id(2), body)]);
        bodies.reveal(id(1), 1);
        bodies.reveal(id(1), 7);
        assert_eq!(revealed(&bodies, enabled(), 1, body), [1]);
        assert!(revealed(&bodies, enabled(), 2, body).is_empty());

        // Edit: the document is redone, nothing is revealed.
        bodies.sync(enabled(), [(id(1), "||un|| et ||trois||")]);
        assert!(revealed(&bodies, enabled(), 1, "||un|| et ||trois||").is_empty());

        // Changement de canal, puis retour.
        bodies.reveal(id(1), 0);
        let other = place(2, ChannelFormatting::Enabled);
        bodies.sync(other, []);
        bodies.sync(enabled(), [(id(1), "||un|| et ||trois||")]);
        assert!(revealed(&bodies, enabled(), 1, "||un|| et ||trois||").is_empty());

        // Setting change.
        bodies.reveal(id(1), 0);
        let disabled = place(1, ChannelFormatting::Disabled);
        bodies.sync(disabled, [(id(1), "||un|| et ||trois||")]);
        bodies.reveal(id(1), 0);
        // Without formatting, there is no spoiler to reveal.
        assert!(revealed(&bodies, disabled, 1, "||un|| et ||trois||").is_empty());
        assert!(
            bodies
                .shown(enabled(), id(1), "||un|| et ||trois||")
                .is_none()
        );
    }

    /// A message that vanished from the channel is forgotten.
    #[test]
    fn a_deleted_message_is_purged() {
        let mut bodies = Bodies::default();
        bodies.sync(enabled(), [(id(1), "a"), (id(2), "b")]);
        bodies.sync(enabled(), [(id(2), "b")]);
        assert!(bodies.shown(enabled(), id(1), "a").is_none());
        assert!(bodies.shown(enabled(), id(2), "b").is_some());
    }

    #[test]
    fn spoilers_are_counted_in_every_block() {
        let document = analyse(
            "||a||\n> ||b||\n- ||c|| ||d||\n1. ||e||\n```\n||f||\n```",
            ChannelFormatting::Enabled,
        );
        assert_eq!(spoilers(&document), 5);
    }
}
