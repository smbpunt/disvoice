//! The changes that the server asks an agreement for (F596, F609, F614): one
//! window for all of them, what it says, and what "yes" and "Annuler" do. The
//! window itself, as part of the page: `admin_question`.

mod cases;
mod turns;
mod words;

use disvoice_protocol::{
    BoundedList, CleanupCount, ClientMessage, ErrorCode, Impact, ImpactId, ImpactKind, KeepChange,
    KeepChanges, Kept, MemberCount, Retention, RoleId, RoleIds, RoleRequest, SettingsRequest,
    ViewChange, ViewChanges,
};

use super::storage::{A, panel};
use super::{Harness, channel};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminIntent, Intent};
use crate::app::view::AdminQuestionView;
use crate::servers::RequestError;

/// Files, then messages.
pub(super) type Durations = (Retention, Retention);

fn roles(ids: &[u64]) -> RoleIds {
    let ids = ids.iter().map(|id| RoleId::new(*id).unwrap());
    RoleIds::new(ids.collect()).unwrap()
}

/// These channels are seen by these roles, then by those.
pub(super) fn seen(changes: &[(u64, &[u64], &[u64])]) -> ViewChanges {
    let channels = changes.iter().map(|(id, before, after)| ViewChange {
        channel_id: channel(*id),
        before: roles(before),
        after: roles(after),
    });
    ViewChanges {
        channels: BoundedList::new(channels.collect()).unwrap(),
        total: changes.len().try_into().unwrap(),
    }
}

fn kept((keep_files, keep_messages): Durations) -> Kept {
    Kept {
        keep_files,
        keep_messages,
    }
}

/// These channels are kept so long, then so long.
pub(super) fn shorter(changes: &[(u64, Durations, Durations)]) -> KeepChanges {
    let channels = changes.iter().map(|(id, before, after)| KeepChange {
        channel_id: channel(*id),
        before: kept(*before),
        after: kept(*after),
    });
    KeepChanges {
        channels: BoundedList::new(channels.collect()).unwrap(),
        total: changes.len().try_into().unwrap(),
    }
}

fn named(id: u8, kind: ImpactKind) -> Impact {
    Impact {
        id: ImpactId::from_bytes([id; 32]),
        kind,
    }
}

/// Channels seen by more people, and nothing else.
pub(super) fn opening(id: u8, changes: &[(u64, &[u64], &[u64])]) -> Impact {
    let kind = ImpactKind::Channels {
        opened: seen(changes),
        shortened: KeepChanges::default(),
        leaving: CleanupCount::default(),
    };
    named(id, kind)
}

/// Channels kept for less time, and nothing else.
pub(super) fn shortening(
    id: u8,
    changes: &[(u64, Durations, Durations)],
    leaving: CleanupCount,
) -> Impact {
    let kind = ImpactKind::Channels {
        opened: ViewChanges::default(),
        shortened: shorter(changes),
        leaving,
    };
    named(id, kind)
}

/// A role deleted, that so many members have.
fn deleting(id: u8, (role, holders): (u64, u64), closed: &[(u64, &[u64], &[u64])]) -> Impact {
    let kind = ImpactKind::RoleDeleted {
        role_id: RoleId::new(role).unwrap(),
        holders: MemberCount::new(holders).unwrap(),
        closed: seen(closed),
    };
    named(id, kind)
}

/// The only change among these commands: what was sent, and what its answer
/// comes back with.
#[track_caller]
pub(super) fn change(commands: &[Command]) -> (ClientMessage, Purpose) {
    let mut changes = commands.iter().filter_map(|command| match command {
        Command::Request {
            server: A,
            message,
            purpose: purpose @ Purpose::Change(_),
        } => Some((message.clone(), purpose.clone())),
        _ => None,
    });
    let first = changes.next();
    assert!(
        changes.next().is_none(),
        "one change expected: {commands:?}"
    );
    first.unwrap_or_else(|| panic!("a change expected, got {commands:?}"))
}

/// The server refuses the change just sent, for this reason.
#[track_caller]
pub(super) fn refused(harness: &mut Harness, sent: &[Command], code: ErrorCode) -> Vec<Command> {
    let (_, purpose) = change(sent);
    let refusal = Err(RequestError::Rejected(code));
    let (states, model) = (&harness.states, &mut harness.model);
    model.request_answered(A, purpose, refusal, states)
}

/// The server answers the change just sent by asking for an agreement.
#[track_caller]
pub(super) fn asks(harness: &mut Harness, sent: &[Command], impact: Impact) -> Vec<Command> {
    let impact = Box::new(impact);
    refused(harness, sent, ErrorCode::ConfirmationRequired { impact })
}

/// The window shown, if there is one.
pub(super) fn question(harness: &Harness) -> Option<AdminQuestionView> {
    panel(harness).question
}

/// "Yes" to what `impact` showed.
pub(super) fn agree(harness: &mut Harness, impact: &Impact) -> Vec<Command> {
    harness.intent(Intent::Admin(AdminIntent::Agree(impact.id)))
}

/// The agreement that a change carries.
pub(super) fn agreement(message: &ClientMessage) -> Option<ImpactId> {
    match message {
        ClientMessage::MoveChannel { confirmed, .. }
        | ClientMessage::DeleteCategory { confirmed, .. }
        | ClientMessage::Roles(
            RoleRequest::SetRoleParent { confirmed, .. }
            | RoleRequest::DeleteRole { confirmed, .. },
        )
        | ClientMessage::Settings(
            SettingsRequest::SetSetting { confirmed, .. }
            | SettingsRequest::ResetSetting { confirmed, .. }
            | SettingsRequest::ResetSettings { confirmed, .. },
        ) => *confirmed,
        other => panic!("a change that may be asked about, got {other:?}"),
    }
}
