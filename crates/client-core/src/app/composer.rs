//! Zone d'écriture du chat : brouillon en texte brut limité à 2 000
//! caractères (F30) et modification d'un de ses messages (F33).

use disvoice_protocol::{MAX_MESSAGE_CHARS, MessageBody, MessageId};

use super::field_text::{FieldText, Revisions};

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
    error: Option<String>,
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

    /// Erreur de validation à afficher.
    pub(crate) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Nombre de caractères du brouillon.
    pub(crate) fn chars(&self) -> usize {
        self.draft.text().chars().count()
    }

    /// Saisie de l'utilisateur.
    pub(crate) fn edited(&mut self, text: String) {
        self.draft.edited(text);
        self.error = None;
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
        self.draft.write(&saved, revisions);
        Some(outgoing)
    }

    /// Commence la modification d'un message : son texte devient le
    /// brouillon, le brouillon en cours est mis de côté.
    pub(crate) fn start_edit(&mut self, id: MessageId, body: &str, revisions: &mut Revisions) {
        if self.editing.replace(id).is_none() {
            self.saved = self.draft.text().to_owned();
        }
        self.error = None;
        self.draft.write(body, revisions);
    }

    /// Abandonne la modification en cours et rend le brouillon mis de
    /// côté ; `false` s'il n'y en avait pas.
    pub(crate) fn cancel_edit(&mut self, revisions: &mut Revisions) -> bool {
        if self.editing.take().is_none() {
            return false;
        }
        self.error = None;
        let saved = std::mem::take(&mut self.saved);
        self.draft.write(&saved, revisions);
        true
    }

    /// Le canal affiché change : la modification en cours est abandonnée et
    /// le brouillon de ce canal est rendu, pour être gardé à part.
    pub(crate) fn park(&mut self, revisions: &mut Revisions) -> String {
        self.cancel_edit(revisions);
        self.error = None;
        let text = self.draft.text().to_owned();
        self.draft.write("", revisions);
        text
    }

    /// Reprend le brouillon gardé du canal qui s'affiche.
    pub(crate) fn unpark(&mut self, text: &str, revisions: &mut Revisions) {
        self.draft.write(text, revisions);
    }

    /// Rend au brouillon le texte d'un envoi échoué, s'il est resté vide.
    pub(crate) fn restore(&mut self, body: &MessageBody, revisions: &mut Revisions) {
        if self.editing.is_none() && self.draft.text().is_empty() {
            self.draft.write(body.as_str(), revisions);
        }
    }
}

fn invalid_reason(text: &str) -> String {
    if text.chars().count() > MAX_MESSAGE_CHARS {
        format!("Message trop long : {MAX_MESSAGE_CHARS} caractères au plus")
    } else {
        "Caractère de contrôle interdit dans le message".to_owned()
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
