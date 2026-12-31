//! The name of the server, changed by its pencil in the "Server" tab (F568,
//! F573).

use crate::state::Role;
use disvoice_protocol::{BanExpiry, ClientMessage, ErrorCode, ServerMessage, ServerName};

use super::admin_page_escape::page;
use super::alerts::role;
use super::storage::{A, panel};
use super::{BOB, DISCUSSION, Harness, ME, channel, user};
use crate::app::command::{Command, Purpose};
use crate::app::inline_edit::EditTarget;
use crate::app::intent::{
    AdminIntent, AdminMemberIntent, AdminTab, AdminTarget, BanChoice, Field, GestureIntent, Intent,
};
use crate::app::view::NameView;
use crate::servers::{ConnectionStatus, RequestError, ServerEventKind, StopReason};

const RULE: &str = "Le nom du serveur fait de 1 à 64 caractères";

fn name(harness: &Harness) -> NameView {
    panel(harness).server.name
}

fn opened() -> Harness {
    let mut harness = page(AdminTab::Server);
    let edit = GestureIntent::EditName(EditTarget::ServerName(A));
    harness.intent(Intent::Gesture(edit));
    harness
}

fn typing(text: &str) -> Harness {
    let mut harness = opened();
    harness.intent(Intent::Edit(Field::Rename, text.into()));
    harness
}

fn enter(harness: &mut Harness) -> Vec<Command> {
    harness.intent(Intent::Submit(Field::Rename))
}

fn leave(harness: &mut Harness) -> Vec<Command> {
    let leave = GestureIntent::LeaveName(EditTarget::ServerName(A));
    harness.intent(Intent::Gesture(leave))
}

/// The names asked for, with what each request is for.
fn sent(commands: &[Command]) -> Vec<(ServerName, Purpose)> {
    let requests = commands.iter().filter_map(|command| match command {
        Command::Request {
            message: ClientMessage::SetServerName { name },
            purpose,
            ..
        } => Some((name.clone(), purpose.clone())),
        _ => None,
    });
    requests.collect()
}

fn why(harness: &Harness) -> Option<String> {
    name(harness).editing?.error
}

fn answer(harness: &mut Harness, purpose: Purpose, result: Result<(), RequestError>) {
    harness
        .model
        .request_answered(A, purpose, result, &harness.states);
}

/// F568: the pencil opens the name, Enter or a press elsewhere sends it once,
/// and the answer closes the field.
#[test]
fn the_server_is_renamed() {
    for save in [enter, leave] {
        let mut harness = typing(" Raids ");
        assert!(name(&harness).pencil.is_some() && name(&harness).editing.is_some());
        let commands = save(&mut harness);
        let mut requests = sent(&commands);
        assert_eq!(requests.len(), 1, "{commands:?}");
        let (asked, purpose) = requests.remove(0);
        assert_eq!(asked.as_str(), "Raids");
        answer(&mut harness, purpose, Ok(()));
        assert_eq!(name(&harness).editing, None);
    }
}

/// F568: Escape gives up, and the page stays.
#[test]
fn escape_keeps_the_name() {
    let mut harness = typing("Raids");
    assert!(sent(&harness.intent(Intent::Cancel)).is_empty());
    assert_eq!(name(&harness).editing, None);
    assert_eq!(name(&harness).text, "Alpha");
}

/// F568: empty or too long, the rule is under the field and nothing is sent;
/// a press elsewhere then gives the name up.
#[test]
fn an_empty_or_too_long_name_stays_with_the_rule() {
    for wrong in ["  ".to_owned(), "x".repeat(65)] {
        let mut harness = typing(&wrong);
        assert!(sent(&enter(&mut harness)).is_empty());
        assert_eq!(why(&harness).as_deref(), Some(RULE));
        assert!(sent(&leave(&mut harness)).is_empty());
        assert_eq!(name(&harness).editing, None);
    }
}

/// F568: a refusal of the server stays under the field, or goes to the banner
/// once the field is gone.
#[test]
fn a_refusal_of_the_server_is_said() {
    for gone in [false, true] {
        let mut harness = typing("Raids");
        let (_, purpose) = sent(&enter(&mut harness)).remove(0);
        if gone {
            harness.intent(Intent::Cancel);
        }
        answer(
            &mut harness,
            purpose,
            Err(RequestError::Rejected(ErrorCode::Forbidden)),
        );
        assert_eq!(why(&harness).is_some(), !gone);
        let said = harness.view().said().map(str::to_owned);
        assert_eq!(said.is_some(), gone);
        assert!(said.is_none_or(|said| said.starts_with("Renommage du serveur : ")));
    }
}

