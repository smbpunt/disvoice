//! "Server" tab of the administration menu: name and password of the server,
//! and the switches kept by their own modules.

use disvoice_protocol::{ClientMessage, ServerName, ServerPassword};

use super::super::super::intent::AdminServerIntent;
use super::super::{playback_admin, priority_settings};
use super::{Form, Request};
use crate::i18n::{AdminAction, AdminLabel};

/// An action of the tab: what it sends, if anything. The limits of the
/// videos wait for the answers of the server: they are not sent from here.
pub(super) fn act(form: Form<'_>, action: AdminServerIntent) -> Option<Request> {
    match action {
        AdminServerIntent::RenameServer => rename_server(form),
        AdminServerIntent::SetPassword => set_password(form),
        AdminServerIntent::MakePublic => {
            let message = ClientMessage::SetServerPassword { password: None };
            Some((message, AdminAction::RemovePassword))
        }
        AdminServerIntent::SetAttenuation(percent) => Some(priority_settings::request(percent)),
        AdminServerIntent::SetPlaybackEnabled(state) => Some(playback_admin::switch(state)),
        AdminServerIntent::SetVideoLimit(_) => None,
    }
}

fn rename_server(mut form: Form<'_>) -> Option<Request> {
    match ServerName::new(form.panel.server_tab.name.text().trim()) {
        Ok(name) => {
            form.panel.server_tab.name.accept();
            Some((
                ClientMessage::SetServerName { name },
                AdminAction::RenameServer,
            ))
        }
        Err(_) => {
            form.refuse(AdminLabel::ServerNameRule);
            None
        }
    }
}

fn set_password(mut form: Form<'_>) -> Option<Request> {
    match ServerPassword::new(form.panel.server_tab.password.text()) {
        Ok(password) => {
            form.panel.server_tab.password.write("", form.revisions);
            let message = ClientMessage::SetServerPassword {
                password: Some(password),
            };
            Some((message, AdminAction::SetPassword))
        }
        Err(_) => {
            form.refuse(AdminLabel::PasswordRule);
            None
        }
    }
}
