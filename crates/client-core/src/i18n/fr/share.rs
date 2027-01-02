//! Partage d'écran, en français.

use disvoice_protocol::ShareSource;

use crate::i18n::share::{ShareLabel, ShareText, ViewerLabel};
use crate::i18n::{ErrorText, Lang};

pub(crate) fn label(label: ShareLabel) -> &'static str {
    match label {
        ShareLabel::Own(ShareSource::Screen | ShareSource::Unknown) => "Vous partagez votre écran",
        ShareLabel::Own(ShareSource::Window) => "Vous partagez une fenêtre",
        ShareLabel::OwnTitle(ShareSource::Screen | ShareSource::Unknown) => "Votre écran",
        ShareLabel::OwnTitle(ShareSource::Window) => "Votre fenêtre",
        ShareLabel::Announcing => "Annonce du partage…",
        ShareLabel::SilentWhileWatching => "Sans son tant que vous regardez la vidéo",
        ShareLabel::SilentSource => "Sans son : le système ne capture pas le son de cette source",
        ShareLabel::RequestingImage => "Demande de l'image…",
        ShareLabel::Silent => "Sans son",
        ShareLabel::VolumeSlider => "Volume du partage",
        ShareLabel::ExitFullscreen => "Quitter le plein écran",
        ShareLabel::Fullscreen => "Plein écran",
        ShareLabel::JoinVoiceToShare => "Rejoignez un canal vocal pour partager",
        ShareLabel::JoinVoiceToWatch => "Rejoignez le canal vocal du partage pour le regarder",
        ShareLabel::NoLongerAllowed => "Le partage d'écran n'est plus permis dans ce canal",
        ShareLabel::StoppedByServer => "Le serveur a arrêté votre partage d'écran",
        ShareLabel::WindowClosed => "La fenêtre partagée s'est fermée : partage arrêté",
        ShareLabel::CaptureEnded => "La capture s'est arrêtée : partage arrêté",
        ShareLabel::SendingLinkLost => "Partage interrompu : liaison vidéo perdue",
        ShareLabel::WatchingLinkLost => "Partage regardé interrompu : liaison vidéo perdue",
        ShareLabel::LimitReached => "trois partages sont déjà en cours dans ce canal",
        ShareLabel::Forbidden => "le droit de partager de ce canal ne vous le permet pas",
        ShareLabel::JoinFirst => {
            "rejoignez d'abord le canal vocal, ou arrêtez votre partage en cours"
        }
        ShareLabel::Ended => "ce partage s'est arrêté",
        ShareLabel::JoinSharerVoice => "rejoignez le canal vocal de ce partage",
        ShareLabel::SourceLost => "source perdue",
        ShareLabel::VideoLinkFailed => "liaison vidéo impossible",
        ShareLabel::NoDecoder => "aucun décodeur vidéo sur ce système",
        ShareLabel::DecoderInterrupted => "décodeur interrompu",
        ShareLabel::PickerInterrupted => "sélecteur interrompu",
        ShareLabel::PickedSourceGone => "La source choisie n'existe plus",
        ShareLabel::PickedWindowMinimized => {
            "La fenêtre choisie est réduite : restaurez-la pour la partager"
        }
        ShareLabel::Stop => "Arrêter",
    }
}

pub(crate) fn viewer(label: ViewerLabel) -> &'static str {
    match label {
        ViewerLabel::Watch => "Regarder",
        ViewerLabel::StopWatching => "Ne plus regarder",
        ViewerLabel::StopWatchingWindow => "Arrêter de regarder",
        ViewerLabel::HideOwn => "Masquer",
        ViewerLabel::ShowOwn => "Afficher",
        ViewerLabel::WatchAll => "Tout regarder",
        ViewerLabel::MuteShare => "Couper le son",
        ViewerLabel::UnmuteShare => "Activer le son",
        ViewerLabel::Enlarge => "Mettre en grand",
        ViewerLabel::BackToGrid => "Revenir à la grille",
        ViewerLabel::SlowConnection => "Connexion lente",
        ViewerLabel::SilentInList => "sans son",
        ViewerLabel::OpenInWindow => "Ouvrir dans une fenêtre",
        ViewerLabel::BringBack => "Ramener",
        ViewerLabel::ShownFullscreen => "Affiché en plein écran",
        ViewerLabel::WaitingForImage => "En attente de l'image…",
        ViewerLabel::EscapeFullscreen => "Échap : quitter le plein écran",
    }
}

pub(crate) fn text(text: &ShareText) -> String {
    match text {
        ShareText::Unavailable(reason) => format!(
            "Partage d'écran indisponible : {}",
            ErrorText::ShareUnavailable(*reason).text(Lang::Fr)
        ),
        ShareText::TooLarge(cap) => {
            let cap = cap.map_or_else(String::new, |mbps| format!(" ({mbps} Mbit/s)"));
            format!(
                "Image trop lourde pour le débit permis par le serveur{cap} : rien ne part. \
                 Partagez une fenêtre plus petite ou passez en 1080p."
            )
        }
        ShareText::SharedBy(Some(ShareSource::Window), name) => format!("Fenêtre de {name}"),
        ShareText::SharedBy(Some(ShareSource::Screen | ShareSource::Unknown) | None, name) => {
            format!("Écran de {name}")
        }
        ShareText::WindowTitle(name) => format!("{name} — partage d'écran"),
        ShareText::OpenInWindow(name) => format!("Partage de {name} ouvert dans une fenêtre"),
        ShareText::Watching(name) => format!("Vous regardez le partage de {name}"),
        ShareText::WatchingSeveral(count) => format!("Vous regardez {count} partages"),
        ShareText::Sharing(name, ShareSource::Screen | ShareSource::Unknown) => {
            format!("{name} partage son écran")
        }
        ShareText::Sharing(name, ShareSource::Window) => format!("{name} partage une fenêtre"),
        ShareText::Watchers(names) => match names.as_slice() {
            [] => "Aucun spectateur".to_owned(),
            [name] => format!("1 spectateur : {name}"),
            names => format!("{} spectateurs : {}", names.len(), names.join(", ")),
        },
        ShareText::ChangeRefused(reason) => {
            format!("Changement impossible, votre partage continue comme avant : {reason}")
        }
        ShareText::Refused(reason) => format!("Partage refusé : {reason}"),
        ShareText::StopFailed(reason) => format!("Arrêt du partage impossible : {reason}"),
        ShareText::WatchFailed(reason) => format!("Impossible de regarder ce partage : {reason}"),
        ShareText::Interrupted(reason) => format!("Partage interrompu : {reason}"),
        ShareText::PickFailed(reason) => format!("Source impossible à partager : {reason}"),
        ShareText::ViewFailed(reason) => format!("Impossible d'afficher le partage : {reason}"),
        ShareText::Screen(screen) => {
            let primary = if screen.primary { " (principal)" } else { "" };
            format!(
                "Écran {}{primary} — {} × {}",
                screen.rank, screen.width, screen.height
            )
        }
    }
}
