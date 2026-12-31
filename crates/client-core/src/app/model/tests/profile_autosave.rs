//! "Profile" tab saved without "Save" (F376) and the picture removed
//! by its trash (F569).

use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{AvatarId, LinkSite, Nickname, ProfileRequest, Tagline};

use super::gesture_lines::press_twice;
use super::profile_page::{ALPHA, answer, github, mine, open, profile, sent};
use super::profile_photo::prepared;
use super::storage::advance;
use super::{Harness, ME, user};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Field, Intent, ProfileIntent, SettingsTab};
use crate::app::panels::profile::ProfilePart;
use crate::app::view::profile::PartView;

/// The tab open on Alpha, my profile read with the tagline "Avant", on a
/// stopped clock.
pub(super) fn read() -> Harness {
    let mut harness = Harness::new();
    advance(&mut harness, Duration::ZERO);
    harness.connect(1, "Alpha", Role::Member);
    let commands = open(&mut harness);
    answer(&mut harness, ALPHA, &commands, profile(Some("Avant"), &[]));
    harness
}

pub(super) fn nickname(text: &str) -> (ProfileRequest, ProfilePart) {
    let request = ProfileRequest::SetNickname {
        user_id: user(ME),
        nickname: Nickname::new(text).unwrap(),
    };
    (request, ProfilePart::Nickname)
}

pub(super) fn tagline(text: &str) -> (ProfileRequest, ProfilePart) {
    let tagline = Some(Tagline::new(text).unwrap());
    (ProfileRequest::SetTagline { tagline }, ProfilePart::Tagline)
}

pub(super) fn accept(harness: &mut Harness, part: ProfilePart) -> Vec<Command> {
    let purpose = Purpose::Profile(part);
    harness
        .model
        .request_answered(ALPHA, purpose, Ok(()), &harness.states)
}

/// F376: leaving the nickname field saves it; Enter in the tagline saves
/// it; an unchanged value sends nothing.
#[test]
fn leaving_a_field_or_enter_saves_it() {
    let mut harness = read();
    harness.intent(Intent::Edit(Field::ProfileNickname, "alicia".into()));
    let left = harness.intent(Intent::FieldLeft(Field::ProfileNickname));
    assert_eq!(sent(&left), [nickname("alicia")]);
    harness.intent(Intent::Edit(Field::ProfileTagline, "Après".into()));
    let entered = harness.intent(Intent::Submit(Field::ProfileTagline));
    assert_eq!(sent(&entered), [tagline("Après")]);
    accept(&mut harness, ProfilePart::Nickname);
    accept(&mut harness, ProfilePart::Tagline);

    assert!(
        harness
            .intent(Intent::FieldLeft(Field::ProfileNickname))
            .is_empty()
    );
    harness.intent(Intent::Edit(Field::ProfileTagline, " Après ".into()));
    assert!(
        sent(&harness.intent(Intent::FieldLeft(Field::ProfileTagline))).is_empty(),
        "unchanged once trimmed"
    );
    assert_eq!(mine(&harness).tagline.unwrap().field.text, "Après");
}

/// F376: « Enregistré ✓ » shows for 2 s next to the field, then goes.
#[test]
fn saved_shows_for_two_seconds() {
    let mut harness = read();
    harness.intent(Intent::Edit(Field::ProfileTagline, "Après".into()));
    harness.intent(Intent::FieldLeft(Field::ProfileTagline));
    assert_eq!(mine(&harness).tagline.unwrap().state, PartView::Saving);
    accept(&mut harness, ProfilePart::Tagline);
    assert_eq!(mine(&harness).tagline.unwrap().state, PartView::Saved);
    assert!(
        harness.model.saved_shown(),
        "the screen refreshes meanwhile"
    );
    advance(&mut harness, Duration::from_millis(1_999));
    assert_eq!(mine(&harness).tagline.unwrap().state, PartView::Saved);
    advance(&mut harness, Duration::from_millis(1));
    assert_eq!(mine(&harness).tagline.unwrap().state, PartView::Idle);
    assert!(!harness.model.saved_shown());
}

/// F376: leaving the tab with a field typed and not yet left saves it.
#[test]
fn closing_the_tab_saves_what_was_typed() {
    let mut harness = read();
    harness.intent(Intent::Edit(Field::ProfileTagline, "En partant".into()));
    let commands = harness.intent(Intent::ShowSettingsTab(SettingsTab::Audio));
    assert_eq!(sent(&commands), [tagline("En partant")]);
}

/// F376: a link is saved as soon as it is added, then as soon as it is
/// removed.
#[test]
fn a_link_is_saved_at_once() {
    let mut harness = read();
    harness.intent(Intent::Profile(ProfileIntent::ChooseSite(LinkSite::Github)));
    harness.intent(Intent::Edit(Field::ProfileLink, "alice".into()));
    let added = sent(&harness.intent(Intent::Profile(ProfileIntent::AddLink)));
    assert!(matches!(
        added.as_slice(),
        [(ProfileRequest::SetLinks { links }, ProfilePart::Links)] if links.as_slice().len() == 1
    ));
    accept(&mut harness, ProfilePart::Links);
    let removed = sent(&harness.intent(Intent::Profile(ProfileIntent::RemoveLink(
        ALPHA,
        github("alice"),
    ))));
    assert!(matches!(
        removed.as_slice(),
        [(ProfileRequest::SetLinks { links }, ProfilePart::Links)] if links.as_slice().is_empty()
    ));
}

/// F376: the picture keeps its « Enregistrer »: leaving the fields and
/// closing the tab send nothing of it.
#[test]
fn the_picture_waits_for_its_save_button() {
    let mut harness = read();
    let path = std::path::PathBuf::from("/tmp/moi.jpg");
    let commands = harness.intent(Intent::Profile(ProfileIntent::PhotoChosen(path)));
    let [Command::PreparePhoto { ticket, .. }] = commands.as_slice() else {
        panic!("preparation expected: {commands:?}");
    };
    harness.model.photo_prepared(*ticket, Ok(prepared()));
    let mut commands = harness.intent(Intent::FieldLeft(Field::ProfileNickname));
    commands.extend(harness.intent(Intent::ShowSettingsTab(SettingsTab::Audio)));
    assert!(commands.is_empty(), "{commands:?}");
}

/// My profile read with a picture.
pub(super) fn with_photo() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    let commands = open(&mut harness);
    let mut read = profile(None, &[]);
    read.avatar = Some(AvatarId::new("a_1").unwrap());
    answer(&mut harness, ALPHA, &commands, read);
    harness
}

/// F302, F569: the trash of my picture, pressed twice, removes it.
#[test]
fn the_trash_removes_my_picture() {
    let mut harness = with_photo();
    let trash = mine(&harness).photo.unwrap().remove.expect("a trash");
    assert_eq!(trash.hint, "Retirer la photo");
    let removed = press_twice(&mut harness, &trash);
    let request = ProfileRequest::RemoveAvatar { user_id: user(ME) };
    assert_eq!(sent(&removed), [(request, ProfilePart::RemovePhoto)]);
}
