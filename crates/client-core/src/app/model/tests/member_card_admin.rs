//! Admin actions of a member's card (F283, F296, F302, F310): offered by
//! the model with the server's rules, sent as requests; the target hears
//! and reads each removal (F134, F135).

use disvoice_protocol::{
    ClientMessage, FeatureState, LinkHandle, LinkSite, Nickname, ProfileEvent, ProfileFeatures,
    ProfileLink, ProfileModeration, ProfileRequest, Role, ServerMessage,
};

use super::alerts::{cues, notice};
use super::member_card::{SERVER, card, fetched, link, open_with, profile};
use super::{BOB, Harness, ME, SALON, channel, open_card, user};
use crate::app::CardStepView;
use crate::app::command::{Command, Purpose};
use crate::app::intent::{BanChoice, Field, Intent, MemberCardIntent};
use crate::app::model::member_card::CardPurpose;
use crate::audio::CueKind;
use crate::i18n::{AdminAction, CardRemoval};
use crate::servers::RequestError;

/// Harness connected as an admin.
pub(super) fn admin() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    harness
}

pub(super) fn act(action: MemberCardIntent) -> Intent {
    Intent::MemberCard(action)
}

/// The request among `commands`.
pub(super) fn request(commands: &[Command]) -> Option<(ClientMessage, Purpose)> {
    commands.iter().find_map(|command| match command {
        Command::Request {
            message, purpose, ..
        } => Some((message.clone(), purpose.clone())),
        _ => None,
    })
}

/// Labels of the admin actions of the open card.
pub(super) fn admin_labels(harness: &Harness) -> Vec<String> {
    card(harness)
        .admin
        .map(|admin| {
            admin
                .buttons
                .into_iter()
                .map(|button| button.label)
                .collect()
        })
        .unwrap_or_default()
}

/// F310: a member sees no admin action, and sending one does nothing.
#[test]
fn a_member_sees_no_admin_action() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    let shown = card(&harness);
    assert_eq!((shown.voice, shown.admin), (None, None));
    assert!(shown.links.iter().all(|link| link.remove.is_none()));
    for action in [
        MemberCardIntent::Kick,
        MemberCardIntent::ConfirmKick,
        MemberCardIntent::Ban(BanChoice::Hour),
        MemberCardIntent::ConfirmBan,
        MemberCardIntent::SetRole(Role::Admin),
        MemberCardIntent::StartRename,
        MemberCardIntent::ClearTagline,
        MemberCardIntent::RemoveLink(link(LinkSite::Github, "bob.dev")),
        MemberCardIntent::RemoveAvatar,
        MemberCardIntent::ConfirmRemoveAvatar,
    ] {
        assert_eq!(
            request(&harness.intent(act(action.clone()))),
            None,
            "{action:?}"
        );
    }
    assert_eq!(card(&harness).step, None);
}

/// F310: an admin, on a member in voice: the voice actions, then kick,
/// ban, role, nickname, tagline and picture; each link can be removed.
#[test]
fn an_admin_sees_every_action_on_a_member_in_voice() {
    let mut harness = admin();
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    let shown = card(&harness);
    assert!(shown.voice.is_some());
    assert_eq!(
        admin_labels(&harness),
        [
            "Expulser",
            "Bannir…",
            "Promouvoir",
            "Changer le pseudo",
            "Supprimer l'accroche",
            "Retirer la photo"
        ]
    );
    assert_eq!(shown.admin.expect("admin").title, "ADMINISTRATION");
    assert!(shown.links.iter().all(|link| link.remove.is_some()));
    // Nothing to remove, nothing offered; an admin is demoted.
    let mut bare = profile(BOB, "bob");
    (bare.tagline, bare.avatar, bare.role) = (None, None, Role::Admin);
    bare.links = disvoice_protocol::ProfileLinks::new(Vec::new()).unwrap();
    open_with(&mut harness, BOB, bare);
    assert_eq!(
        admin_labels(&harness),
        ["Expulser", "Bannir…", "Rétrograder", "Changer le pseudo"]
    );
}

