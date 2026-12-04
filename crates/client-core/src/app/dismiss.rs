//! Clic hors d'une popup (F68, F69) : une popup intacte se ferme, une
//! popup modifiée reste ouverte, l'alerte d'empreinte exige toujours un
//! choix explicite. Échap garde son propre comportement.

use super::field_text::Changes;
use super::form::{AddServerForm, FormStage};
use super::modal::Modal;
use super::panels::{Panel, TokenPanel};

/// Ce qui est affiché par-dessus l'écran, vu du clic extérieur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Popup {
    /// Alerte d'empreinte : jamais fermée par un clic extérieur (F69).
    CertificateAlert,
    /// Page de réglages en plein écran : pas d'extérieur où cliquer.
    Page,
    /// Popup ordinaire, intacte ou modifiée par l'utilisateur.
    Window(Changes),
}

/// Effet d'un clic extérieur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutsideClick {
    /// La popup se ferme, comme par Échap.
    Close,
    /// Rien ne se passe.
    Ignore,
}

/// Règle du clic extérieur (F68, F69).
pub(crate) fn outside_click(popup: Popup) -> OutsideClick {
    match popup {
        Popup::Window(Changes::Untouched) => OutsideClick::Close,
        Popup::Window(Changes::Modified) | Popup::CertificateAlert | Popup::Page => {
            OutsideClick::Ignore
        }
    }
}

/// Popup affichée : la fenêtre bloquante d'abord, puis le formulaire
/// d'ajout, puis le panneau ouvert.
pub(crate) fn shown(
    modal: Option<&Modal>,
    form: Option<&AddServerForm>,
    panel: Option<&Panel>,
) -> Option<Popup> {
    if let Some(modal) = modal {
        return Some(match modal {
            Modal::Fingerprint(_) | Modal::InviteMismatch(_) => Popup::CertificateAlert,
            Modal::Password(prompt) => Popup::Window(prompt.password.changes()),
            Modal::ConfirmRemoval(_) => Popup::Window(Changes::Untouched),
        });
    }
    if let Some(form) = form {
        return Some(Popup::Window(add_server_changes(form)));
    }
    Some(match panel? {
        Panel::Settings(_) => Popup::Page,
        Panel::Admin(admin) => Popup::Window(admin.changes()),
        Panel::Token(token) => Popup::Window(token_changes(token)),
        Panel::User(_) => Popup::Window(Changes::Untouched),
    })
}

/// Formulaire d'ajout : un champ modifié, ou un ajout en cours.
fn add_server_changes(form: &AddServerForm) -> Changes {
    let busy = Changes::when(form.stage != FormStage::Editing);
    [&form.host, &form.port, &form.nickname, &form.password]
        .into_iter()
        .fold(busy, |changes, field| changes.or(field.changes()))
}

/// Jeton admin : saisi, ou envoyé et en attente de réponse.
fn token_changes(token: &TokenPanel) -> Changes {
    Changes::when(token.sent).or(token.token.changes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F68, F69 : seule une popup intacte se ferme au clic extérieur.
    #[test]
    fn only_untouched_windows_close_on_an_outside_click() {
        let cases = [
            (Popup::Window(Changes::Untouched), OutsideClick::Close),
            (Popup::Window(Changes::Modified), OutsideClick::Ignore),
            (Popup::CertificateAlert, OutsideClick::Ignore),
            (Popup::Page, OutsideClick::Ignore),
        ];
        for (popup, expected) in cases {
            assert_eq!(outside_click(popup), expected, "{popup:?}");
        }
    }
}
