//! Excerpts of the open results (F193, F222): drawn by `crates/text`
//! (`search_excerpt`) from the marked source (F281, `bodies::marked`)
//! parsed according to the setting of its channel (F200), found words
//! highlighted except in a hidden spoiler; kept as long as the source and
//! the setting do not change (a rename changes neither), so that the
//! screen parses nothing.

use std::borrow::Cow;
use std::collections::HashMap;

use disvoice_protocol::{ChannelFormatting, ChatMessage, MessageContent, MessageId, PreviewTitle};
use disvoice_text::{Excerpt, Query, search_excerpt};

use super::super::bodies::analyse;
use super::super::bodies::marked::marked;
use crate::state::ServerState;
use crate::state::shown::{NO_SPANS, written};

/// Excerpt of each result, with the text and the setting it comes from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SearchExcerpts {
    kept: HashMap<MessageId, Kept>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Kept {
    body: String,
    formatting: ChannelFormatting,
    excerpt: Excerpt,
}

impl SearchExcerpts {
    /// Updates the excerpts for these results: only the new,
    /// the edited and those whose channel changed setting are
    /// parsed. A result of an unknown channel has no excerpt.
    pub(crate) fn sync<'a>(
        &mut self,
        query: &Query,
        messages: impl Iterator<Item = &'a ChatMessage>,
        state: &ServerState,
    ) {
        let mut kept = HashMap::with_capacity(self.kept.len());
        for message in messages {
            let Some(formatting) = formatting(state, message) else {
                continue;
            };
            let (body, formatting) = source(&message.content, formatting);
            let entry = match self.kept.remove(&message.id) {
                Some(entry) if *entry.body == *body && entry.formatting == formatting => entry,
                Some(_) | None => Kept {
                    excerpt: search_excerpt(query, &analyse(&body, formatting)),
                    body: body.into_owned(),
                    formatting,
                },
            };
            kept.insert(message.id, entry);
        }
        self.kept = kept;
    }

    /// Excerpt of a result, if it was drawn.
    pub(crate) fn get(&self, id: MessageId) -> Option<&Excerpt> {
        self.kept.get(&id).map(|entry| &entry.excerpt)
    }
}

/// What is searched in a message, and how it is parsed: the title of the note
/// of a playback has no formatting, whatever its channel (F539).
fn source(
    content: &MessageContent,
    formatting: ChannelFormatting,
) -> (Cow<'_, str>, ChannelFormatting) {
    match content {
        MessageContent::Text(_) => {
            let (body, spans) = written(content);
            (marked(body, spans), formatting)
        }
        MessageContent::Playback(note) => {
            let title = note.title().map_or("", PreviewTitle::as_str);
            let title = marked(title, &NO_SPANS);
            (title, ChannelFormatting::Disabled)
        }
        MessageContent::Unknown => (Cow::Borrowed(""), ChannelFormatting::Disabled),
    }
}

/// Formatting setting of a message's channel.
fn formatting(state: &ServerState, message: &ChatMessage) -> Option<ChannelFormatting> {
    state
        .channel(message.channel_id)
        .map(|channel| channel.formatting)
}
