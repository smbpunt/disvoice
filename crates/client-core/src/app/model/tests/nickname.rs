//! Nickname (F278 to F283): the entry of the server follows the
//! nickname the server gives, a line once when it changed while I was
//! offline, banner and sound of a nickname changed by an admin, sending
//! `set_nickname` and its refusal.

use crate::state::Role;
use disvoice_protocol::{
    ClientMessage, ErrorCode, Nickname, ProfileEvent, ProfileModeration, ProfileRequest,
    ServerMessage,
};

use super::alerts::{cues, notice};
use super::{BOB, Harness, ME, user, welcome};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Intent, ProfileIntent};
use crate::audio::CueKind;
use crate::servers::{ConnectionStatus, RequestError, RetryCause, ServerEventKind, ServerId};
use crate::state::ServerState;

const SERVER: ServerId = ServerId(1);

fn nickname(text: &str) -> Nickname {
    Nickname::new(text).unwrap()
}

fn renamed(who: u64, text: &str) -> ServerMessage {
    ServerMessage::Profile(ProfileEvent::NicknameChanged {
        user_id: user(who),
        nickname: nickname(text),
    })
}

fn moderated() -> ServerMessage {
    ServerMessage::Profile(ProfileEvent::ProfileModerated {
        action: ProfileModeration::NicknameChanged,
    })
}

/// Nickname kept in the entry of the server.
fn kept(harness: &Harness) -> String {
    let entry = harness.model.saved.iter().next().expect("saved server");
    entry.nickname.to_string()
}

fn notes(harness: &Harness) -> Vec<String> {
    harness
        .view()
        .nickname_notes
        .into_iter()
        .map(|note| note.text)
        .collect()
}

fn saves(commands: &[Command]) -> usize {
    commands
        .iter()
        .filter(|command| matches!(command, Command::SaveServers(_)))
        .count()
}

/// The server is connected again, its `welcome` giving `nickname`.
fn reconnect(harness: &mut Harness, nickname: &str) -> Vec<Command> {
    reconnect_to(harness, (SERVER, "Un"), nickname)
}

fn reconnect_to(
    harness: &mut Harness,
    (server, name): (ServerId, &str),
    nickname: &str,
) -> Vec<Command> {
    let cut = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    harness.event(server, ServerEventKind::Status(cut));
    harness.event(server, ServerEventKind::Status(ConnectionStatus::Connected));
    let mut welcome = welcome(name, Role::Member);
    welcome.nickname = self::nickname(nickname);
    harness
        .states
        .servers
        .insert(server, ServerState::from_welcome(&welcome));
    harness.event(server, ServerEventKind::Synchronized)
}

/// F279, F283: renamed while offline, the entry takes the nickname of
/// `welcome` and a line says so, once; the same nickname again: nothing.
#[test]
fn a_new_welcome_nickname_rewrites_the_entry_with_a_line_once() {
    let mut harness = Harness::new();
    let commands = harness.connect(1, "Un", Role::Member);
    assert_eq!(saves(&commands), 0, "same nickname: nothing kept");
    assert_eq!(notes(&harness), Vec::<String>::new());

    let commands = reconnect(&mut harness, "Alicia");
    assert_eq!(saves(&commands), 1);
    assert_eq!(kept(&harness), "Alicia");
    assert_eq!(
        notes(&harness).first().map(String::as_str),
        Some("Votre pseudo sur Un est maintenant Alicia.")
    );
    assert_eq!(notice(&harness), None, "neutral line, not the red banner");
    harness.intent(Intent::Profile(ProfileIntent::DismissNicknameNote(SERVER)));
    assert_eq!(notes(&harness), Vec::<String>::new());

    let commands = reconnect(&mut harness, "Alicia");
    assert_eq!(saves(&commands), 0);
    assert_eq!(notes(&harness), Vec::<String>::new());
}

/// N6: a change of case only is a new nickname too.
#[test]
fn a_case_change_is_a_new_nickname() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    reconnect(&mut harness, "Alice");
    assert_eq!(kept(&harness), "Alice");
    assert_eq!(notes(&harness).len(), 1);
}

/// F278, F283: renamed online, by myself or by an admin, then
/// reconnected: the entry already follows, no line.
#[test]
fn renamed_online_then_reconnected_shows_no_line() {
    for by_admin in [false, true] {
        let mut harness = Harness::new();
        harness.connect(1, "Un", Role::Member);
        let commands = harness.message(SERVER, renamed(ME, "Alicia"));
        assert_eq!(saves(&commands), 1);
        assert_eq!(kept(&harness), "Alicia");
        if by_admin {
            harness.message(SERVER, moderated());
        }
        let commands = reconnect(&mut harness, "Alicia");
        assert_eq!(saves(&commands), 0, "by admin: {by_admin}");
        assert_eq!(
            notes(&harness),
            Vec::<String>::new(),
            "by admin: {by_admin}"
        );
    }
}

