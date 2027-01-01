//! Calm home and greeting (F167, F171): calm threshold, live
//! rooms, pills of the other servers, greeting nickname and last
//! visit.

use crate::state::Role;
use disvoice_protocol::{Nickname, ServerMessage, Timestamp, VoiceState};

use super::home::{home, set_unread, unread};
use super::{BOB, DISCUSSION, Harness, SALON, channel, user, welcome};
use crate::app::command::Command;
use crate::app::intent::Intent;
use crate::app::view::{CalmHomeView, HomePage};
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind, ServerId};
use crate::state::ServerState;

/// Tuesday 1 December 2026, 21:40 UTC.
const TUESDAY: i64 = 1_796_161_200_000;
const DAY: i64 = 24 * 3_600_000;

fn calm(harness: &Harness) -> CalmHomeView {
    match home(harness).page {
        HomePage::Calm(calm) => calm,
        HomePage::Busy(busy) => panic!("calm home expected, got {busy:?}"),
    }
}

fn is_calm(harness: &Harness) -> bool {
    matches!(home(harness).page, HomePage::Calm(_))
}

/// F171: 10 unreads across all servers, calm; 11, not; a
/// personal mention or `@all`, not.
#[test]
fn calm_until_ten_unread_without_mention() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    harness.intent(Intent::OpenHome);
    set_unread(&mut harness, 1, "Un", vec![unread(DISCUSSION, 6, 0, 0)]);
    set_unread(&mut harness, 2, "Deux", vec![unread(DISCUSSION, 4, 0, 0)]);
    assert!(is_calm(&harness));
    assert_eq!(
        calm(&harness).reading,
        "10 messages non lus, aucune mention."
    );
    set_unread(&mut harness, 2, "Deux", vec![unread(DISCUSSION, 5, 0, 0)]);
    assert!(!is_calm(&harness));
    set_unread(&mut harness, 2, "Deux", vec![unread(DISCUSSION, 1, 1, 0)]);
    assert!(!is_calm(&harness));
    set_unread(&mut harness, 2, "Deux", vec![unread(DISCUSSION, 1, 0, 1)]);
    assert!(!is_calm(&harness));
    set_unread(&mut harness, 2, "Deux", Vec::new());
    set_unread(&mut harness, 1, "Un", vec![unread(DISCUSSION, 1, 0, 0)]);
    assert_eq!(calm(&harness).reading, "1 message non lu, aucune mention.");
    set_unread(&mut harness, 1, "Un", Vec::new());
    assert_eq!(calm(&harness).reading, "Tout est lu.");
}

/// F171: the unreads of an unreachable server do not count.
#[test]
fn an_unreachable_server_does_not_break_the_calm() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    set_unread(&mut harness, 2, "Deux", vec![unread(DISCUSSION, 40, 3, 0)]);
    harness.intent(Intent::OpenHome);
    assert!(!is_calm(&harness));
    harness.event(
        ServerId(2),
        ServerEventKind::Status(ConnectionStatus::Reconnecting {
            attempt: 1,
            retry_in: std::time::Duration::from_secs(1),
            cause: RetryCause::ServerFull,
        }),
    );
    let page = calm(&harness);
    assert_eq!(page.reading, "2 messages non lus, aucune mention.");
    // The unreachable server stays as a pill, without unreads.
    let deux = page.others.iter().find(|chip| chip.server == ServerId(2));
    assert_eq!(deux.map(|chip| chip.unread.clone()), Some(None));
}

/// Server "name" whose voice room has `people` people (bob
/// included), nobody speaking except bob.
fn with_voice(harness: &mut Harness, id: u32, name: &str, people: u64) {
    let mut welcome = welcome(name, Role::Member);
    welcome.server.unread.clear();
    welcome.server.voice_states = (BOB..BOB + people)
        .map(|user_id| VoiceState {
            server_mute: disvoice_protocol::ServerMute::Unmuted,
            user_id: user(user_id),
            channel_id: channel(SALON),
            self_voice: disvoice_protocol::SelfVoice::Open,
            speech: disvoice_protocol::SpeechRight::Allowed,
        })
        .collect();
    welcome.server.users = (BOB..BOB + people)
        .map(|user_id| disvoice_protocol::OnlineUser {
            user_id: user(user_id),
            nickname: disvoice_protocol::Nickname::new(format!("p{user_id}")).unwrap(),
            standing: crate::state::role::fixtures::standing(Role::Member),
            status: disvoice_protocol::Status::Online,
            avatar: None,
        })
        .collect();
    let mut state = ServerState::from_welcome(&welcome);
    state.apply(&ServerMessage::SpeakingChanged {
        user_id: user(BOB),
        channel_id: channel(SALON),
        state: disvoice_protocol::SpeakingState::Speaking,
    });
    harness.states.servers.insert(ServerId(id), state);
}

