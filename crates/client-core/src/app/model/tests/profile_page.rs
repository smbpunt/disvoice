//! "Profile" tab (F288, F292 to F305): the server shown, the parts the
//! server disables, what is sent and the refusals said.

use crate::state::Role;
use disvoice_protocol::{
    ClientMessage, ErrorCode, FeatureState, LinkHandle, LinkSite, MemberCount, Nickname, Profile,
    ProfileEvent, ProfileFeatures, ProfileLink, ProfileLinks, ProfileRequest, QuotaScope,
    RequestId, ServerMessage, Tagline, Timestamp,
};

use super::{Harness, ME, user, welcome};
use crate::app::command::{Asked, Command, Purpose};
use crate::app::intent::{Field, Intent, ProfileIntent, SettingsTab};
use crate::app::panels::profile::ProfilePart;
use crate::app::view::profile::{MyPartsView, MyProfileView, PartView, ProfileView};
use crate::app::view::{ModalView, SettingsView};
use crate::servers::{ConnectionStatus, RequestError, RetryCause, ServerEventKind, ServerId};
use crate::state::ServerState;

pub(super) const ALPHA: ServerId = ServerId(1);
pub(super) const BETA: ServerId = ServerId(2);

/// The "Profile" tab as shown.
pub(super) fn page(harness: &Harness) -> ProfileView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Profile(profile) => *profile,
            other => panic!("profile tab expected, got {other:?}"),
        },
        other => panic!("settings page expected, got {other:?}"),
    }
}

/// My profile on the shown server, read or not.
pub(super) fn shown(harness: &Harness) -> MyProfileView {
    page(harness).mine.expect("a server shown")
}

/// The parts of my profile on the shown server, once read.
pub(super) fn mine(harness: &Harness) -> MyPartsView {
    shown(harness).parts().cloned().expect("my profile read")
}

/// Opens the tab; its `fetch_profile`, if any.
pub(super) fn open(harness: &mut Harness) -> Vec<Command> {
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Profile))
}

/// A link to this GitHub account.
pub(super) fn github(handle: &str) -> ProfileLink {
    ProfileLink {
        site: LinkSite::Github,
        handle: LinkHandle::new(handle).unwrap(),
    }
}

/// My profile as the server gives it.
pub(super) fn profile(tagline: Option<&str>, links: &[(LinkSite, &str)]) -> Profile {
    let links = links
        .iter()
        .map(|(site, handle)| ProfileLink {
            site: *site,
            handle: LinkHandle::new(*handle).unwrap(),
        })
        .collect();
    Profile {
        user_id: user(ME),
        nickname: Nickname::new("alice").unwrap(),
        standing: crate::state::role::fixtures::standing(Role::Member),
        status: None,
        tagline: tagline.map(|text| Tagline::new(text).unwrap()),
        links: ProfileLinks::new(links).unwrap(),
        avatar: None,
        member_since: Timestamp(0),
        message_count: MemberCount::new(0).unwrap(),
        direct: disvoice_protocol::DirectAvailability::Available,
    }
}

/// The ticket of the `fetch_profile` of my profile among `commands`.
pub(super) fn fetch_ticket(commands: &[Command], server: ServerId) -> u64 {
    commands
        .iter()
        .find_map(|command| {
            let Command::Ask {
                server: at,
                message: ClientMessage::Profile(ProfileRequest::FetchProfile { user_id }),
                asked: Asked::MyProfile(ticket),
            } = command
            else {
                return None;
            };
            (*at == server && *user_id == user(ME)).then_some(*ticket)
        })
        .expect("fetch_profile of my profile")
}

/// The server answers the `fetch_profile` of `commands`.
pub(super) fn answer(harness: &mut Harness, server: ServerId, commands: &[Command], read: Profile) {
    let ticket = fetch_ticket(commands, server);
    let reply = ServerMessage::Profile(ProfileEvent::Profile {
        request_id: RequestId(1),
        profile: read,
    });
    harness.model.reply_arrived(
        server,
        (Asked::MyProfile(ticket), Ok(reply)),
        &harness.states,
    );
}

/// The profile requests sent, with their purpose.
pub(super) fn sent(commands: &[Command]) -> Vec<(ProfileRequest, ProfilePart)> {
    commands
        .iter()
        .filter_map(|command| {
            let Command::Request {
                message: ClientMessage::Profile(request),
                purpose: Purpose::Profile(part),
                ..
            } = command
            else {
                return None;
            };
            Some((request.clone(), *part))
        })
        .collect()
}

