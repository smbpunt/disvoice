//! Blocking windows, one at a time and in order of arrival: fingerprint
//! alert (certificate changed, like SSH, or invitation link that does not
//! carry the known fingerprint, F107), password asked again (missing or
//! wrong, F66), confirmation of a server removal (F70), the picture of
//! the server (F361) and the warning before opening the link of a preview
//! (F387).

use std::collections::VecDeque;

use disvoice_protocol::ErrorCode;

use super::field_text::{FieldText, Revisions};
use super::model::server_photo::ServerPhotoDialog;
use crate::address::ServerAddress;
use crate::fingerprint::Fingerprint;
use crate::i18n::Translated;
use crate::servers::{ServerId, StopReason};

/// The certificate of a server changed since the first connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FingerprintAlert {
    pub(crate) server: ServerId,
    pub(crate) address: ServerAddress,
    /// Fingerprint pinned at the first connection.
    pub(crate) expected: Fingerprint,
    /// Fingerprint presented now.
    pub(crate) presented: Fingerprint,
}

/// Why the server refused the connection for lack of a good password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PasswordRefusal {
    /// No password sent to a protected server (F66).
    Missing,
    /// Mot de passe faux.
    Wrong,
}

impl PasswordRefusal {
    /// Corresponding server error code.
    pub(crate) fn code(self) -> ErrorCode {
        match self {
            Self::Missing => ErrorCode::PasswordRequired,
            Self::Wrong => ErrorCode::WrongPassword,
        }
    }
}

/// Password asked again for a server of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PasswordPrompt {
    pub(crate) server: ServerId,
    pub(crate) address: ServerAddress,
    pub(crate) refusal: PasswordRefusal,
    pub(crate) password: FieldText,
    pub(crate) error: Option<Translated>,
}

/// Link of a preview waiting for "Open" (F387): the normalized address
/// the server gave, read in the message when the card was clicked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PendingLink {
    pub(crate) server: ServerId,
    pub(crate) address: disvoice_protocol::PreviewAddress,
}

/// Blocking window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Modal {
    Fingerprint(FingerprintAlert),
    /// Invitation link of a server of the list, with another fingerprint
    /// than the known one (F107): `expected` is the known fingerprint, kept,
    /// `presented` that of the link.
    InviteMismatch(FingerprintAlert),
    Password(PasswordPrompt),
    /// Removal of a server of the list, to confirm (F70).
    ConfirmRemoval(ServerId),
    /// "Leave this group?" (F319).
    ConfirmLeave(ServerId, disvoice_protocol::ChannelId),
    /// "Remove {nickname} from the group?" (F380).
    ConfirmRemove(
        ServerId,
        disvoice_protocol::ChannelId,
        disvoice_protocol::UserId,
    ),
    /// The picture of the server, for an admin (F361, F362).
    ServerPhoto(Box<ServerPhotoDialog>),
    /// "Open this link in your browser?" of a preview (F387).
    OpenLink(PendingLink),
}

impl Modal {
    fn server(&self) -> ServerId {
        match self {
            Self::Fingerprint(alert) | Self::InviteMismatch(alert) => alert.server,
            Self::Password(prompt) => prompt.server,
            Self::ConfirmRemoval(server)
            | Self::ConfirmLeave(server, _)
            | Self::ConfirmRemove(server, ..) => *server,
            Self::ServerPhoto(dialog) => dialog.server,
            Self::OpenLink(link) => link.server,
        }
    }
}

/// Window to open when the connection to a server of the list stops:
/// alert if the certificate changed, password if the server refuses it.
pub(crate) fn for_stop(
    server: ServerId,
    address: &ServerAddress,
    reason: &StopReason,
    revisions: &mut Revisions,
) -> Option<Modal> {
    match reason {
        StopReason::CertificateChanged {
            expected,
            presented,
        } => Some(Modal::Fingerprint(FingerprintAlert {
            server,
            address: address.clone(),
            expected: *expected,
            presented: *presented,
        })),
        StopReason::Refused(ErrorCode::WrongPassword) => Some(password_prompt(
            server,
            address,
            PasswordRefusal::Wrong,
            revisions,
        )),
        StopReason::Refused(ErrorCode::PasswordRequired) => Some(password_prompt(
            server,
            address,
            PasswordRefusal::Missing,
            revisions,
        )),
        StopReason::Removed
        | StopReason::Kicked
        | StopReason::Banned(_)
        | StopReason::SessionReplaced
        | StopReason::Refused(_)
        | StopReason::UnsupportedVersion { .. }
        | StopReason::Unusable(_) => None,
    }
}

