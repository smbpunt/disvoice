//! Servers: list (F05), adding (F01), several servers (F06),
//! visible reconnection, fingerprint alert and password asked again.

use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{BanExpiry, ErrorCode, ServerMessage};

use super::{BOB, DISCUSSION, Harness, message, saved, themes, welcome};
use crate::app::command::{Command, Origin};
use crate::app::intent::{Field, Intent};
use crate::app::model::AppModel;
use crate::app::time::TimeZoneChoice;
use crate::app::view::{ConnectionBadge, MainView, ModalView};
use crate::fingerprint::Fingerprint;
use crate::server_list::ServerList;
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind, ServerId, StopReason};
use crate::state::ServerState;

fn status(harness: &mut Harness, id: u32, status: ConnectionStatus) -> Vec<Command> {
    harness.event(ServerId(id), ServerEventKind::Status(status))
}

fn fill_form(harness: &mut Harness, host: &str, nickname: &str, password: &str) {
    harness.intent(Intent::OpenAddServer);
    harness.intent(Intent::Edit(Field::Host, host.to_owned()));
    harness.intent(Intent::Edit(Field::Nickname, nickname.to_owned()));
    harness.intent(Intent::Edit(Field::Password, password.to_owned()));
}

/// Form validated and entrusted to the manager under identifier `id`.
fn submit_form(harness: &mut Harness, id: u32) {
    let commands = harness.intent(Intent::ConfirmAddServer);
    let [
        Command::Connect {
            request, origin, ..
        },
    ] = commands.as_slice()
    else {
        panic!("connexion attendue : {commands:?}");
    };
    assert_eq!(*origin, Origin::Form);
    let saved = crate::server_list::SavedServer {
        address: request.address.clone(),
        nickname: request.nickname.clone(),
    };
    harness
        .model
        .server_added(saved, Origin::Form, Ok(ServerId(id)));
}

fn form_error(harness: &Harness) -> Option<String> {
    match harness.view().modal {
        Some(ModalView::AddServer(form)) => form.error,
        other => panic!("form expected, got {other:?}"),
    }
}

#[test]
fn saved_servers_are_connected_and_listed_at_startup() {
    let mut list = ServerList::default();
    list.add(saved("a.example.org"));
    list.add(saved("b.example.org:9000"));
    let mut model = AppModel::new(list, TimeZoneChoice::Fixed(0), themes());
    let commands = model.start();
    assert_eq!(commands.len(), 2);
    for (index, command) in commands.into_iter().enumerate() {
        let Command::Connect {
            request, origin, ..
        } = command
        else {
            panic!("connexion attendue");
        };
        assert_eq!((origin, request.password), (Origin::Saved, None));
        let saved = crate::server_list::SavedServer {
            address: request.address,
            nickname: request.nickname,
        };
        model.server_added(saved, Origin::Saved, Ok(ServerId(index as u32 + 1)));
    }
    let view = model.view(&super::TestStates::default());
    let names: Vec<&str> = view.servers.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(names, ["a.example.org:7443", "b.example.org:9000"]);
    // The client opens on the home (F150): no server displayed.
    assert_eq!(model.selected(), None);
    assert_eq!(view.servers[0].badge, ConnectionBadge::Connecting);
    assert!(matches!(view.main, MainView::Home(_)));
}

#[test]
fn added_server_joins_the_saved_list_once_it_answers() {
    let mut harness = Harness::new();
    fill_form(&mut harness, "", "a", "");
    assert!(harness.intent(Intent::ConfirmAddServer).is_empty());
    let Some(ModalView::AddServer(form)) = harness.view().modal else {
        panic!("formulaire attendu");
    };
    assert!(form.host_error.is_some() && form.nickname_error.is_some());
    harness.intent(Intent::Edit(Field::Host, "jeux.example.org".into()));
    harness.intent(Intent::Edit(Field::Nickname, "alice".into()));
    submit_form(&mut harness, 1);
    let Some(ModalView::AddServer(form)) = harness.view().modal else {
        panic!("formulaire attendu");
    };
    assert!(form.busy);
    harness.states.servers.insert(
        ServerId(1),
        ServerState::from_welcome(&welcome("Chez nous", Role::Member)),
    );
    let commands = harness.event(ServerId(1), ServerEventKind::Synchronized);
    let [Command::SaveServers(list), ..] = commands.as_slice() else {
        panic!("enregistrement attendu : {commands:?}");
    };
    assert_eq!(list.iter().count(), 1);
    assert!(super::history_request(&commands).is_some());
    let view = harness.view();
    assert_eq!(view.modal, None);
    assert_eq!(view.servers[0].name, "Chez nous");
    assert_eq!(view.servers[0].monogram.initials, "CN");
}

