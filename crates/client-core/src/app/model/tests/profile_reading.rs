//! "Profile" tab (F278, F293, F294, F305): nothing of my profile is
//! changed before it is read; an entry is accepted at the `ack` only, so
//! a reading never overwrites one refused or being typed; a refusal for a
//! part no longer drawn goes to the banner.

use disvoice_protocol::{
    ErrorCode, FeatureState, LinkSite, ProfileEvent, ProfileFeatures, Role, ServerMessage,
};

use super::profile_page::{
    ALPHA, answer, connect_with, fetch_ticket, mine, open, profile, sent, shown,
};
use super::{Harness, ME, user};
use crate::app::command::{Asked, Command, Purpose};
use crate::app::focus::{Form, ProfileEntry};
use crate::app::intent::{Field, Intent, ProfileIntent};
use crate::app::panels::profile::ProfilePart;
use crate::app::view::profile::{MyPartsView, PartView, ReadingView};
use crate::i18n::Lang;
use crate::servers::RequestError;

fn profile_intent(harness: &mut Harness, intent: ProfileIntent) -> Vec<Command> {
    harness.intent(Intent::Profile(intent))
}

/// Types in every field of my profile and tries every save: nothing goes.
fn nothing_is_saved(harness: &mut Harness) {
    harness.intent(Intent::Edit(Field::ProfileNickname, "bob".into()));
    harness.intent(Intent::Edit(Field::ProfileTagline, "Salut".into()));
    harness.intent(Intent::Edit(Field::ProfileLink, "alice".into()));
    let path = std::path::PathBuf::from("/tmp/moi.png");
    for intent in [
        ProfileIntent::SaveNickname,
        ProfileIntent::SaveTagline,
        ProfileIntent::AddLink,
        ProfileIntent::PhotoChosen(path),
        ProfileIntent::SavePhoto,
        ProfileIntent::RemovePhoto,
        ProfileIntent::ConfirmRemovePhoto,
    ] {
        let commands = profile_intent(harness, intent.clone());
        assert!(commands.is_empty(), "{intent:?}: {commands:?}");
    }
    assert_eq!(
        harness.model.keyboard_form(),
        Some(Form::Profile(ProfileEntry::IdentityOnly))
    );
}

/// Four links on the server.
const FOUR: [(LinkSite, &str); 4] = [
    (LinkSite::Github, "a"),
    (LinkSite::Gitlab, "b"),
    (LinkSite::Twitch, "c"),
    (LinkSite::X, "d"),
];

/// My profile being read, then not read, then read on "Retry": until it
/// is, nothing can be changed nor saved; then a link added keeps the four
/// the server holds.
#[test]
fn nothing_is_saved_before_my_profile_is_read() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    let commands = open(&mut harness);
    assert_eq!(shown(&harness).reading, ReadingView::Loading);
    nothing_is_saved(&mut harness);

    let ticket = fetch_ticket(&commands, ALPHA);
    let failed = Err(RequestError::Interrupted);
    let commands =
        harness
            .model
            .reply_arrived(ALPHA, (Asked::MyProfile(ticket), failed), &harness.states);
    assert!(commands.is_empty());
    assert!(matches!(shown(&harness).reading, ReadingView::Failed(_)));
    nothing_is_saved(&mut harness);

    let commands = profile_intent(&mut harness, ProfileIntent::RetryProfile);
    assert_eq!(shown(&harness).reading, ReadingView::Loading);
    answer(
        &mut harness,
        ALPHA,
        &commands,
        profile(Some("Avant"), &FOUR),
    );
    assert_eq!(
        harness.model.keyboard_form(),
        Some(Form::Profile(ProfileEntry::Full))
    );
    let parts = mine(&harness);
    // What was typed before the reading was not kept.
    assert_eq!(parts.nickname.text, "alice");
    assert_eq!(parts.tagline.unwrap().field.text, "Avant");
    assert_eq!(parts.links.unwrap().links.len(), 4);

    profile_intent(&mut harness, ProfileIntent::ChooseSite(LinkSite::Steam));
    harness.intent(Intent::Edit(Field::ProfileLink, "e".into()));
    let commands = profile_intent(&mut harness, ProfileIntent::AddLink);
    let requests = sent(&commands);
    let [(disvoice_protocol::ProfileRequest::SetLinks { links }, _)] = requests.as_slice() else {
        panic!("set_links expected: {commands:?}");
    };
    assert_eq!(links.as_slice().len(), 5);
}

/// `ProfileChanged` of my own: my profile is read again, answered with
/// `read`.
fn read_again(harness: &mut Harness, read: disvoice_protocol::Profile) {
    let changed = ProfileEvent::ProfileChanged { user_id: user(ME) };
    let commands = harness.message(ALPHA, ServerMessage::Profile(changed));
    answer(harness, ALPHA, &commands, read);
}

fn refuse(harness: &mut Harness, part: ProfilePart, error: RequestError) {
    let purpose = Purpose::Profile(part);
    harness
        .model
        .request_answered(ALPHA, purpose, Err(error), &harness.states);
}

/// Site and account name of the links shown.
fn links_of(parts: &MyPartsView) -> Vec<(String, String)> {
    let links = parts.links.as_ref().map(|links| links.links.clone());
    links
        .unwrap_or_default()
        .into_iter()
        .map(|link| (link.site, link.handle))
        .collect()
}

