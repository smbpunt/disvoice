//! The roles of the members in their tab (F594, F616): the pills, their cross
//! and the "+" for what I may give, and the filter of the visitors with its
//! numbers.

use crate::state::Role;
use crate::state::role::fixtures::{
    FRIEND, RAID, giving, holding, now_holds, role_id, told, with_created,
};
use disvoice_protocol::{
    BanExpiry, ClientMessage, Protection, RoleId, RoleRequest, ServerRight, Standing,
};

use super::admin::{admin, panel, request};
use super::admin_member_lists::{Shown, answer_all, asked, due, groups, members_tab, row, search};
use super::storage::A;
use super::{BOB, Harness, ME, user};
use crate::app::ShownMembers;
use crate::app::command::{Command, Purpose};
use crate::app::inline_edit::EditTarget;
use crate::app::intent::{
    AdminIntent, AdminMemberIntent, Field, GestureIntent, Intent, MemberList, SelectIntent,
};
use crate::app::member_lists::fake::{Server, banned, gone};
use crate::app::view::AdminMemberView;

/// A member gone.
const EVE: u64 = 5;
const VISITOR: u64 = 2;

fn role(id: u64) -> RoleId {
    RoleId::new(id).unwrap()
}

fn act(harness: &mut Harness, action: AdminMemberIntent) -> Option<ClientMessage> {
    admin(harness, AdminIntent::Members(action))
}

/// The tab of an admin of a server with two created roles.
fn tab(server: &Server) -> Harness {
    let mut harness = members_tab(server);
    let roles = with_created(crate::state::role::fixtures::roles(Role::Admin));
    harness.message(A, told(roles));
    harness
}

fn with_eve() -> Server {
    Server {
        offline: vec![gone(EVE, 10)],
        bans: Vec::new(),
    }
}

/// Mine are these rights alone, and these roles to give.
fn holder(rights: &[ServerRight], may_give: &[u64]) -> Harness {
    let mut harness = tab(&with_eve());
    harness.message(A, told(giving(rights, may_give)));
    harness
}

fn becomes(harness: &mut Harness, who: u64, standing: Standing) {
    harness.message(A, now_holds(user(who), standing));
}

/// The names of the pills, each with whether it has a cross.
fn pills(row: &AdminMemberView) -> Vec<(&str, bool)> {
    let pills = row.roles.iter();
    pills
        .map(|pill| (pill.label.as_str(), pill.remove.is_some()))
        .collect()
}

fn offered(row: &AdminMemberView) -> Vec<&str> {
    let options = row.add.iter().flat_map(|add| &add.options);
    options.map(|option| option.label.as_str()).collect()
}

/// F594, F616: the first role, by the "+", then a second one; each leaves by
/// its cross in one press, and without any the pill says "Visiteur" again. For
/// a member gone as for one connected.
#[test]
fn roles_come_and_go_by_their_pill() {
    for who in [BOB, EVE] {
        let mut harness = tab(&with_eve());
        assert_eq!(pills(&row(&harness, who)), [("Visiteur", false)]);
        let add = row(&harness, who).add.expect("roles to give");
        assert_eq!(offered(&row(&harness, who)), ["Admin", "Raid", "Ami"]);
        let sent = request(&harness.choose(&add, "Ami"));
        let given = RoleRequest::GrantRole {
            user_id: user(who),
            role_id: role(FRIEND),
        };
        assert_eq!(sent, Some(ClientMessage::Roles(given)));
        becomes(&mut harness, who, holding(&[RAID, FRIEND], &[]));
        let shown = row(&harness, who);
        assert_eq!(pills(&shown), [("Raid", true), ("Ami", true)]);
        assert_eq!(offered(&shown), ["Admin"]);
        let (hint, cross) = shown.roles[1].remove.clone().unwrap();
        assert_eq!(hint, "Retirer le rôle « Ami »");
        let taken = RoleRequest::RevokeRole {
            user_id: user(who),
            role_id: role(FRIEND),
        };
        let sent = request(&harness.intent(cross));
        assert_eq!(sent, Some(ClientMessage::Roles(taken)));
        becomes(&mut harness, who, holding(&[VISITOR], &[]));
        assert_eq!(pills(&row(&harness, who)), [("Visiteur", false)]);
    }
}