/// Server connected with these parts enabled, displayed if it is the
/// first.
pub(super) fn connect_with(harness: &mut Harness, id: u32, features: ProfileFeatures) {
    harness.connect(id, &format!("Serveur {id}"), Role::Member);
    let mut welcome = welcome(&format!("Serveur {id}"), Role::Member);
    welcome.server.profile_features = features;
    harness
        .states
        .servers
        .insert(ServerId(id), ServerState::from_welcome(&welcome));
}

fn features(photos: FeatureState, links: FeatureState, taglines: FeatureState) -> ProfileFeatures {
    ProfileFeatures {
        photos,
        links,
        taglines,
    }
}

/// F304: without a connected server, only the status, the automatic
/// absence and the identity are set; nothing is asked.
#[test]
fn without_a_connected_server_only_the_local_settings_are_shown() {
    let mut harness = Harness::new();
    let commands = open(&mut harness);
    assert!(commands.is_empty(), "{commands:?}");
    let view = page(&harness);
    assert!(view.servers.is_empty());
    assert!(view.mine.is_none());
    assert_eq!(view.statuses.len(), 4);
    assert!(
        harness
            .intent(Intent::Profile(ProfileIntent::SaveNickname))
            .is_empty()
    );
    assert_eq!(harness.view().focus, None);
    // A server connecting while the tab is open is shown and read.
    let commands = harness.connect(1, "Alpha", Role::Member);
    fetch_ticket(&commands, ALPHA);
    assert_eq!(shown(&harness).server, ALPHA);
}

/// C1, F304: the displayed server is shown by default, another connected
/// one can be chosen; when the shown one disconnects, another connected
/// one is shown, then none.
#[test]
fn the_shown_server_follows_the_connections() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness.connect_in_background(2, "Beta", Role::Member);
    let commands = open(&mut harness);
    fetch_ticket(&commands, ALPHA);
    let view = page(&harness);
    let names: Vec<_> = view
        .servers
        .iter()
        .map(|choice| (choice.name.as_str(), choice.chosen))
        .collect();
    assert_eq!(names, [("Alpha", true), ("Beta", false)]);
    let commands = harness.intent(Intent::Profile(ProfileIntent::ChooseServer(BETA)));
    fetch_ticket(&commands, BETA);
    assert_eq!(shown(&harness).server, BETA);
    let lost = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    let commands = harness.event(BETA, ServerEventKind::Status(lost.clone()));
    fetch_ticket(&commands, ALPHA);
    let view = page(&harness);
    assert_eq!(view.servers.len(), 1);
    assert_eq!(view.mine.map(|mine| mine.server), Some(ALPHA));
    harness.event(ALPHA, ServerEventKind::Status(lost));
    assert!(page(&harness).mine.is_none());
    assert!(page(&harness).servers.is_empty());
}

/// F305, F312: a part disabled at `welcome` is absent, its request never
/// sent; disabled then enabled again while the tab is open, it goes then
/// comes back.
#[test]
fn disabled_parts_are_absent_and_follow_the_server() {
    use FeatureState::{Disabled, Enabled};
    let mut harness = Harness::new();
    connect_with(&mut harness, 1, features(Enabled, Enabled, Disabled));
    let commands = open(&mut harness);
    answer(&mut harness, ALPHA, &commands, profile(None, &[]));
    let shown = mine(&harness);
    assert!(shown.tagline.is_none());
    assert!(shown.links.is_some() && shown.photo.is_some());
    harness.intent(Intent::Edit(Field::ProfileTagline, "Salut".into()));
    assert!(sent(&harness.intent(Intent::Profile(ProfileIntent::SaveTagline))).is_empty());

    let changed =
        |features| ServerMessage::Profile(ProfileEvent::ProfileFeaturesChanged { features });
    harness.message(ALPHA, changed(features(Disabled, Disabled, Disabled)));
    let shown = mine(&harness);
    assert!(shown.tagline.is_none() && shown.links.is_none() && shown.photo.is_none());
    harness.intent(Intent::Edit(Field::ProfileLink, "alice".into()));
    assert!(sent(&harness.intent(Intent::Profile(ProfileIntent::AddLink))).is_empty());
    assert!(sent(&harness.intent(Intent::Profile(ProfileIntent::RemovePhoto))).is_empty());
    // Only the nickname and the identity remain for the keyboard.
    harness.intent(Intent::FocusNext(Field::ProfileNickname));
    assert_eq!(harness.view().focus, Some(Field::IdentityPath));

    harness.message(ALPHA, changed(features(Enabled, Enabled, Enabled)));
    let shown = mine(&harness);
    assert!(shown.tagline.is_some() && shown.links.is_some() && shown.photo.is_some());
    harness.intent(Intent::Edit(Field::ProfileLink, "alice".into()));
    let requests = sent(&harness.intent(Intent::Profile(ProfileIntent::AddLink)));
    assert_eq!(requests.len(), 1);
}

