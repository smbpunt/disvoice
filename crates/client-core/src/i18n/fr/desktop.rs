//! Icon near the clock and window settings, in French (F350, F352, F355,
//! word for word).

use crate::i18n::desktop::DesktopLabel;

pub(crate) fn label(label: DesktopLabel) -> &'static str {
    match label {
        DesktopLabel::Open => "Ouvrir Disvoice",
        DesktopLabel::MuteMic => "Couper le micro",
        DesktopLabel::UnmuteMic => "Rétablir le micro",
        DesktopLabel::MuteSound => "Couper le son",
        DesktopLabel::UnmuteSound => "Rétablir le son",
        DesktopLabel::Quit => "Quitter",
        DesktopLabel::CloseToTray => "La croix réduit dans la zone de notification",
        DesktopLabel::Autostart => "Lancer Disvoice au démarrage de la session",
        DesktopLabel::StartMinimized => "Démarrer réduit",
        DesktopLabel::Unavailable => "Indisponible sur ce système.",
        DesktopLabel::Refused => "Le système a refusé ce changement.",
    }
}
