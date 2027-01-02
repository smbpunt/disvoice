//! Webcam, in French.

use crate::i18n::video::{WebcamLabel, WebcamText};

pub(crate) fn label(label: WebcamLabel) -> &'static str {
    match label {
        WebcamLabel::NoLongerAllowed => "La webcam n'est plus permise dans ce canal",
        WebcamLabel::StoppedByAdmin => "Un modérateur a éteint votre webcam",
        WebcamLabel::StoppedByServer => "Le serveur a éteint votre webcam",
        WebcamLabel::CameraGone => "La caméra n'est plus disponible : webcam éteinte",
        WebcamLabel::PreviewGone => "La caméra choisie n'est plus disponible",
        WebcamLabel::LinkLost => "Webcam éteinte : liaison vidéo perdue",
        WebcamLabel::LimitReached => "ce canal a déjà toutes ses webcams",
        WebcamLabel::Forbidden => "le droit de ce canal ne vous le permet pas",
        WebcamLabel::JoinFirst => "rejoignez d'abord le canal vocal, ou éteignez votre webcam",
        WebcamLabel::NoCamera => "aucune caméra sur ce système",
        WebcamLabel::AccessDenied => "l'accès à la caméra est refusé dans les réglages du système",
        WebcamLabel::CameraBusy => "elle est déjà prise par une autre application",
        WebcamLabel::CameraMissing => "elle n'est plus branchée",
        WebcamLabel::Hide => "Masquer la webcam",
        WebcamLabel::Show => "Afficher la webcam",
        WebcamLabel::TurnOff => "Éteindre",
        WebcamLabel::HideAll => "Masquer les webcams",
        WebcamLabel::ShowAll => "Afficher les webcams",
        WebcamLabel::NotShown => "Webcam impossible à afficher",
        WebcamLabel::Retry => "Réessayer",
        WebcamLabel::ViewRefused => "le serveur a refusé de l'envoyer",
    }
}

pub(crate) fn text(text: &WebcamText) -> String {
    match text {
        WebcamText::Refused(reason) => format!("Webcam refusée : {reason}"),
        WebcamText::StopFailed(reason) => format!("Arrêt de la webcam impossible : {reason}"),
        WebcamText::OpenFailed(reason) => format!("Caméra impossible à ouvrir : {reason}"),
        WebcamText::ChangeRefused(reason) => {
            format!("Changement impossible, votre webcam continue comme avant : {reason}")
        }
        WebcamText::TooLarge(cap) => format!(
            "Image trop lourde pour le débit permis aux webcams ({cap} kbit/s) : \
             rien ne part. Choisissez une définition plus basse."
        ),
        WebcamText::On(name) => format!("Webcam de {name} allumée"),
        WebcamText::OpenInWindow(name) => format!("Webcam de {name} ouverte dans une fenêtre"),
        WebcamText::NotShown(reason) => format!("Webcam impossible à afficher : {reason}"),
        WebcamText::Interrupted(reason) => format!("Webcam éteinte : {reason}"),
    }
}