/// F568: renamed by another admin while I type, what I type stays; left
/// untouched, nothing is sent.
#[test]
fn another_admin_renames_while_i_type() {
    let renamed = || ServerMessage::ServerRenamed {
        name: ServerName::new("Autre").unwrap(),
    };
    let mut harness = typing("Raids");
    harness.message(A, renamed());
    assert!(name(&harness).editing.is_some());
    assert_eq!(panel(&harness).title, "Autre");
    assert_eq!(sent(&enter(&mut harness))[0].0.as_str(), "Raids");

    let mut harness = opened();
    harness.message(A, renamed());
    assert!(sent(&enter(&mut harness)).is_empty());
}

/// F568: another tab saves what was typed.
#[test]
fn leaving_the_tab_saves() {
    let mut harness = typing("Raids");
    let tab = AdminIntent::ShowTab(AdminTab::Members);
    assert_eq!(sent(&harness.intent(Intent::Admin(tab))).len(), 1);
}

/// What closes the page under a field being typed.
#[derive(Debug, Clone, Copy)]
enum Loss {
    Right,
    Kicked,
    Banned,
}

fn lose(harness: &mut Harness, loss: Loss) -> Vec<Command> {
    let reason = match loss {
        Loss::Right => return harness.message(A, role(ME, Role::Member)),
        Loss::Kicked => StopReason::Kicked,
        Loss::Banned => StopReason::Banned(BanExpiry::Permanent),
    };
    let status = ConnectionStatus::Stopped(reason);
    harness.event(A, ServerEventKind::Status(status))
}

/// F579, X187: thrown out or demoted while typing the name of the server, of a
/// channel or of a member, nothing is sent, and the banner keeps saying why.
#[test]
fn a_page_lost_while_typing_sends_and_says_nothing() {
    let talk = AdminTarget::Channel(channel(DISCUSSION));
    let fields = [
        (AdminTab::Server, EditTarget::ServerName(A)),
        (AdminTab::Channels, EditTarget::Place(A, talk)),
        (AdminTab::Members, EditTarget::Nickname(A, user(BOB))),
    ];
    for (tab, target) in fields {
        for loss in [Loss::Right, Loss::Kicked, Loss::Banned] {
            let case = format!("{tab:?}, {loss:?}");
            let mut idle = page(tab);
            lose(&mut idle, loss);
            let why = idle.view().said().map(str::to_owned);
            assert!(why.is_some(), "{case}");

            let mut harness = page(tab);
            let edit = GestureIntent::EditName(target.clone());
            harness.intent(Intent::Gesture(edit));
            harness.intent(Intent::Edit(Field::Rename, "Raids".into()));
            assert!(harness.model.gestures.edit.is_some(), "{case}");
            let commands = lose(&mut harness, loss);
            let renames = commands.iter().filter(|command| {
                matches!(
                    command,
                    Command::Request {
                        purpose: Purpose::Rename(..),
                        ..
                    }
                )
            });
            assert_eq!(renames.count(), 0, "{case}: {commands:?}");
            assert_eq!(harness.view().modal, None, "{case}");
            assert!(harness.model.gestures.edit.is_none(), "{case}");
            assert_eq!(harness.view().said().map(str::to_owned), why, "{case}");
        }
    }
}

/// F579, X187: the same with a ban being prepared, its duration half typed.
#[test]
fn a_page_lost_while_preparing_a_ban_bans_nobody() {
    for loss in [Loss::Right, Loss::Kicked, Loss::Banned] {
        let mut idle = page(AdminTab::Members);
        lose(&mut idle, loss);
        let why = idle.view().said().map(str::to_owned);
        assert!(why.is_some(), "{loss:?}");

        let mut harness = page(AdminTab::Members);
        for action in [
            AdminMemberIntent::StartBan(user(BOB)),
            AdminMemberIntent::SelectBan(BanChoice::Custom),
        ] {
            harness.intent(Intent::Admin(AdminIntent::Members(action)));
        }
        harness.intent(Intent::Edit(Field::BanDuration, "2".into()));
        assert!(panel(&harness).members.ban().is_some(), "{loss:?}");
        let commands = lose(&mut harness, loss);
        let request = |command: &&Command| matches!(command, Command::Request { .. });
        assert!(
            !commands.iter().any(|c| request(&c)),
            "{loss:?}: {commands:?}"
        );
        assert_eq!(harness.view().modal, None, "{loss:?}");
        assert_eq!(harness.view().said().map(str::to_owned), why, "{loss:?}");
    }
}
