//! Message auquel le brouillon répond (F211) : la bande « Réponse à
//! {pseudo} », posée par « Répondre », annulée par son bouton ou Échap,
//! retirée quand le message visé est supprimé (le brouillon reste) et au
//! changement de canal ([`Composer::park`]). Pendant la modification d'un
//! message, elle est cachée et revient avec le brouillon.

use disvoice_protocol::{ChannelId, MessageBody, MessageId};

use super::Composer;
use crate::app::field_text::Revisions;

/// Message visé par la réponse en cours d'écriture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReplyTarget {
    /// Message visé.
    pub(crate) message: MessageId,
    /// Pseudo de son auteur, tel qu'affiché au clic sur « Répondre ».
    pub(crate) author: String,
}

/// Réponse envoyée, gardée avec sa requête : en cas d'échec, son texte
/// et sa bande reviennent dans la saisie de son canal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SentReply {
    /// Texte envoyé.
    pub(crate) body: MessageBody,
    /// Canal de l'envoi.
    pub(crate) channel: ChannelId,
    /// Message visé.
    pub(crate) target: ReplyTarget,
}

impl Composer {
    /// « Répondre » : le brouillon répondra à ce message ; rien pendant la
    /// modification d'un message, qui ne peut pas devenir une réponse.
    pub(crate) fn start_reply(&mut self, target: ReplyTarget) {
        if self.editing.is_none() {
            self.reply = Some(target);
        }
    }

    /// Bande affichée : celle du brouillon, sauf pendant une modification.
    pub(crate) fn replying(&self) -> Option<&ReplyTarget> {
        self.reply.as_ref().filter(|_| self.editing.is_none())
    }

    /// Bouton de la bande ou Échap : la bande disparaît, le brouillon
    /// reste ; `false` s'il n'y en avait pas d'affichée.
    pub(crate) fn cancel_reply(&mut self) -> bool {
        if self.replying().is_none() {
            return false;
        }
        self.reply = None;
        true
    }

    /// Réponse non envoyée : son texte revient comme celui d'un envoi
    /// échoué, et sa bande avec lui si `target` est donnée.
    pub(crate) fn restore_reply(
        &mut self,
        body: &MessageBody,
        target: Option<ReplyTarget>,
        revisions: &mut Revisions,
    ) {
        if self.editing.is_none() && self.draft.text().is_empty() {
            self.rewrite(body.as_str(), revisions);
            if target.is_some() {
                self.reply = target;
            }
        }
    }

    /// Un message est supprimé : la bande qui le vise disparaît, le
    /// brouillon reste et partira comme un message ordinaire.
    pub(crate) fn reply_target_deleted(&mut self, id: MessageId) {
        if self
            .reply
            .as_ref()
            .is_some_and(|target| target.message == id)
        {
            self.reply = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Outgoing;
    use super::*;
    use crate::app::field_text::Revisions;

    fn target(id: u64) -> ReplyTarget {
        ReplyTarget {
            message: MessageId::new(id).unwrap(),
            author: "bob".into(),
        }
    }

    fn typed(text: &str) -> Composer {
        let mut composer = Composer::default();
        composer.edited(text.into());
        composer
    }

    /// F211 : la bande posée, le brouillon part comme réponse, puis elle
    /// disparaît ; annulée, il part comme un message ordinaire.
    #[test]
    fn the_band_makes_the_next_message_a_reply() {
        let mut revisions = Revisions::default();
        let mut composer = typed("salut");
        composer.start_reply(target(7));
        assert_eq!(composer.replying(), Some(&target(7)));
        assert!(matches!(
            composer.take(&mut revisions),
            Some(Outgoing::Reply(body, sent)) if body.as_str() == "salut" && sent == target(7)
        ));
        assert_eq!(composer.replying(), None);
        composer.edited("encore".into());
        composer.start_reply(target(7));
        assert!(composer.cancel_reply());
        assert!(!composer.cancel_reply());
        assert!(matches!(
            composer.take(&mut revisions),
            Some(Outgoing::New(_))
        ));
    }

    /// F211 : le message visé supprimé, la bande part et le brouillon
    /// reste ; un autre message supprimé ne la touche pas.
    #[test]
    fn a_deleted_target_removes_the_band_but_keeps_the_draft() {
        let mut composer = typed("brouillon");
        composer.start_reply(target(7));
        composer.reply_target_deleted(MessageId::new(8).unwrap());
        assert!(composer.replying().is_some());
        composer.reply_target_deleted(MessageId::new(7).unwrap());
        assert_eq!(composer.replying(), None);
        assert_eq!(composer.draft().text(), "brouillon");
    }

    /// F211, F33 : pendant une modification, la bande est cachée et
    /// « Répondre » ne fait rien ; elle revient avec le brouillon, et la
    /// modification envoyée reste une modification.
    #[test]
    fn editing_hides_the_band_until_it_ends() {
        let mut revisions = Revisions::default();
        let mut composer = typed("ma réponse");
        composer.start_reply(target(7));
        let edited = MessageId::new(3).unwrap();
        composer.start_edit(edited, "ancien", &mut revisions);
        assert_eq!(composer.replying(), None);
        composer.start_reply(target(9));
        assert!(!composer.cancel_reply(), "Échap annule la modification");
        assert!(matches!(
            composer.take(&mut revisions),
            Some(Outgoing::Edit(id, _)) if id == edited
        ));
        assert_eq!(composer.replying(), Some(&target(7)));
        assert_eq!(composer.draft().text(), "ma réponse");
    }

    /// F211 : la bande est propre au canal, elle disparaît quand on en
    /// change.
    #[test]
    fn changing_channel_drops_the_band() {
        let mut revisions = Revisions::default();
        let mut composer = typed("texte");
        composer.start_reply(target(7));
        assert_eq!(composer.park(&mut revisions), "texte");
        composer.unpark("texte", &mut revisions);
        assert_eq!(composer.replying(), None);
    }
}
