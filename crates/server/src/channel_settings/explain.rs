//! `explain_access`, « See as » (F610): read by the admins, without changing
//! nor announcing anything.

use disvoice_protocol::{AccessSubject, ChannelId, ErrorCode, ServerMessage, SettingsEvent};

use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{
    Action, HistoryFloor, NotExplained, Powers, Roles, Viewer, authorize, explain,
};
use crate::storage::SqliteStore;

impl From<NotExplained> for ErrorCode {
    fn from(error: NotExplained) -> Self {
        match error {
            NotExplained::NotFound => Self::NotFound,
            NotExplained::Unexpected(_) | NotExplained::OutOfBounds(_) => internal(error),
        }
    }
}

/// Answers what `subject` may do in this channel now, and why: with the roles
/// and the lists of one instant, and the seat where a member was moved (F110).
pub(super) async fn answer(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    subject: AccessSubject,
) -> Result<(), ErrorCode> {
    let guest = match subject {
        AccessSubject::Role { .. } => None,
        AccessSubject::Member { user_id } => {
            let session = context.hub.session_of(user_id).await.map_err(internal)?;
            session.and_then(|session| session.guest)
        }
    };
    let judge = |powers| authorize(powers, Action::SetChannels);
    let read = move |store: &mut SqliteStore| {
        let stored = store.stored_rights()?;
        let powers = powers_of(&stored.roles, subject).ok_or(ErrorCode::NotFound)?;
        let viewer = Viewer {
            guest,
            ..Viewer::new(powers, HistoryFloor::default())
        };
        explain(&stored, viewer, channel_id).map_err(ErrorCode::from)
    };
    let actions = context.run_if(caller.user_id, judge, read).await?;
    let event = SettingsEvent::AccessExplained {
        channel_id,
        subject,
        actions,
    };
    let message = ServerMessage::Settings(event);
    let answered = context.hub.answer(caller.session(), message).await;
    answered.map_err(internal)
}

fn powers_of(roles: &Roles, subject: AccessSubject) -> Option<Powers> {
    match subject {
        AccessSubject::Role { role_id } => roles.powers_of_role(role_id),
        AccessSubject::Member { user_id } => roles.powers_of(user_id),
    }
}
