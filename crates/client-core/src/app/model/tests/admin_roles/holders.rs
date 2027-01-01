//! Who has a role, in its settings (F592): those known here, and what may be
//! missing.

use disvoice_protocol::{ChangedMembers, HeldRoles, MemberStanding};

use super::super::BOB;
use super::super::admin_member_lists::{Shown as _, members_tab, never_came, search};
use super::*;
use crate::app::member_lists::fake::{Server, gone};
use crate::app::view::RoleHoldersView;
use crate::state::Role;
use crate::state::role::fixtures::standing;

/// The server says that this member now has this role alone.
fn given(harness: &mut Harness, member: u64, id: u64) {
    let mut standing = standing(Role::Member);
    standing.roles = HeldRoles::new(vec![role(id)]).unwrap();
    let user_id = super::super::user(member);
    let members = ChangedMembers::new(vec![MemberStanding { user_id, standing }]).unwrap();
    let event = RoleEvent::MemberRolesChanged { members };
    harness.message(A, ServerMessage::Roles(event));
}

/// F592: who has the role, among those known here, and what may be missing; a
/// role given or taken back shows at once.
#[test]
fn the_holders_known_are_listed() {
    let mut harness = tab();
    let missing = Some("Des membres hors ligne ou bannis peuvent manquer ici.".to_owned());
    let nobody = RoleHoldersView {
        names: Vec::new(),
        note: missing.clone(),
    };
    assert_eq!(open(&mut harness, HELPER).holders, nobody);
    given(&mut harness, BOB, HELPER);
    assert_eq!(
        view(&harness).settings.unwrap().holders,
        RoleHoldersView {
            names: vec!["bob".into()],
            note: missing,
        }
    );
    let everyone = open(&mut harness, EVERYONE).holders;
    assert_eq!(everyone.note.as_deref(), Some("Chacun a ce rôle."));
}

/// F592: once the "Members" tab read everything, those offline are listed too,
/// whatever is searched there; a ban hides the roles of the banned.
#[test]
fn the_holders_offline_are_those_already_read() {
    let mut server = Server {
        offline: vec![gone(5, 10), gone(6, 20)],
        bans: Vec::new(),
    };
    for banned in [false, true] {
        if banned {
            server.bans.push(never_came(9));
        }
        let mut harness = members_tab(&server);
        harness.message(A, told(&chain()));
        harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Roles)));
        given(&mut harness, 5, HELPER);
        let holders = open(&mut harness, HELPER).holders;
        assert_eq!(holders.names.len(), 1, "{holders:?}");
        let nobody = open(&mut harness, MODERATOR).holders;
        assert_eq!(nobody.names, Vec::<String>::new());
        assert_eq!(
            nobody.note.as_deref() == Some("Personne pour l'instant."),
            !banned
        );
        // What is searched there does not empty the list.
        harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Members)));
        search(&mut harness, "nobody");
        harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Roles)));
        assert_eq!(open(&mut harness, HELPER).holders.names, holders.names);
        // Back, they are among those connected, once.
        harness.arrives(5);
        given(&mut harness, 5, HELPER);
        assert_eq!(open(&mut harness, HELPER).holders.names, ["m5"]);
    }
}
