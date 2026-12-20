//! Notifications, in French (F341 to F349, word for word).

use crate::i18n::notifications::{NotifyLabel, NotifyText};
use crate::notify::Level;

pub(crate) fn label(label: NotifyLabel) -> &'static str {
    match label {
        NotifyLabel::System => "Notifications système",
        NotifyLabel::DefaultLevel => "Niveau par défaut",
        NotifyLabel::Everyone => "Me notifier pour @tous",
        NotifyLabel::Replies => "Me prévenir quand on répond à mes messages",
        NotifyLabel::HidePreview => "Masquer l'aperçu",
        NotifyLabel::QuietSounds => {
            "Couper les sons de messages quand le système est en « Ne pas déranger »"
        }
        NotifyLabel::Granted => "Autorisées par le système.",
        NotifyLabel::Undetermined => "Pas encore autorisées par le système.",
        NotifyLabel::Denied => "Les notifications sont bloquées par le système.",
        NotifyLabel::Unavailable => "Indisponible sur ce système.",
        NotifyLabel::OpenSettings => "Ouvrir les réglages du système",
        NotifyLabel::Menu => "Notifications",
        NotifyLabel::Level(level) => match level {
            Level::All => "Tout",
            Level::Mentions => "Mentions seulement",
            Level::Nothing => "Rien",
        },
        NotifyLabel::NewMessage => "Nouveau message",
    }
}

pub(crate) fn text(text: &NotifyText) -> String {
    match text {
        NotifyText::DirectPlace(server) => format!("{server} · message privé"),
    }
}
