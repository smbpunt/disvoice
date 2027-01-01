//! Frames added by version 17 (V1.16, roles and rights): their JSON form,
//! what each session is told, and their heaviest ones.

use serde_json::{Value, json};

use crate::messages::tests_v14::{read_client, read_server};
use crate::types::tests_v14::{assert_json, without};
use crate::types::tests_v17::{admin, member, role, roles_json, roles_view, standing};
use crate::*;

mod explain;
mod impact;
mod settings;
mod size;
mod speech;

#[test]
fn constants_of_version_seventeen() {
    assert_eq!(PROTOCOL_VERSION, 17);
    assert_eq!(MAX_ROLES, 50, "F592");
}

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

/// Checks the JSON of a request; each field is required.
fn assert_request(request: RoleRequest, mut expected: Value) {
    let message = ClientMessage::Roles(request);
    let fields: Vec<String> = expected.as_object().unwrap().keys().cloned().collect();
    expected["request_id"] = json!(1);
    let sent = ClientFrame {
        request_id: RequestId(1),
        message: message.clone(),
    };
    assert_eq!(serde_json::to_value(&sent).unwrap(), expected);
    assert_eq!(read_client(expected.clone()).unwrap(), message);
    for field in fields {
        assert!(read_client(without(&expected, &field)).is_err(), "{field}");
    }
}

/// Same for a message of the server.
fn assert_event(event: RoleEvent, expected: Value) {
    assert_json(ServerMessage::Roles(event), expected.clone());
    for field in expected.as_object().unwrap().keys() {
        assert!(read_server(without(&expected, field)).is_err(), "{field}");
    }
}

/// F592 to F596.
#[test]
fn the_requests_on_a_role_have_this_shape() {
    let (role_id, parent_id) = (role(5), role(4));
    let name = || RoleName::new("Raid").unwrap();
    assert_request(
        RoleRequest::CreateRole {
            name: name(),
            color: RoleColor::Orange,
            parent_id,
        },
        json!({"type": "create_role", "name": "Raid", "color": "orange", "parent_id": 4}),
    );
    assert_request(
        RoleRequest::RenameRole {
            role_id,
            name: name(),
        },
        json!({"type": "rename_role", "role_id": 5, "name": "Raid"}),
    );
    assert_request(
        RoleRequest::SetRoleColor {
            role_id,
            color: RoleColor::Gray,
        },
        json!({"type": "set_role_color", "role_id": 5, "color": "gray"}),
    );
    assert_request(
        RoleRequest::MoveRole {
            role_id,
            position: Position(2),
        },
        json!({"type": "move_role", "role_id": 5, "position": 2}),
    );
    assert_request(
        RoleRequest::SetRoleParent {
            role_id,
            parent_id,
            confirmed: None,
        },
        json!({"type": "set_role_parent", "role_id": 5, "parent_id": 4, "confirmed": null}),
    );
    assert_request(
        RoleRequest::DeleteRole {
            role_id,
            confirmed: None,
        },
        json!({"type": "delete_role", "role_id": 5, "confirmed": null}),
    );
}

/// F598: a right is given to a role, or taken back.
#[test]
fn the_right_of_a_role_has_this_shape() {
    let role_id = role(5);
    for (state, written) in [
        (RightState::Given, "given"),
        (RightState::NotGiven, "not_given"),
    ] {
        assert_request(
            RoleRequest::SetRoleRight {
                role_id,
                right: ServerRight::GiveRoles,
                state,
            },
            json!({"type": "set_role_right", "role_id": 5, "right": "give_roles",
                   "state": written}),
        );
    }
}

/// F594: `set_role`, which it replaces, is refused.
#[test]
fn a_role_is_given_and_taken_back() {
    let (user_id, role_id) = (user(7), role(5));
    assert_request(
        RoleRequest::GrantRole { user_id, role_id },
        json!({"type": "grant_role", "user_id": 7, "role_id": 5}),
    );
    assert_request(
        RoleRequest::RevokeRole { user_id, role_id },
        json!({"type": "revoke_role", "user_id": 7, "role_id": 5}),
    );
    let old = json!({"request_id": 1, "type": "set_role", "user_id": 7, "role": "admin"});
    assert!(read_client(old).is_err());
}

#[test]
fn the_events_on_the_roles_have_this_shape() {
    assert_event(
        RoleEvent::RolesChanged {
            roles: roles_view(),
        },
        json!({"type": "roles_changed", "roles": roles_json()}),
    );
    let changed = |id, standing| MemberStanding {
        user_id: user(id),
        standing,
    };
    let members = vec![changed(7, admin()), changed(8, member())];
    assert_event(
        RoleEvent::MemberRolesChanged {
            members: ChangedMembers::new(members).unwrap(),
        },
        json!({"type": "member_roles_changed", "members": [
            {"user_id": 7, "roles": [1], "protections": ["admin"]},
            {"user_id": 8, "roles": [4], "protections": []}]}),
    );
    let old = json!({"type": "role_changed", "user_id": 7, "role": "admin"});
    assert!(read_server(old).is_err());
}

/// F592: the only error code added by this version.
#[test]
fn a_cycle_has_its_own_code() {
    assert_json(ErrorCode::RoleCycle, json!({"code": "role_cycle"}));
}

/// The heaviest roles there can be: 50, with the longest names, and someone
/// who has them all.
fn heaviest() -> (Vec<RoleInfo>, Vec<RoleId>) {
    let ids: Vec<RoleId> = (0..50).map(|rank| role(999_950 + rank)).collect();
    let info = |id: &RoleId| RoleInfo {
        id: *id,
        name: RoleName::new("😀".repeat(MAX_ROLE_NAME_CHARS)).unwrap(),
        color: RoleColor::Turquoise,
        kind: RoleKind::Everyone,
    };
    (ids.iter().map(info).collect(), ids)
}

/// Both fit in a frame, and leave room in that of the connection.
#[test]
fn the_heaviest_events_fit() {
    let (list, ids) = heaviest();
    let settings = |role_id: &RoleId| RoleSettings {
        role_id: *role_id,
        parent_id: Some(ids[0]),
        rights: ServerRights::new(ServerRight::ALL.to_vec()).unwrap(),
    };
    let settings = RoleSettingsList::new(ids.iter().map(settings).collect()).unwrap();
    let roles = RoleEvent::RolesChanged {
        roles: RolesView {
            list: RoleList::new(list).unwrap(),
            access: Access::Admin { settings },
        },
    };
    let raw: Vec<u64> = ids.iter().map(|id| id.get()).collect();
    let all = [
        Protection::Admin,
        Protection::ManageMembers,
        Protection::GiveRoles,
    ];
    let members = (0..MAX_CHANGED_MEMBERS as u64).map(|rank| MemberStanding {
        user_id: user(u64::MAX - rank),
        standing: standing(&raw, &all),
    });
    let members = RoleEvent::MemberRolesChanged {
        members: ChangedMembers::new(members.collect()).unwrap(),
    };
    for (event, max) in [(roles, MAX_FRAME_BYTES / 2), (members, MAX_FRAME_BYTES / 2)] {
        let message = ServerMessage::Roles(event);
        let size = serde_json::to_string(&message).unwrap().len();
        println!("heaviest event: {size} bytes");
        assert!(size <= max, "{size} bytes");
        assert!(size > max / 4, "{size} bytes: not the heaviest");
    }
}
