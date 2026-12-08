//! Menu de modération vocale de la fiche d'un participant (F108, F110,
//! F111) : couper ou rétablir son micro, le déplacer vers un autre canal
//! vocal, le sortir du vocal. Présent pour un admin seulement, jamais sur
//! soi-même.

use disvoice_protocol::{ChannelKind, ServerMute, UserId};

use super::super::intent::{Intent, Moderation};
use super::super::model::can_moderate;
use crate::i18n::{Lang, VoiceLabel, VoiceText};
use crate::state::ServerState;

/// Action du menu de modération.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModerationAction {
    /// Libellé du bouton.
    pub label: String,
    /// Action d'un clic.
    pub intent: Intent,
}

/// Menu de modération vocale d'un participant, pour un admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModerationView {
    /// Couper ou rétablir son micro (F108), qu'il soit en vocal ou non.
    pub mute: ModerationAction,
    /// Le déplacer vers chacun des autres canaux vocaux (F110), réservés
    /// compris ; vide hors du vocal.
    pub moves: Vec<ModerationAction>,
    /// Le sortir du vocal (F111) ; absent hors du vocal.
    pub remove: Option<ModerationAction>,
}

/// Menu de `user` vu par l'utilisateur de `state` ; `None` pour un membre
/// ou sur soi-même.
pub(super) fn menu(state: &ServerState, user: UserId, lang: Lang) -> Option<ModerationView> {
    if !can_moderate(state, user) {
        return None;
    }
    let mute = if state.is_server_muted(user) {
        action(
            VoiceLabel::ServerUnmute.text(lang),
            Moderation::ServerMute(user, ServerMute::Unmuted),
        )
    } else {
        action(
            VoiceLabel::ServerMute.text(lang),
            Moderation::ServerMute(user, ServerMute::Muted),
        )
    };
    let current = state.voice_channel_of(user);
    let moves = state
        .channels()
        .iter()
        .filter(|channel| matches!(channel.kind, ChannelKind::Voice { .. }))
        .filter(|channel| current.is_some_and(|current| current != channel.id))
        .map(|channel| {
            action(
                &VoiceText::MoveTo(channel.name.to_string()).text(lang),
                Moderation::Move(user, channel.id),
            )
        })
        .collect();
    let remove = current.map(|_| {
        action(
            VoiceLabel::RemoveFromVoice.text(lang),
            Moderation::RemoveFromVoice(user),
        )
    });
    Some(ModerationView {
        mute,
        moves,
        remove,
    })
}

fn action(label: &str, moderation: Moderation) -> ModerationAction {
    ModerationAction {
        label: label.to_owned(),
        intent: Intent::Moderate(moderation),
    }
}
