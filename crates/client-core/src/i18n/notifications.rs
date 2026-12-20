//! Notifications (F341 to F349): the "Notifications" tab, the menu of a
//! server or a place, and the words of a notification.

use super::{Lang, en, fr};
use crate::notify::Level;

/// Label of the notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyLabel {
    /// Box of the tab (F349).
    System,
    /// Choice of the tab (F342).
    DefaultLevel,
    /// Box of the tab (F341).
    Everyone,
    /// Box of the tab (F216).
    Replies,
    /// Box of the tab (F345).
    HidePreview,
    /// Box of the tab (F344).
    QuietSounds,
    /// The system lets the client notify.
    Granted,
    /// The system was not asked yet.
    Undetermined,
    /// The system refused (F348).
    Denied,
    /// No notification on this system (F348).
    Unavailable,
    /// Button under a refusal (F348).
    OpenSettings,
    /// Entry of the server's menu, and title of the level menu (F65).
    Menu,
    /// A level, in the menu and the tab (F342).
    Level(Level),
    /// Body of a notification whose preview is hidden (F345).
    NewMessage,
}

impl NotifyLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::notifications::label(self),
            Lang::En => en::notifications::label(self),
        }
    }
}

/// Sentence of the notifications, with its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotifyText {
    /// Place of a message of a conversation between two (F345), with the
    /// name of the server.
    DirectPlace(String),
}

impl NotifyText {
    /// Text in the requested language.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::notifications::text(self),
            Lang::En => en::notifications::text(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F341 to F349: the words of the specification in French, and an
    /// English text for each.
    #[test]
    fn the_notification_texts_are_translated() {
        let labels = [
            (NotifyLabel::System, "Notifications système"),
            (NotifyLabel::DefaultLevel, "Niveau par défaut"),
            (NotifyLabel::Everyone, "Me notifier pour @tous"),
            (
                NotifyLabel::Replies,
                "Me prévenir quand on répond à mes messages",
            ),
            (NotifyLabel::HidePreview, "Masquer l'aperçu"),
            (
                NotifyLabel::QuietSounds,
                "Couper les sons de messages quand le système est en « Ne pas déranger »",
            ),
            (
                NotifyLabel::Denied,
                "Les notifications sont bloquées par le système.",
            ),
            (NotifyLabel::Unavailable, "Indisponible sur ce système."),
            (NotifyLabel::OpenSettings, "Ouvrir les réglages du système"),
            (NotifyLabel::Menu, "Notifications"),
            (NotifyLabel::Level(Level::All), "Tout"),
            (NotifyLabel::Level(Level::Mentions), "Mentions seulement"),
            (NotifyLabel::Level(Level::Nothing), "Rien"),
            (NotifyLabel::NewMessage, "Nouveau message"),
        ];
        for (label, french) in labels {
            assert_eq!(label.text(Lang::Fr), french);
            assert!(!label.text(Lang::En).is_empty());
        }
        for label in [NotifyLabel::Granted, NotifyLabel::Undetermined] {
            assert!(!label.text(Lang::Fr).is_empty());
            assert!(!label.text(Lang::En).is_empty());
        }
        let place = NotifyText::DirectPlace("Club".into());
        assert_eq!(place.text(Lang::Fr), "Club · message privé");
        assert_eq!(place.text(Lang::En), "Club · direct message");
    }
}
