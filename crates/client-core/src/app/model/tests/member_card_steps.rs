//! Steps of a member's card (F283, F296, F306, F310, F311): a press
//! outside closes it whatever the step, a step whose action is no longer offered goes away, and
//! the profile is read again after the `ack` of a request of the card.

use crate::state::Role;
use disvoice_protocol::{ClientMessage, LinkSite, ProfileRequest};

use super::member_card::{SERVER, card, link, open_with, profile};
use super::member_card_admin::{act, admin, request};
use super::{BOB, Harness, SALON, channel, user};
use crate::app::intent::{BanChoice, Intent, MemberCardIntent};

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
        vec![MemberCardIntent::AskLink(link(LinkSite::Github, "bob.dev"))],
        vec![MemberCardIntent::StartBan],
        vec![
            MemberCardIntent::StartBan,
            MemberCardIntent::Ban(BanChoice::Week),
        ],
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

/// F311, F616: a role given from the page under the card to a member offline
/// shows on the card.
#[test]
fn a_role_given_to_someone_away_shows_on_the_card() {
    let mut harness = admin();
    let mut absent = profile(7, "carl");
    absent.status = None;
    open_with(&mut harness, 7, absent);
    let roles = |harness: &Harness| {
        let roles = card(harness).roles.into_iter();
        roles.map(|role| role.label).collect::<Vec<_>>()
    };
    assert_eq!(roles(&harness), ["Visiteur"]);
    let given = crate::state::role::fixtures::role_of(user(7), Role::Admin);
    harness.message(SERVER, given);
    assert_eq!(roles(&harness), ["Admin"]);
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

/// F310: a ban to confirm goes away when I am no longer admin.
#[test]
fn a_step_no_longer_offered_goes_away() {
    let mut harness = admin();
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    harness.intent(act(MemberCardIntent::StartBan));
    harness.intent(act(MemberCardIntent::Ban(BanChoice::Hour)));
    assert!(card(&harness).step.is_some());
    harness.message(SERVER, crate::state::role::fixtures::my_role(Role::Member));
    assert_eq!(card(&harness).step, None);
}
