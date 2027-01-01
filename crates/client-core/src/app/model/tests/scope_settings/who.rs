//! The lists of roles (F604): « Membre +2 », what is greyed, and what a tick
//! sends, also when several follow each other faster than the server answers.

use disvoice_protocol::ErrorCode;

use super::*;
use crate::app::model::tests::admin_member_lists::due;
use crate::app::model::tests::admin_roles::{HELPER, MODERATOR};
use crate::servers::RequestError;

const EVERYONE: u64 = 3;
const WRITE: ChannelAction = ChannelAction::Write;
/// Place of « Écrire » among the lists.
const AT: usize = 1;

/// The settings of « salon », these roles its own for « Écrire ».
fn written_by(roles: &[u64]) -> (Harness, ScopeSettings) {
    let mut settings = all_from(SettingsScope::Server);
    list(&mut settings, WRITE, own(ids(roles), Some(ids(&[MEMBER]))));
    (opened(of_channel(SALON), &settings), settings)
}

fn row(harness: &mut Harness, name: &str) -> CheckRowView {
    let rows = boxes(harness, AT);
    rows.into_iter().find(|row| row.label == name).expect(name)
}

fn tick(harness: &mut Harness, name: &str) -> Vec<Command> {
    let row = row(harness, name);
    press(harness, &row)
}

/// The whole list that a tick sends.
#[track_caller]
fn list_sent(commands: &[Command]) -> Vec<u64> {
    match sent(commands) {
        SettingsRequest::SetSetting {
            value:
                SettingValue::Allowed {
                    action: WRITE,
                    roles,
                },
            ..
        } => roles.as_slice().iter().map(|id| id.get()).collect(),
        other => panic!("a list expected, got {other:?}"),
    }
}

fn replied(
    harness: &mut Harness,
    commands: &[Command],
    result: Result<(), RequestError>,
) -> Vec<Command> {
    let purpose = commands.iter().find_map(|command| match command {
        Command::Request { purpose, .. } => Some(purpose.clone()),
        _ => None,
    });
    let states = &harness.states;
    let purpose = purpose.expect("a request");
    harness.model.request_answered(A, purpose, result, states)
}

/// F604: the line in short. A role says how many others have its rights; that
/// of everybody says nothing more; an empty list leaves the admins.
#[test]
fn the_roles_in_short() {
    for (roles, short) in [
        (&[][..], "Admin seulement"),
        (&[MEMBER], "Membre +2"),
        (&[MODERATOR], "Modérateur +1"),
        (&[HELPER], "Aide"),
        (&[MEMBER, HELPER], "Membre +2"),
        (&[EVERYONE], "Tout le monde"),
    ] {
        let (mut harness, _) = written_by(roles);
        let view = who(&mut harness).swap_remove(AT);
        assert_eq!(view.list.value, short, "{roles:?}");
        assert_eq!(view.list.title, "Écrire");
        // F611: an empty list of its own is not "follows".
        assert!(matches!(view.origin, OriginView::Own(Some(_))));
        let first = boxes(&mut harness, AT).swap_remove(0);
        assert_eq!(first.label, "Comme la catégorie (Membre +2)");
        assert!(matches!(first.state, CheckState::Off(_)));
    }
}

/// Two roles that owe nothing to each other are both named.
#[test]
fn two_roles_apart() {
    let (mut harness, _) = written_by(&[20, MODERATOR]);
    with_raid(&mut harness);
    assert_eq!(who(&mut harness)[AT].list.value, "Raid, Modérateur +1");
}

/// F604: a role that has the rights of a ticked one is ticked and greyed, and
/// says thanks to which; neither Admin nor Visiteur is offered.
#[test]
fn what_a_ticked_role_gives_is_greyed() {
    let (mut harness, _) = written_by(&[MODERATOR]);
    let rows = boxes(&mut harness, AT);
    let names: Vec<&str> = rows[1..].iter().map(|row| row.label.as_str()).collect();
    assert_eq!(names, ["Aide", "Modérateur", "Membre", "Tout le monde"]);
    let why = "a aussi les droits de Modérateur".to_owned();
    assert_eq!(rows[1].state, CheckState::Held(why));
    assert!(matches!(rows[2].state, CheckState::On(_)));
    assert!(matches!(rows[3].state, CheckState::Off(_)));
    assert!(matches!(rows[4].state, CheckState::Off(_)));
}

/// A tick from a followed list makes one of its own that starts from it, down
/// to an empty one.
#[test]
fn a_tick_starts_from_what_was_followed() {
    let scope = of_channel(SALON);
    let (mut harness, _) = written_by(&[]);
    answer(&mut harness, scope, &all_from(SettingsScope::Server));
    assert_eq!(list_sent(&tick(&mut harness, "Membre")), [0_u64; 0]);
    // The box of what is above, unticked: the same roles, its own.
    let (mut harness, _) = written_by(&[]);
    answer(&mut harness, scope, &all_from(SettingsScope::Server));
    let first = boxes(&mut harness, AT).swap_remove(0);
    assert_eq!(list_sent(&press(&mut harness, &first)), [MEMBER]);
}

/// A role ticked takes the place of those that have its rights too.
#[test]
fn a_wider_role_replaces_the_others() {
    let (mut harness, _) = written_by(&[HELPER]);
    assert_eq!(list_sent(&tick(&mut harness, "Membre")), [MEMBER]);
}

