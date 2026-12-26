//! Chat writing area: plain-text draft limited to 2,000
//! characters (F30), editing one of one's messages (F33), list of
//! nicknames offered after `@` (F113), formatting buttons (F195,
//! F196), inserted emoji and `:name:` completion (F203, F204), message the
//! draft replies to (F211), commands for the music and videos (F514).

pub(crate) mod command;
mod commands;
mod emoji;
mod format;
mod mention;
mod reply;

use std::ops::Range;

use disvoice_protocol::{MAX_MESSAGE_CHARS, MessageBody, MessageId};

use super::field_text::{FieldText, Revisions};
use crate::i18n::{ChatText, Lang, Translated};
pub use format::FormatButton;
use mention::Suggestions;
pub(crate) use reply::{ReplyTarget, SentReply};

/// Visible lines of the writing area at most; beyond that, it scrolls
/// (F197).
pub const COMPOSER_LINES: usize = 8;

/// Nicknames offered for the mention being typed, and the chosen one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Proposed<'a> {
    pub(crate) names: Vec<&'a str>,
    pub(crate) selected: usize,
}

/// Arrow in the offered list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Arrow {
    Up,
    Down,
}

/// What sending the draft must produce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outgoing {
    /// Nouveau message.
    New(MessageBody),
    /// New text of an existing message.
    Edit(MessageId, MessageBody),
    /// New message that replies to this message (F211).
    Reply(MessageBody, ReplyTarget),
}

/// Draft of a message with files, its text possibly empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FilesDraft {
    /// New message, replying or not (F211).
    New(Option<MessageBody>, Option<ReplyTarget>),
    /// New text of a message being edited.
    Edit(MessageId, Option<MessageBody>),
}

/// Draft and mode of the writing area.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Composer {
    draft: FieldText,
    /// Message en cours de modification.
    editing: Option<MessageId>,
    /// Draft set aside during an edit, given back afterwards.
    saved: String,
    error: Option<Translated>,
    suggestions: Suggestions,
    /// Cursor position in the draft, in bytes, reported by
    /// the interface or set by a completion; `None`: at the end of the text.
    caret: Option<usize>,
    /// Other end of the selection left by a formatting button,
    /// to restore with the draft; `None`: simple cursor.
    anchor: Option<usize>,
    /// Message the draft replies to (F211): the strip, hidden
    /// during an edit and restored afterwards, like the draft.
    reply: Option<ReplyTarget>,
}

impl Composer {
    /// Text of the draft.
    pub(crate) fn draft(&self) -> &FieldText {
        &self.draft
    }

    /// Message en cours de modification.
    pub(crate) fn editing(&self) -> Option<MessageId> {
        self.editing
    }

    /// Validation error to display, in the interface language.
    pub(crate) fn error_in(&self, lang: Lang) -> Option<String> {
        let error = self.error.as_ref()?;
        Some(error.text(lang).to_owned())
    }

    /// The same error, in French, as the module's tests
    /// check it.
    #[cfg(test)]
    fn error(&self) -> Option<String> {
        self.error_in(Lang::Fr)
    }

    /// Number of characters of the draft.
    pub(crate) fn chars(&self) -> usize {
        self.draft.text().chars().count()
    }

    /// User input; the cursor follows at the end of the text until
    /// the interface reports its place.
    pub(crate) fn edited(&mut self, text: String) {
        self.draft.edited(text);
        self.error = None;
        self.suggestions.reset();
        self.caret = None;
        self.anchor = None;
    }

    /// The interface reports the cursor place, in bytes.
    pub(crate) fn moved(&mut self, caret: usize) {
        self.caret = Some(caret);
        self.anchor = None;
    }

    /// Cursor place, in bytes; the end of the text if the known one
    /// does not fall on a character.
    pub(crate) fn caret(&self) -> usize {
        let text = self.draft.text();
        self.caret
            .filter(|caret| text.is_char_boundary(*caret))
            .unwrap_or(text.len())
    }

    /// Other end of the selection to restore with the draft, if there is one
    /// and it falls on a character.
    pub(crate) fn anchor(&self) -> Option<usize> {
        let text = self.draft.text();
        self.anchor
            .filter(|anchor| text.is_char_boundary(*anchor) && *anchor != self.caret())
    }

