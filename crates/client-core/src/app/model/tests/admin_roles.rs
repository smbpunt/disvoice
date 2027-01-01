//! "Roles" tab of the administration (F592, F593, F595): its creation line, the
//! parents offered, where a right comes from, the built-in roles, and what a
//! role that disappears closes. Its order: `moves`. What the server makes of
//! it: `tests/admin_roles.rs`.

mod holders;
mod moves;
mod names;

use disvoice_protocol::{
    Access, ClientMessage, ErrorCode, RightState, RoleColor, RoleEvent, RoleId, RoleInfo, RoleKind,
    RoleList, RoleName, RoleRequest, RoleSettings, RoleSettingsList, RolesView, ServerMessage,
    ServerRight, ServerRights,
};

use super::Harness;
use super::admin::{admin, request};
use super::admin_page_escape::page;
use super::storage::{A, panel};
use crate::app::NamedColor;
use crate::app::command::Purpose;
use crate::app::intent::{AdminIntent, AdminRoleIntent, AdminTab, Field, Intent};
use crate::app::view::{
    AdminRoleView, AdminRolesView, CheckRowView, CheckState, RoleRightsView, RoleSettingsView,
};
use crate::i18n::AdminAction;
use crate::servers::RequestError;

const ADMIN: u64 = 1;
const VISITOR: u64 = 2;
const EVERYONE: u64 = 3;
pub(super) const HELPER: u64 = 10;
pub(super) const MODERATOR: u64 = 11;
pub(super) const MEMBER: u64 = 12;

fn role(id: u64) -> RoleId {
    RoleId::new(id).unwrap()
}

