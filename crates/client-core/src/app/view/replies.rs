//! Réponses à l'écran (F211 à F213, F216) : ligne du message cité au-dessus
//! d'une réponse, bande « Réponse à {pseudo} » au-dessus de la saisie, case
//! de l'onglet « Apparence ». Tout est préparé ici ; l'interface dessine.

use disvoice_protocol::{ChatMessage, Reply};

use super::super::intent::{Intent, ReplyIntent};
use super::super::interface_prefs::ReplyNotice;
use super::super::model::AppModel;
use super::excerpt::{ExcerptPart, parts};
use crate::i18n::{CommonLabel, ReplyLabel, ReplyText};

/// Ligne du message cité, au-dessus d'une réponse (F212, F213).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuoteView {
    /// Message cité lisible : un clic y saute (F214).
    Available {
        /// Pseudo courant de son auteur.
        author: String,
        /// Début de son texte, sur une ligne, spoilers masqués (F193).
        excerpt: Vec<ExcerptPart>,
        /// Action du clic : saut au message cité.
        jump: Intent,
    },
    /// Message cité supprimé, ou illisible pour moi : « Message supprimé »
    /// (texte du catalogue), sans clic.
    Unavailable,
}

/// Bande au-dessus de la saisie pendant l'écriture d'une réponse (F211).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyBandView {
    /// « Réponse à {pseudo} ».
    pub label: String,
    /// « Annuler » : bouton d'annulation, qui transmet
    /// `Intent::Reply(ReplyIntent::Cancel)` (Échap aussi).
    pub cancel_label: String,
}

/// Case « Me prévenir quand on répond à mes messages » (F216).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyNoticeView {
    /// Libellé de la case.
    pub label: String,
    /// Cochée.
    pub on: bool,
    /// Action d'un clic.
    pub intent: Intent,
}

/// Ligne du message cité par ce message, s'il est une réponse. L'extrait
/// vient de ceux que le modèle garde (`AppModel::sync_bodies`) : un
/// message cité qu'il n'a pas vu a un extrait vide.
pub(super) fn quote(model: &AppModel, message: &ChatMessage) -> Option<QuoteView> {
    Some(match message.reply.as_ref()? {
        Reply::Available {
            message_id,
            author_nickname,
            ..
        } => QuoteView::Available {
            author: author_nickname.to_string(),
            excerpt: model
                .bodies
                .quotes
                .get(*message_id)
                .map(parts)
                .unwrap_or_default(),
            jump: Intent::JumpToMessage(message.channel_id, *message_id),
        },
        Reply::Unavailable => QuoteView::Unavailable,
    })
}

/// Bande de la zone d'écriture, si le brouillon répond à un message.
pub(super) fn band(model: &AppModel) -> Option<ReplyBandView> {
    let target = model.composer.replying()?;
    let lang = model.lang();
    Some(ReplyBandView {
        label: ReplyText::ReplyingTo(target.author.clone()).text(lang),
        cancel_label: CommonLabel::Cancel.text(lang).to_owned(),
    })
}

/// Case de l'onglet « Apparence ».
pub(super) fn notice(model: &AppModel) -> ReplyNoticeView {
    ReplyNoticeView {
        label: ReplyLabel::Notice.text(model.lang()).to_owned(),
        on: model.interface.reply_notice == ReplyNotice::On,
        intent: Intent::Reply(ReplyIntent::ToggleNotice),
    }
}