/// F310, F286: moving and removing only in voice, the microphone and
/// "Kick" for a member seen connected, never for an Invisible one out of
/// voice.
#[test]
fn kick_and_voice_follow_what_is_seen() {
    let mut harness = admin();
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    harness.message(
        SERVER,
        ServerMessage::VoiceLeft {
            user_id: user(BOB),
            channel_id: channel(SALON),
            reason: disvoice_protocol::VoiceLeaveReason::Left,
        },
    );
    let voice = card(&harness).voice.expect("microphone");
    assert_eq!((voice.moves.len(), voice.remove), (0, None));
    assert!(admin_labels(&harness).contains(&"Expulser".to_owned()));
    // Invisible out of voice: absent from the list, as if offline.
    harness.message(
        SERVER,
        ServerMessage::UserDisconnected { user_id: user(BOB) },
    );
    assert!(!admin_labels(&harness).contains(&"Expulser".to_owned()));
    assert_eq!(card(&harness).voice, None);
    let kick = harness.intent(act(MemberCardIntent::Kick));
    assert_eq!(request(&kick), None);
    assert_eq!(card(&harness).step, None);
    let mut hidden = profile(7, "carl");
    hidden.status = None;
    open_with(&mut harness, 7, hidden);
    let labels = admin_labels(&harness);
    assert!(!labels.contains(&"Expulser".to_owned()), "{labels:?}");
    assert!(labels.contains(&"Bannir…".to_owned()));
    assert_eq!(card(&harness).voice, None);
}

/// F310: kick after its confirmation, ban for a chosen duration after its
/// confirmation, role.
#[test]
fn an_admin_kicks_bans_and_promotes_from_the_card() {
    let mut harness = admin();
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    assert_eq!(
        request(&harness.intent(act(MemberCardIntent::ConfirmKick))),
        None
    );
    harness.intent(act(MemberCardIntent::Kick));
    let Some(CardStepView::Confirm {
        question, confirm, ..
    }) = card(&harness).step
    else {
        panic!("confirmation expected");
    };
    assert_eq!(question, "Expulser bob ? Il pourra revenir.");
    let kick = ClientMessage::Kick { user_id: user(BOB) };
    let purpose = Purpose::Admin(AdminAction::Kick);
    assert_eq!(
        request(&harness.intent(confirm.intent)),
        Some((kick, purpose))
    );
    harness.intent(act(MemberCardIntent::StartBan));
    let Some(CardStepView::Ban { choices, .. }) = card(&harness).step else {
        panic!("durations expected");
    };
    assert_eq!(
        choices.len(),
        BanChoice::ALL.len() - 1,
        "no custom duration"
    );
    assert_eq!(request(&harness.intent(choices[1].intent.clone())), None);
    let Some(CardStepView::Confirm {
        question, confirm, ..
    }) = card(&harness).step
    else {
        panic!("confirmation expected");
    };
    assert_eq!(question, "Bannir bob ? Durée : 1 jour.");
    assert_eq!(confirm.label, "Bannir");
    let ban = request(&harness.intent(confirm.intent));
    let Some((ClientMessage::Ban { user_id, duration }, purpose)) = ban else {
        panic!("ban expected, got {ban:?}");
    };
    assert_eq!(
        (user_id, duration, purpose),
        (
            user(BOB),
            disvoice_protocol::BanDuration::Temporary {
                seconds: disvoice_protocol::BanSeconds::new(86_400).unwrap()
            },
            Purpose::Admin(AdminAction::Ban)
        )
    );
    assert_eq!(card(&harness).step, None);
    // Without its step, a ban confirmation sends nothing.
    let unasked = harness.intent(act(MemberCardIntent::ConfirmBan));
    assert_eq!(request(&unasked), None);
    let promote = request(&harness.intent(act(MemberCardIntent::SetRole(Role::Admin))));
    let role = ClientMessage::SetRole {
        user_id: user(BOB),
        role: Role::Admin,
    };
    assert_eq!(promote, Some((role, Purpose::Card(CardPurpose::Role))));
    // The role already held is not offered.
    let same = harness.intent(act(MemberCardIntent::SetRole(Role::Member)));
    assert_eq!(request(&same), None);
}

/// F283: the nickname input starts from the current nickname; a press
/// outside keeps a typed nickname; Enter sends `set_nickname`, and the
/// input closes on its `ack`; an impossible nickname says so and sends
/// nothing.
#[test]
fn an_admin_renames_from_the_card() {
    let mut harness = admin();
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    harness.intent(act(MemberCardIntent::StartRename));
    let field = harness
        .view()
        .field(Field::MemberNickname)
        .cloned()
        .expect("input");
    assert_eq!(field.text, "bob");
    harness.intent(Intent::Edit(Field::MemberNickname, "   ".to_owned()));
    harness.intent(Intent::DismissOutside);
    assert!(harness.model.card().is_some(), "typed nickname kept");
    assert_eq!(
        request(&harness.intent(Intent::Submit(Field::MemberNickname))),
        None
    );
    assert!(notice(&harness).is_some());
    harness.intent(Intent::Edit(Field::MemberNickname, "Robert".to_owned()));
    let sent = request(&harness.intent(Intent::Submit(Field::MemberNickname)));
    let rename = ClientMessage::Profile(ProfileRequest::SetNickname {
        user_id: user(BOB),
        nickname: Nickname::new("Robert").unwrap(),
    });
    let purpose = Purpose::Card(CardPurpose::Rename);
    assert_eq!(sent, Some((rename, purpose.clone())));
    assert!(card(&harness).step.is_some(), "kept until the ack");
    let commands = harness
        .model
        .request_answered(SERVER, purpose, Ok(()), &harness.states);
    assert!(fetched(&commands, BOB).is_some(), "read again");
    assert_eq!(card(&harness).step, None);
}