/// F171: a large card per busy room, the most populated first;
/// four avatars at most, the names, nobody speaking where I am not; the other servers as
/// pills; "Back to the call" if I am in it.
#[test]
fn live_rooms_come_first_and_others_shrink_to_chips() {
    let mut harness = Harness::new();
    for (id, name) in [(1, "Un"), (2, "Deux"), (3, "Trois")] {
        harness.connect(id, name, Role::Member);
    }
    with_voice(&mut harness, 1, "Un", 2);
    with_voice(&mut harness, 2, "Deux", 0);
    with_voice(&mut harness, 3, "Trois", 5);
    harness.intent(Intent::OpenHome);
    let page = calm(&harness);
    assert_eq!(page.title, "Tout est calme, alice.");
    assert_eq!(page.talking, "2 salons parlent en ce moment.");
    let rooms: Vec<(&str, &str)> = page
        .live
        .iter()
        .map(|room| (room.server_name.as_str(), room.names.as_str()))
        .collect();
    assert_eq!(
        rooms,
        [("Trois", "p2, p3, p4 et 2 autres"), ("Un", "p2 et p3")]
    );
    assert_eq!(page.live[0].faces.len(), 4);
    let speaking: Vec<bool> = page.live[0]
        .faces
        .iter()
        .map(|face| face.speaking.is_speaking())
        .collect();
    assert_eq!(speaking, [false; 4]);
    assert!(!page.live[0].joined);
    let chips: Vec<&str> = page.others.iter().map(|chip| chip.name.as_str()).collect();
    assert_eq!(chips, ["Deux"]);
    assert_eq!(page.elsewhere.as_deref(), Some("Ailleurs, tout est à jour"));
    // I am in it: "Back to the call".
    harness.states.voice = Some((ServerId(1), channel(SALON)));
    assert!(calm(&harness).live[1].joined);
    with_voice(&mut harness, 3, "Trois", 0);
    with_voice(&mut harness, 1, "Un", 0);
    assert_eq!(calm(&harness).talking, "Personne ne parle en ce moment.");
}

/// F171: "Open the server" and "Join the call" of a card.
#[test]
fn a_live_room_opens_or_joins() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    harness.intent(Intent::OpenHome);
    let page = calm(&harness);
    assert_eq!(page.talking, "2 salons parlent en ce moment.");
    // All servers are live: neither pill nor "Elsewhere".
    assert!(page.others.is_empty());
    assert_eq!(page.elsewhere, None);
    let commands = harness.intent(Intent::JoinFromHome(ServerId(2), channel(SALON)));
    assert!(commands.iter().any(|command| matches!(
        command,
        Command::JoinVoice { server: ServerId(2), channel: joined } if *joined == channel(SALON)
    )));
    assert_eq!(harness.server_view().id, ServerId(2));
    harness.intent(Intent::OpenHome);
    harness.intent(Intent::SelectServer(ServerId(1)));
    assert_eq!(harness.server_view().id, ServerId(1));
}

/// F167: the greeting takes the nickname of the first server; the last
/// visit is read at launch, absent the very first time, and
/// the launch instant is recorded.
#[test]
fn greeting_and_last_visit() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(Intent::OpenHome);
    let commands = harness.model.visit_started(Timestamp(TUESDAY));
    assert_eq!(home(&harness).last_visit, None, "premier lancement");
    assert!(matches!(
        commands.as_slice(),
        [Command::SaveVisit(prefs)] if prefs.last_visit == Some(Timestamp(TUESDAY))
    ));
    harness.model.visit_started(Timestamp(TUESDAY + DAY));
    assert_eq!(
        home(&harness).last_visit.as_deref(),
        Some("Depuis votre dernier passage · hier, 21 h 40")
    );
    // Closing records its instant, without changing the sentence.
    let closed = harness.model.visit_recorded(Timestamp(TUESDAY + 2 * DAY));
    assert!(matches!(
        closed.as_slice(),
        [Command::SaveVisit(prefs)] if prefs.last_visit == Some(Timestamp(TUESDAY + 2 * DAY))
    ));
    assert_eq!(
        home(&harness).last_visit.as_deref(),
        Some("Depuis votre dernier passage · hier, 21 h 40")
    );
    set_unread(&mut harness, 1, "Un", vec![unread(DISCUSSION, 1, 1, 0)]);
    assert_eq!(super::home::busy(&harness).title, "Bon retour, alice.");
}

/// F167: the greeting takes the nickname of the first server of the list, even
/// when another is the one connected and has unreads.
#[test]
fn the_greeting_uses_the_first_server_nickname() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    harness.model.slots[0].saved.nickname = Nickname::new("chloe").unwrap();
    harness.model.slots[1].saved.nickname = Nickname::new("zoe").unwrap();
    harness.intent(Intent::OpenHome);
    assert_eq!(calm(&harness).title, "Tout est calme, chloe.");
    set_unread(&mut harness, 2, "Deux", vec![unread(DISCUSSION, 1, 1, 0)]);
    assert_eq!(super::home::busy(&harness).title, "Bon retour, chloe.");
}
