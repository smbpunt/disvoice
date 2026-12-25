//! Parsed text of the messages of the displayed channel and revealed spoilers
//! (F190 to F194, F200). The parsing (`crates/text`) is done once per
//! message and kept with it; it is redone only if the message is edited
//! (text, date of edit or spans) or the channel setting changes, never for
//! a rename (F281: the spans are markers in the parsed source,
//! [`marked`]). Revealed spoilers (F193) are kept here, on my side only,
//! and forgotten when I change channel, when the message is edited or
//! when the channel setting changes.

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::sync::Arc;

use disvoice_protocol::{
    ChannelFormatting, ChannelId, ChatMessage, MentionSpans, MessageId, Timestamp, UserId,
};
use disvoice_text::{Block, Document, Line, Piece, code_ranges};

use crate::servers::ServerId;

pub(crate) mod drawn;
pub(crate) mod excerpts;
pub(crate) mod marked;
pub(crate) mod wakes;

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
    /// The messages of the last published screen.
    drawn: drawn::Drawn,
}

/// What an edit changes in a message, and a rename does not: its text as
/// written, its date of edit and the place and identity of its spans.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Version {
    body: String,
    edited_at: Option<Timestamp>,
    spans: Vec<(u64, u64, UserId)>,
}

impl Version {
    fn of(message: &ChatMessage) -> Self {
        Self {
            body: message.content.body_text().to_owned(),
            edited_at: message.edited_at,
            spans: placements(message.content.mention_spans()).collect(),
        }
    }

    /// Is `message` still this version?
    fn is(&self, message: &ChatMessage) -> bool {
        self.body == message.content.body_text()
            && self.edited_at == message.edited_at
            && self
                .spans
                .iter()
                .copied()
                .eq(placements(message.content.mention_spans()))
    }
}

/// Place and identity of each span, without its nickname.
fn placements(spans: &MentionSpans) -> impl Iterator<Item = (u64, u64, UserId)> + '_ {
    spans
        .as_slice()
        .iter()
        .map(|span| (span.start.get(), span.length.get(), span.user_id))
}

#[derive(Debug, Clone)]
struct Entry {
    /// Version parsed, to recognize an edit.
    version: Version,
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
    fn new(message: &ChatMessage, formatting: ChannelFormatting) -> Self {
        let content = &message.content;
        let source = marked::marked(content.body_text(), content.mention_spans());
        let raw_code = match formatting {
            ChannelFormatting::Enabled => Vec::new(),
            ChannelFormatting::Disabled => code_ranges(&source),
        };
        Self {
            version: Version::of(message),
            document: Arc::new(analyse(&source, formatting)),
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
pub(crate) fn spoilers(document: &Document) -> usize {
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
    /// edited message redoes its document and forgets its revealed
    /// spoilers, a vanished message is forgotten.
    pub(crate) fn sync<'a>(
        &mut self,
        place: Place,
        messages: impl IntoIterator<Item = &'a ChatMessage>,
    ) {
        if self.place != Some(place) {
            self.place = Some(place);
            self.entries.clear();
        }
        let formatting = place.2;
        let mut kept = HashMap::with_capacity(self.entries.len());
        for message in messages {
            let entry = match self.entries.remove(&message.id) {
                Some(entry) if entry.version.is(message) => entry,
                Some(_) | None => Entry::new(message, formatting),
            };
            kept.insert(message.id, entry);
        }
        self.entries = kept;
    }

    /// Kept document of a message of `place`, raw code ranges and
    /// revealed spoilers; `None` if the message has not been seen by
    /// [`Self::sync`] in this version and with this setting.
    pub(crate) fn shown(&self, place: Place, message: &ChatMessage) -> Option<Kept<'_>> {
        if self.place != Some(place) {
            return None;
        }
        self.entries
            .get(&message.id)
            .filter(|entry| entry.version.is(message))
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
mod tests;