/// A role: its number, its name, its parent and what it gives by itself.
pub(super) type Made = (u64, &'static str, Option<u64>, Vec<ServerRight>);

fn info((id, name, ..): &Made) -> RoleInfo {
    RoleInfo {
        id: role(*id),
        name: RoleName::new(*name).unwrap(),
        color: match *id {
            HELPER => RoleColor::Purple,
            _ => RoleColor::Gray,
        },
        kind: match *id {
            ADMIN => RoleKind::Admin,
            VISITOR => RoleKind::Visitor,
            EVERYONE => RoleKind::Everyone,
            _ => RoleKind::Custom,
        },
    }
}

/// What the server says after a change: Admin, these roles, then the others.
pub(super) fn told(created: &[Made]) -> ServerMessage {
    let mut all = vec![(ADMIN, "Admin", None, Vec::new())];
    all.extend_from_slice(created);
    all.push((VISITOR, "Visiteur", None, Vec::new()));
    all.push((
        EVERYONE,
        "Tout le monde",
        None,
        vec![ServerRight::SeeMembers],
    ));
    let settings = all.iter().map(|(id, _, parent, rights)| RoleSettings {
        role_id: role(*id),
        parent_id: parent.map(role),
        rights: ServerRights::new(rights.clone()).unwrap(),
    });
    let roles = RolesView {
        list: RoleList::new(all.iter().map(info).collect()).unwrap(),
        access: Access::Admin {
            settings: RoleSettingsList::new(settings.collect()).unwrap(),
        },
    };
    ServerMessage::Roles(RoleEvent::RolesChanged { roles })
}

/// « Aide » over « Modérateur » over « Membre », each with the rights of the
/// next one, the last with everybody's.
pub(super) fn chain() -> Vec<Made> {
    use ServerRight::{GiveRoles, ManageChannels, ManageGifs, ModerateMessages};
    vec![
        (HELPER, "Aide", Some(MODERATOR), vec![GiveRoles, ManageGifs]),
        (
            MODERATOR,
            "Modérateur",
            Some(MEMBER),
            vec![ModerateMessages],
        ),
        (
            MEMBER,
            "Membre",
            Some(EVERYONE),
            vec![ManageChannels, ManageGifs],
        ),
    ]
}

/// As many roles as a server may have, the built-in ones included.
fn full() -> Vec<Made> {
    let created = (100..147).map(|id| {
        let name: &'static str = format!("rôle {id}").leak();
        (id, name, Some(EVERYONE), Vec::new())
    });
    created.collect()
}

fn tab() -> Harness {
    let mut harness = page(AdminTab::Roles);
    harness.message(A, told(&chain()));
    harness
}

fn act(harness: &mut Harness, action: AdminRoleIntent) -> Option<RoleRequest> {
    asked(admin(harness, AdminIntent::Roles(action)))
}

fn asked(message: Option<ClientMessage>) -> Option<RoleRequest> {
    message.map(|message| match message {
        ClientMessage::Roles(request) => request,
        other => panic!("a request on the roles, got {other:?}"),
    })
}

fn view(harness: &Harness) -> AdminRolesView {
    panel(harness).roles
}

fn all(view: &AdminRolesView) -> Vec<&AdminRoleView> {
    let rows = view.top.iter().chain(&view.created).chain(&view.bottom);
    rows.collect()
}

fn open(harness: &mut Harness, id: u64) -> RoleSettingsView {
    act(harness, AdminRoleIntent::OpenSettings(role(id)));
    view(harness).settings.expect("its settings")
}

fn boxes(settings: RoleSettingsView) -> Vec<CheckRowView> {
    match settings.rights {
        RoleRightsView::Boxes(rows) => rows,
        RoleRightsView::Fixed(why) => panic!("boxes, got {why}"),
    }
}

fn refuse(harness: &mut Harness, action: AdminAction, code: ErrorCode) -> Option<String> {
    let refused = Err(RequestError::Rejected(code));
    harness
        .model
        .request_answered(A, Purpose::Admin(action), refused, &harness.states);
    panel(harness).error
}

/// F592, F595: the roles in the order of the server, each with its colour and
/// whose rights it has too, never said to inherit.
#[test]
fn the_list_follows_the_order_of_the_server() {
    let harness = tab();
    let view = view(&harness);
    let shown = all(&view)
        .into_iter()
        .map(|row| (row.name.text.as_str(), row.under.as_str()));
    assert_eq!(
        shown.collect::<Vec<_>>(),
        [
            ("Admin", "Peut tout"),
            ("Aide", "A aussi les droits de : Modérateur"),
            ("Modérateur", "A aussi les droits de : Membre"),
            ("Membre", "A aussi les droits de : Tout le monde"),
            ("Visiteur", "Qui n'a aucun autre rôle"),
            ("Tout le monde", "La base commune à tous"),
        ]
    );
    assert_eq!(view.created[0].color, NamedColor::Violet);
}

/// F592: name, colour and parent leave together; the name is emptied, the
/// choices stay for the next one.
#[test]
fn a_role_is_created_from_one_line() {
    let mut harness = tab();
    harness.intent(Intent::Edit(Field::NewRole, " Raids ".into()));
    assert_eq!(view(&harness).new_parent.value, "Tout le monde");
    let colors = view(&harness).new_colors;
    harness.choose(&colors, "Rose");
    let parents = view(&harness).new_parent;
    harness.choose(&parents, "Membre");
    let sent = harness.intent(Intent::Submit(Field::NewRole));
    assert_eq!(
        asked(request(&sent)),
        Some(RoleRequest::CreateRole {
            name: RoleName::new("Raids").unwrap(),
            color: RoleColor::Pink,
            parent_id: role(MEMBER),
        })
    );
    let after = view(&harness);
    assert_eq!(after.new_name.text, "");
    assert_eq!(after.new_color, NamedColor::Pink);
    assert_eq!(after.new_parent.value, "Membre");
    // The parent chosen is gone: everybody's rights again.
    harness.message(A, told(&chain()[..2]));
    assert_eq!(view(&harness).new_parent.value, "Tout le monde");
}

/// F592: an empty name is refused here, with the rule.
#[test]
fn a_role_needs_a_name() {
    let mut harness = tab();
    harness.intent(Intent::Edit(Field::NewRole, "  ".into()));
    assert_eq!(act(&mut harness, AdminRoleIntent::Create), None);
    assert_eq!(
        panel(&harness).error.as_deref(),
        Some("Le nom d'un rôle fait de 1 à 32 caractères, sur une ligne")
    );
}

/// F592: a name taken, whatever its case, or a list already full is said
/// before anything leaves; the name stays, to be corrected.
#[test]
fn a_role_known_to_be_refused_keeps_its_name() {
    let mut harness = tab();
    for (name, why) in [
        ("membre", "ce nom est déjà celui d'un autre rôle"),
        ("Raids", "le serveur a déjà 50 rôles, le maximum"),
    ] {
        harness.intent(Intent::Edit(Field::NewRole, name.into()));
        assert_eq!(act(&mut harness, AdminRoleIntent::Create), None);
        let said = panel(&harness).error;
        assert_eq!(said, Some(format!("Création du rôle : {why}")));
        assert_eq!(view(&harness).new_name.text, name);
        harness.message(A, told(&full()));
    }
}

/// F592: the parents offered never close a loop, and are neither Admin nor the
/// visitors.
#[test]
fn the_parents_offered_never_loop() {
    let mut harness = tab();
    let labels = |view: &crate::app::view::SelectView| {
        let options = view.options.iter();
        options
            .map(|option| option.label.clone())
            .collect::<Vec<_>>()
    };
    let everyone = "Tout le monde";
    let new = view(&harness).new_parent;
    assert_eq!(labels(&new), ["Aide", "Modérateur", "Membre", everyone]);
    for (id, expected) in [
        (HELPER, vec!["Modérateur", "Membre", everyone]),
        (MODERATOR, vec!["Membre", everyone]),
        (MEMBER, vec![everyone]),
    ] {
        let parent = open(&mut harness, id).parent.expect("a parent to choose");
        assert_eq!(labels(&parent), expected);
    }
    let parent = open(&mut harness, HELPER).parent.expect("a parent");
    assert_eq!(parent.value, "Modérateur");
    let sent = harness.choose(&parent, "Membre");
    assert_eq!(
        asked(request(&sent)),
        Some(RoleRequest::SetRoleParent {
            role_id: role(HELPER),
            parent_id: role(MEMBER),
            confirmed: None,
        })
    );
}

/// F592: a right of a parent, near or far, is ticked, greyed and says where it
/// comes from, even if the role gives it by itself too.
#[test]
fn the_rights_of_the_parents_are_held() {
    let mut harness = tab();
    let rows = boxes(open(&mut harness, HELPER));
    let from = |name: &str| CheckState::Held(format!("vient de {name}"));
    let set = |right, state| {
        let action = AdminRoleIntent::SetRight(role(HELPER), right, state);
        Intent::Admin(AdminIntent::Roles(action))
    };
    let given = |right| CheckState::Off(set(right, RightState::Given));
    let taken = |right| CheckState::On(set(right, RightState::NotGiven));
    let shown: Vec<_> = rows
        .iter()
        .map(|row| (row.label.as_str(), row.state.clone()))
        .collect();
    assert_eq!(
        shown,
        [
            ("Gérer les canaux", from("Membre")),
            ("Modérer les messages", from("Modérateur")),
            ("Modérer le vocal", given(ServerRight::ModerateVoice)),
            ("Gérer les membres", given(ServerRight::ManageMembers)),
            ("Donner des rôles", taken(ServerRight::GiveRoles)),
            ("Gérer les GIF", from("Membre")),
            ("Voir les membres et leur écrire", from("Tout le monde")),
        ]
    );
    let sent = harness.intent(set(ServerRight::GiveRoles, RightState::NotGiven));
    assert_eq!(
        asked(request(&sent)),
        Some(RoleRequest::SetRoleRight {
            role_id: role(HELPER),
            right: ServerRight::GiveRoles,
            state: RightState::NotGiven,
        })
    );
}

/// F593, X194: a built-in role only changes its name and its colour; everybody's
/// has its rights to tick, the visitors' has none, the admins' has them all.
#[test]
fn the_built_in_roles_keep_their_place_and_their_parent() {
    let mut harness = tab();
    for row in all(&view(&harness)) {
        let created = view(&harness).created.contains(row);
        assert_eq!(row.delete.is_some(), created, "{}", row.name.text);
        assert!(row.name.pencil.is_some(), "{}", row.name.text);
    }
    for (id, fixed) in [
        (ADMIN, Some("Ce rôle a tous les droits.")),
        (
            VISITOR,
            Some("Aucun droit à lui : un visiteur a ceux de « Tout le monde »."),
        ),
        (EVERYONE, None),
    ] {
        let settings = open(&mut harness, id);
        assert_eq!(settings.parent, None);
        let sent = harness.intent(settings.pick(NamedColor::Green));
        assert_eq!(
            asked(request(&sent)),
            Some(RoleRequest::SetRoleColor {
                role_id: role(id),
                color: RoleColor::Green,
            })
        );
        match (settings.rights, fixed) {
            (RoleRightsView::Fixed(why), Some(fixed)) => assert_eq!(why, fixed),
            (RoleRightsView::Boxes(rows), None) => {
                let held = |row: &CheckRowView| matches!(row.state, CheckState::Held(_));
                assert!(rows.len() == ServerRight::ALL.len() && !rows.iter().any(held));
            }
            (other, _) => panic!("{id}: {other:?}"),
        }
    }
}

/// F592: a role deleted by another admin while its settings are open closes
/// them, with the open list of its parents; the page stays.
#[test]
fn a_role_that_disappears_closes_its_settings() {
    let mut harness = tab();
    let parents = open(&mut harness, MODERATOR).parent.expect("a parent");
    harness.intent(parents.opening().expect("a choice"));
    assert!(harness.view().open_select.is_some());
    // Another role changes: they stay.
    let mut left = chain();
    left[0].1 = "Aidant";
    harness.message(A, told(&left));
    assert!(view(&harness).settings.is_some());
    assert!(harness.view().open_select.is_some());
    left.remove(1);
    left[0].2 = Some(MEMBER);
    harness.message(A, told(&left));
    assert_eq!(view(&harness).settings, None);
    assert_eq!(harness.view().open_select, None);
}

/// F578: Escape closes the list of the parents, the settings, then the page.
#[test]
fn escape_closes_one_thing_at_a_time() {
    let mut harness = tab();
    let parents = open(&mut harness, HELPER).parent.expect("a parent");
    harness.intent(parents.opening().expect("a choice"));
    harness.intent(Intent::Cancel);
    assert_eq!(harness.view().open_select, None);
    assert!(view(&harness).settings.is_some());
    harness.intent(Intent::Cancel);
    assert_eq!(view(&harness).settings, None);
    harness.intent(Intent::Cancel);
    assert!(harness.view().modal.is_none());
}

/// F592: the code of the server for a name taken and for one role too many is
/// the same; what is said is not. A loop is said in plain words.
#[test]
fn a_refusal_is_said_in_the_words_of_the_roles() {
    let mut harness = tab();
    let invalid = || ErrorCode::InvalidState;
    assert_eq!(
        refuse(&mut harness, AdminAction::CreateRole, invalid()).as_deref(),
        Some("Création du rôle : ce nom est déjà celui d'un autre rôle")
    );
    assert_eq!(
        refuse(&mut harness, AdminAction::RoleParent, ErrorCode::RoleCycle).as_deref(),
        Some("Rôle dont il a aussi les droits : le rôle choisi a déjà les droits de celui-ci")
    );
    harness.message(A, told(&full()));
    assert_eq!(
        refuse(&mut harness, AdminAction::CreateRole, invalid()).as_deref(),
        Some("Création du rôle : le serveur a déjà 50 rôles, le maximum")
    );
}
