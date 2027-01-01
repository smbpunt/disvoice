//! "Members" tab of the administration menu (F41, F585, F616): roles given and
//! taken away, kick, ban and its end.

use disvoice_protocol::{ClientMessage, ErrorCode, RoleRequest, UserId};

use super::super::super::intent::AdminMemberIntent;
use super::super::super::panels::admin::ban_duration;
use super::{Form, Request};
use crate::i18n::{AdminAction, Translated};
use crate::servers::RequestError;
use crate::state::ServerState;
use crate::state::rights::{MemberGesture, ServerRight};

/// An action of the tab: what it sends, if anything, and only what its row
/// offers now.
pub(super) fn act(
    form: Form<'_>,
    action: AdminMemberIntent,
    state: &ServerState,
) -> Option<Request> {
    let members = &form.panel.members;
    let may = |user: UserId, gesture| members.allows(user, gesture, state).then_some(user);
    match action {
        AdminMemberIntent::Kick(user) => {
            let user_id = may(user, MemberGesture::Kick)?;
            Some((ClientMessage::Kick { user_id }, AdminAction::Kick))
        }
        AdminMemberIntent::StartBan(user) => {
            let user = may(user, MemberGesture::Ban)?;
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
        AdminMemberIntent::CancelBan => {
            form.panel.members.ban = None;
            None
        }
        AdminMemberIntent::ConfirmBan => ban(form, state),
        AdminMemberIntent::LiftBan(public_key) => state
            .may(ServerRight::ManageMembers)
            .then_some((ClientMessage::Unban { public_key }, AdminAction::LiftBan)),
        AdminMemberIntent::GiveRole(user, role_id) => {
            let user_id = may(user, MemberGesture::GiveRole(role_id))?;
            let request = RoleRequest::GrantRole { user_id, role_id };
            Some((ClientMessage::Roles(request), AdminAction::SetRole))
        }
        AdminMemberIntent::TakeRole(user, role_id) => {
            let user_id = may(user, MemberGesture::TakeRole(role_id))?;
            let request = RoleRequest::RevokeRole { user_id, role_id };
            Some((ClientMessage::Roles(request), AdminAction::SetRole))
        }
        AdminMemberIntent::Filter(filter) => {
            form.panel.members.filter = filter;
            None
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

fn ban(form: Form<'_>, state: &ServerState) -> Option<Request> {
    let members = &mut form.panel.members;
    let user = members.ban.as_ref()?.user;
    if !members.allows(user, MemberGesture::Ban, state) {
        return None;
    }
    let draft = members.ban.as_mut()?;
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
