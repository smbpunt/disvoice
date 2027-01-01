//! "Members" tab of the administration (F41, F585): roles, kick, ban and its
//! end, and my own row.

use std::time::Duration;

use crate::state::Role;
use crate::state::role::fixtures::{role_id, role_of};
use disvoice_protocol::{
    BanDuration, BanExpiry, BanSeconds, ClientMessage, ErrorCode, ProfileRequest, PublicKey,
};

use super::admin::{admin, admin_harness, panel, request};
use super::admin_member_lists::{Shown, answer_all, members_tab, row};
use super::storage::{A, advance};
use super::{BOB, Harness, ME, user};
use crate::app::arming::ArmTarget;
use crate::app::command::{Asked, Command, Purpose};
use crate::app::inline_edit::EditTarget;
use crate::app::intent::{
    AdminIntent, AdminMemberIntent, AdminTab, BanChoice, Field, GestureIntent, Intent,
};
use crate::app::member_lists::fake::{Server, banned, gone};
use crate::i18n::AdminAction;
use crate::servers::{ConnectionStatus, RequestError, RetryCause, ServerEventKind};

/// A member gone, whose row takes the same commands as any other.
const EVE: u64 = 5;

fn with_eve() -> Harness {
    let server = Server {
        offline: vec![gone(EVE, 10)],
        bans: vec![banned(9, 5, BanExpiry::Permanent)],
    };
    members_tab(&server)
}

fn members(action: AdminMemberIntent) -> AdminIntent {
    AdminIntent::Members(action)
}

fn arm_kick(harness: &mut Harness, id: u64) -> Vec<Command> {
    let kick = GestureIntent::Arm(ArmTarget::Kick(A, user(id)));
    harness.intent(Intent::Gesture(kick))
}

/// F585: kicked at the second press, nothing at the first one.
#[test]
fn the_second_press_kicks() {
    let mut harness = with_eve();
    let kick = |harness: &Harness| row(harness, BOB).kick.unwrap();
    assert!(arm_kick(&mut harness, BOB).is_empty());
    assert!(kick(&harness).armed);
    assert_eq!(kick(&harness).text(), "Expulser ?");
    assert!(arm_kick(&mut harness, BOB).is_empty(), "a double click");
    advance(&mut harness, Duration::from_millis(500));
    let commands = arm_kick(&mut harness, BOB);
    let user_id = user(BOB);
    assert_eq!(request(&commands), Some(ClientMessage::Kick { user_id }));
}

/// F585: nobody to kick when they are offline, and what waited gives up when
/// they leave.
#[test]
fn only_the_connected_are_kicked() {
    let mut harness = with_eve();
    assert_eq!(row(&harness, EVE).kick, None);
    for id in [EVE, ME] {
        arm_kick(&mut harness, id);
        assert!(!harness.view().confirming, "{id}");
    }
    arm_kick(&mut harness, BOB);
    assert!(harness.view().confirming);
    harness.leaves(BOB);
    assert!(!harness.view().confirming);
}

/// F585, F616: a role is given by the "+", to a member offline too.
#[test]
fn a_role_is_given_by_the_plus() {
    let mut harness = with_eve();
    for id in [BOB, EVE] {
        let before = row(&harness, id);
        let add = before.add.clone().expect("roles to give");
        assert_eq!(add.title, "Ajouter un rôle");
        let labels: Vec<&str> = add.options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, ["Admin"]);
        let commands = harness.choose(&add, "Admin");
        let expected = crate::state::role::fixtures::set_role(user(id), Role::Admin);
        assert_eq!(request(&commands), Some(expected));
        // Nothing changes before the server says so.
        assert_eq!(row(&harness, id).roles, before.roles);
    }
}

/// F585: the last admin keeps their role, and the page says why.
#[test]
fn the_last_admin_is_not_demoted() {
    let mut harness = with_eve();
    let refused = RequestError::Rejected(ErrorCode::InvalidState);
    let purpose = Purpose::Admin(AdminAction::SetRole);
    let states = &harness.states;
    harness
        .model
        .request_answered(A, purpose, Err(refused), states);
    assert_eq!(
        panel(&harness).error.as_deref(),
        Some("Changement de rôle : il faut au moins un admin")
    );
}

/// F585: the pencil renames a member, connected or not.
#[test]
fn the_pencil_renames() {
    for id in [BOB, EVE] {
        let mut harness = with_eve();
        let pencil = row(&harness, id).name.pencil.expect("a pencil").target;
        assert_eq!(pencil, EditTarget::Nickname(A, user(id)));
        harness.intent(Intent::Gesture(GestureIntent::EditName(pencil)));
        assert!(row(&harness, id).name.editing.is_some());
        harness.intent(Intent::Edit(Field::Rename, "Zoé".into()));
        let sent = harness.intent(Intent::Submit(Field::Rename));
        let nickname = sent.iter().find_map(|command| match command {
            Command::Request {
                message: ClientMessage::Profile(ProfileRequest::SetNickname { user_id, nickname }),
                ..
            } => Some((user_id.get(), nickname.to_string())),
            _ => None,
        });
        assert_eq!(nickname, Some((id, "Zoé".into())));
    }
}

