//! Types added by version 17 (roles and rights): their bounds, their JSON
//! form, and the values the other tests share.

use serde_json::{Value, json};

use crate::types::tests_v14::{accepts, assert_json, without};
use crate::*;

/// Role of this identifier.
pub(crate) fn role(id: u64) -> RoleId {
    RoleId::new(id).unwrap()
}

/// Someone with these roles, protected this way.
pub(crate) fn standing(roles: &[u64], protections: &[Protection]) -> Standing {
    Standing {
        roles: HeldRoles::new(roles.iter().copied().map(role).collect()).unwrap(),
        protections: Protections::new(protections.to_vec()).unwrap(),
    }
}

/// Someone with role 4 and nothing else.
pub(crate) fn member() -> Standing {
    standing(&[4], &[])
}

/// An admin.
pub(crate) fn admin() -> Standing {
    standing(&[1], &[Protection::Admin])
}

/// The roles of a server that has one, seen by whoever has no right.
pub(crate) fn roles_view() -> RolesView {
    let info = RoleInfo {
        id: role(4),
        name: RoleName::new("Membre").unwrap(),
        color: RoleColor::Blue,
        kind: RoleKind::Custom,
    };
    RolesView {
        list: RoleList::new(vec![info]).unwrap(),
        access: Access::Member {
            rights: ServerRights::default(),
            may_give: RoleIds::default(),
        },
    }
}

/// The frame of `roles_view`.
pub(crate) fn roles_json() -> Value {
    json!({"list": [{"id": 4, "name": "Membre", "color": "blue", "kind": "custom"}],
           "access": {"kind": "member", "rights": [], "may_give": []}})
}

/// F592: 1 to 32 characters on one line, compared whatever the case.
#[test]
fn a_role_has_a_short_name_compared_without_case() {
    for name in ["M", "Membre", &"é".repeat(32)] {
        assert!(RoleName::new(name).is_ok(), "{name}");
    }
    for name in ["", " ", " Membre", "a\nb", &"é".repeat(33)] {
        assert!(RoleName::new(name).is_err(), "{name:?}");
    }
    let key = |name: &str| RoleName::new(name).unwrap().key();
    assert_eq!(key("ÉLITE"), key("élite"));
    assert_ne!(key("Raid"), key("Raids"));
}

/// F592: nine colors, no other.
#[test]
fn a_role_has_one_of_nine_colors() {
    let names = [
        "white",
        "blue",
        "green",
        "purple",
        "pink",
        "orange",
        "turquoise",
        "yellow",
        "gray",
    ];
    for (color, name) in RoleColor::ALL.into_iter().zip(names) {
        assert_json(color, json!(name));
    }
    assert!(!accepts::<RoleColor>(json!("red")));
    assert!(!accepts::<RoleColor>(json!("#0000ff")));
}

/// F598: seven rights, each once in a set.
#[test]
fn there_are_seven_rights_on_the_server() {
    let names = json!([
        "manage_channels",
        "moderate_messages",
        "moderate_voice",
        "manage_members",
        "give_roles",
        "manage_gifs",
        "see_members"
    ]);
    let all = ServerRights::new(ServerRight::ALL.to_vec()).unwrap();
    assert_json(all, names);
    assert!(!accepts::<ServerRights>(json!([
        "give_roles",
        "give_roles"
    ])));
    assert!(!accepts::<ServerRights>(json!(["manage_roles"])));
}

#[test]
fn a_standing_has_a_role_and_its_protections() {
    let protections = [
        Protection::Admin,
        Protection::ManageMembers,
        Protection::GiveRoles,
    ];
    let expected = json!({"roles": [1, 4],
                          "protections": ["admin", "manage_members", "give_roles"]});
    assert_json(standing(&[1, 4], &protections), expected.clone());
    for field in ["roles", "protections"] {
        assert!(!accepts::<Standing>(without(&expected, field)), "{field}");
    }
    for wrong in [json!([]), json!([4, 4]), json!([0])] {
        let mut frame = expected.clone();
        frame["roles"] = wrong;
        assert!(!accepts::<Standing>(frame));
    }
    assert!(admin().has(Protection::Admin));
    assert!(!member().has(Protection::Admin));
}

/// F592: a server has 50 roles at most, each once.
#[test]
fn a_server_has_fifty_roles_at_most() {
    let list = |count: u64| {
        let one = &roles_view().list.into_inner()[0];
        let roles = (1..=count).map(|id| RoleInfo {
            id: role(id),
            ..one.clone()
        });
        RoleList::new(roles.collect())
    };
    assert!(list(50).is_ok());
    assert!(list(51).is_err());
    let twice = [roles_view().list, roles_view().list].map(RoleList::into_inner);
    assert!(RoleList::new(twice.concat()).is_err());
}

/// The parents and the rights of the roles are told to the admins alone: a
/// member has no field for them.
#[test]
fn only_an_admin_has_the_settings_of_the_roles() {
    assert_json(roles_view(), roles_json());
    let settings = RoleSettings {
        role_id: role(4),
        parent_id: Some(role(3)),
        rights: ServerRights::new(vec![ServerRight::SeeMembers]).unwrap(),
    };
    let admin = Access::Admin {
        settings: RoleSettingsList::new(vec![settings]).unwrap(),
    };
    let expected = json!({"kind": "admin", "settings": [
        {"role_id": 4, "parent_id": 3, "rights": ["see_members"]}]});
    assert_json(admin, expected.clone());
    let without_parent = without(&expected["settings"][0], "parent_id");
    assert!(!accepts::<RoleSettings>(without_parent));
}
