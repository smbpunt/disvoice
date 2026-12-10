//! Emojis in the writing area, in pure logic: insertion at the cursor
//! place (F203) and `:name:` completion (F204).
//!
//! The completion starts from the last `:` before the cursor, at the start of the text
//! or after a blank, outside code when the channel has formatting
//! (`text::code_ranges`; without formatting there is no code, F200),
//! followed by at least two characters of a name (letters, digits, `_`, `+`,
//! `-`). "10:10" therefore opens nothing, nor does an already closed `:name:`, which stays
//! text. The chosen emoji replaces what was typed: the message
//! contains the emoji, never its name.

use std::ops::Range;

use disvoice_protocol::{ChannelFormatting, Emoji, MAX_MESSAGE_CHARS};

use super::super::emoji::{Entry, find};
use super::super::field_text::Revisions;
use super::{Arrow, Composer};

/// Emojis offered at a time, like the nicknames (F113).
pub(crate) const MAX_PROPOSED: usize = 8;

/// Characters typed at most after the `:`: beyond that, it is no longer a name.
const MAX_NAME_CHARS: usize = 32;

/// Emojis offered for the name being typed, and the chosen one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EmojiProposed {
    pub(crate) entries: Vec<Entry>,
    pub(crate) selected: usize,
}

/// Name being typed: place of the `:` (in bytes) and what follows it
/// up to the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Typed<'a> {
    pub(crate) colon: usize,
    pub(crate) name: &'a str,
}

/// Name being typed just before `caret`, outside the `code` ranges.
pub(crate) fn typed<'a>(draft: &'a str, caret: usize, code: &[Range<usize>]) -> Option<Typed<'a>> {
    let before = draft.get(..caret)?;
    let colon = before.rfind(':')?;
    let name = &before[colon + 1..];
    let count = name.chars().count();
    let named = (2..=MAX_NAME_CHARS).contains(&count) && name.chars().all(name_char);
    let blank = before[..colon]
        .chars()
        .next_back()
        .is_none_or(char::is_whitespace);
    let in_code = code.iter().any(|range| range.contains(&colon));
    (named && blank && !in_code).then_some(Typed { colon, name })
}

fn name_char(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '_' | '+' | '-')
}

/// Draft where the emoji replaces the typed name, and the cursor place,
/// just after the emoji; `None` beyond 2,000 characters.
pub(crate) fn complete(draft: &str, typed: Typed<'_>, emoji: Emoji) -> Option<(String, usize)> {
    let end = typed.colon + 1 + typed.name.len();
    replace(draft, typed.colon..end, emoji)
}

/// Draft where the emoji is inserted at `caret`, and the cursor place;
/// `None` beyond 2,000 characters or outside the text.
pub(crate) fn insert(draft: &str, caret: usize, emoji: Emoji) -> Option<(String, usize)> {
    replace(draft, caret..caret, emoji)
}

fn replace(draft: &str, range: Range<usize>, emoji: Emoji) -> Option<(String, usize)> {
    let (head, tail) = (draft.get(..range.start)?, draft.get(range.end..)?);
    let text = format!("{head}{}{tail}", emoji.as_str());
    let fits = text.chars().count() <= MAX_MESSAGE_CHARS;
    fits.then(|| (text, range.start + emoji.as_str().len()))
}

impl Composer {
    /// Code ranges of the draft, if there is code in this channel.
    fn code(&self, formatting: ChannelFormatting) -> Vec<Range<usize>> {
        match formatting {
            ChannelFormatting::Enabled => disvoice_text::code_ranges(self.draft.text()),
            ChannelFormatting::Disabled => Vec::new(),
        }
    }

    /// Emojis offered for the name being typed before the cursor;
    /// `None` without a name in progress, without a matching emoji or after Escape
    /// (F204).
    pub(crate) fn emoji_proposed(&self, formatting: ChannelFormatting) -> Option<EmojiProposed> {
        if self.suggestions.dismissed() {
            return None;
        }
        let code = self.code(formatting);
        let typed = typed(self.draft.text(), self.caret(), &code)?;
        let entries = find(typed.name, MAX_PROPOSED);
        let selected = self.suggestions.selected(entries.len());
        (!entries.is_empty()).then_some(EmojiProposed { entries, selected })
    }

    /// Up or down arrow in the emoji list; `false` without a list.
    pub(crate) fn emoji_arrow(&mut self, arrow: Arrow, formatting: ChannelFormatting) -> bool {
        let Some(count) = self
            .emoji_proposed(formatting)
            .map(|list| list.entries.len())
        else {
            return false;
        };
        match arrow {
            Arrow::Up => self.suggestions.previous(count),
            Arrow::Down => self.suggestions.next(count),
        }
        true
    }

    /// Enter, Tab or click: the chosen emoji (or the one at place `pick`)
    /// replaces the typed name; `false` without a list.
    pub(crate) fn emoji_accept(
        &mut self,
        pick: Option<usize>,
        formatting: ChannelFormatting,
        revisions: &mut Revisions,
    ) -> bool {
        let Some(list) = self.emoji_proposed(formatting) else {
            return false;
        };
        let Some(entry) = list.entries.get(pick.unwrap_or(list.selected)) else {
            return false;
        };
        let code = self.code(formatting);
        let draft = self.draft.text();
        let completed =
            typed(draft, self.caret(), &code).and_then(|typed| complete(draft, typed, entry.emoji));
        match completed {
            Some((text, caret)) => {
                self.rewrite_for_user(&text, revisions);
                self.caret = Some(caret);
            }
            // Too long: the list closes, the name stays as is.
            None => self.suggestions.dismiss(),
        }
        true
    }

    /// Escape: closes the emoji list; `false` if there was none.
    pub(crate) fn emoji_dismiss(&mut self, formatting: ChannelFormatting) -> bool {
        if self.emoji_proposed(formatting).is_none() {
            return false;
        }
        self.suggestions.dismiss();
        true
    }

    /// Emoji chosen in the picker: inserted at the cursor place
    /// (F203), the cursor just after it. Nothing beyond 2,000
    /// characters, like a formatting button.
    pub(crate) fn insert_emoji(&mut self, emoji: Emoji, revisions: &mut Revisions) -> bool {
        let Some((text, caret)) = insert(self.draft.text(), self.caret(), emoji) else {
            return false;
        };
        self.rewrite_for_user(&text, revisions);
        self.error = None;
        self.caret = Some(caret);
        true
    }
}

#[cfg(test)]
mod tests;
