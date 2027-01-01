//! Interface sounds, in French (F357, word for word).

use crate::audio::{CueCategory, CueKind};
use crate::i18n::cues::CueLabel;

pub(crate) fn label(label: CueLabel) -> &'static str {
    match label {
        CueLabel::Category(category) => category_label(category),
        CueLabel::Cue(kind) => cue_label(kind),
        CueLabel::Listen => "Écouter",
    }
}

fn category_label(category: CueCategory) -> &'static str {
    match category {
        CueCategory::VoiceMoves => "Arrivées et départs en vocal",
        CueCategory::MicAndHeadset => "Micro et casque",
        CueCategory::Messages => "Messages et mentions",
        CueCategory::AdminActions => "Actions d'admin",
        CueCategory::ScreenShare => "Partage, webcam et vidéo",
    }
}

fn cue_label(kind: CueKind) -> &'static str {
    match kind {
        CueKind::Joined => "Arrivée",
        CueKind::Left => "Départ",
        CueKind::MovedIn => "Déplacé dans mon salon",
        CueKind::MovedOut => "Déplacé hors de mon salon",
        CueKind::MicMuted => "Micro coupé",
        CueKind::MicUnmuted => "Micro rétabli",
        CueKind::Deafened => "Casque coupé",
        CueKind::Undeafened => "Casque rétabli",
        CueKind::Unheard => "On ne vous entend pas",
        CueKind::Mention => "Mention",
        CueKind::DirectMessage => "Message privé",
        CueKind::Message => "Message",
        CueKind::AdminMuted => "Micro coupé par un modérateur",
        CueKind::AdminUnmuted => "Micro rétabli par un modérateur",
        CueKind::Removed => "Sorti du vocal",
        CueKind::Kicked => "Expulsé",
        CueKind::Banned => "Banni",
        CueKind::Promoted => "Nommé admin",
        CueKind::Demoted => "Rôle admin retiré",
        CueKind::ProfileModerated => "Profil modifié par un modérateur",
        CueKind::ShareStarted => "Partage démarré",
        CueKind::ShareInterrupted => "Partage interrompu",
        CueKind::WebcamStarted => "Webcam allumée",
        CueKind::VideoLaunched => "Vidéo lancée",
    }
}