/// F283, F134, F135: a nickname changed by an admin shows the banner
/// with the new nickname and plays "Profile changed by a moderator".
#[test]
fn a_nickname_changed_by_an_admin_is_shown_and_heard() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let commands = harness.message(SERVER, renamed(ME, "Alicia"));
    assert!(cues(&commands).is_empty(), "the rename alone rings nothing");
    assert_eq!(notice(&harness), None);
    let commands = harness.message(SERVER, moderated());
    assert_eq!(cues(&commands), [CueKind::ProfileModerated]);
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un modérateur a changé votre pseudo en Alicia.")
    );
}

/// A rename overtaken by a newer one comes without its
/// `nickname_changed`: the banner gives the nickname the state holds.
#[test]
fn the_banner_does_not_wait_for_a_rename() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let commands = harness.message(SERVER, moderated());
    assert_eq!(cues(&commands), [CueKind::ProfileModerated]);
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un modérateur a changé votre pseudo en alice.")
    );
}

/// The banner and the sound are for the target only: someone else's
/// rename gives neither, and the other profile actions wait for T110
/// and T111.
#[test]
fn someone_else_renamed_gives_no_banner_nor_sound() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let commands = harness.message(SERVER, renamed(BOB, "Bobby"));
    assert!(cues(&commands).is_empty());
    assert_eq!(saves(&commands), 0);
    assert_eq!(notice(&harness), None);
    assert_eq!(kept(&harness), "alice");
}

/// F138: "Interface sounds" unticked, the banner stays, the sound goes.
#[test]
fn the_sound_is_muted_when_cues_are_off() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.model.prefs.cues.flip_enabled();
    let commands = harness.message(SERVER, moderated());
    assert!(cues(&commands).is_empty());
    assert!(notice(&harness).is_some());
}

/// F278: `set_nickname` leaves trimmed; a nickname that cannot be one
/// does not leave; the server's refusal is said.
#[test]
fn set_nickname_is_sent_and_its_refusal_said() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let set = |text: &str| {
        Intent::Profile(ProfileIntent::SetNickname {
            server: SERVER,
            user: user(ME),
            nickname: text.to_owned(),
        })
    };
    let commands = harness.intent(set(" Alicia "));
    assert!(matches!(
        commands.as_slice(),
        [Command::Request {
            server: SERVER,
            message: ClientMessage::Profile(ProfileRequest::SetNickname { user_id, nickname }),
            purpose: Purpose::Nickname,
        }] if *user_id == user(ME) && nickname.as_str() == "Alicia"
    ));
    assert!(harness.intent(set("   ")).is_empty());
    assert!(notice(&harness).is_some_and(|text| text.starts_with("Pseudo non changé : ")));

    harness.model.request_answered(
        SERVER,
        Purpose::Nickname,
        Err(RequestError::Rejected(ErrorCode::NicknameTaken)),
        &harness.states,
    );
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Ce pseudo est déjà pris sur ce serveur.")
    );
}

/// F283: two servers renamed me while I was offline: one line each,
/// closed one by one.
#[test]
fn each_server_has_its_own_line() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect_in_background(2, "Deux", Role::Member);
    reconnect(&mut harness, "Alicia");
    reconnect_to(&mut harness, (ServerId(2), "Deux"), "Ali");
    assert_eq!(
        notes(&harness),
        [
            "Votre pseudo sur Un est maintenant Alicia.",
            "Votre pseudo sur Deux est maintenant Ali.",
        ]
    );
    harness.intent(Intent::Profile(ProfileIntent::DismissNicknameNote(SERVER)));
    assert_eq!(
        notes(&harness),
        ["Votre pseudo sur Deux est maintenant Ali."]
    );
}

/// F283: a line about an older nickname goes when I am renamed online,
/// on this server only.
#[test]
fn a_rename_online_closes_the_line_of_its_server() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect_in_background(2, "Deux", Role::Member);
    reconnect(&mut harness, "Alicia");
    reconnect_to(&mut harness, (ServerId(2), "Deux"), "Ali");
    harness.message(SERVER, renamed(BOB, "Bobby"));
    assert_eq!(notes(&harness).len(), 2, "someone else's rename");
    harness.message(SERVER, renamed(ME, "Alice"));
    assert_eq!(
        notes(&harness),
        ["Votre pseudo sur Deux est maintenant Ali."]
    );
}

/// A removed server takes its line with it.
#[test]
fn a_removed_server_forgets_its_line() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    reconnect(&mut harness, "Alicia");
    assert_eq!(harness.model.nickname_notes.len(), 1);
    harness.intent(Intent::RemoveServer(SERVER));
    harness.intent(Intent::ConfirmRemoveServer);
    assert!(harness.model.nickname_notes.is_empty());
}