/// F594: each refusal of whoever is not an admin, on a member connected or
/// not: no cross, nothing in the "+", and nothing sent if it is asked anyway.
#[test]
fn what_i_may_not_give_is_not_offered() {
    use Protection::{Admin, GiveRoles};
    let plain = holding(&[RAID, FRIEND], &[]);
    let giver = holding(&[RAID, FRIEND], &[GiveRoles]);
    let chief = holding(&[1, FRIEND], &[Admin, GiveRoles]);
    for who in [BOB, EVE] {
        let mut harness = holder(&[ServerRight::GiveRoles], &[FRIEND]);
        // « Raid » has a right that I do not have, and Admin is never mine.
        assert_eq!(offered(&row(&harness, who)), ["Ami"]);
        for id in [RAID, 1, VISITOR, 3] {
            let give = AdminMemberIntent::GiveRole(user(who), role(id));
            assert_eq!(act(&mut harness, give), None, "{id}");
        }
        becomes(&mut harness, who, plain.clone());
        let shown = row(&harness, who);
        assert_eq!(pills(&shown), [("Raid", false), ("Ami", true)]);
        assert_eq!(shown.add, None, "nothing left to give");
        let take = |id| AdminMemberIntent::TakeRole(user(who), role(id));
        assert_eq!(act(&mut harness, take(RAID)), None);
        assert!(act(&mut harness, take(FRIEND)).is_some());

        // Whoever gives roles too keeps theirs, and may have more.
        becomes(&mut harness, who, giver.clone());
        assert!(pills(&row(&harness, who)).iter().all(|(_, cross)| !cross));
        assert_eq!(act(&mut harness, take(FRIEND)), None);
        becomes(&mut harness, who, holding(&[RAID], &[GiveRoles]));
        assert_eq!(offered(&row(&harness, who)), ["Ami"]);

        // Nothing changes on an admin.
        becomes(&mut harness, who, chief.clone());
        let shown = row(&harness, who);
        assert_eq!(pills(&shown), [("Admin", false), ("Ami", false)]);
        assert_eq!(act(&mut harness, take(FRIEND)), None);
        becomes(&mut harness, who, holding(&[1], &[Admin, GiveRoles]));
        assert_eq!(row(&harness, who).add, None);
        let give = AdminMemberIntent::GiveRole(user(who), role(FRIEND));
        assert_eq!(act(&mut harness, give), None);
    }
    // Nor on me.
    let mut harness = holder(&[ServerRight::GiveRoles], &[FRIEND]);
    becomes(&mut harness, ME, holding(&[FRIEND], &[GiveRoles]));
    let mine = row(&harness, ME);
    assert_eq!(pills(&mine), [("Ami", false)]);
    assert_eq!(mine.add, None);
}

/// F601: the roles are only read without « Donner des rôles », the other
/// commands are absent without « Gérer les membres », and a row on which I may
/// do nothing has none at all.
#[test]
fn a_row_offers_what_i_may_do() {
    use Protection::{Admin, GiveRoles, ManageMembers};
    let icons = |row: AdminMemberView| {
        let crosses = row.roles.iter().filter(|pill| pill.remove.is_some());
        let roles = crosses.count() > 0 || row.add.is_some();
        let pencil = row.name.pencil.is_some();
        let manages = [pencil, row.kick.is_some(), row.start_ban.is_some()];
        (roles, manages)
    };
    let all = [true; 3];
    let none = [false; 3];
    let cases = [
        (ServerRight::ManageMembers, (false, all)),
        (ServerRight::GiveRoles, (true, none)),
    ];
    for (right, expected) in cases {
        let may_give: &[u64] = match right {
            ServerRight::GiveRoles => &[FRIEND],
            _ => &[],
        };
        let mut harness = holder(&[right], may_give);
        assert_eq!(icons(row(&harness, BOB)), expected, "{right:?}");
        let protections = [Admin, ManageMembers, GiveRoles];
        for who in [BOB, EVE] {
            becomes(&mut harness, who, holding(&[1], &protections));
            let shown = row(&harness, who);
            assert_eq!(pills(&shown), [("Admin", false)]);
            assert_eq!(icons(shown), (false, none), "{right:?}");
        }
    }
}

