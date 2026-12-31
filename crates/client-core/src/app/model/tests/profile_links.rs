//! "Profile" tab (F288, F292, F294): links typed then saved, and the
//! automatic absence.

use crate::state::Role;
use disvoice_protocol::{LinkSite, ProfileRequest};

use super::Harness;
use super::profile_page::{ALPHA, answer, github, mine, open, page, profile, sent};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Field, Intent, ProfileIntent};
use crate::app::panels::profile::ProfilePart;
use crate::presence::AutoAway;

/// F294, F376: links typed are added to the list as a site and an account
/// name, refusals said; the list is sent as soon as a link is added or
/// removed.
#[test]
fn links_are_added_then_saved() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    let commands = open(&mut harness);
    answer(
        &mut harness,
        ALPHA,
        &commands,
        profile(None, &[(LinkSite::Github, "alice")]),
    );
    harness.intent(Intent::Profile(ProfileIntent::ChooseSite(LinkSite::Twitch)));
    harness.intent(Intent::Edit(
        Field::ProfileLink,
        "https://mastodon.social/@alice".into(),
    ));
    harness.intent(Intent::Submit(Field::ProfileLink));
    let links = mine(&harness).links.unwrap();
    assert_eq!(
        links.error.as_deref(),
        Some("Ce site n'est pas dans la liste.")
    );
    assert_eq!(links.field.text, "https://mastodon.social/@alice");
    harness.intent(Intent::Edit(Field::ProfileLink, "alice smith".into()));
    harness.intent(Intent::Profile(ProfileIntent::AddLink));
    let links = mine(&harness).links.unwrap();
    assert_eq!(
        links.error.as_deref(),
        Some("Identifiant invalide pour Twitch.")
    );
    harness.intent(Intent::Edit(Field::ProfileLink, "@alice_live".into()));
    let added = sent(&harness.intent(Intent::Profile(ProfileIntent::AddLink)));
    assert!(matches!(
        added.as_slice(),
        [(ProfileRequest::SetLinks { links }, ProfilePart::Links)] if links.as_slice().len() == 2
    ));
    harness.intent(Intent::Edit(
        Field::ProfileLink,
        "www.youtube.com/@AliceTube?si=1".into(),
    ));
    let meanwhile = harness.intent(Intent::Profile(ProfileIntent::AddLink));
    assert!(sent(&meanwhile).is_empty(), "one list on its way at a time");
    let links_part = Purpose::Profile(ProfilePart::Links);
    let then = harness
        .model
        .request_answered(ALPHA, links_part.clone(), Ok(()), &harness.states);
    assert!(matches!(
        sent(&then).as_slice(),
        [(ProfileRequest::SetLinks { links }, ProfilePart::Links)] if links.as_slice().len() == 3
    ));
    harness
        .model
        .request_answered(ALPHA, links_part, Ok(()), &harness.states);
    let links = mine(&harness).links.unwrap();
    assert_eq!(links.error, None);
    assert_eq!(links.field.text, "");
    let addresses: Vec<_> = links
        .links
        .iter()
        .map(|link| link.address.as_str())
        .collect();
    assert_eq!(
        addresses,
        [
            "https://github.com/alice",
            "https://www.twitch.tv/alice_live",
            "https://www.youtube.com/@AliceTube"
        ]
    );
    let commands = harness.intent(Intent::Profile(ProfileIntent::RemoveLink(
        ALPHA,
        github("alice"),
    )));
    let requests = sent(&commands);
    let [(ProfileRequest::SetLinks { links }, ProfilePart::Links)] = requests.as_slice() else {
        panic!("set_links expected: {commands:?}");
    };
    let sites: Vec<_> = links.as_slice().iter().map(|link| link.site).collect();
    assert_eq!(sites, [LinkSite::Twitch, LinkSite::Youtube]);
}

/// F288, F292: without an idle source, "Go away automatically" is
/// greyed out and cannot change; with one, it is saved.
#[test]
fn auto_away_is_greyed_without_an_idle_source() {
    let mut harness = Harness::new();
    open(&mut harness);
    let away = page(&harness).auto_away;
    assert!(!away.available);
    assert_eq!(away.delays.len(), 5);
    assert!(
        harness
            .intent(Intent::Profile(ProfileIntent::ToggleAutoAway))
            .is_empty()
    );
    assert_eq!(
        page(&harness).auto_away.on,
        harness.model.interface.auto_away == AutoAway::On
    );

    harness.model.set_idle_supported(true);
    let before = harness.model.interface.auto_away;
    let commands = harness.intent(Intent::Profile(ProfileIntent::ToggleAutoAway));
    assert!(matches!(commands.as_slice(), [Command::SaveInterface(_)]));
    assert_ne!(harness.model.interface.auto_away, before);
    let delay = crate::presence::AwayDelay::Minutes60;
    harness.intent(Intent::Profile(ProfileIntent::SetAwayDelay(delay)));
    let away = page(&harness).auto_away;
    assert!(away.available);
    let chosen: Vec<_> = away
        .delays
        .iter()
        .filter(|choice| choice.chosen)
        .map(|choice| choice.label.as_str())
        .collect();
    assert_eq!(chosen, ["60 minutes"]);
}
