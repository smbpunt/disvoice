//! Zone d'écriture du chat : brouillon en texte brut limité à 2 000
//! caractères (F30), modification d'un de ses messages (F33), liste des
//! pseudos proposés après `@` (F113), boutons de mise en forme (F195,
//! F196), emoji inséré et complétion `:nom:` (F203, F204), message auquel
//! le brouillon répond (F211).

mod emoji;
mod format;
mod mention;
mod reply;

use std::ops::Range;

use disvoice_protocol::{MAX_MESSAGE_CHARS, MessageBody, MessageId};

use super::field_text::{FieldText, Revisions};
use crate::i18n::{ChatText, Lang};
pub use format::FormatButton;
use mention::Suggestions;
pub(crate) use reply::{ReplyTarget, SentReply};

/// Lignes visibles de la zone d'écriture au plus ; au-delà, elle défile
/// (F197).
pub const COMPOSER_LINES: usize = 8;

/// Pseudos proposés pour la mention en cours de frappe, et le choisi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Proposed<'a> {
    pub(crate) names: Vec<&'a str>,
    pub(crate) selected: usize,
}

/// Flèche dans la liste proposée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Arrow {
    Up,
    Down,
}

/// Ce que l'envoi du brouillon doit produire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outgoing {
    /// Nouveau message.
    New(MessageBody),
    /// Nouveau texte d'un message existant.
    Edit(MessageId, MessageBody),
    /// Nouveau message qui répond à ce message (F211).
    Reply(MessageBody, ReplyTarget),
}

/// Brouillon et mode de la zone d'écriture.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Composer {
    draft: FieldText,
    /// Message en cours de modification.
    editing: Option<MessageId>,
    /// Brouillon mis de côté pendant une modification, rendu après.
    saved: String,
    error: Option<ChatText>,
    suggestions: Suggestions,
    /// Place du curseur dans le brouillon, en octets, signalée par
    /// l'interface ou fixée par une complétion ; `None` : en fin de texte.
    caret: Option<usize>,
    /// Autre bout de la sélection laissée par un bouton de mise en forme,
    /// à reprendre avec le brouillon ; `None` : simple curseur.
    anchor: Option<usize>,
    /// Message auquel le brouillon répond (F211) : la bande, cachée
    /// pendant une modification et rendue après, comme le brouillon.
    reply: Option<ReplyTarget>,
}

impl Composer {
    /// Texte du brouillon.
    pub(crate) fn draft(&self) -> &FieldText {
        &self.draft
    }

    /// Message en cours de modification.
    pub(crate) fn editing(&self) -> Option<MessageId> {
        self.editing
    }

    /// Erreur de validation à afficher, dans la langue de l'interface.
    pub(crate) fn error_in(&self, lang: Lang) -> Option<String> {
        self.error.as_ref().map(|error| error.text(lang))
    }

    /// La même erreur, en français, telle que les tests du module la
    /// vérifient.
    #[cfg(test)]
    fn error(&self) -> Option<String> {
        self.error_in(Lang::Fr)
    }

    /// Nombre de caractères du brouillon.
    pub(crate) fn chars(&self) -> usize {
        self.draft.text().chars().count()
    }

    /// Saisie de l'utilisateur ; le curseur suit en fin de texte jusqu'à ce
    /// que l'interface signale sa place.
    pub(crate) fn edited(&mut self, text: String) {
        self.draft.edited(text);
        self.error = None;
        self.suggestions.reset();
        self.caret = None;
        self.anchor = None;
    }

    /// L'interface signale la place du curseur, en octets.
    pub(crate) fn moved(&mut self, caret: usize) {
        self.caret = Some(caret);
        self.anchor = None;
    }

    /// Place du curseur, en octets ; la fin du texte si celle connue n'y
    /// tombe pas sur un caractère.
    pub(crate) fn caret(&self) -> usize {
        let text = self.draft.text();
        self.caret
            .filter(|caret| text.is_char_boundary(*caret))
            .unwrap_or(text.len())
    }

    /// Autre bout de la sélection à reprendre avec le brouillon, s'il y en
    /// a une et qu'elle tombe sur un caractère.
    pub(crate) fn anchor(&self) -> Option<usize> {
        let text = self.draft.text();
        self.anchor
            .filter(|anchor| text.is_char_boundary(*anchor) && *anchor != self.caret())
    }

