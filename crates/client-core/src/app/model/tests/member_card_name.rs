//! The nickname changed on the card of a member (F283, F568, F587): under its
//! pencil, saved by Enter or by the press outside that closes the card; what
//! the server refuses once the card is closed is said in the banner.

use crate::state::Role;
use disvoice_protocol::{ClientMessage, ErrorCode, LinkSite, ProfileRequest};

use super::alerts::{notice, role};
use super::member_card::{SERVER, card, fetched, link, open_with, profile};
use super::member_card_admin::{act, admin};
use super::{BOB, Harness, ME, open_card, user};
use crate::app::CardStepView;
use crate::app::command::{Command, Purpose};
use crate::app::inline_edit::EditTarget;
use crate::app::intent::{AdminIntent, AdminTab, Field, GestureIntent, Intent, MemberCardIntent};
use crate::app::modal::Modal;
use crate::app::view::NameFieldView;
use crate::servers::{ConnectionStatus, RequestError, ServerEventKind, StopReason};

const INVALID: &str = "Le pseudo doit faire de 2 à 32 caractères, sur une ligne";
const TAKEN: &str = "Ce pseudo est déjà pris sur ce serveur.";

fn bobs() -> EditTarget {
    EditTarget::Nickname(SERVER, user(BOB))
}

/// The card of bob, seen by an admin, its nickname a field.
fn renaming() -> Harness {
    let mut harness = admin();
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    pencil(&mut harness);
    harness
}

/// The same, `text` typed.
fn typing(text: &str) -> Harness {
    let mut harness = renaming();
    harness.intent(Intent::Edit(Field::Rename, text.into()));
    harness
}

fn pencil(harness: &mut Harness) {
    let shown = card(harness).nickname.pencil.expect("a pencil");
    assert_eq!(shown.target, bobs());
    harness.intent(Intent::Gesture(GestureIntent::EditName(shown.target)));
}

fn leave_name() -> Intent {
    Intent::Gesture(GestureIntent::LeaveName(bobs()))
}

fn enter(harness: &mut Harness) -> Vec<Command> {
    harness.intent(Intent::Submit(Field::Rename))
}

fn field(harness: &Harness) -> Option<NameFieldView> {
    card(harness).nickname.editing
}

/// The nicknames asked for, with what their answer comes back to.
fn renamed(commands: &[Command]) -> Vec<(String, Purpose)> {
    let names = commands.iter().filter_map(|command| match command {
        Command::Request {
            server: SERVER,
            message: ClientMessage::Profile(ProfileRequest::SetNickname { user_id, nickname }),
            purpose,
        } if *user_id == user(BOB) => Some((nickname.to_string(), purpose.clone())),
        _ => None,
    });
    names.collect()
}

fn answered(
    harness: &mut Harness,
    purpose: Purpose,
    result: Result<(), RequestError>,
) -> Vec<Command> {
    harness
        .model
        .request_answered(SERVER, purpose, result, &harness.states)
}

fn taken() -> Result<(), RequestError> {
    Err(RequestError::Rejected(ErrorCode::NicknameTaken))
}

/// F283, F568: the pencil opens the field on the nickname; Enter sends it,
/// the field stays until the answer, and the profile is then read again.
#[test]
fn enter_renames_the_member() {
    let mut harness = renaming();
    let open = harness.view().renaming.expect("the field");
    assert_eq!(open.field.text, "bob");
    assert_eq!(harness.view().focus, Some(Field::Rename));
    assert!(renamed(&enter(&mut harness)).is_empty(), "unchanged");
    assert_eq!(field(&harness), None);

    let mut harness = typing(" Robert ");
    let sent = renamed(&enter(&mut harness));
    let [(name, purpose)] = sent.as_slice() else {
        panic!("one request: {sent:?}");
    };
    assert_eq!(name, "Robert");
    assert!(field(&harness).is_some(), "until the answer");
    let commands = answered(&mut harness, purpose.clone(), Ok(()));
    assert!(fetched(&commands, BOB).is_some(), "read again");
    assert_eq!(field(&harness), None);
}

/// F568: refused at Enter, or by the server, the field stays open with the
/// reason under it, and nothing goes in the banner.
#[test]
fn a_refusal_stays_under_the_nickname() {
    let mut harness = typing("   ");
    assert!(enter(&mut harness).is_empty());
    let error = field(&harness).expect("open").error;
    assert_eq!(error.as_deref(), Some(INVALID));

    harness.intent(Intent::Edit(Field::Rename, "carl".into()));
    let (_, purpose) = renamed(&enter(&mut harness)).remove(0);
    answered(&mut harness, purpose, taken());
    let error = field(&harness).expect("open").error;
    assert_eq!(error.as_deref(), Some(TAKEN));
    assert_eq!(notice(&harness), None);
    assert_eq!(harness.view().renaming.expect("field").field.text, "carl");
}

/// F568: Escape gives the name up first, then closes the card.
#[test]
fn escape_gives_the_nickname_up_before_the_card() {
    let mut harness = typing("Robert");
    assert!(harness.intent(Intent::Cancel).is_empty());
    assert_eq!(field(&harness), None);
    harness.intent(Intent::Cancel);
    assert!(harness.view().modal.is_none());
}

/// F587: a press outside closes the card and saves a valid name, once,
/// whichever of the field and the card hears of it first; an invalid or an
/// unchanged one is given up.
#[test]
fn a_press_outside_closes_the_card_with_its_name() {
    let orders = [
        vec![leave_name(), Intent::DismissOutside],
        vec![Intent::DismissOutside, leave_name()],
        vec![Intent::DismissOutside],
    ];
    for order in orders {
        for (text, expected) in [("Robert", vec!["Robert"]), ("   ", vec![]), ("bob", vec![])] {
            let mut harness = typing(text);
            let mut commands = Vec::new();
            for intent in &order {
                commands.extend(harness.intent(intent.clone()));
            }
            let names: Vec<_> = renamed(&commands).into_iter().map(|sent| sent.0).collect();
            assert_eq!(names, expected, "{text:?}, {order:?}");
            assert!(harness.view().modal.is_none(), "{text:?}, {order:?}");
            assert_eq!(notice(&harness), None, "{text:?}, {order:?}");
        }
    }
}