/// « Raid » besides « Aide », « Modérateur » and « Membre ».
fn with_raid(harness: &mut Harness) {
    let mut made = vec![(20, "Raid", Some(EVERYONE), Vec::new())];
    made.extend(chain());
    harness.message(A, told(&made));
}

/// The server says that something changed, and a reading leaves.
fn changed_and_read(harness: &mut Harness) {
    let changed = ServerMessage::Settings(SettingsEvent::SettingsChanged);
    harness.message(A, changed);
    assert!(!due(harness).is_empty());
}

/// Two ticks before the server has answered the first: the second list has
/// both, and the third all of them, even once the first was read back. Nothing
/// is shown before the server has it.
#[test]
fn a_second_tick_keeps_the_first_one() {
    let (mut harness, mut settings) = written_by(&[]);
    with_raid(&mut harness);
    assert_eq!(list_sent(&tick(&mut harness, "Raid")), [20]);
    assert_eq!(who(&mut harness)[AT].list.value, "Admin seulement");
    // This reading leaves between the two: it has the first one alone.
    changed_and_read(&mut harness);
    let second = tick(&mut harness, "Modérateur");
    assert_eq!(list_sent(&second), [20, MODERATOR]);
    list(&mut settings, WRITE, own(ids(&[20]), Some(ids(&[MEMBER]))));
    answer(&mut harness, of_channel(SALON), &settings);
    assert_eq!(who(&mut harness)[AT].list.value, "Raid");
    let third = tick(&mut harness, "Membre");
    assert_eq!(list_sent(&third), [20, MEMBER]);
}

/// A role that one ticked just before already covers is not sent: it would stay
/// once the other is unticked.
#[test]
fn a_role_covered_meanwhile_is_not_listed() {
    let (mut harness, _) = written_by(&[]);
    tick(&mut harness, "Membre");
    assert!(tick(&mut harness, "Modérateur").is_empty());
}

/// The reading sent after a tick has it, before its `ack` as well: what another
/// admin added by then is kept by the next tick.
#[test]
fn a_reading_before_the_ack_counts() {
    let (mut harness, mut settings) = written_by(&[]);
    with_raid(&mut harness);
    let first = tick(&mut harness, "Aide");
    changed_and_read(&mut harness);
    replied(&mut harness, &first, Ok(()));
    list(
        &mut settings,
        WRITE,
        own(ids(&[HELPER, 20]), Some(ids(&[MEMBER]))),
    );
    answer(&mut harness, of_channel(SALON), &settings);
    assert_eq!(list_sent(&tick(&mut harness, "Membre")), [20, MEMBER]);
}

/// Once the server answered everything, its list is the one that counts: what
/// another admin made of it is not undone.
#[test]
fn what_another_admin_did_is_not_undone() {
    let (mut harness, mut settings) = written_by(&[]);
    let first = tick(&mut harness, "Aide");
    assert!(!replied(&mut harness, &first, Ok(())).is_empty(), "read");
    list(&mut settings, WRITE, own(ids(&[]), Some(ids(&[MEMBER]))));
    answer(&mut harness, of_channel(SALON), &settings);
    assert_eq!(list_sent(&tick(&mut harness, "Modérateur")), [MODERATOR]);
}

/// Refused, a tick is forgotten and the refusal names the action; the one sent
/// after it still counts.
#[test]
fn a_refused_tick_is_forgotten() {
    let refused = || Err(RequestError::Rejected(ErrorCode::Forbidden));
    let (mut harness, _) = written_by(&[]);
    let first = tick(&mut harness, "Aide");
    replied(&mut harness, &first, refused());
    let error = panel(&harness).error.expect("said");
    assert!(error.starts_with("Écrire : "), "{error}");
    let second = tick(&mut harness, "Tout le monde");
    assert_eq!(list_sent(&second), [EVERYONE]);

    // The second one refused, the first one applied but not read yet: it stays.
    let (mut harness, _) = written_by(&[]);
    with_raid(&mut harness);
    let first = tick(&mut harness, "Raid");
    let second = tick(&mut harness, "Aide");
    replied(&mut harness, &first, Ok(()));
    replied(&mut harness, &second, refused());
    assert_eq!(list_sent(&tick(&mut harness, "Membre")), [20, MEMBER]);
}

/// Given back then ticked at once: the list starts from what is above.
#[test]
fn a_tick_after_giving_back() {
    let (mut harness, _) = written_by(&[HELPER]);
    let key = SettingKey::Allowed { action: WRITE };
    for gives_back in [
        AdminChannelIntent::Reset(of_channel(SALON), key),
        AdminChannelIntent::ResetAll(of_channel(SALON)),
    ] {
        harness.intent(act(gives_back));
        let role = RoleId::new(MEMBER).unwrap();
        let untick = disvoice_protocol::RightState::NotGiven;
        let untick = AdminChannelIntent::SetRole(of_channel(SALON), WRITE, role, untick);
        assert_eq!(list_sent(&harness.intent(act(untick))), [0_u64; 0]);
    }
}

/// A role deleted since is not sent back: the server would refuse the list.
#[test]
fn a_deleted_role_leaves_the_list_sent() {
    let (mut harness, _) = written_by(&[20]);
    assert_eq!(list_sent(&tick(&mut harness, "Membre")), [MEMBER]);
}
