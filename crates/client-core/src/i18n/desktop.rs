//! The icon near the clock and its menu (F352), and the settings of the
//! window and of the launch at session start in the "Appearance" tab
//! (F350, F355, F129 extended).

use super::{Lang, en, fr};

/// Label of the icon's menu or of a window setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopLabel {
    /// Menu entry that brings the window back (F353).
    Open,
    /// Menu entry, microphone open.
    MuteMic,
    /// Menu entry, microphone muted.
    UnmuteMic,
    /// Menu entry, sound open.
    MuteSound,
    /// Menu entry, sound muted.
    UnmuteSound,
    /// Menu entry that ends the client (F356).
    Quit,
    /// Checkbox of F350.
    CloseToTray,
    /// Checkbox of F355.
    Autostart,
    /// Checkbox under the previous one (F355).
    StartMinimized,
    /// A greyed setting, on a system that does not offer it (F129
    /// extended).
    Unavailable,
    /// The system refused to change or read the registration (F129
    /// extended).
    Refused,
}

impl DesktopLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::desktop::label(self),
            Lang::En => en::desktop::label(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F352, F350, F355: the words of the specification in French, and
    /// an English text for each.
    #[test]
    fn the_desktop_labels_are_translated() {
        let labels = [
            (DesktopLabel::Open, "Ouvrir Disvoice", "Open Disvoice"),
            (DesktopLabel::MuteMic, "Couper le micro", "Mute microphone"),
            (
                DesktopLabel::UnmuteMic,
                "Rétablir le micro",
                "Unmute microphone",
            ),
            (DesktopLabel::MuteSound, "Couper le son", "Mute sound"),
            (DesktopLabel::UnmuteSound, "Rétablir le son", "Unmute sound"),
            (DesktopLabel::Quit, "Quitter", "Quit"),
            (
                DesktopLabel::CloseToTray,
                "La croix réduit dans la zone de notification",
                "The close button minimizes to the notification area",
            ),
            (
                DesktopLabel::Autostart,
                "Lancer Disvoice au démarrage de la session",
                "Launch Disvoice at session start",
            ),
            (
                DesktopLabel::StartMinimized,
                "Démarrer réduit",
                "Start minimized",
            ),
            (
                DesktopLabel::Unavailable,
                "Indisponible sur ce système.",
                "Unavailable on this system.",
            ),
            (
                DesktopLabel::Refused,
                "Le système a refusé ce changement.",
                "The system refused this change.",
            ),
        ];
        for (label, fr, en) in labels {
            assert_eq!(label.text(Lang::Fr), fr);
            assert_eq!(label.text(Lang::En), en);
        }
    }
}