/// F594: a role gains a right while I give it: it leaves the open list, and
/// nothing is sent any more.
#[test]
fn a_role_gains_a_right_while_it_is_given() {
    let mut harness = holder(&[ServerRight::GiveRoles], &[FRIEND]);
    let add = row(&harness, BOB).add.expect("roles to give");
    harness.intent(add.opening().unwrap());
    assert!(harness.view().open_select.is_some());
    harness.message(A, told(giving(&[ServerRight::GiveRoles], &[])));
    assert_eq!(row(&harness, BOB).add, None);
    assert_eq!(harness.view().open_select, None);
    for late in [SelectIntent::Choose(0), SelectIntent::Confirm] {
        assert_eq!(request(&harness.intent(Intent::Select(late))), None);
    }
    let give = AdminMemberIntent::GiveRole(user(BOB), role(FRIEND));
    assert_eq!(act(&mut harness, give), None);
}

fn filters(harness: &Harness) -> Vec<(String, bool)> {
    let filters = panel(harness).members.filters.into_iter();
    filters
        .map(|filter| (filter.label, filter.chosen))
        .collect()
}

fn labels(harness: &Harness) -> Vec<String> {
    let filters = filters(harness).into_iter();
    filters.map(|(label, _)| label).collect()
}

/// Presses « Visiteurs ».
fn visitors(harness: &mut Harness) {
    let filters = panel(harness).members.filters;
    harness.intent(filters[1].intent.clone());
}

/// F616: « Tous » and « Visiteurs » with their numbers, connected or not; the
/// visitors alone, without the banned.
#[test]
fn the_visitors_alone() {
    let mut ranked = gone(6, 20);
    ranked.standing = holding(&[FRIEND], &[]);
    let server = Server {
        offline: vec![gone(EVE, 10), ranked],
        bans: vec![banned(7, 3, BanExpiry::Permanent)],
    };
    let mut harness = tab(&server);
    becomes(&mut harness, ME, holding(&[1], &[Protection::Admin]));
    let all = [
        ("Tous · 4".to_owned(), true),
        ("Visiteurs · 2".to_owned(), false),
    ];
    assert_eq!(filters(&harness), all);
    visitors(&mut harness);
    assert!(filters(&harness)[1].1);
    let (titles, online, offline) = groups(&harness);
    assert_eq!(titles, ["En ligne · 1", "Hors ligne · 1"]);
    assert_eq!((online, offline), (vec![BOB], vec![EVE]));
    let everyone = panel(&harness).members.filters[0].intent.clone();
    harness.intent(everyone);
    assert_eq!(groups(&harness).0[2], "Bannis · 1");
}

/// F594, F616: a visitor gone is given their first role: the numbers and the
/// rows are right at once, before any page, then after them; the last role
/// lost, they are back.
#[test]
fn the_number_follows_a_role_at_once() {
    for (who, after) in [(EVE, [1, 0]), (BOB, [0, 1])] {
        let mut server = with_eve();
        let mut harness = tab(&server);
        becomes(&mut harness, ME, holding(&[1], &[Protection::Admin]));
        visitors(&mut harness);
        let titles = |[online, offline]: [u64; 2]| {
            [
                format!("En ligne · {online}"),
                format!("Hors ligne · {offline}"),
            ]
        };
        assert_eq!(labels(&harness), ["Tous · 3", "Visiteurs · 2"]);
        assert_eq!(groups(&harness).0, titles([1, 1]));

        let friend = holding(&[FRIEND], &[]);
        becomes(&mut harness, who, friend.clone());
        assert_eq!(labels(&harness), ["Tous · 3", "Visiteurs · 1"]);
        assert_eq!(groups(&harness).0, titles(after));
        server.offline[0].standing = match who {
            EVE => friend,
            _ => holding(&[VISITOR], &[]),
        };
        let mut commands = harness.changed();
        if asked(&commands).is_none() {
            commands = due(&mut harness);
        }
        answer_all(&mut harness, commands, &server);
        assert_eq!(labels(&harness), ["Tous · 3", "Visiteurs · 1"]);

        becomes(&mut harness, who, holding(&[VISITOR], &[]));
        assert_eq!(labels(&harness), ["Tous · 3", "Visiteurs · 2"]);
        assert_eq!(groups(&harness).0, titles([1, 1]));
    }
}

