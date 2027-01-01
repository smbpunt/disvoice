//! Pencil and trash of the roles (F568, F569, F592, F593).

use std::sync::Arc;
use std::time::Duration;

use super::super::storage::{TestClock, advance};
use super::*;
use crate::app::arming::ArmTarget;
use crate::app::command::Command;
use crate::app::inline_edit::EditTarget;
use crate::app::intent::GestureIntent;

/// The pencil of a role, and a name typed in its field.
fn typing(id: u64, name: &str) -> Harness {
    let mut harness = tab();
    let edit = GestureIntent::EditName(EditTarget::Role(A, role(id)));
    harness.intent(Intent::Gesture(edit));
    harness.intent(Intent::Edit(Field::Rename, name.into()));
    harness
}

/// Enter: what leaves, and what for.
fn enter(harness: &mut Harness) -> Option<(RoleRequest, Purpose)> {
    let commands = harness.intent(Intent::Submit(Field::Rename));
    commands.into_iter().find_map(|command| match command {
        Command::Request {
            message: ClientMessage::Roles(request),
            purpose,
            ..
        } => Some((request, purpose)),
        _ => None,
    })
}

/// The refusal under the open field; `None` without a field.
fn why(harness: &Harness) -> Option<String> {
    let view = view(harness);
    let field = all(&view)
        .into_iter()
        .find_map(|row| row.name.editing.clone());
    field?.error
}

/// F592, F593: any role takes another name, a built-in one too; a name taken
/// is said under its field.
#[test]
fn a_role_is_renamed_in_its_row() {
    for id in [HELPER, ADMIN, VISITOR, EVERYONE] {
        let mut harness = typing(id, " Anciens ");
        let (request, purpose) = enter(&mut harness).expect("a request");
        assert_eq!(
            request,
            RoleRequest::RenameRole {
                role_id: role(id),
                name: RoleName::new("Anciens").unwrap(),
            }
        );
        let taken = Err(RequestError::Rejected(ErrorCode::InvalidState));
        harness
            .model
            .request_answered(A, purpose, taken, &harness.states);
        assert_eq!(
            why(&harness).as_deref(),
            Some("ce nom est déjà celui d'un autre rôle")
        );
        let (_, purpose) = enter(&mut harness).expect("a request");
        harness
            .model
            .request_answered(A, purpose, Ok(()), &harness.states);
        assert!(harness.view().renaming.is_none());
    }
    let mut harness = typing(HELPER, &"a".repeat(33));
    assert!(enter(&mut harness).is_none());
}

/// F568: the role disappears while its name is typed: the field closes and it
/// is said.
#[test]
fn a_role_that_disappears_closes_its_field() {
    let mut harness = typing(HELPER, "Anciens");
    harness.message(A, told(&chain()[1..]));
    assert!(harness.view().renaming.is_none());
    assert!(harness.view().said().is_some());
}

/// F569: the trash takes two presses, and never deletes a built-in role;
/// deleted first by another admin, it is not a refusal.
#[test]
fn a_role_is_deleted_in_two_presses() {
    let press = |harness: &mut Harness, id| {
        let arm = GestureIntent::Arm(ArmTarget::Role(A, role(id)));
        asked(request(&harness.intent(Intent::Gesture(arm))))
    };
    let mut harness = tab();
    harness.model.storage.clock = Arc::new(TestClock::stopped());
    assert_eq!(press(&mut harness, HELPER), None);
    let armed = view(&harness).created.remove(0).delete.expect("a trash");
    assert!(armed.armed);
    assert_eq!(armed.question, "Supprimer ?");
    advance(&mut harness, Duration::from_secs(1));
    let deleted = RoleRequest::DeleteRole {
        role_id: role(HELPER),
        confirmed: None,
    };
    assert_eq!(press(&mut harness, HELPER), Some(deleted));
    let gone = refuse(&mut harness, AdminAction::DeleteRole, ErrorCode::NotFound);
    assert_eq!(gone, None);
    for id in [ADMIN, VISITOR, EVERYONE] {
        assert_eq!(press(&mut harness, id), None);
        advance(&mut harness, Duration::from_secs(1));
        assert_eq!(press(&mut harness, id), None);
    }
}
