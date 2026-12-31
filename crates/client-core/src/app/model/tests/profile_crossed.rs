//! "Profile" tab saved without "Save" (F376), its edges: an answer is
//! matched to the value sent, not to what is typed since; one request at
//! a time per part, what is saved meanwhile sent at the answer; what is
//! typed when the tab goes is sent to its server; refusals said.

use crate::state::Role;
use disvoice_protocol::{ErrorCode, LinkSite, ProfileRequest};

use super::Harness;
use super::alerts::notice;
use super::profile_autosave::{accept, nickname, read};
use super::profile_page::{ALPHA, BETA, github, mine, sent};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Field, Intent, ProfileIntent};
use crate::app::panels::profile::ProfilePart;
use crate::app::view::profile::PartView;
use crate::servers::RequestError;

fn refuse(harness: &mut Harness, part: ProfilePart, code: ErrorCode) -> Vec<Command> {
    let purpose = Purpose::Profile(part);
    let refused = Err(RequestError::Rejected(code));
    harness
        .model
        .request_answered(ALPHA, purpose, refused, &harness.states)
}

fn type_nickname(harness: &mut Harness, text: &str) {
    harness.intent(Intent::Edit(Field::ProfileNickname, text.into()));
}

fn leave_nickname(harness: &mut Harness) -> Vec<(ProfileRequest, ProfilePart)> {
    sent(&harness.intent(Intent::FieldLeft(Field::ProfileNickname)))
}

/// I1 (a): typed again before the `ack`, the field does not say « Enregistré
/// ✓ » for a value not sent; the value accepted is the one read since,
/// so typing the old one again sends it.
#[test]
fn an_ack_takes_the_value_sent_not_the_one_typed_since() {
    let mut harness = read();
    type_nickname(&mut harness, "alicia");
    let entered = sent(&harness.intent(Intent::Submit(Field::ProfileNickname)));
    assert_eq!(entered, [nickname("alicia")]);
    type_nickname(&mut harness, "alicia2");
    assert!(accept(&mut harness, ProfilePart::Nickname).is_empty());
    let parts = mine(&harness);
    assert_eq!(parts.nickname.text, "alicia2");
    assert_eq!(parts.nickname_state, PartView::Idle);

    type_nickname(&mut harness, "alice");
    assert_eq!(leave_nickname(&mut harness), [nickname("alice")]);
}

/// I1 (b): saved again while a nickname is on its way, the new one goes
/// at the answer; refused, the one accepted before comes back.
#[test]
fn a_value_saved_meanwhile_goes_at_the_answer() {
    let mut harness = read();
    type_nickname(&mut harness, "alicia");
    assert_eq!(leave_nickname(&mut harness), [nickname("alicia")]);
    type_nickname(&mut harness, "bob");
    assert!(leave_nickname(&mut harness).is_empty(), "one at a time");
    let then = sent(&accept(&mut harness, ProfilePart::Nickname));
    assert_eq!(then, [nickname("bob")]);
    assert_eq!(mine(&harness).nickname_state, PartView::Saving);

    refuse(
        &mut harness,
        ProfilePart::Nickname,
        ErrorCode::NicknameTaken,
    );
    let parts = mine(&harness);
    assert_eq!(parts.nickname.text, "alicia", "the value accepted before");
    assert_eq!(
        parts.nickname_state,
        PartView::Failed("Ce pseudo est déjà pris sur ce serveur.".into())
    );
    type_nickname(&mut harness, "alice");
    assert_eq!(leave_nickname(&mut harness), [nickname("alice")]);
}

/// I1 (c): a link added, then one removed while the list is on its way:
/// the list refused, the list read comes back, never « Enregistré ✓ ».
#[test]
fn a_refused_list_gives_back_the_list_read() {
    let mut harness = read();
    harness.intent(Intent::Profile(ProfileIntent::ChooseSite(LinkSite::Github)));
    harness.intent(Intent::Edit(Field::ProfileLink, "alice".into()));
    let added = sent(&harness.intent(Intent::Profile(ProfileIntent::AddLink)));
    assert_eq!(added.len(), 1);
    let removed = harness.intent(Intent::Profile(ProfileIntent::RemoveLink(
        ALPHA,
        github("alice"),
    )));
    assert!(sent(&removed).is_empty(), "one list at a time");
    let then = refuse(
        &mut harness,
        ProfilePart::Links,
        ErrorCode::MalformedMessage,
    );
    assert!(sent(&then).is_empty());
    let links = mine(&harness).links.unwrap();
    assert!(links.links.is_empty(), "the list read");
    assert!(matches!(links.state, PartView::Failed(_)));
}

/// F376: Enter, then the field left before the `ack`: sent once.
#[test]
fn enter_then_leaving_sends_once() {
    let mut harness = read();
    type_nickname(&mut harness, "alicia");
    let entered = sent(&harness.intent(Intent::Submit(Field::ProfileNickname)));
    assert_eq!(entered, [nickname("alicia")]);
    assert!(leave_nickname(&mut harness).is_empty());
    assert!(accept(&mut harness, ProfilePart::Nickname).is_empty());
    assert_eq!(mine(&harness).nickname_state, PartView::Saved);
}

/// F376: another server chosen in the tab with a nickname typed: it is
/// sent to the server it was typed for.
#[test]
fn another_server_chosen_sends_to_the_first() {
    let mut harness = read();
    harness.connect_in_background(2, "Beta", Role::Member);
    type_nickname(&mut harness, "alicia");
    let commands = harness.intent(Intent::Profile(ProfileIntent::ChooseServer(BETA)));
    let to_alpha: Vec<_> = commands
        .iter()
        .filter(|command| matches!(command, Command::Request { server, .. } if *server == ALPHA))
        .cloned()
        .collect();
    assert_eq!(sent(&to_alpha), [nickname("alicia")]);
}

/// F376: a nickname the client refuses (only spaces): said next to the
/// field, the value read back in it, nothing sent.
#[test]
fn a_nickname_refused_by_the_client_gives_back_the_value_read() {
    let mut harness = read();
    type_nickname(&mut harness, "   ");
    assert!(leave_nickname(&mut harness).is_empty());
    let parts = mine(&harness);
    assert_eq!(parts.nickname.text, "alice");
    assert!(matches!(parts.nickname_state, PartView::Failed(_)));
}

/// F376: a refusal arriving once the tab is closed goes to the banner.
#[test]
fn a_refusal_with_the_tab_closed_goes_to_the_banner() {
    let mut harness = read();
    type_nickname(&mut harness, "bob");
    assert_eq!(leave_nickname(&mut harness), [nickname("bob")]);
    harness.intent(Intent::Cancel);
    refuse(
        &mut harness,
        ProfilePart::Nickname,
        ErrorCode::NicknameTaken,
    );
    let banner = notice(&harness).expect("banner");
    assert!(banner.contains("Ce pseudo est déjà pris"), "{banner}");
}
