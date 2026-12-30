//! "Members" tab of the administration (F41): roles, kick, ban.

use disvoice_protocol::{BanDuration, BanSeconds, ClientMessage, Role};

use super::admin::{admin, admin_harness, panel, request};
use super::{BOB, ME, user};
use crate::app::intent::{AdminIntent, AdminMemberIntent, AdminTab, BanChoice, Field, Intent};

/// F41: kick after confirmation; promote.
#[test]
fn kick_and_roles() {
    let mut harness = admin_harness();
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Members)));
    let members = panel(&harness).members.members;
    assert!(
        members
            .iter()
            .any(|member| member.me && member.id == user(ME))
    );
    assert_eq!(
        admin(
            &mut harness,
            AdminIntent::Members(AdminMemberIntent::Kick(user(BOB)))
        ),
        None
    );
    assert_eq!(
        admin(&mut harness, AdminIntent::Confirm),
        Some(ClientMessage::Kick { user_id: user(BOB) })
    );

    assert_eq!(
        admin(
            &mut harness,
            AdminIntent::Members(AdminMemberIntent::SetRole(user(BOB), Role::Admin))
        ),
        Some(ClientMessage::SetRole {
            user_id: user(BOB),
            role: Role::Admin
        })
    );
}

/// F41: ban permanently or for a chosen or typed duration.
#[test]
fn timed_and_permanent_bans() {
    let mut harness = admin_harness();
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
    assert!(panel(&harness).members.ban.unwrap().error.is_some());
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
