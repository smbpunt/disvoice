//! Steps of a member's card (F283, F296, F306, F310, F311): a press
//! outside closes it whatever the step, a nickname being typed is never
//! thrown away, a step whose action is no longer offered goes away, and
//! the profile is read again after the `ack` of a request of the card.

use disvoice_protocol::{ClientMessage, ErrorCode, LinkSite, ProfileRequest, Role, ServerMessage};

use super::member_card::{SERVER, card, fetched, link, open_with, profile, reply};
use super::member_card_admin::{act, admin, admin_labels, request};
use super::{BOB, Harness, ME, SALON, channel, open_card, user};
use crate::app::command::Purpose;
use crate::app::intent::{BanChoice, Field, Intent, MemberCardIntent};
use crate::app::model::member_card::CardPurpose;
use crate::servers::RequestError;

/// Admin's card of bob, with a modified nickname being typed.
fn typing() -> Harness {
    let mut harness = admin();
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    harness.intent(act(MemberCardIntent::StartRename));
    harness.intent(Intent::Edit(Field::MemberNickname, "Robert".to_owned()));
    harness
}

fn typed(harness: &Harness) -> Option<String> {
    harness
        .view()
        .field(Field::MemberNickname)
        .map(|field| field.text.clone())
}

/// F306: while the card is open, a click meant for the page behind does
/// nothing (the interface swallows the press that closes it).
#[test]
fn an_open_card_takes_no_other_action() {
    let mut harness = admin();
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    assert!(
        harness
            .intent(Intent::SelectChannel(channel(SALON)))
            .is_empty()
    );
    assert!(harness.model.card().is_some());
}

/// F306: a press outside closes the card at any step, without going back
/// a step first; Escape goes back a step.
#[test]
fn a_press_outside_closes_the_card_at_any_step() {
    let steps = [
        vec![MemberCardIntent::Kick],
        vec![MemberCardIntent::StartBan],
        vec![
            MemberCardIntent::StartBan,
            MemberCardIntent::Ban(BanChoice::Week),
        ],
        vec![MemberCardIntent::StartRename],
    ];
    for step in steps {
        let mut harness = admin();
        open_with(&mut harness, BOB, profile(BOB, "bob"));
        for action in &step {
            harness.intent(act(action.clone()));
        }
        assert!(card(&harness).step.is_some(), "{step:?}");
        harness.intent(Intent::Cancel);
        assert!(harness.model.card().is_some(), "Escape: {step:?}");
        for action in &step {
            harness.intent(act(action.clone()));
        }
        harness.intent(Intent::DismissOutside);
        assert!(harness.model.card().is_none(), "outside: {step:?}");
    }
}

/// F283, F306: a modified nickname is not thrown away by a press outside,
/// a link or another card.
#[test]
fn a_nickname_being_typed_keeps_the_card() {
    let mut harness = typing();
    harness.intent(Intent::DismissOutside);
    let github = link(LinkSite::Github, "bob.dev");
    harness.intent(act(MemberCardIntent::AskLink(github)));
    let other = harness.intent(open_card(7));
    assert_eq!(fetched(&other, 7), None);
    assert_eq!(harness.model.card().map(|card| card.user), Some(user(BOB)));
    assert_eq!(typed(&harness).as_deref(), Some("Robert"));
}

/// F283: a refused nickname stays in its input, to be corrected.
#[test]
fn a_refused_nickname_stays_to_be_corrected() {
    let mut harness = typing();
    let sent = request(&harness.intent(Intent::Submit(Field::MemberNickname)));
    let (_, purpose) = sent.expect("set_nickname");
    harness.model.request_answered(
        SERVER,
        purpose,
        Err(RequestError::Rejected(ErrorCode::NicknameTaken)),
        &harness.states,
    );
    assert_eq!(typed(&harness).as_deref(), Some("Robert"));
    let banner = super::alerts::notice(&harness).expect("banner");
    assert_eq!(banner, "Ce pseudo est déjà pris sur ce serveur.");
}

/// F311: no event follows the role of a member offline; the `ack` of the
/// change reads the profile again, and the card offers the other role.
#[test]
fn a_role_given_is_read_again_after_its_ack() {
    let mut harness = admin();
    let mut absent = profile(7, "carl");
    absent.status = None;
    open_with(&mut harness, 7, absent.clone());
    let promote = request(&harness.intent(act(MemberCardIntent::SetRole(Role::Admin))));
    let (_, purpose) = promote.expect("set_role");
    assert_eq!(purpose, Purpose::Card(CardPurpose::Role));
    let commands = harness
        .model
        .request_answered(SERVER, purpose, Ok(()), &harness.states);
    let ticket = fetched(&commands, 7).expect("read again");
    absent.role = Role::Admin;
    reply(&mut harness, ticket, absent);
    assert!(admin_labels(&harness).contains(&"Rétrograder".to_owned()));
}

/// F296: a link no longer in the profile is not removed.
#[test]
fn a_link_gone_is_not_removed() {
    let mut harness = admin();
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    let gone = link(LinkSite::Reddit, "bob");
    let commands = harness.intent(act(MemberCardIntent::RemoveLink(gone)));
    assert_eq!(request(&commands), None);
    let upper = link(LinkSite::Steam, "BOBBY");
    let sent = request(&harness.intent(act(MemberCardIntent::RemoveLink(upper))));
    let removed = ProfileRequest::RemoveLink {
        user_id: user(BOB),
        link: link(LinkSite::Steam, "bobby"),
    };
    assert_eq!(
        sent.map(|(message, _)| message),
        Some(ClientMessage::Profile(removed))
    );
}

/// F310: a kick to confirm goes away when the member is no longer seen
/// connected, a ban to confirm when I am no longer admin.
#[test]
fn a_step_no_longer_offered_goes_away() {
    let mut harness = admin();
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    harness.intent(act(MemberCardIntent::Kick));
    harness.message(
        SERVER,
        ServerMessage::UserDisconnected { user_id: user(BOB) },
    );
    assert_eq!(card(&harness).step, None);
    let confirm = harness.intent(act(MemberCardIntent::ConfirmKick));
    assert_eq!(request(&confirm), None);
    harness.intent(act(MemberCardIntent::StartBan));
    harness.intent(act(MemberCardIntent::Ban(BanChoice::Hour)));
    assert!(card(&harness).step.is_some());
    harness.message(
        SERVER,
        ServerMessage::RoleChanged {
            user_id: user(ME),
            role: Role::Member,
        },
    );
    assert_eq!(card(&harness).step, None);
}
