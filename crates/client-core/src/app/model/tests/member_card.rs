//! Card of a member (F306 to F311): one at a time, near the click, its
//! profile asked at the opening and followed live; a link opens behind
//! its warning; my own card leads to my profile.

use crate::state::Role;
use disvoice_protocol::{
    AvatarId, ClientMessage, LinkHandle, LinkSite, MemberCount, Nickname, Profile, ProfileEvent,
    ProfileLink, ProfileLinks, ProfileRequest, RequestId, ServerMessage, Status, Tagline,
    Timestamp,
};

use super::{BOB, Harness, ME, user};
use crate::app::command::{Asked, Command};
use crate::app::intent::{
    CardAnchor, CardTarget, Intent, MemberCardIntent, ProfileIntent, SettingsTab, Slider,
};
use crate::app::view::ModalView;
use crate::app::{CardEdge, CardStepView, LinkWarningView, MemberCardView};
use crate::servers::{ConnectionStatus, ServerId, StopReason};

pub(super) const SERVER: ServerId = ServerId(1);

/// Click on a member of [`SERVER`], in the middle of a large window
/// (F306).
pub(super) fn open_card(id: u64) -> Intent {
    open_on(SERVER, id)
}

/// Click on a member of `server`, in the middle of a large window (F308).
pub(super) fn open_on(server: ServerId, id: u64) -> Intent {
    let anchor = CardAnchor::new(400, 300, 1440, 900);
    let target = CardTarget::new(server, user(id));
    Intent::MemberCard(MemberCardIntent::Open(target, anchor))
}

/// Link to `handle` on `site`.
pub(super) fn link(site: LinkSite, handle: &str) -> ProfileLink {
    ProfileLink {
        site,
        handle: LinkHandle::new(handle).unwrap(),
    }
}

/// Profile of `id`: a tagline, two links, a picture, 42 messages.
pub(super) fn profile(id: u64, nickname: &str) -> Profile {
    Profile {
        user_id: user(id),
        nickname: Nickname::new(nickname).unwrap(),
        standing: crate::state::role::fixtures::standing(Role::Member),
        status: Some(Status::Online),
        tagline: Some(Tagline::new("Toujours en vocal").unwrap()),
        links: ProfileLinks::new(vec![
            link(LinkSite::Github, "bob.dev"),
            link(LinkSite::Steam, "bobby"),
        ])
        .unwrap(),
        avatar: Some(AvatarId::new("p1").unwrap()),
        member_since: Timestamp(1_700_000_000_000),
        message_count: MemberCount::new(42).unwrap(),
        direct: disvoice_protocol::DirectAvailability::Available,
    }
}

/// Ticket of the `fetch_profile` of `id` among `commands`.
pub(super) fn fetched(commands: &[Command], id: u64) -> Option<u64> {
    commands.iter().find_map(|command| match command {
        Command::Ask {
            server: SERVER,
            message: ClientMessage::Profile(ProfileRequest::FetchProfile { user_id }),
            asked: Asked::Profile(ticket),
        } if *user_id == user(id) => Some(*ticket),
        _ => None,
    })
}

/// Opens the card of `id` and answers it with `answer`.
pub(super) fn open_with(harness: &mut Harness, id: u64, answer: Profile) {
    let commands = harness.intent(open_card(id));
    let ticket = fetched(&commands, id).expect("fetch_profile");
    reply(harness, ticket, answer);
}

pub(super) fn reply(harness: &mut Harness, ticket: u64, profile: Profile) {
    let answer = ServerMessage::Profile(ProfileEvent::Profile {
        request_id: RequestId(1),
        profile,
    });
    harness.model.reply_arrived(
        SERVER,
        (Asked::Profile(ticket), Ok(answer)),
        &harness.states,
    );
}

pub(super) fn card(harness: &Harness) -> MemberCardView {
    match harness.view().modal {
        Some(ModalView::MemberCard(card)) => *card,
        other => panic!("card expected, got {other:?}"),
    }
}

fn member() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness
}

/// F306, F307: the card opens near the click and asks the profile;
/// answered, it shows nickname, status, tagline, links, date, role and
/// number of messages.
#[test]
fn a_card_shows_the_profile_near_the_click() {
    let mut harness = member();
    let anchor = CardAnchor::new(1400, 880, 1440, 900);
    let commands = harness.intent(Intent::MemberCard(MemberCardIntent::Open(
        CardTarget::new(SERVER, user(BOB)),
        anchor,
    )));
    let ticket = fetched(&commands, BOB).expect("fetch_profile");
    let waiting = card(&harness);
    assert_eq!(waiting.loading.as_deref(), Some("Chargement du profil…"));
    assert_eq!(waiting.nickname.text, "bob");
    assert_eq!(
        waiting.placement.left,
        1400 - crate::app::view::member_card::CARD_WIDTH
    );
    assert_eq!(waiting.placement.edge, CardEdge::Bottom(880));
    reply(&mut harness, ticket, profile(BOB, "bob"));
    let shown = card(&harness);
    assert_eq!(shown.loading, None);
    assert_eq!(shown.status, Some(Status::Online));
    assert_eq!(shown.status_label, "En ligne");
    assert_eq!(shown.tagline.as_deref(), Some("Toujours en vocal"));
    let links: Vec<(LinkSite, &str)> = shown
        .links
        .iter()
        .map(|link| (link.site, link.handle.as_str()))
        .collect();
    assert_eq!(
        links,
        [(LinkSite::Github, "bob.dev"), (LinkSite::Steam, "bobby")]
    );
    assert_eq!(shown.links[0].site_name, "GitHub");
    assert_eq!(shown.facts, ["Membre depuis le 14/11/2023", "42 messages"]);
}