/// F296, F302: tagline, a link and the picture removed by an admin; a
/// refusal is said in the banner.
#[test]
fn an_admin_removes_tagline_link_and_picture() {
    let mut harness = admin();
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    let bob = user(BOB);
    let removed = |request: ProfileRequest, removal| {
        let purpose = Purpose::Card(CardPurpose::Removal(removal));
        Some((ClientMessage::Profile(request), purpose))
    };
    let tagline = request(&harness.intent(act(MemberCardIntent::ClearTagline)));
    let cleared = ProfileRequest::ClearTagline { user_id: bob };
    assert_eq!(tagline, removed(cleared, CardRemoval::Tagline));
    let unlink = card(&harness).links[1].remove.clone().expect("remove");
    let steam = ProfileLink {
        site: LinkSite::Steam,
        handle: LinkHandle::new("bobby").unwrap(),
    };
    let link = ProfileRequest::RemoveLink {
        user_id: bob,
        link: steam,
    };
    assert_eq!(
        request(&harness.intent(unlink.intent)),
        removed(link, CardRemoval::Link)
    );
    assert_eq!(
        request(&harness.intent(act(MemberCardIntent::RemoveAvatar))),
        None,
        "« Retirer la photo ? » first (F377)"
    );
    let picture = request(&harness.intent(act(MemberCardIntent::ConfirmRemoveAvatar)));
    let avatar = ProfileRequest::RemoveAvatar { user_id: bob };
    assert_eq!(picture, removed(avatar, CardRemoval::Avatar));
    harness.model.request_failed(
        SERVER,
        Purpose::Card(CardPurpose::Removal(CardRemoval::Tagline)),
        &RequestError::Interrupted,
    );
    let banner = notice(&harness).expect("banner");
    assert!(banner.starts_with("Accroche non supprimée : "), "{banner}");
}

/// F312, F296: a part switched off: the card is asked again; a member
/// then sees no tagline nor link, an admin still sees them, with their
/// removal.
#[test]
fn a_part_switched_off_reads_again() {
    let mut member = Harness::new();
    member.connect(1, "Un", Role::Member);
    open_with(&mut member, BOB, profile(BOB, "bob"));
    let off = ProfileFeatures {
        links: FeatureState::Disabled,
        taglines: FeatureState::Disabled,
        ..ProfileFeatures::default()
    };
    let changed = ServerMessage::Profile(ProfileEvent::ProfileFeaturesChanged { features: off });
    let ticket = fetched(&member.message(SERVER, changed.clone()), BOB).expect("asked again");
    let mut filtered = profile(BOB, "bob");
    filtered.tagline = None;
    filtered.links = disvoice_protocol::ProfileLinks::new(Vec::new()).unwrap();
    super::member_card::reply(&mut member, ticket, filtered);
    let shown = card(&member);
    assert_eq!((shown.tagline, shown.links.len()), (None, 0));

    let mut harness = admin();
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    let ticket = fetched(&harness.message(SERVER, changed), BOB).expect("asked again");
    super::member_card::reply(&mut harness, ticket, profile(BOB, "bob"));
    let shown = card(&harness);
    assert!(shown.tagline.is_some());
    assert!(shown.links.iter().all(|link| link.remove.is_some()));
    assert!(admin_labels(&harness).contains(&"Supprimer l'accroche".to_owned()));
}

/// F134, F135, F296, F302: each removal by an admin shows its banner and
/// plays "Profile changed by an admin"; someone else's card opens no
/// banner.
#[test]
fn each_removal_is_shown_and_heard_by_its_target() {
    let cases = [
        (
            ProfileModeration::TaglineCleared,
            "Un admin a supprimé votre accroche.",
        ),
        (
            ProfileModeration::LinkRemoved,
            "Un admin a retiré un lien de votre profil.",
        ),
        (
            ProfileModeration::AvatarRemoved,
            "Un admin a retiré votre photo de profil.",
        ),
    ];
    for (action, banner) in cases {
        let mut harness = Harness::new();
        harness.connect(1, "Un", Role::Member);
        let moderated = ServerMessage::Profile(ProfileEvent::ProfileModerated { action });
        let commands = harness.message(SERVER, moderated);
        assert_eq!(cues(&commands), [CueKind::ProfileModerated], "{action:?}");
        assert_eq!(notice(&harness).as_deref(), Some(banner));
    }
    // Opening a card plays nothing.
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    assert!(cues(&harness.intent(open_card(ME))).is_empty());
}
