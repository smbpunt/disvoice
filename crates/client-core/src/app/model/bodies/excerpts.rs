//! One-line excerpts (F193), drawn by `crates/text` from the marked source
//! (F281, [`super::marked`]: each span a marker, its `@nickname` put back
//! by the screen) parsed according to the channel setting (F200). Those of
//! the pinned messages of the open list (F218) and of the quoted messages
//! of the thread (F212) are kept as long as the source and the setting do
//! not change (a rename changes neither), so that the screen parses
//! nothing; those of "Talking about you" (F170), three at most, are drawn
//! at display time.

use std::borrow::Cow;
use std::collections::HashMap;

use disvoice_protocol::{ChannelFormatting, MessageId};
use disvoice_text::Excerpt;

use super::analyse;

/// Excerpt of a marked source according to the setting of its channel,
/// spoilers hidden (F193, F200, F281).
pub(crate) fn excerpt(body: &str, formatting: ChannelFormatting) -> Excerpt {
    disvoice_text::excerpt(&analyse(body, formatting))
}

/// Excerpt of each message, with the text it comes from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Excerpts {
    formatting: Option<ChannelFormatting>,
    kept: HashMap<MessageId, (String, Excerpt)>,
}

impl Excerpts {
    /// Updates the excerpts for these messages, by identifier and marked
    /// source (a message can come back several times): only the new or
    /// edited ones are parsed, all of them if the setting changed.
    pub(crate) fn sync<'a>(
        &mut self,
        formatting: ChannelFormatting,
        messages: impl IntoIterator<Item = (MessageId, Cow<'a, str>)>,
    ) {
        if self.formatting != Some(formatting) {
            self.formatting = Some(formatting);
            self.kept.clear();
        }
        let mut kept = HashMap::with_capacity(self.kept.len());
        for (id, body) in messages {
            if kept.contains_key(&id) {
                continue;
            }
            let entry = match self.kept.remove(&id) {
                Some((text, excerpt)) if *text == *body => (text, excerpt),
                Some(_) | None => {
                    let excerpt = excerpt(&body, formatting);
                    (body.into_owned(), excerpt)
                }
            };
            kept.insert(id, entry);
        }
        self.kept = kept;
    }

    /// Excerpt of a message, if it was drawn.
    pub(crate) fn get(&self, id: MessageId) -> Option<&Excerpt> {
        self.kept.get(&id).map(|(_, excerpt)| excerpt)
    }
}
