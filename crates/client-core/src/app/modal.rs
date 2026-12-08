//! Fenêtres bloquantes, une à la fois et dans l'ordre d'arrivée : alerte
//! d'empreinte (certificat changé, comme SSH, ou lien d'invitation qui ne
//! porte pas l'empreinte connue, F107), mot de passe redemandé (absent ou
//! faux, F66) et confirmation du retrait d'un serveur (F70).

use std::collections::VecDeque;

use disvoice_protocol::ErrorCode;

use super::field_text::{FieldText, Revisions};
use crate::address::ServerAddress;
use crate::fingerprint::Fingerprint;
use crate::i18n::Translated;
use crate::servers::{ServerId, StopReason};

/// Le certificat d'un serveur a changé depuis la première connexion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FingerprintAlert {
    pub(crate) server: ServerId,
    pub(crate) address: ServerAddress,
    /// Empreinte épinglée à la première connexion.
    pub(crate) expected: Fingerprint,
    /// Empreinte présentée maintenant.
    pub(crate) presented: Fingerprint,
}

/// Pourquoi le serveur a refusé la connexion faute de bon mot de passe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PasswordRefusal {
    /// Aucun mot de passe envoyé à un serveur protégé (F66).
    Missing,
    /// Mot de passe faux.
    Wrong,
}

impl PasswordRefusal {
    /// Code d'erreur du serveur correspondant.
    pub(crate) fn code(self) -> ErrorCode {
        match self {
            Self::Missing => ErrorCode::PasswordRequired,
            Self::Wrong => ErrorCode::WrongPassword,
        }
    }
}

/// Mot de passe redemandé pour un serveur de la liste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PasswordPrompt {
    pub(crate) server: ServerId,
    pub(crate) address: ServerAddress,
    pub(crate) refusal: PasswordRefusal,
    pub(crate) password: FieldText,
    pub(crate) error: Option<Translated>,
}

/// Fenêtre bloquante.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Modal {
    Fingerprint(FingerprintAlert),
    /// Lien d'invitation d'un serveur de la liste, avec une autre empreinte
    /// que celle connue (F107) : `expected` est l'empreinte connue, gardée,
    /// `presented` celle du lien.
    InviteMismatch(FingerprintAlert),
    Password(PasswordPrompt),
    /// Retrait d'un serveur de la liste, à confirmer (F70).
    ConfirmRemoval(ServerId),
}

impl Modal {
    fn server(&self) -> ServerId {
        match self {
            Self::Fingerprint(alert) | Self::InviteMismatch(alert) => alert.server,
            Self::Password(prompt) => prompt.server,
            Self::ConfirmRemoval(server) => *server,
        }
    }
}

/// Fenêtre à ouvrir quand la connexion à un serveur de la liste s'arrête :
/// alerte si le certificat a changé, mot de passe si le serveur le refuse.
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

/// File des fenêtres bloquantes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Modals {
    queue: VecDeque<Modal>,
}

impl Modals {
    /// Fenêtre affichée.
    pub(crate) fn front(&self) -> Option<&Modal> {
        self.queue.front()
    }

    /// Fenêtre affichée, modifiable.
    pub(crate) fn front_mut(&mut self) -> Option<&mut Modal> {
        self.queue.front_mut()
    }

    /// Ajoute une fenêtre, en remplaçant celle déjà en attente pour ce
    /// serveur.
    pub(crate) fn push(&mut self, modal: Modal) {
        self.forget(modal.server());
        self.queue.push_back(modal);
    }

    /// Ferme la fenêtre affichée.
    pub(crate) fn pop(&mut self) -> Option<Modal> {
        self.queue.pop_front()
    }

    /// Oublie les fenêtres d'un serveur (retiré, reconnecté).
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
        // F66 : serveur protégé, aucun mot de passe envoyé.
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