    /// Toolbar button or shortcut (F195, F196), applied to the
    /// draft whose `selection` is selected: the draft is
    /// rewritten, with the resulting selection. Nothing if the button
    /// does nothing (selection outside the draft, 2,000 characters exceeded).
    pub(crate) fn format(
        &mut self,
        button: FormatButton,
        selection: Range<usize>,
        revisions: &mut Revisions,
    ) {
        let Some(formatted) = format::apply(self.draft.text(), selection, button) else {
            return;
        };
        self.rewrite_for_user(&formatted.text, revisions);
        self.error = None;
        self.caret = Some(formatted.selection.end);
        self.anchor = Some(formatted.selection.start);
    }

    /// Is a mention being typed, list not closed? Without
    /// one, no need to look for nicknames to offer.
    pub(crate) fn mentioning(&self) -> bool {
        !self.suggestions.dismissed() && mention::typed(self.draft.text(), self.caret()).is_some()
    }

    /// Nicknames offered among `candidates` for the mention being
    /// typed before the cursor; `None` without a mention in progress, without a nickname
    /// that matches, for an already complete mention
    /// ([`mention::settled`]) or after Escape (F113).
    pub(crate) fn proposed<'a>(&self, candidates: &'a [String]) -> Option<Proposed<'a>> {
        if self.suggestions.dismissed() {
            return None;
        }
        let typed = mention::typed(self.draft.text(), self.caret())?;
        if mention::settled(candidates, typed.text) {
            return None;
        }
        let names = mention::filter(candidates, typed.text);
        let selected = self.suggestions.selected(names.len());
        (!names.is_empty()).then_some(Proposed { names, selected })
    }

    /// Up or down arrow: changes the chosen nickname; `false` without a list.
    pub(crate) fn arrow(&mut self, arrow: Arrow, candidates: &[String]) -> bool {
        let Some(count) = self.proposed(candidates).map(|list| list.names.len()) else {
            return false;
        };
        match arrow {
            Arrow::Up => self.suggestions.previous(count),
            Arrow::Down => self.suggestions.next(count),
        }
        true
    }

    /// Enter, Tab or click: the chosen nickname (or the one at place `pick`)
    /// replaces the typed mention; `false` without a list.
    pub(crate) fn accept(
        &mut self,
        pick: Option<usize>,
        candidates: &[String],
        revisions: &mut Revisions,
    ) -> bool {
        let Some(list) = self.proposed(candidates) else {
            return false;
        };
        let index = pick.unwrap_or(list.selected);
        let draft = self.draft.text();
        let typed = mention::typed(draft, self.caret());
        let (Some(typed), Some(name)) = (typed, list.names.get(index)) else {
            return false;
        };
        let (completed, caret) = mention::complete(draft, typed, name);
        self.rewrite_for_user(&completed, revisions);
        self.caret = Some(caret);
        true
    }

    /// The model rewrites the draft: cursor at the end of the text, list
    /// closed until the next keystroke. Otherwise a restored draft
    /// ("hi @bob" to edit, draft from another channel) would reopen
    /// the list and the first Enter would complete instead of sending; in the
    /// same way a completed "@jean" would reopen "Jean Pierre".
    fn rewrite(&mut self, text: &str, revisions: &mut Revisions) {
        self.draft.write(text, revisions);
        self.rewritten();
    }

    /// Like [`Self::rewrite`], for a change the user asked for (toolbar
    /// button, completion, emoji): the field can undo it (F225).
    fn rewrite_for_user(&mut self, text: &str, revisions: &mut Revisions) {
        self.draft.write_edit(text, revisions);
        self.rewritten();
    }

    fn rewritten(&mut self) {
        self.suggestions.dismiss();
        self.caret = None;
        self.anchor = None;
    }

    /// Escape: closes the open list; `false` if there was none.
    pub(crate) fn dismiss(&mut self, candidates: &[String]) -> bool {
        if self.proposed(candidates).is_none() {
            return false;
        }
        self.suggestions.dismiss();
        true
    }

    /// Validates the draft and empties it; `None` if it is empty or invalid
    /// (the error is then displayed and the draft kept).
    pub(crate) fn take(&mut self, revisions: &mut Revisions) -> Option<Outgoing> {
        let text = self.draft.text();
        if text.trim().is_empty() {
            return None;
        }
        let body = match MessageBody::new(text) {
            Ok(body) => body,
            Err(_) => {
                self.error = Some(invalid_reason(text));
                return None;
            }
        };
        let outgoing = match (self.editing.take(), self.reply.take()) {
            (Some(id), reply) => {
                // The strip waits for the end of the edit (F211).
                self.reply = reply;
                Outgoing::Edit(id, body)
            }
            (None, Some(target)) => Outgoing::Reply(body, target),
            (None, None) => Outgoing::New(body),
        };
        let saved = std::mem::take(&mut self.saved);
        self.rewrite(&saved, revisions);
        Some(outgoing)
    }

    /// Like [`Self::take`], for a message with files: the text may be
    /// empty (F30, F238). `None` if the text is invalid (the error is
    /// displayed and the draft kept).
    pub(crate) fn take_with_files(&mut self, revisions: &mut Revisions) -> Option<FilesDraft> {
        let text = self.draft.text();
        let body = if text.trim().is_empty() {
            None
        } else {
            match MessageBody::new(text) {
                Ok(body) => Some(body),
                Err(_) => {
                    self.error = Some(invalid_reason(text));
                    return None;
                }
            }
        };
        let taken = match self.editing.take() {
            Some(id) => FilesDraft::Edit(id, body),
            None => FilesDraft::New(body, self.reply.take()),
        };
        let saved = std::mem::take(&mut self.saved);
        self.rewrite(&saved, revisions);
        Some(taken)
    }

    /// Starts editing a message: its text becomes the
    /// draft, the current draft is set aside.
    pub(crate) fn start_edit(&mut self, id: MessageId, body: &str, revisions: &mut Revisions) {
        if self.editing.replace(id).is_none() {
            self.saved = self.draft.text().to_owned();
        }
        self.error = None;
        // The multi-line field cleans the text (`\r`, control
        // characters): the draft follows it, so that the positions the
        // field reports fall in the same place.
        self.rewrite(&super::text_field::multiline(body), revisions);
    }

    /// Abandons the current edit and gives back the draft set aside;
    /// `false` if there was none.
    pub(crate) fn cancel_edit(&mut self, revisions: &mut Revisions) -> bool {
        if self.editing.take().is_none() {
            return false;
        }
        self.error = None;
        let saved = std::mem::take(&mut self.saved);
        self.rewrite(&saved, revisions);
        true
    }

    /// The displayed channel changes: the current edit is abandoned,
    /// the reply strip disappears (F211) and this channel's draft is
    /// given back, to be kept apart.
    pub(crate) fn park(&mut self, revisions: &mut Revisions) -> String {
        self.cancel_edit(revisions);
        self.reply = None;
        self.error = None;
        let text = self.draft.text().to_owned();
        self.rewrite("", revisions);
        text
    }

    /// Restores the kept draft of the displayed channel.
    pub(crate) fn unpark(&mut self, text: &str, revisions: &mut Revisions) {
        self.rewrite(text, revisions);
    }

    /// Text of a send with files that did not go through (F237): back
    /// before what was typed meanwhile; during an edit, into the draft
    /// that comes back after it.
    pub(crate) fn give_back(&mut self, body: &MessageBody, revisions: &mut Revisions) {
        if self.editing.is_some() {
            self.saved = before(body.as_str(), &self.saved);
        } else {
            let text = before(body.as_str(), self.draft.text());
            self.rewrite(&text, revisions);
        }
    }

    /// Gives back to the draft the text of a failed send, if it stayed empty.
    pub(crate) fn restore(&mut self, body: &MessageBody, revisions: &mut Revisions) {
        self.give_back_text(body.as_str(), revisions);
    }
}

/// A text given back, before what was typed meanwhile (nothing is lost).
pub(crate) fn before(given_back: &str, typed: &str) -> String {
    if typed.is_empty() {
        given_back.to_owned()
    } else {
        format!("{given_back}\n{typed}")
    }
}

fn invalid_reason(text: &str) -> Translated {
    let reason = if text.chars().count() > MAX_MESSAGE_CHARS {
        ChatText::TooLong
    } else {
        ChatText::ControlChar
    };
    Translated::new(|lang| reason.text(lang))
}

#[cfg(test)]
mod tests;
