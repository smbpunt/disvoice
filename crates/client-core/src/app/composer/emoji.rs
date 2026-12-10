//! Emojis dans la zone d'écriture, en logique pure : insertion à la place
//! du curseur (F203) et complétion `:nom:` (F204).
//!
//! La complétion part du dernier `:` avant le curseur, en début de texte
//! ou après un blanc, hors du code quand le canal a la mise en forme
//! (`text::code_ranges` ; sans mise en forme il n'y a pas de code, F200),
//! suivi d'au moins deux caractères d'un nom (lettres, chiffres, `_`, `+`,
//! `-`). « 10:10 » n'ouvre donc rien, ni un `:nom:` déjà fermé, qui reste
//! du texte. L'emoji choisi remplace ce qui a été tapé : le message
//! contient l'emoji, jamais son nom.

use std::ops::Range;

use disvoice_protocol::{ChannelFormatting, Emoji, MAX_MESSAGE_CHARS};

use super::super::emoji::{Entry, find};
use super::super::field_text::Revisions;
use super::{Arrow, Composer};

/// Emojis proposés à la fois, comme les pseudos (F113).
pub(crate) const MAX_PROPOSED: usize = 8;

/// Caractères tapés au plus après le `:` : au-delà, ce n'est plus un nom.
const MAX_NAME_CHARS: usize = 32;

/// Emojis proposés pour le nom en cours de frappe, et le choisi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EmojiProposed {
    pub(crate) entries: Vec<Entry>,
    pub(crate) selected: usize,
}

/// Nom en cours de frappe : place du `:` (en octets) et ce qui le suit
/// jusqu'au curseur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Typed<'a> {
    pub(crate) colon: usize,
    pub(crate) name: &'a str,
}

/// Nom en cours de frappe juste avant `caret`, hors des plages de `code`.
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

/// Brouillon où l'emoji remplace le nom tapé, et la place du curseur,
/// juste après l'emoji ; `None` au-delà de 2 000 caractères.
pub(crate) fn complete(draft: &str, typed: Typed<'_>, emoji: Emoji) -> Option<(String, usize)> {
    let end = typed.colon + 1 + typed.name.len();
    replace(draft, typed.colon..end, emoji)
}

/// Brouillon où l'emoji est inséré à `caret`, et la place du curseur ;
/// `None` au-delà de 2 000 caractères ou hors du texte.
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
    /// Plages de code du brouillon, s'il y a du code dans ce canal.
    fn code(&self, formatting: ChannelFormatting) -> Vec<Range<usize>> {
        match formatting {
            ChannelFormatting::Enabled => disvoice_text::code_ranges(self.draft.text()),
            ChannelFormatting::Disabled => Vec::new(),
        }
    }

    /// Emojis proposés pour le nom en cours de frappe devant le curseur ;
    /// `None` sans nom en cours, sans emoji qui corresponde ou après Échap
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

    /// Flèche haut ou bas dans la liste des emojis ; `false` sans liste.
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

    /// Entrée, Tab ou clic : l'emoji choisi (ou celui à la place `pick`)
    /// remplace le nom tapé ; `false` sans liste.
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
            // Trop long : la liste se ferme, le nom reste tel quel.
            None => self.suggestions.dismiss(),
        }
        true
    }

    /// Échap : ferme la liste des emojis ; `false` s'il n'y en avait pas.
    pub(crate) fn emoji_dismiss(&mut self, formatting: ChannelFormatting) -> bool {
        if self.emoji_proposed(formatting).is_none() {
            return false;
        }
        self.suggestions.dismiss();
        true
    }

    /// Emoji choisi dans le sélecteur : inséré à la place du curseur
    /// (F203), le curseur juste après lui. Rien au-delà de 2 000
    /// caractères, comme un bouton de mise en forme.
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