/// F584, F616: the filter with the search: the numbers are those found; « Voir
/// plus » brings the next visitors, and those of everyone stay as they were.
#[test]
fn the_filter_with_a_search_and_see_more() {
    let mut offline: Vec<_> = (100..250).map(|id| gone(id, id)).collect();
    for member in offline.iter_mut().filter(|row| row.user_id.get() % 2 == 1) {
        member.standing = holding(&[FRIEND], &[]);
    }
    let server = Server {
        offline,
        bans: Vec::new(),
    };
    let mut harness = tab(&server);
    visitors(&mut harness);
    let shown = |harness: &Harness| panel(harness).members.offline;
    assert_eq!(shown(&harness).title, "Hors ligne · 75");
    assert_eq!(shown(&harness).rows.len(), 50);

    let commands = search(&mut harness, "m1");
    assert_eq!(labels(&harness), ["Tous", "Visiteurs"], "not known yet");
    let commands = match asked(&commands) {
        Some(_) => commands,
        None => due(&mut harness),
    };
    answer_all(&mut harness, commands, &server);
    assert_eq!(labels(&harness), ["Tous · 100", "Visiteurs · 50"]);
    assert_eq!(shown(&harness).more, None, "they all fit");

    let clear = panel(&harness).members.search.clear.expect("a cross");
    let mut commands = harness.intent(clear.intent);
    if asked(&commands).is_none() {
        commands = due(&mut harness);
    }
    answer_all(&mut harness, commands, &server);
    let more = shown(&harness).more.expect("more to see").intent;
    let list = AdminMemberIntent::SeeMore(MemberList::Visitors);
    assert_eq!(more, Intent::Admin(AdminIntent::Members(list)));
    let commands = harness.intent(more);
    assert_eq!(shown(&harness).note.as_deref(), Some("Chargement…"));
    answer_all(&mut harness, commands, &server);
    let all = shown(&harness);
    assert_eq!((all.rows.len(), all.more), (75, None));
    assert!(all.rows.iter().all(|row| row.id.get() % 2 == 0));
    let everyone = AdminMemberIntent::Filter(ShownMembers::Everyone);
    act(&mut harness, everyone);
    assert_eq!(shown(&harness).rows.len(), 50, "its own pages");
}

/// F568, F616: given a role while I type their nickname under « Visiteurs »:
/// their row goes, they do not: what is typed is saved, as when the tab is
/// left, and nothing says that they are gone.
#[test]
fn a_name_typed_when_its_row_leaves_the_filter() {
    let mut harness = tab(&with_eve());
    visitors(&mut harness);
    let target = EditTarget::Nickname(A, user(BOB));
    harness.intent(Intent::Gesture(GestureIntent::EditName(target)));
    harness.intent(Intent::Edit(Field::Rename, "Robert".into()));
    let commands = harness.message(A, now_holds(user(BOB), holding(&[FRIEND], &[])));
    let saved = commands.iter().filter(|command| {
        let purpose = match command {
            Command::Request { purpose, .. } => purpose,
            _ => return false,
        };
        matches!(purpose, Purpose::Rename(..))
    });
    assert_eq!(saved.count(), 1);
    assert!(harness.view().renaming.is_none());
    assert_eq!(harness.view().notice, None);
}

/// F616: nobody left without a role, the group says so.
#[test]
fn no_visitor_is_said() {
    let mut harness = tab(&Server::default());
    visitors(&mut harness);
    let note = panel(&harness).members.offline.note;
    assert_eq!(note.as_deref(), Some("Aucun visiteur hors ligne."));
}

/// F593: nobody gives nor takes the role of the visitors, nor everybody's,
/// an admin included.
#[test]
fn the_built_in_roles_are_not_given() {
    let mut harness = tab(&with_eve());
    for id in [VISITOR, 3] {
        for action in [
            AdminMemberIntent::GiveRole(user(EVE), role(id)),
            AdminMemberIntent::TakeRole(user(EVE), role(id)),
        ] {
            assert_eq!(act(&mut harness, action), None, "{id}");
        }
    }
    let give = AdminMemberIntent::GiveRole(user(EVE), role_id(Role::Admin));
    assert!(act(&mut harness, give).is_some());
}