/// F587: a nickname typed on the card is saved with it, and its field does
/// not move to the row under it; the reverse as well.
#[test]
fn the_card_and_the_row_have_their_own_field() {
    let mut harness = with_eve();
    let target = EditTarget::Nickname(A, user(BOB));
    let rename = Intent::Gesture(GestureIntent::EditName(target));
    harness.intent(rename);
    harness.intent(Intent::Edit(Field::Rename, "Zoé".into()));
    let sent = harness.intent(super::member_card::open_card(BOB));
    let leaves = |command: &Command| {
        matches!(
            command,
            Command::Request {
                purpose: Purpose::Rename(..),
                ..
            }
        )
    };
    assert_eq!(sent.iter().filter(|command| leaves(command)).count(), 1);
    assert!(harness.view().renaming.is_none());
}

/// F568: the row of a member banned by someone else goes: the field closes,
/// the banner says it, and what was half typed is not sent.
#[test]
fn a_name_half_typed_leaves_with_its_row() {
    let mut harness = with_eve();
    let target = EditTarget::Nickname(A, user(EVE));
    harness.intent(Intent::Gesture(GestureIntent::EditName(target)));
    harness.intent(Intent::Edit(Field::Rename, "Zo".into()));
    advance(&mut harness, Duration::from_secs(1));
    let commands = harness.changed();
    let server = Server {
        offline: Vec::new(),
        bans: vec![banned(EVE, 30, BanExpiry::Permanent)],
    };
    let sent = answer_all(&mut harness, commands, &server);
    assert_eq!(sent, 3);
    let view = harness.view();
    assert!(view.renaming.is_none());
    let said = view.notice.expect("said").text;
    assert!(said.contains("n'existe plus"), "{said}");
}

/// F579: during a cut, "Cancel" still closes the choice of a ban, and the
/// member who left with the link keeps theirs until the lists are read.
#[test]
fn a_ban_prepared_during_a_cut() {
    let mut harness = with_eve();
    admin(
        &mut harness,
        members(AdminMemberIntent::StartBan(user(BOB))),
    );
    advance(&mut harness, Duration::from_secs(1));
    let reading = harness.leaves(BOB);
    let ticket = reading.iter().find_map(|command| match command {
        Command::Ask {
            asked: Asked::AdminMembers(ticket),
            ..
        } => Some(*ticket),
        _ => None,
    });
    let lost = ServerEventKind::Status(ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    });
    harness.event(A, lost);
    let asking = Asked::AdminMembers(ticket.expect("a reading"));
    let states = &harness.states;
    let cut = Err(RequestError::Interrupted);
    harness.model.reply_arrived(A, (asking, cut), states);
    let draft = |harness: &Harness| harness.model.members_tab_shown().unwrap().1.ban.clone();
    assert!(draft(&harness).is_some());
    admin(&mut harness, members(AdminMemberIntent::CancelBan));
    assert_eq!(draft(&harness), None);
}

/// D52: nothing changes on my own row, whatever is asked.
#[test]
fn my_row_has_no_command() {
    let mut harness = with_eve();
    harness.message(A, role_of(user(ME), Role::Admin));
    let mine = row(&harness, ME);
    assert_eq!(mine.name.pencil, None);
    assert_eq!((mine.add, mine.kick, mine.start_ban), (None, None, None));
    assert_eq!(mine.me.as_deref(), Some("(vous)"));
    assert_eq!(mine.roles.len(), 1);
    assert_eq!(
        (mine.roles[0].label.as_str(), &mine.roles[0].remove),
        ("Admin", &None)
    );
    let target = EditTarget::Nickname(A, user(ME));
    harness.intent(Intent::Gesture(GestureIntent::EditName(target)));
    assert!(harness.view().renaming.is_none());
    for action in [
        AdminMemberIntent::Kick(user(ME)),
        AdminMemberIntent::StartBan(user(ME)),
        AdminMemberIntent::TakeRole(user(ME), role_id(Role::Admin)),
    ] {
        assert_eq!(admin(&mut harness, members(action)), None);
    }
    assert!(panel(&harness).members.ban().is_none());
}