    /// Bouton de la barre d'outils ou raccourci (F195, F196), appliqué au
    /// brouillon dont `selection` est sélectionnée : le brouillon est
    /// réécrit, avec la sélection qui en résulte. Rien si le bouton ne
    /// fait rien (sélection hors du brouillon, 2 000 caractères dépassés).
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

    /// Une mention est-elle en cours de frappe, liste non fermée ? Sans
    /// elle, inutile de chercher les pseudos à proposer.
    pub(crate) fn mentioning(&self) -> bool {
        !self.suggestions.dismissed() && mention::typed(self.draft.text(), self.caret()).is_some()
    }

    /// Pseudos proposés parmi `candidates` pour la mention en cours de
    /// frappe devant le curseur ; `None` sans mention en cours, sans pseudo
    /// qui corresponde, pour une mention déjà complète
    /// ([`mention::settled`]) ou après Échap (F113).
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

    /// Flèche haut ou bas : change de pseudo choisi ; `false` sans liste.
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

    /// Entrée, Tab ou clic : le pseudo choisi (ou celui à la place `pick`)
    /// remplace la mention tapée ; `false` sans liste.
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

    /// Le modèle réécrit le brouillon : curseur en fin de texte, liste
    /// fermée jusqu'à la prochaine frappe. Sinon un brouillon repris
    /// (« salut @bob » à modifier, brouillon d'un autre canal) rouvrirait
    /// la liste et la première Entrée compléterait au lieu d'envoyer ; de
    /// même « @jean » complété rouvrirait « Jean Pierre ».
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

    /// Échap : ferme la liste ouverte ; `false` s'il n'y en avait pas.
    pub(crate) fn dismiss(&mut self, candidates: &[String]) -> bool {
        if self.proposed(candidates).is_none() {
            return false;
        }
        self.suggestions.dismiss();
        true
    }

    /// Valide le brouillon et le vide ; `None` s'il est vide ou invalide
    /// (l'erreur est alors affichée et le brouillon gardé).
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
                // La bande attend la fin de la modification (F211).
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

    /// Commence la modification d'un message : son texte devient le
    /// brouillon, le brouillon en cours est mis de côté.
    pub(crate) fn start_edit(&mut self, id: MessageId, body: &str, revisions: &mut Revisions) {
        if self.editing.replace(id).is_none() {
            self.saved = self.draft.text().to_owned();
        }
        self.error = None;
        // Le champ à plusieurs lignes nettoie le texte (`\r`, caractères de
        // contrôle) : le brouillon le suit, pour que les positions que le
        // champ signale tombent au même endroit.
        self.rewrite(&super::text_field::multiline(body), revisions);
    }

    /// Abandonne la modification en cours et rend le brouillon mis de
    /// côté ; `false` s'il n'y en avait pas.
    pub(crate) fn cancel_edit(&mut self, revisions: &mut Revisions) -> bool {
        if self.editing.take().is_none() {
            return false;
        }
        self.error = None;
        let saved = std::mem::take(&mut self.saved);
        self.rewrite(&saved, revisions);
        true
    }

    /// Le canal affiché change : la modification en cours est abandonnée,
    /// la bande de réponse disparaît (F211) et le brouillon de ce canal est
    /// rendu, pour être gardé à part.
    pub(crate) fn park(&mut self, revisions: &mut Revisions) -> String {
        self.cancel_edit(revisions);
        self.reply = None;
        self.error = None;
        let text = self.draft.text().to_owned();
        self.rewrite("", revisions);
        text
    }

    /// Reprend le brouillon gardé du canal qui s'affiche.
    pub(crate) fn unpark(&mut self, text: &str, revisions: &mut Revisions) {
        self.rewrite(text, revisions);
    }

    /// Rend au brouillon le texte d'un envoi échoué, s'il est resté vide.
    pub(crate) fn restore(&mut self, body: &MessageBody, revisions: &mut Revisions) {
        if self.editing.is_none() && self.draft.text().is_empty() {
            self.rewrite(body.as_str(), revisions);
        }
    }
}

fn invalid_reason(text: &str) -> ChatText {
    if text.chars().count() > MAX_MESSAGE_CHARS {
        ChatText::TooLong
    } else {
        ChatText::ControlChar
    }
}

#[cfg(test)]
mod tests;