/// F587: refused by the server after that, the banner says it; accepted,
/// nothing is said.
#[test]
fn a_refusal_after_the_card_is_said_in_the_banner() {
    for (result, said) in [(taken(), Some(TAKEN)), (Ok(()), None)] {
        let mut harness = typing("carl");
        let (_, purpose) = renamed(&harness.intent(Intent::DismissOutside)).remove(0);
        let commands = answered(&mut harness, purpose, result);
        assert_eq!(notice(&harness).as_deref(), said);
        assert_eq!(fetched(&commands, BOB), None, "no card to fill");
    }
}

/// A window that comes by itself over the card sends nothing: what is half typed
/// is still there once it is closed.
#[test]
fn a_window_over_the_card_keeps_what_is_typed() {
    let mut harness = typing("Rob");
    let alert = Modal::ConfirmRemoval(SERVER);
    harness.model.modals.push(alert);
    let commands = harness.message(SERVER, role(7, Role::Member));
    assert!(renamed(&commands).is_empty());
    assert_eq!(harness.view().focus, None, "the window has the keyboard");
    harness.intent(Intent::Cancel);
    let view = harness.view();
    assert_eq!(view.renaming.expect("the field").field.text, "Rob");
    assert_eq!(view.focus, Some(Field::Rename));
}

/// The server stopped takes the card away: nothing is sent to it, and the
/// banner says that the name is lost.
#[test]
fn a_stopped_server_sends_no_nickname() {
    let mut harness = typing("Robert");
    let kind = ServerEventKind::Status(ConnectionStatus::Stopped(StopReason::Kicked));
    let commands = harness.event(SERVER, kind);
    assert!(renamed(&commands).is_empty(), "{commands:?}");
    assert_eq!(harness.view().renaming, None);
}

/// F587: the same from the administration: the card goes, the page stays.
#[test]
fn the_administration_stays_under_the_card() {
    let mut harness = admin();
    harness.intent(Intent::Admin(AdminIntent::Open));
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Members)));
    harness.intent(open_card(BOB));
    let page = |harness: &Harness| super::admin::panel(harness);
    let shown = page(&harness).card.expect("the card");
    let pencil = shown.nickname.pencil.expect("a pencil");
    harness.intent(Intent::Gesture(GestureIntent::EditName(pencil.target)));
    harness.intent(Intent::Edit(Field::Rename, "Robert".into()));
    let commands = harness.intent(Intent::DismissOutside);
    assert_eq!(renamed(&commands).len(), 1);
    let left = page(&harness);
    assert!(left.card.is_none());
    assert_eq!(left.tab, AdminTab::Members);
}

/// F306, F568: a link asks its question, the cross and another card do what
/// they say; what was typed is saved in each case.
#[test]
fn what_is_pressed_on_the_card_saves_the_name() {
    let github = link(LinkSite::Github, "bob.dev");
    let mut harness = typing("Robert");
    let mut commands = harness.intent(leave_name());
    commands.extend(harness.intent(act(MemberCardIntent::AskLink(github))));
    assert_eq!(renamed(&commands).len(), 1);
    assert!(matches!(card(&harness).step, Some(CardStepView::Link(_))));

    let mut harness = typing("Robert");
    let commands = harness.intent(act(MemberCardIntent::Close));
    assert_eq!(renamed(&commands).len(), 1);
    assert!(harness.view().modal.is_none());

    let mut harness = typing("Robert");
    let commands = harness.intent(open_card(7));
    assert_eq!(renamed(&commands).len(), 1);
    assert!(fetched(&commands, 7).is_some());
}

/// F587, X171: my own card has neither pencil nor trash, even for an admin,
/// and neither has that of another for a member; "Edit my profile" stays.
#[test]
fn my_card_has_neither_pencil_nor_trash() {
    let mut member = Harness::new();
    member.connect(1, "Un", Role::Member);
    for (mut harness, who, name) in [(admin(), ME, "alice"), (member, BOB, "bob")] {
        open_with(&mut harness, who, profile(who, name));
        let shown = card(&harness);
        assert_eq!(shown.nickname.pencil, None, "{name}");
        assert_eq!((shown.remove_photo, shown.remove_tagline), (None, None));
        assert!(shown.links.iter().all(|link| link.remove.is_none()));
        assert_eq!(shown.admin, None, "{name}");
        assert_eq!(shown.edit_mine.is_some(), who == ME, "{name}");
        let target = EditTarget::Nickname(SERVER, user(who));
        harness.intent(Intent::Gesture(GestureIntent::EditName(target)));
        assert_eq!(harness.view().renaming, None, "{name}");
    }
}

/// F283: no longer an admin while the name is typed: the server refuses it
/// under the field; the pencil is gone.
#[test]
fn a_right_lost_leaves_the_refusal_under_the_field() {
    let mut harness = typing("Robert");
    harness.message(SERVER, role(ME, Role::Member));
    let (_, purpose) = renamed(&enter(&mut harness)).remove(0);
    let refused = Err(RequestError::Rejected(ErrorCode::Forbidden));
    answered(&mut harness, purpose, refused);
    let shown = card(&harness).nickname;
    assert_eq!(shown.pencil, None);
    assert!(shown.editing.expect("open").error.is_some());
}
