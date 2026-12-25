//! Launcher, in French.

use crate::i18n::launcher::{LauncherLabel, webcam_definition};
use crate::media::{Definition, Smoothness};

pub(crate) fn label(label: LauncherLabel) -> &'static str {
    match label {
        LauncherLabel::Title => "Partager",
        LauncherLabel::OpenButton => "Partager",
        LauncherLabel::OpenHint => "Partager un écran, une application ou votre webcam",
        LauncherLabel::MenuButton => "Gérer",
        LauncherLabel::MenuHint => "Arrêter, changer ou ajouter un partage",
        LauncherLabel::StopScreen => "Arrêter l'écran",
        LauncherLabel::StopWindow => "Arrêter l'application",
        LauncherLabel::StopWebcam => "Arrêter la webcam",
        LauncherLabel::Change => "Changer de source ou de qualité",
        LauncherLabel::AddWebcam => "Ajouter la webcam",
        LauncherLabel::AddShare => "Partager un écran ou une application",
        LauncherLabel::WebcamStarting => "Allumage de la webcam…",
        LauncherLabel::WebcamOn => "Votre webcam est allumée",
        LauncherLabel::Screens => "Écrans",
        LauncherLabel::Windows => "Applications",
        LauncherLabel::Cameras => "Caméras",
        LauncherLabel::NothingChosen => {
            "Votre choix s'affichera ici. Rien ne part avant « Partager »."
        }
        LauncherLabel::OpeningSource => "Ouverture de la source…",
        LauncherLabel::OpeningCamera => "Ouverture de la caméra…",
        LauncherLabel::ChoosingScreen => "Choisissez l'écran dans la fenêtre du système",
        LauncherLabel::ChoosingWindow => "Choisissez l'application dans la fenêtre du système",
        LauncherLabel::SourceGone => "Cette source n'est plus là : choisissez-en une autre",
        LauncherLabel::SearchingSources => "Recherche des sources…",
        LauncherLabel::NoScreen => "Aucun écran à partager.",
        LauncherLabel::NoWindow => "Aucune application ouverte à partager.",
        LauncherLabel::NoCamera => "Aucune caméra branchée.",
        LauncherLabel::ChooseScreen => "Choisir un écran…",
        LauncherLabel::ChooseWindow => "Choisir une application…",
        LauncherLabel::SystemSource => "Écran choisi",
        LauncherLabel::SystemWindow => "Application choisie",
        LauncherLabel::AccessDenied => {
            "Le système refuse l'accès à la caméra. Autorisez Disvoice dans ses réglages, puis revenez ici."
        }
        LauncherLabel::AccessNotAsked => {
            "Au premier clic sur une caméra, le système vous demandera l'accès."
        }
        LauncherLabel::OpenSettings => "Ouvrir les réglages du système",
        LauncherLabel::NoCamerasHere => "Webcam indisponible sur ce système",
        LauncherLabel::ShareNotAllowed => {
            "Vous n'avez pas le droit de partager un écran dans ce canal"
        }
        LauncherLabel::WebcamNotAllowed => {
            "Vous n'avez pas le droit d'allumer votre webcam dans ce canal"
        }
        LauncherLabel::Starting => "Votre partage démarre : un instant",
        LauncherLabel::Next => "Suivant",
        LauncherLabel::Back => "Retour",
        LauncherLabel::Share => "Partager",
        LauncherLabel::DefinitionTitle => "Définition",
        LauncherLabel::PaceTitle => "Rythme",
        LauncherLabel::Sound => "Partager le son",
        LauncherLabel::NoSound => "Le système ne capture pas le son de cette source",
        LauncherLabel::Definition(Definition::Hd) => "720p",
        LauncherLabel::Definition(Definition::FullHd) => "1080p",
        LauncherLabel::Definition(Definition::Source) => "Source (jusqu'à 1440p)",
        LauncherLabel::Smoothness(Smoothness::Standard) => "30 images/s",
        LauncherLabel::Smoothness(Smoothness::Fluid) => "60 images/s",
        LauncherLabel::WebcamDefinition(definition) => webcam_definition(definition),
    }
}
