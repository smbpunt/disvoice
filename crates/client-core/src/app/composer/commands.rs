//! The commands in the writing area (F514, F529): the draft read as one, and
//! the list offered after `!`, handled like that of the nicknames.

use super::super::field_text::Revisions;
use super::command::{self, ChatCommand, CommandFault, CommandWord};
use super::{Arrow, Composer};
use crate::i18n::Translated;

/// Commands offered for the word being typed, and the chosen one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CommandsProposed {
    pub(crate) words: Vec<CommandWord>,
    pub(crate) selected: usize,
}

impl Composer {
    /// The draft as a command; `None` for an ordinary message, which an edit
    /// and a reply always are.
    pub(crate) fn command(&self) -> Option<Result<ChatCommand, CommandFault>> {
        self.may_command()
            .then(|| command::read(self.draft.text()))
            .flatten()
    }

    /// Nothing is written, nor being edited or answered: Enter would do
    /// nothing here.
    pub(crate) fn is_idle(&self) -> bool {
        self.may_command() && self.draft.text().is_empty()
    }

    fn may_command(&self) -> bool {
        self.editing.is_none() && self.reply.is_none()
    }

    /// Commands among `offered` for the word being typed; `None` without any,
    /// or after Escape.
    pub(crate) fn commands_proposed(&self, offered: &[CommandWord]) -> Option<CommandsProposed> {
        if self.suggestions.dismissed() || !self.may_command() {
            return None;
        }
        let words = command::proposed(self.draft.text(), self.caret(), offered);
        let selected = self.suggestions.selected(words.len());
        (!words.is_empty()).then_some(CommandsProposed { words, selected })
    }

    /// Arrow in the list of the commands; `false` without a list.
    pub(crate) fn command_arrow(&mut self, arrow: Arrow, offered: &[CommandWord]) -> bool {
        let Some(list) = self.commands_proposed(offered) else {
            return false;
        };
        match arrow {
            Arrow::Up => self.suggestions.previous(list.words.len()),
            Arrow::Down => self.suggestions.next(list.words.len()),
        }
        true
    }

    /// Enter, Tab or click: the chosen command (or the one at place `pick`)
    /// replaces the typed word; `false` without a list.
    pub(crate) fn command_accept(
        &mut self,
        pick: Option<usize>,
        offered: &[CommandWord],
        revisions: &mut Revisions,
    ) -> bool {
        let Some(list) = self.commands_proposed(offered) else {
            return false;
        };
        let Some(chosen) = list.words.get(pick.unwrap_or(list.selected)) else {
            return false;
        };
        let (text, caret) = command::complete(self.draft.text(), *chosen);
        self.rewrite_for_user(&text, revisions);
        self.caret = Some(caret);
        true
    }

    /// Escape: closes the list of the commands; `false` if there was none.
    pub(crate) fn command_dismiss(&mut self, offered: &[CommandWord]) -> bool {
        let open = self.commands_proposed(offered).is_some();
        if open {
            self.suggestions.dismiss();
        }
        open
    }

    /// The command was not sent: its text stays, `why` under it.
    pub(crate) fn command_refused(&mut self, why: Translated) {
        self.error = Some(why);
    }

    /// The command left: its text goes, and is given back to be kept until
    /// the request is known to be on its way.
    pub(crate) fn command_sent(&mut self, revisions: &mut Revisions) -> String {
        self.error = None;
        let text = self.draft.text().to_owned();
        self.rewrite("", revisions);
        text
    }

    /// Gives back a text that did not leave, unless something was typed
    /// meanwhile.
    pub(crate) fn give_back_text(&mut self, text: &str, revisions: &mut Revisions) {
        if self.editing.is_none() && self.draft.text().is_empty() {
            self.rewrite(text, revisions);
        }
    }
}
