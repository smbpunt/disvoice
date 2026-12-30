//! Blocking window displayed: fingerprint alert, password or
//! confirmation of a removal first, in order of arrival, then the
//! add form, then the agreement of the YouTube videos (F531).

use super::super::form::FormStage;
use super::super::modal::{FingerprintAlert, Modal};
use super::super::model::AppModel;
use super::super::states::ServerStates;
use super::{
    AddServerView, FingerprintView, InviteView, ModalView, PasswordView, RemoveServerView,
    field_view, server_items,
};
use crate::i18n::{ConnectionText, ServersText};
use crate::invite::shown_address;
use crate::servers::ServerId;

pub(super) fn view(model: &AppModel, states: &dyn ServerStates) -> Option<ModalView> {
    if let Some(modal) = model.modals.front() {
        return Some(match modal {
            Modal::Fingerprint(alert) => ModalView::Fingerprint(fingerprint(alert)),
            Modal::InviteMismatch(alert) => ModalView::InviteMismatch(fingerprint(alert)),
            Modal::Password(prompt) => ModalView::Password(PasswordView {
                address: prompt.address.to_string(),
                reason: ConnectionText::Refusal(prompt.refusal.code(), model.zone)
                    .text(model.lang()),
                password: field_view(&prompt.password),
                error: prompt
                    .error
                    .as_ref()
                    .map(|error| error.text(model.lang()).to_owned()),
            }),
            Modal::ConfirmRemoval(server) => {
                ModalView::RemoveServer(removal(model, *server, states))
            }
            Modal::ConfirmLeave(..) => ModalView::LeaveGroup(super::groups::leave(model.lang())),
            Modal::ServerPhoto(dialog) => {
                ModalView::ServerPhoto(Box::new(super::server_photo::view(model, dialog, states)))
            }
            Modal::OpenLink(link) => {
                ModalView::OpenLink(super::link_warning::preview_warning(link, model.lang()))
            }
        });
    }
    let Some(form) = model.form.as_ref() else {
        return super::watch::agreement(model).map(ModalView::WatchAgreement);
    };
    Some(ModalView::AddServer(Box::new(AddServerView {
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
    })))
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
        server_items::name(slot, states.state(server))
    });
    RemoveServerView {
        question: ServersText::ConfirmRemoval(name).text(model.lang()),
    }
}