#[test]
fn refused_additions_explain_why_and_are_dropped() {
    let cases = [
        (
            ConnectionStatus::Stopped(StopReason::Refused(ErrorCode::WrongPassword)),
            "Mot de passe du serveur incorrect",
        ),
        // F66: protected server, no password typed.
        (
            ConnectionStatus::Stopped(StopReason::Refused(ErrorCode::PasswordRequired)),
            "Serveur protégé par mot de passe. Veuillez le saisir.",
        ),
        (
            ConnectionStatus::Stopped(StopReason::Refused(ErrorCode::NicknameTaken)),
            "Ce pseudo est lié à une autre identité sur ce serveur",
        ),
        (
            ConnectionStatus::Stopped(StopReason::Banned(BanExpiry::Permanent)),
            "Banni définitivement de ce serveur",
        ),
        (
            ConnectionStatus::Reconnecting {
                attempt: 1,
                retry_in: Duration::from_secs(1),
                cause: RetryCause::ServerFull,
            },
            "Connexion impossible : serveur plein",
        ),
    ];
    for (stop, expected) in cases {
        let mut harness = Harness::new();
        fill_form(&mut harness, "h.example.org", "alice", "");
        submit_form(&mut harness, 7);
        let commands = status(&mut harness, 7, stop);
        assert!(matches!(
            commands.as_slice(),
            [Command::Remove(ServerId(7))]
        ));
        assert_eq!(form_error(&harness).as_deref(), Some(expected));
        // The user corrects and tries again.
        assert_eq!(harness.intent(Intent::ConfirmAddServer).len(), 1);
    }
}

#[test]
fn an_address_already_listed_is_refused() {
    let mut harness = Harness::new();
    fill_form(&mut harness, "h.example.org", "alice", "");
    harness.intent(Intent::ConfirmAddServer);
    harness.model.server_added(
        saved("h.example.org"),
        Origin::Form,
        Err(crate::servers::AlreadyAdded(ServerId(1))),
    );
    assert_eq!(
        form_error(&harness).as_deref(),
        Some("Ce serveur est déjà dans la liste")
    );
}

#[test]
fn changed_certificate_blocks_until_an_explicit_choice() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    let expected = Fingerprint::of_certificate(b"ancien");
    let presented = Fingerprint::of_certificate(b"nouveau");
    let changed = StopReason::CertificateChanged {
        expected,
        presented,
    };
    status(&mut harness, 1, ConnectionStatus::Stopped(changed));
    let Some(ModalView::Fingerprint(alert)) = harness.view().modal else {
        panic!("alerte attendue");
    };
    assert_eq!(alert.expected, expected.to_string());
    assert_eq!(alert.presented, presented.to_string());
    // Blocking: neither Esc nor any other action goes through.
    assert!(harness.intent(Intent::Cancel).is_empty());
    harness.intent(Intent::SelectServer(ServerId(2)));
    assert_eq!(harness.model.selected(), Some(ServerId(1)));
    let commands = harness.intent(Intent::TrustCertificate);
    assert!(matches!(
        commands.as_slice(),
        [Command::TrustCertificate { server: ServerId(1), presented: shown }] if *shown == presented
    ));
    assert_eq!(harness.view().modal, None);
}

#[test]
fn rejected_certificate_keeps_the_server_blocked() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let changed = StopReason::CertificateChanged {
        expected: Fingerprint::of_certificate(b"a"),
        presented: Fingerprint::of_certificate(b"b"),
    };
    status(&mut harness, 1, ConnectionStatus::Stopped(changed));
    assert!(harness.intent(Intent::RejectCertificate).is_empty());
    let view = harness.view();
    assert_eq!(view.modal, None);
    assert_eq!(view.servers[0].badge, ConnectionBadge::Offline);
    let MainView::Offline(offline) = view.main else {
        panic!("stopped server expected");
    };
    assert!(offline.status.contains("certificat"));
    assert!(offline.can_reconnect);
}

#[test]
fn wrong_password_at_startup_asks_for_it() {
    let mut harness = Harness::new();
    harness
        .model
        .server_added(saved("prive.example.org"), Origin::Saved, Ok(ServerId(1)));
    let refused = StopReason::Refused(ErrorCode::WrongPassword);
    status(&mut harness, 1, ConnectionStatus::Stopped(refused));
    assert!(matches!(harness.view().modal, Some(ModalView::Password(_))));
    assert!(harness.intent(Intent::ConfirmPassword).is_empty());
    let Some(ModalView::Password(prompt)) = harness.view().modal else {
        panic!("mot de passe attendu");
    };
    assert!(prompt.error.is_some());
    harness.intent(Intent::Edit(Field::PromptPassword, "sésame".into()));
    let commands = harness.intent(Intent::Submit(Field::PromptPassword));
    assert!(matches!(
        commands.as_slice(),
        [Command::ReconnectWithPassword { server: ServerId(1), password }] if password.as_str() == "sésame"
    ));
    assert_eq!(harness.view().servers[0].badge, ConnectionBadge::Connecting);
    // Closed without answering, the password is asked again through "Retry".
    status(
        &mut harness,
        1,
        ConnectionStatus::Stopped(StopReason::Refused(ErrorCode::WrongPassword)),
    );
    harness.intent(Intent::Cancel);
    assert_eq!(harness.view().modal, None);
    assert!(harness.intent(Intent::Reconnect(ServerId(1))).is_empty());
    assert!(matches!(harness.view().modal, Some(ModalView::Password(_))));
}