/// F293: the tagline is trimmed before leaving; one of only spaces
/// removes it.
#[test]
fn the_tagline_is_trimmed_and_spaces_remove_it() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    let commands = open(&mut harness);
    answer(&mut harness, ALPHA, &commands, profile(Some("Avant"), &[]));
    assert_eq!(mine(&harness).tagline.unwrap().field.text, "Avant");

    harness.intent(Intent::Edit(
        Field::ProfileTagline,
        "  Toujours en vocal  ".into(),
    ));
    let commands = harness.intent(Intent::Submit(Field::ProfileTagline));
    let expected = ProfileRequest::SetTagline {
        tagline: Some(Tagline::new("Toujours en vocal").unwrap()),
    };
    assert_eq!(sent(&commands), [(expected, ProfilePart::Tagline)]);
    let tagline = mine(&harness).tagline.unwrap();
    assert_eq!(tagline.field.text, "Toujours en vocal");
    assert_eq!(tagline.state, PartView::Saving);
    harness.model.request_answered(
        ALPHA,
        Purpose::Profile(ProfilePart::Tagline),
        Ok(()),
        &harness.states,
    );
    assert_eq!(mine(&harness).tagline.unwrap().state, PartView::Saved);
    harness.intent(Intent::Edit(
        Field::ProfileTagline,
        "Toujours en vocal ".into(),
    ));
    assert!(
        sent(&harness.intent(Intent::Profile(ProfileIntent::SaveTagline))).is_empty(),
        "unchanged once trimmed"
    );

    harness.intent(Intent::Edit(Field::ProfileTagline, "    ".into()));
    let commands = harness.intent(Intent::Profile(ProfileIntent::SaveTagline));
    let removed = ProfileRequest::SetTagline { tagline: None };
    assert_eq!(sent(&commands), [(removed, ProfilePart::Tagline)]);
}

/// F278, F259: `nickname_taken` and `storage_quota_reached` are said in
/// the tab in the words of the specification; once the tab is closed, in
/// the banner.
#[test]
fn refusals_are_said_in_the_tab() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    let commands = open(&mut harness);
    answer(&mut harness, ALPHA, &commands, profile(None, &[]));
    harness.intent(Intent::Edit(Field::ProfileNickname, " bob ".into()));
    let commands = harness.intent(Intent::Profile(ProfileIntent::SaveNickname));
    let expected = ProfileRequest::SetNickname {
        user_id: user(ME),
        nickname: Nickname::new("bob").unwrap(),
    };
    assert_eq!(sent(&commands), [(expected, ProfilePart::Nickname)]);
    let taken = RequestError::Rejected(ErrorCode::NicknameTaken);
    let purpose = Purpose::Profile(ProfilePart::Nickname);
    harness
        .model
        .request_answered(ALPHA, purpose, Err(taken), &harness.states);
    assert_eq!(
        mine(&harness).nickname_state,
        PartView::Failed("Ce pseudo est déjà pris sur ce serveur.".into())
    );

    let quota = RequestError::Rejected(ErrorCode::StorageQuotaReached {
        scope: QuotaScope::Member,
    });
    let purpose = Purpose::Profile(ProfilePart::Photo);
    harness
        .model
        .request_answered(ALPHA, purpose.clone(), Err(quota.clone()), &harness.states);
    let photo = mine(&harness).photo.unwrap();
    assert_eq!(
        photo.state,
        PartView::Failed("Vous avez atteint votre quota de fichiers sur ce serveur.".into())
    );
    // Tab closed: the banner says it.
    harness.intent(Intent::Cancel);
    assert!(harness.view().modal.is_none());
    harness
        .model
        .request_answered(ALPHA, purpose, Err(quota), &harness.states);
    assert_eq!(
        harness.view().said(),
        Some("Non enregistré : Vous avez atteint votre quota de fichiers sur ce serveur.")
    );
}