/// F585: the choice of a ban is under the row, connected or not; it follows
/// the member who leaves, and closes when they are banned.
#[test]
fn a_ban_is_prepared_under_the_row() {
    let mut harness = with_eve();
    let under = |harness: &Harness| {
        let shown = panel(harness).members;
        let rows = shown.members().filter(|row| row.ban.is_some());
        rows.map(|row| row.id.get()).collect::<Vec<_>>()
    };
    for id in [EVE, BOB] {
        admin(&mut harness, members(AdminMemberIntent::StartBan(user(id))));
        assert_eq!(under(&harness), [id]);
    }
    admin(&mut harness, members(AdminMemberIntent::CancelBan));
    assert_eq!(under(&harness), [0; 0]);
    admin(
        &mut harness,
        members(AdminMemberIntent::StartBan(user(BOB))),
    );
    let mut server = Server {
        offline: vec![gone(BOB, 20), gone(EVE, 10)],
        bans: Vec::new(),
    };
    advance(&mut harness, Duration::from_secs(1));
    let commands = harness.leaves(BOB);
    answer_all(&mut harness, commands, &server);
    assert_eq!(under(&harness), [BOB], "still there, offline");
    server.offline.remove(0);
    server.bans = vec![banned(BOB, 30, BanExpiry::Permanent)];
    advance(&mut harness, Duration::from_secs(1));
    let commands = harness.changed();
    answer_all(&mut harness, commands, &server);
    assert_eq!(under(&harness), [0; 0]);
    let draft = |harness: &Harness| harness.model.members_tab_shown().unwrap().1.ban.clone();
    assert_eq!(draft(&harness), None, "banned by someone else");
}

/// F585: a ban is lifted in one click; already lifted, it is no error.
#[test]
fn a_ban_is_lifted_in_one_click() {
    let mut harness = with_eve();
    let banned = panel(&harness).members.banned.expect("a banned member");
    let lift = banned.rows[0].lift.clone();
    assert_eq!(lift.label, "Lever le bannissement");
    let commands = harness.intent(lift.intent);
    let public_key = PublicKey::from_bytes([9; 32]);
    assert_eq!(
        request(&commands),
        Some(ClientMessage::Unban { public_key })
    );
    let purpose = Purpose::Admin(AdminAction::LiftBan);
    for (error, said) in [
        (ErrorCode::NotFound, None),
        (ErrorCode::Forbidden, Some("Levée du bannissement")),
    ] {
        let error = Err(RequestError::Rejected(error));
        let states = &harness.states;
        harness
            .model
            .request_answered(A, purpose.clone(), error, states);
        let shown = panel(&harness).error;
        assert_eq!(shown.is_some(), said.is_some());
        assert!(said.is_none_or(|said| shown.unwrap().starts_with(said)));
    }
}

/// F41: ban permanently or for a chosen or typed duration.
#[test]
fn timed_and_permanent_bans() {
    let mut harness = admin_harness();
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Members)));
    harness.intent(Intent::Admin(AdminIntent::Members(
        AdminMemberIntent::StartBan(user(BOB)),
    )));
    harness.intent(Intent::Admin(AdminIntent::Members(
        AdminMemberIntent::SelectBan(BanChoice::Week),
    )));
    assert_eq!(
        admin(
            &mut harness,
            AdminIntent::Members(AdminMemberIntent::ConfirmBan)
        ),
        Some(ClientMessage::Ban {
            user_id: user(BOB),
            duration: BanDuration::Temporary {
                seconds: BanSeconds::new(7 * 86_400).unwrap()
            },
        })
    );
    harness.intent(Intent::Admin(AdminIntent::Members(
        AdminMemberIntent::StartBan(user(BOB)),
    )));
    harness.intent(Intent::Admin(AdminIntent::Members(
        AdminMemberIntent::SelectBan(BanChoice::Custom),
    )));
    harness.intent(Intent::Edit(Field::BanDuration, "deux".into()));
    assert_eq!(
        admin(
            &mut harness,
            AdminIntent::Members(AdminMemberIntent::ConfirmBan)
        ),
        None
    );
    assert!(panel(&harness).members.ban().unwrap().error.is_some());
    harness.intent(Intent::Edit(Field::BanDuration, "2h".into()));
    let banned = harness.intent(Intent::Submit(Field::BanDuration));
    assert!(matches!(
        request(&banned),
        Some(ClientMessage::Ban { duration: BanDuration::Temporary { seconds }, .. }) if seconds.get() == 7_200
    ));
    harness.intent(Intent::Admin(AdminIntent::Members(
        AdminMemberIntent::StartBan(user(BOB)),
    )));
    harness.intent(Intent::Admin(AdminIntent::Members(
        AdminMemberIntent::SelectBan(BanChoice::Permanent),
    )));
    assert!(matches!(
        admin(
            &mut harness,
            AdminIntent::Members(AdminMemberIntent::ConfirmBan)
        ),
        Some(ClientMessage::Ban {
            duration: BanDuration::Permanent,
            ..
        })
    ));
}