/// F306: a second card closes the first; a late answer for the first is
/// ignored.
#[test]
fn a_second_card_replaces_the_first() {
    let mut harness = member();
    let first = fetched(&harness.intent(open_card(BOB)), BOB).expect("first");
    let second = fetched(&harness.intent(open_card(ME)), ME).expect("second");
    assert_ne!(first, second);
    reply(&mut harness, first, profile(BOB, "bob"));
    let shown = card(&harness);
    assert_eq!(
        (shown.user, shown.nickname.text.as_str()),
        (user(ME), "alice")
    );
    assert_eq!(shown.tagline, None);
    assert!(shown.loading.is_some());
}

/// F306: Escape goes back from a step first, then closes; a press outside
/// closes, whatever the step (F587 for the nickname being typed).
#[test]
fn escape_and_a_press_outside_close_the_card() {
    let mut harness = member();
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    harness.intent(card(&harness).links[0].open.clone());
    assert!(card(&harness).step.is_some());
    harness.intent(Intent::Cancel);
    assert_eq!(card(&harness).step, None);
    harness.intent(Intent::Cancel);
    assert!(harness.view().modal.is_none());
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    harness.intent(Intent::DismissOutside);
    assert!(harness.view().modal.is_none());
    // A press outside a step closes the card at once.
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    harness.intent(card(&harness).links[0].open.clone());
    harness.intent(Intent::DismissOutside);
    assert!(harness.view().modal.is_none());
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    harness.intent(card(&harness).close.intent);
    assert!(harness.view().modal.is_none());
}

/// F310: my card offers neither volume nor action, only "Edit my
/// profile", which opens the settings on my profile.
#[test]
fn my_card_leads_to_my_profile() {
    let mut harness = member();
    open_with(&mut harness, ME, profile(ME, "alice"));
    let mine = card(&harness);
    assert_eq!(mine.volume, None);
    assert_eq!((mine.voice.is_none(), mine.admin.is_none()), (true, true));
    let edit = mine.edit_mine.expect("Edit my profile");
    assert_eq!(edit.label, "Modifier mon profil");
    harness.intent(edit.intent);
    match harness.view().modal {
        Some(ModalView::Settings(_)) => {}
        other => panic!("settings expected, got {other:?}"),
    }
    let tab = harness.model.panel.as_ref().and_then(|panel| match panel {
        crate::app::panels::Panel::Settings(settings) => Some(settings.tab()),
        _ => None,
    });
    assert_eq!(tab, Some(SettingsTab::Profile));
}

/// F285, F309: on my card my "Invisible" shows; another member's card
/// has their volume and no "Edit my profile".
#[test]
fn my_invisible_status_shows_on_my_card() {
    let mut harness = member();
    harness.intent(Intent::Profile(ProfileIntent::ChooseStatus(
        Status::Invisible,
    )));
    open_with(&mut harness, ME, profile(ME, "alice"));
    let mine = card(&harness);
    assert_eq!(mine.status, Some(Status::Invisible));
    assert_eq!(mine.status_label, "Invisible");
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    let other = card(&harness);
    assert_eq!(other.edit_mine, None);
    let volume = other.volume.expect("volume");
    assert_eq!(volume.slider, Slider::UserVolume(user(BOB)));
}

/// F295: a link opens only behind its warning, which shows the address
/// rebuilt from the site and the handle; "Cancel" goes back.
#[test]
fn a_link_asks_before_opening() {
    let mut harness = member();
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    let steam = card(&harness).links[1].open.clone();
    assert!(harness.intent(steam).is_empty());
    let Some(CardStepView::Link(LinkWarningView {
        question,
        address,
        open,
        cancel,
    })) = card(&harness).step
    else {
        panic!("warning expected");
    };
    assert_eq!(question, "Ouvrir ce lien dans votre navigateur ?");
    assert_eq!(address, "https://steamcommunity.com/id/bobby");
    assert_eq!(open.label, "Ouvrir");
    harness.intent(cancel.intent);
    assert_eq!(card(&harness).step, None);
    harness.intent(card(&harness).links[0].open.clone());
    let Some(CardStepView::Link(LinkWarningView { open, address, .. })) = card(&harness).step
    else {
        panic!("warning expected");
    };
    assert_eq!(address, "https://github.com/bob.dev");
    // The interface hands the address to the browser, then says so.
    assert!(harness.intent(open.intent).is_empty());
    assert_eq!(card(&harness).step, None);
    // A link out of the profile asks nothing; the case of the handle
    // does not matter.
    let absent = link(LinkSite::Reddit, "bob");
    harness.intent(Intent::MemberCard(MemberCardIntent::AskLink(absent)));
    assert_eq!(card(&harness).step, None);
    let upper = link(LinkSite::Steam, "BOBBY");
    harness.intent(Intent::MemberCard(MemberCardIntent::AskLink(upper)));
    let Some(CardStepView::Link(LinkWarningView { address, .. })) = card(&harness).step else {
        panic!("warning expected");
    };
    assert_eq!(address, "https://steamcommunity.com/id/bobby");
}