/// F278, F305, F376: a refused nickname, tagline or list of links gives
/// back the value read, with its refusal next to its field; the next
/// reading is followed.
#[test]
fn a_refused_entry_gives_back_the_value_read() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    let commands = open(&mut harness);
    let read = profile(Some("Avant"), &[(LinkSite::Github, "alice")]);
    answer(&mut harness, ALPHA, &commands, read);
    harness.intent(Intent::Edit(Field::ProfileNickname, "bob".into()));
    profile_intent(&mut harness, ProfileIntent::SaveNickname);
    harness.intent(Intent::Edit(Field::ProfileTagline, "Après".into()));
    profile_intent(&mut harness, ProfileIntent::SaveTagline);
    profile_intent(&mut harness, ProfileIntent::ChooseSite(LinkSite::Twitch));
    harness.intent(Intent::Edit(Field::ProfileLink, "alice_live".into()));
    profile_intent(&mut harness, ProfileIntent::AddLink);
    let taken = RequestError::Rejected(ErrorCode::NicknameTaken);
    refuse(&mut harness, ProfilePart::Nickname, taken);
    refuse(
        &mut harness,
        ProfilePart::Tagline,
        RequestError::Interrupted,
    );
    refuse(&mut harness, ProfilePart::Links, RequestError::Interrupted);

    let parts = mine(&harness);
    assert_eq!(parts.nickname.text, "alice");
    assert_eq!(
        parts.nickname_state,
        PartView::Failed("Ce pseudo est déjà pris sur ce serveur.".into())
    );
    let tagline = parts.tagline.clone().unwrap();
    assert_eq!(tagline.field.text, "Avant");
    assert!(matches!(tagline.state, PartView::Failed(_)));
    let expected = vec![("GitHub".to_owned(), "alice".to_owned())];
    assert_eq!(links_of(&parts), expected);
    assert!(matches!(
        parts.links.as_ref().map(|links| &links.state),
        Some(PartView::Failed(_))
    ));

    read_again(
        &mut harness,
        profile(Some("Serveur"), &[(LinkSite::Gitlab, "x")]),
    );
    let parts = mine(&harness);
    assert_eq!(parts.tagline.as_ref().unwrap().field.text, "Serveur");
    let expected = vec![("GitLab".to_owned(), "x".to_owned())];
    assert_eq!(links_of(&parts), expected);
}

/// F293, F294: accepted at its `ack`, an entry follows the next reading.
#[test]
fn an_accepted_entry_follows_the_next_reading() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    let commands = open(&mut harness);
    answer(&mut harness, ALPHA, &commands, profile(None, &[]));
    harness.intent(Intent::Edit(Field::ProfileTagline, "Après".into()));
    profile_intent(&mut harness, ProfileIntent::SaveTagline);
    let purpose = Purpose::Profile(ProfilePart::Tagline);
    harness
        .model
        .request_answered(ALPHA, purpose, Ok(()), &harness.states);
    // An admin changed it since.
    read_again(&mut harness, profile(Some("Modéré"), &[]));
    assert_eq!(mine(&harness).tagline.unwrap().field.text, "Modéré");
}

/// A reading: the untouched field follows it, the one being typed stays.
#[test]
fn an_untouched_field_follows_a_reading_without_overwriting_another() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    let commands = open(&mut harness);
    let read = profile(Some("Avant"), &[(LinkSite::Github, "alice")]);
    answer(&mut harness, ALPHA, &commands, read);
    harness.intent(Intent::Edit(Field::ProfileTagline, "En cours".into()));
    read_again(
        &mut harness,
        profile(Some("Serveur"), &[(LinkSite::Gitlab, "x")]),
    );
    let parts = mine(&harness);
    assert_eq!(parts.tagline.clone().unwrap().field.text, "En cours");
    assert_eq!(links_of(&parts), [("GitLab".to_owned(), "x".to_owned())]);
}

/// F305: a part disabled while its saving was on its way is no longer
/// drawn; its refusal goes to the banner.
#[test]
fn a_refusal_of_a_part_disabled_meanwhile_goes_to_the_banner() {
    use FeatureState::{Disabled, Enabled};
    let all = ProfileFeatures {
        photos: Enabled,
        links: Enabled,
        taglines: Enabled,
    };
    let cases = [
        (
            ProfilePart::Tagline,
            ProfileFeatures {
                taglines: Disabled,
                ..all
            },
        ),
        (
            ProfilePart::Links,
            ProfileFeatures {
                links: Disabled,
                ..all
            },
        ),
        (
            ProfilePart::Photo,
            ProfileFeatures {
                photos: Disabled,
                ..all
            },
        ),
    ];
    for (part, features) in cases {
        let mut harness = Harness::new();
        connect_with(&mut harness, 1, all);
        let commands = open(&mut harness);
        answer(&mut harness, ALPHA, &commands, profile(None, &[]));
        let changed = ProfileEvent::ProfileFeaturesChanged { features };
        harness.message(ALPHA, ServerMessage::Profile(changed));
        let disabled = RequestError::Rejected(ErrorCode::ProfilePartDisabled);
        refuse(&mut harness, part, disabled);
        let banner = harness
            .model
            .notice
            .as_ref()
            .map(|notice| notice.text(Lang::Fr).to_owned());
        assert_eq!(
            banner.as_deref(),
            Some("Non enregistré : Cette partie du profil est désactivée sur ce serveur."),
            "{part:?}"
        );
    }
}
