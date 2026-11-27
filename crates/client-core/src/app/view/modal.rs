//! Fenêtre bloquante affichée : alerte d'empreinte ou mot de passe d'abord,
//! dans l'ordre d'arrivée, puis le formulaire d'ajout.

use super::super::form::FormStage;
use super::super::modal::Modal;
use super::super::model::AppModel;
use super::{AddServerView, FingerprintView, ModalView, PasswordView, field_view};

pub(super) fn view(model: &AppModel) -> Option<ModalView> {
    if let Some(modal) = model.modals.front() {
        return Some(match modal {
            Modal::Fingerprint(alert) => ModalView::Fingerprint(FingerprintView {
                address: alert.address.to_string(),
                expected: alert.expected.to_string(),
                presented: alert.presented.to_string(),
            }),
            Modal::Password(prompt) => ModalView::Password(PasswordView {
                address: prompt.address.to_string(),
                password: field_view(&prompt.password),
                error: prompt.error.clone(),
            }),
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
    }))
}
