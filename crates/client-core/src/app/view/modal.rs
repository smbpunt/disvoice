//! Fenêtre bloquante affichée : alerte d'empreinte, mot de passe ou
//! confirmation d'un retrait d'abord, dans l'ordre d'arrivée, puis le
//! formulaire d'ajout.

use super::super::describe;
use super::super::form::FormStage;
use super::super::modal::{FingerprintAlert, Modal};
use super::super::model::AppModel;
use super::super::states::ServerStates;
use super::{
    AddServerView, FingerprintView, InviteView, ModalView, PasswordView, RemoveServerView,
    field_view, sidebar,
};
use crate::invite::shown_address;
use crate::servers::ServerId;

pub(super) fn view(model: &AppModel, states: &dyn ServerStates) -> Option<ModalView> {
    if let Some(modal) = model.modals.front() {
        return Some(match modal {
            Modal::Fingerprint(alert) => ModalView::Fingerprint(fingerprint(alert)),
            Modal::InviteMismatch(alert) => ModalView::InviteMismatch(fingerprint(alert)),
            Modal::Password(prompt) => ModalView::Password(PasswordView {
                address: prompt.address.to_string(),
                reason: describe::refusal(&prompt.refusal.code(), model.zone),
                password: field_view(&prompt.password),
                error: prompt.error.clone(),
            }),
            Modal::ConfirmRemoval(server) => {
                ModalView::RemoveServer(removal(model, *server, states))
            }
        });
    }
    let form = model.form.as_ref()?;
    Some(ModalView::AddServer(AddServerView {
        host: field_view(&form.host),
        port: field_view(&form.port),
        nickname: field_view(&form.nickname),
        password: field_view(&form.password),
        host_error: form.errors.host.clone(),
        port_error: form.errors.port.clone(),
        nickname_error: form.errors.nickname.clone(),
        password_error: form.errors.password.clone(),
        error: form.errors.general.clone(),
        busy: form.stage != FormStage::Editing,
        invite: form.invite.as_ref().map(|invite| InviteView {
            server: shown_address(invite.address()),
            fingerprint: invite.fingerprint().to_string(),
        }),
    }))
}

fn fingerprint(alert: &FingerprintAlert) -> FingerprintView {
    FingerprintView {
        address: shown_address(&alert.address),
        expected: alert.expected.to_string(),
        presented: alert.presented.to_string(),
    }
}

/// Question avant de retirer un serveur (F70).
fn removal(model: &AppModel, server: ServerId, states: &dyn ServerStates) -> RemoveServerView {
    let name = model.slot(server).map_or_else(String::new, |slot| {
        sidebar::name(slot, states.state(server))
    });
    RemoveServerView {
        question: format!(
            "Retirer « {name} » de la liste ? Vous pourrez l'ajouter de nouveau, avec le même \
             pseudo."
        ),
    }
}