/// F311: with the card open, a nickname, a picture, a role, a status and
/// a changed profile follow; the latter is asked again, as after a
/// synchronization.
#[test]
fn an_open_card_follows_its_member() {
    let mut harness = member();
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    harness.message(
        SERVER,
        ServerMessage::Profile(ProfileEvent::NicknameChanged {
            user_id: user(BOB),
            nickname: Nickname::new("Bobby").unwrap(),
        }),
    );
    assert_eq!(card(&harness).nickname.text, "Bobby");
    let picture = |harness: &Harness| {
        harness
            .model
            .card()
            .and_then(|card| card.profile.profile())
            .and_then(|profile| profile.avatar.clone())
    };
    let p2 = AvatarId::new("p2").unwrap();
    harness.message(
        SERVER,
        ServerMessage::Profile(ProfileEvent::AvatarChanged {
            user_id: user(BOB),
            avatar: Some(p2.clone()),
        }),
    );
    assert_eq!(picture(&harness), Some(p2));
    harness.message(
        SERVER,
        crate::state::role::fixtures::role_of(user(BOB), Role::Admin),
    );
    let roles = card(&harness).roles;
    assert!(roles.iter().all(|role| role.remove.is_none()), "only read");
    let roles: Vec<_> = roles.iter().map(|role| role.label.as_str()).collect();
    assert_eq!(roles, ["Admin"]);
    harness.message(
        SERVER,
        ServerMessage::Profile(ProfileEvent::StatusChanged {
            user_id: user(BOB),
            status: Status::DoNotDisturb,
        }),
    );
    assert_eq!(card(&harness).status_label, "Ne pas déranger");
    let commands = harness.message(
        SERVER,
        ServerMessage::Profile(ProfileEvent::ProfileChanged { user_id: user(BOB) }),
    );
    let ticket = fetched(&commands, BOB).expect("asked again");
    let mut changed = profile(BOB, "Bobby");
    changed.tagline = None;
    reply(&mut harness, ticket, changed);
    assert_eq!(card(&harness).tagline, None);
    // Another member's change asks nothing.
    let other = harness.message(
        SERVER,
        ServerMessage::Profile(ProfileEvent::ProfileChanged { user_id: user(ME) }),
    );
    assert_eq!(fetched(&other, BOB), None);
    let synchronized = harness.event(SERVER, crate::servers::ServerEventKind::Synchronized);
    assert!(fetched(&synchronized, BOB).is_some(), "read again");
}

/// F309: the member disconnects with the card open: it stays, "Offline",
/// with the volume; a member never seen connected opens "Offline" too.
#[test]
fn a_member_who_leaves_stays_on_the_card_offline() {
    let mut harness = member();
    open_with(&mut harness, BOB, profile(BOB, "bob"));
    harness.message(
        SERVER,
        ServerMessage::UserDisconnected { user_id: user(BOB) },
    );
    let left = card(&harness);
    assert_eq!(
        (left.status, left.status_label.as_str()),
        (None, "Hors ligne")
    );
    assert!(left.volume.is_some());
    let mut absent = profile(7, "carl");
    absent.status = None;
    open_with(&mut harness, 7, absent);
    let offline = card(&harness);
    assert_eq!(
        (offline.nickname.text.as_str(), offline.status),
        ("carl", None)
    );
    assert_eq!(offline.status_label, "Hors ligne");
}

/// The card closes with its server, and a refused profile says so.
#[test]
fn a_card_closes_with_its_server_and_says_a_refusal() {
    let mut harness = member();
    let ticket = fetched(&harness.intent(open_card(BOB)), BOB).expect("asked");
    let refused = Err(crate::servers::RequestError::Interrupted);
    harness
        .model
        .reply_arrived(SERVER, (Asked::Profile(ticket), refused), &harness.states);
    let loading = card(&harness).loading.expect("reason");
    assert!(loading.starts_with("Profil indisponible : "), "{loading}");
    harness.event(
        SERVER,
        crate::servers::ServerEventKind::Status(ConnectionStatus::Stopped(StopReason::Kicked)),
    );
    assert!(harness.model.card().is_none());
}
