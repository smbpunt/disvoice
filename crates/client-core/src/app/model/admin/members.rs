//! "Members" tab of the administration menu (F41, F585): role, kick, ban and
//! its end.

use disvoice_protocol::{ClientMessage, ErrorCode, UserId};

use super::super::super::intent::AdminMemberIntent;
use super::super::super::panels::admin::ban_duration;
use super::{Form, Request};
use crate::i18n::{AdminAction, Translated};
use crate::servers::RequestError;
use crate::state::ServerState;

/// An action of the tab: what it sends, if anything. Nothing is done to
/// oneself from there (D52).
pub(super) fn act(
    form: Form<'_>,
    action: AdminMemberIntent,
    state: &ServerState,
) -> Option<Request> {
    let other = |user: UserId| (user != state.user_id()).then_some(user);
    match action {
        AdminMemberIntent::Kick(user) => {
            let user_id = other(user)?;
            Some((ClientMessage::Kick { user_id }, AdminAction::Kick))
        }
        AdminMemberIntent::StartBan(user) => {
            form.panel.start_ban(other(user)?, form.revisions);
            None
        }
        AdminMemberIntent::SelectBan(choice) => {
            if let Some(ban) = form.panel.members.ban.as_mut() {
                ban.choice = choice;
                ban.error = None;
            }
            None
        }
        AdminMemberIntent::CancelBan => {
            form.panel.members.ban = None;
            None
        }
        AdminMemberIntent::ConfirmBan => ban(form),
        AdminMemberIntent::LiftBan(public_key) => {
            Some((ClientMessage::Unban { public_key }, AdminAction::LiftBan))
        }
        AdminMemberIntent::SetRole(user, role) => {
            let user_id = other(user)?;
            let request = state.role_request(user_id, role)?;
            Some((ClientMessage::Roles(request), AdminAction::SetRole))
        }
        // Sent by `settle_member_lists`.
        AdminMemberIntent::SeeMore(list) => {
            form.panel.members.lists.see_more(list);
            None
        }
        AdminMemberIntent::Retry => {
            form.panel.members.lists.ask();
            None
        }
        AdminMemberIntent::ClearSearch => {
            form.panel.members.search.write("", form.revisions);
            None
        }
    }
}

/// Refused because nobody else would be an admin: the only reason the server
/// has to find a change of role impossible.
pub(super) fn keeps_last_admin(action: AdminAction, error: &RequestError) -> bool {
    action == AdminAction::SetRole && *error == RequestError::Rejected(ErrorCode::InvalidState)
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