/// Reason displayed in the password window.
fn prompt_reason(harness: &Harness) -> String {
    match harness.view().modal {
        Some(ModalView::Password(prompt)) => prompt.reason,
        other => panic!("password expected, got {other:?}"),
    }
}

/// F66: the password window tells a missing password from a
/// wrong one.
#[test]
fn password_window_says_whether_it_was_missing_or_wrong() {
    let mut harness = Harness::new();
    harness
        .model
        .server_added(saved("prive.example.org"), Origin::Saved, Ok(ServerId(1)));
    let missing = StopReason::Refused(ErrorCode::PasswordRequired);
    status(&mut harness, 1, ConnectionStatus::Stopped(missing));
    assert_eq!(
        prompt_reason(&harness),
        "Serveur protégé par mot de passe. Veuillez le saisir."
    );
    harness.intent(Intent::Edit(Field::PromptPassword, "faux".into()));
    harness.intent(Intent::ConfirmPassword);
    let wrong = StopReason::Refused(ErrorCode::WrongPassword);
    status(&mut harness, 1, ConnectionStatus::Stopped(wrong));
    assert_eq!(prompt_reason(&harness), "Mot de passe du serveur incorrect");
}

#[test]
fn reconnection_in_progress_is_visible_over_the_last_state() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let reconnecting = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(2),
        cause: RetryCause::Lost,
    };
    status(&mut harness, 1, reconnecting);
    let view = harness.view();
    assert_eq!(view.servers[0].badge, ConnectionBadge::Reconnecting);
    let banner = harness.server_view().banner.unwrap();
    assert!(banner.starts_with("Reconnexion en cours"));
    let composer = harness.server_view().chat().cloned().unwrap().composer;
    assert!(!composer.enabled);
}

#[test]
fn several_servers_stay_connected_and_switch() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    assert_eq!(harness.server_view().name, "Un");
    // A message arrives on the undisplayed server: unread of the server.
    harness.message(
        ServerId(2),
        ServerMessage::MessageCreated {
            message: message(40, DISCUSSION, BOB),
        },
    );
    let view = harness.view();
    assert_eq!(view.servers[1].unread.as_deref(), Some("3"));
    assert_eq!(view.servers[0].unread.as_deref(), Some("2"));
    let commands = harness.intent(Intent::SelectServer(ServerId(2)));
    assert!(super::history_request(&commands).is_some());
    assert_eq!(harness.server_view().name, "Deux");
    assert_eq!(harness.model.selected(), Some(ServerId(2)));
}

/// F70: removing a server asks for confirmation; cancelled, nothing
/// changes; confirmed, the server is forgotten.
#[test]
fn removing_a_server_is_confirmed_then_forgets_it() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    assert!(harness.intent(Intent::RemoveServer(ServerId(1))).is_empty());
    let Some(ModalView::RemoveServer(confirm)) = harness.view().modal else {
        panic!("confirmation attendue");
    };
    assert!(confirm.question.contains("« Un »"), "{}", confirm.question);
    // Blocking: nothing else goes through, Esc cancels.
    assert!(harness.intent(Intent::SelectServer(ServerId(2))).is_empty());
    assert!(harness.intent(Intent::Cancel).is_empty());
    assert_eq!(harness.view().modal, None);
    assert_eq!(harness.view().servers.len(), 2);
    assert!(harness.intent(Intent::ConfirmRemoveServer).is_empty());
    harness.intent(Intent::RemoveServer(ServerId(1)));
    let commands = harness.intent(Intent::ConfirmRemoveServer);
    assert!(matches!(
        commands.as_slice(),
        [
            Command::Remove(ServerId(1)),
            Command::SaveServers(list),
            Command::ServerPhotoDisk(_),
            Command::ServerThemeDisk(_),
        ] if list.iter().count() == 1
    ));
    // The displayed server removed, the home returns (F150).
    let view = harness.view();
    assert_eq!(view.servers.len(), 1);
    assert_eq!(harness.model.selected(), None);
    assert!(matches!(view.main, MainView::Home(_)));
}
