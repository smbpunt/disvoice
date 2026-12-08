//! Zone d'écriture du chat : brouillon en texte brut limité à 2 000
//! caractères (F30), modification d'un de ses messages (F33) et liste des
//! pseudos proposés après `@` (F113).

mod mention;

use disvoice_protocol::{MAX_MESSAGE_CHARS, MessageBody, MessageId};

use super::field_text::{FieldText, Revisions};
use crate::i18n::{ChatText, Lang};
use mention::Suggestions;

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
    }

    /// L'interface signale la place du curseur, en octets.
    pub(crate) fn moved(&mut self, caret: usize) {
        self.caret = Some(caret);
    }

    /// Place du curseur, en octets ; la fin du texte si celle connue n'y
    /// tombe pas sur un caractère.
    pub(crate) fn caret(&self) -> usize {
        let text = self.draft.text();
        self.caret
            .filter(|caret| text.is_char_boundary(*caret))
            .unwrap_or(text.len())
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
        self.rewrite(&completed, revisions);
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
        self.suggestions.dismiss();
        self.caret = None;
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
        let outgoing = match self.editing.take() {
            Some(id) => Outgoing::Edit(id, body),
            None => Outgoing::New(body),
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
        self.rewrite(body, revisions);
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

    /// Le canal affiché change : la modification en cours est abandonnée et
    /// le brouillon de ce canal est rendu, pour être gardé à part.
    pub(crate) fn park(&mut self, revisions: &mut Revisions) -> String {
        self.cancel_edit(revisions);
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
mod tests {
    use super::*;

    fn id(value: u64) -> MessageId {
        MessageId::new(value).unwrap()
    }

    #[test]
    fn plain_text_up_to_2000_chars_is_sent_then_cleared() {
        let mut revisions = Revisions::default();
        let mut composer = Composer::default();
        composer.edited("   ".to_owned());
        assert_eq!(composer.take(&mut revisions), None);
        assert_eq!(composer.error(), None);
        composer.edited("é".repeat(MAX_MESSAGE_CHARS));
        let Some(Outgoing::New(body)) = composer.take(&mut revisions) else {
            panic!("message attendu");
        };
        assert_eq!(body.as_str().chars().count(), MAX_MESSAGE_CHARS);
        assert_eq!(composer.draft().text(), "");
    }

    #[test]
    fn too_long_draft_is_kept_with_an_error() {
        let mut revisions = Revisions::default();
        let mut composer = Composer::default();
        composer.edited("a".repeat(MAX_MESSAGE_CHARS + 1));
        assert_eq!(composer.take(&mut revisions), None);
        assert!(composer.error().unwrap().contains("2000"));
        assert_eq!(composer.chars(), MAX_MESSAGE_CHARS + 1);
    }

    /// F188 : l'erreur est gardée telle quelle et écrite dans la langue
    /// affichée.
    #[test]
    fn the_error_follows_the_language() {
        let mut revisions = Revisions::default();
        let mut composer = Composer::default();
        composer.edited("a".repeat(MAX_MESSAGE_CHARS + 1));
        assert_eq!(composer.take(&mut revisions), None);
        assert_eq!(
            composer.error_in(Lang::En).as_deref(),
            Some("Message too long: 2000 characters at most")
        );
        assert!(composer.error_in(Lang::Fr).unwrap().contains("2000"));
    }

    #[test]
    fn editing_sends_the_new_text_for_that_message() {
        let mut revisions = Revisions::default();
        let mut composer = Composer::default();
        composer.start_edit(id(7), "avant", &mut revisions);
        assert_eq!(composer.draft().text(), "avant");
        composer.edited("après".to_owned());
        let outgoing = composer.take(&mut revisions).unwrap();
        assert_eq!(
            outgoing,
            Outgoing::Edit(id(7), MessageBody::new("après").unwrap())
        );
        assert_eq!(composer.editing(), None);
        composer.edited("brouillon".to_owned());
        composer.start_edit(id(8), "x", &mut revisions);
        assert!(composer.cancel_edit(&mut revisions));
        assert!(!composer.cancel_edit(&mut revisions));
        assert_eq!(composer.draft().text(), "brouillon");
        composer.start_edit(id(8), "x", &mut revisions);
        assert!(composer.take(&mut revisions).is_some());
        assert_eq!(composer.draft().text(), "brouillon");
    }

    #[test]
    fn drafts_are_parked_per_channel() {
        let mut revisions = Revisions::default();
        let mut composer = Composer::default();
        composer.edited("pour #a".to_owned());
        composer.start_edit(id(3), "x", &mut revisions);
        assert_eq!(composer.park(&mut revisions), "pour #a");
        assert_eq!((composer.draft().text(), composer.editing()), ("", None));
        composer.unpark("pour #b", &mut revisions);
        assert_eq!(composer.draft().text(), "pour #b");
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    /// F113 : un brouillon réécrit par le modèle (message à modifier,
    /// modification abandonnée, brouillon d'un autre canal) n'ouvre pas la
    /// liste : Entrée envoie au lieu de compléter.
    #[test]
    fn a_rewritten_draft_keeps_the_list_closed() {
        let mut revisions = Revisions::default();
        let candidates = names(&["bob", "bobby"]);
        let mut composer = Composer::default();
        composer.start_edit(id(4), "salut @bob", &mut revisions);
        assert_eq!(composer.proposed(&candidates), None);
        assert!(!composer.accept(None, &candidates, &mut revisions));
        composer.edited("salut @bo".to_owned());
        assert!(composer.proposed(&candidates).is_some());
        composer.cancel_edit(&mut revisions);
        composer.edited("@b".to_owned());
        assert_eq!(composer.park(&mut revisions), "@b");
        composer.unpark("@b", &mut revisions);
        assert_eq!(composer.proposed(&candidates), None);
        assert!(!composer.mentioning());
    }

    /// F113 : la mention complétée est celle devant le curseur, et le
    /// curseur passe après elle ; curseur en début de texte, rien à
    /// compléter.
    #[test]
    fn the_mention_at_the_caret_is_completed() {
        let mut revisions = Revisions::default();
        let candidates = names(&["bob", "carol"]);
        let mut composer = Composer::default();
        composer.edited("@bo et @carol".to_owned());
        composer.moved(0);
        assert_eq!(composer.proposed(&candidates), None);
        composer.moved(3);
        assert!(composer.accept(None, &candidates, &mut revisions));
        assert_eq!(composer.draft().text(), "@bob et @carol");
        assert_eq!(&composer.draft().text()[composer.caret()..], "et @carol");
        // Curseur signalé hors d'un caractère : fin du texte.
        composer.edited("é".to_owned());
        composer.moved(1);
        assert_eq!(composer.caret(), 2);
    }

    #[test]
    fn failed_send_restores_an_empty_draft() {
        let mut revisions = Revisions::default();
        let mut composer = Composer::default();
        let body = MessageBody::new("perdu ?").unwrap();
        composer.restore(&body, &mut revisions);
        assert_eq!(composer.draft().text(), "perdu ?");
        composer.edited("autre".to_owned());
        composer.restore(&body, &mut revisions);
        assert_eq!(composer.draft().text(), "autre");
    }
}
