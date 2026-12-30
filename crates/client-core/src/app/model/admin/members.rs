//! "Members" tab of the administration menu (F41): role, kick, ban.

use disvoice_protocol::ClientMessage;

use super::super::super::intent::AdminMemberIntent;
use super::super::super::panels::admin::{Pending, ban_duration};
use super::{Form, Request};
use crate::i18n::{AdminAction, Translated};

/// An action of the tab: what it sends, if anything.
pub(super) fn act(form: Form<'_>, action: AdminMemberIntent) -> Option<Request> {
    match action {
        AdminMemberIntent::Kick(user) => {
            form.panel.pending = Some(Pending::Kick(user));
            None
        }
        AdminMemberIntent::StartBan(user) => {
            form.panel.start_ban(user, form.revisions);
            None
        }
        AdminMemberIntent::SelectBan(choice) => {
            if let Some(ban) = form.panel.members.ban.as_mut() {
                ban.choice = choice;
                ban.error = None;
            }
            None
        }
        AdminMemberIntent::ConfirmBan => ban(form),
        AdminMemberIntent::SetRole(user_id, role) => Some((
            ClientMessage::SetRole { user_id, role },
            AdminAction::SetRole,
        )),
    }
}

fn ban(form: Form<'_>) -> Option<Request> {
    let draft = form.panel.members.ban.as_mut()?;
    match ban_duration(draft.choice, draft.custom.text()) {
        Ok(duration) => {
            let user_id = draft.user;
            form.panel.members.ban = None;
            Some((ClientMessage::Ban { user_id, duration }, AdminAction::Ban))
        }
        Err(error) => {
            draft.error = Some(Translated::new(|lang| error.text(lang).to_owned()));
            None
        }
    }
}