fn password_prompt(
    server: ServerId,
    address: &ServerAddress,
    refusal: PasswordRefusal,
    revisions: &mut Revisions,
) -> Modal {
    Modal::Password(PasswordPrompt {
        server,
        address: address.clone(),
        refusal,
        password: FieldText::written("", revisions),
        error: None,
    })
}

/// Queue of blocking windows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Modals {
    queue: VecDeque<Modal>,
}

impl Modals {
    /// Window displayed.
    pub(crate) fn front(&self) -> Option<&Modal> {
        self.queue.front()
    }

    /// The windows, displayed first.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Modal> {
        self.queue.iter()
    }

    /// Window displayed, modifiable.
    pub(crate) fn front_mut(&mut self) -> Option<&mut Modal> {
        self.queue.front_mut()
    }

    /// Adds a window, replacing the one already waiting for this
    /// server.
    pub(crate) fn push(&mut self, modal: Modal) {
        self.forget(modal.server());
        self.queue.push_back(modal);
    }

    /// Closes the displayed window.
    pub(crate) fn pop(&mut self) -> Option<Modal> {
        self.queue.pop_front()
    }

    /// Withdraws a window, displayed or waiting.
    pub(crate) fn withdraw(&mut self, modal: &Modal) {
        self.queue.retain(|queued| queued != modal);
    }

    /// Keeps only the windows for which `keep` is true.
    pub(crate) fn retain(&mut self, keep: impl Fn(&Modal) -> bool) {
        self.queue.retain(keep);
    }

    /// Forgets the windows of a server.
    pub(crate) fn forget(&mut self, server: ServerId) {
        self.queue.retain(|modal| modal.server() != server);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address() -> ServerAddress {
        "jeux.example.org".parse().unwrap()
    }

    #[test]
    fn changed_certificate_raises_an_alert_with_both_fingerprints() {
        let expected = Fingerprint::of_certificate(b"ancien");
        let presented = Fingerprint::of_certificate(b"nouveau");
        let reason = StopReason::CertificateChanged {
            expected,
            presented,
        };
        let modal = for_stop(ServerId(1), &address(), &reason, &mut Revisions::default());
        let Some(Modal::Fingerprint(alert)) = modal else {
            panic!("alerte attendue");
        };
        assert_eq!((alert.expected, alert.presented), (expected, presented));
    }

    #[test]
    fn wrong_password_asks_again_and_other_stops_do_not() {
        let wrong = StopReason::Refused(ErrorCode::WrongPassword);
        let mut revisions = Revisions::default();
        let modal = for_stop(ServerId(1), &address(), &wrong, &mut revisions);
        assert!(matches!(
            modal,
            Some(Modal::Password(PasswordPrompt {
                refusal: PasswordRefusal::Wrong,
                ..
            }))
        ));
        // F66: protected server, no password sent.
        let missing = StopReason::Refused(ErrorCode::PasswordRequired);
        let modal = for_stop(ServerId(1), &address(), &missing, &mut revisions);
        assert!(matches!(
            modal,
            Some(Modal::Password(PasswordPrompt {
                refusal: PasswordRefusal::Missing,
                ..
            }))
        ));
        let kicked = for_stop(ServerId(1), &address(), &StopReason::Kicked, &mut revisions);
        assert_eq!(kicked, None);
    }

    #[test]
    fn one_modal_per_server_in_arrival_order() {
        let mut revisions = Revisions::default();
        let wrong = StopReason::Refused(ErrorCode::WrongPassword);
        let mut modals = Modals::default();
        for server in [1, 2, 1] {
            let modal = for_stop(ServerId(server), &address(), &wrong, &mut revisions);
            modals.push(modal.unwrap());
        }
        assert_eq!(modals.pop().map(|modal| modal.server()), Some(ServerId(2)));
        assert_eq!(modals.pop().map(|modal| modal.server()), Some(ServerId(1)));
        assert_eq!(modals.pop(), None);
    }
}
