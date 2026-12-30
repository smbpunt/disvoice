//! Click outside a popup (F68, F69): an untouched popup closes, a
//! modified popup stays open, the fingerprint alert always requires an
//! explicit choice. Escape keeps its own behavior.

use super::field_text::Changes;
use super::form::{AddServerForm, FormStage};
use super::modal::Modal;
use super::panels::{Panel, TokenPanel};

/// What is displayed over the screen, as seen by the outside click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Popup {
    /// Fingerprint alert: never closed by an outside click (F69).
    CertificateAlert,
    /// Full-screen page, settings or administration: no outside to click.
    Page,
    /// Ordinary popup, untouched or modified by the user.
    Window(Changes),
}

/// Effect of an outside click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutsideClick {
    /// The popup closes, as with Escape.
    Close,
    /// Nothing happens.
    Ignore,
}

/// Rule of the outside click (F68, F69).
pub(crate) fn outside_click(popup: Popup) -> OutsideClick {
    match popup {
        Popup::Window(Changes::Untouched) => OutsideClick::Close,
        Popup::Window(Changes::Modified) | Popup::CertificateAlert | Popup::Page => {
            OutsideClick::Ignore
        }
    }
}

/// Popup displayed: the blocking window first, then the add
/// form, then the open panel.
pub(crate) fn shown(
    modal: Option<&Modal>,
    form: Option<&AddServerForm>,
    panel: Option<&Panel>,
) -> Option<Popup> {
    if let Some(modal) = modal {
        return Some(match modal {
            Modal::Fingerprint(_) | Modal::InviteMismatch(_) => Popup::CertificateAlert,
            Modal::Password(prompt) => Popup::Window(prompt.password.changes()),
            Modal::ConfirmRemoval(_) | Modal::ConfirmLeave(..) | Modal::OpenLink(_) => {
                Popup::Window(Changes::Untouched)
            }
            Modal::ServerPhoto(dialog) => Popup::Window(dialog.changes()),
        });
    }
    if let Some(form) = form {
        return Some(Popup::Window(add_server_changes(form)));
    }
    Some(match panel? {
        Panel::Settings(_) => Popup::Page,
        // No click closes the page (F68), only the card over it (F587).
        Panel::Admin(admin) => match &admin.card {
            Some(_) => Popup::Window(Changes::Untouched),
            None => Popup::Page,
        },
        Panel::Token(token) => Popup::Window(token_changes(token)),
        // A nickname being changed there is saved on the way out (F587).
        Panel::MemberCard(_) | Panel::Music(_) => Popup::Window(Changes::Untouched),
        Panel::Group(group) => Popup::Window(group.changes()),
    })
}

/// Add form: a modified field, or an add in progress.
fn add_server_changes(form: &AddServerForm) -> Changes {
    let busy = Changes::when(form.stage != FormStage::Editing);
    [&form.host, &form.port, &form.nickname, &form.password]
        .into_iter()
        .fold(busy, |changes, field| changes.or(field.changes()))
}

/// Admin token: typed, or sent and awaiting a response.
fn token_changes(token: &TokenPanel) -> Changes {
    Changes::when(token.sent).or(token.token.changes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F68, F69: only an untouched popup closes on an outside click.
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
