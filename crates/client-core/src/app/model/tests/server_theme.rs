//! The theme of a server in the model (F507, F509, F510): what is asked, what
//! is accepted, what "Ignore server themes" changes, and what is forgotten.
//! Helpers shared by the other tests of the servers' themes.

use std::sync::Arc;

use crate::state::Role;
use disvoice_protocol::{
    ClientMessage, RequestId, ServerMessage, ServerTheme, ThemeEvent, ThemeId, ThemeRequest,
    ThemeValues,
};
use disvoice_theme::{BuiltIn, Theme};

use super::Harness;
use super::harness::Drawn;
use super::storage::TestClock;
use crate::app::command::{Asked, Command};
use crate::app::intent::{Intent, SettingsTab};
use crate::app::interface_prefs::ThemeChoice;
use crate::app::themes::samples::{given, theme_id};
use crate::app::themes::server::disk::DiskChange;
use crate::app::view::{AppearanceView, ModalView, SettingsView};
use crate::servers::{ConnectionStatus, RequestError, RetryCause, ServerEventKind, ServerId};

pub(super) const UN: ServerId = ServerId(1);
pub(super) const DEUX: ServerId = ServerId(2);

/// "Un" connected and on screen, the clock stopped, the member on the dark
/// theme.
pub(super) fn on_un() -> Harness {
    let mut harness = Harness::new();
    harness.model.storage.clock = Arc::new(TestClock::stopped());
    harness.connect(1, "Un", Role::Admin);
    harness
}

/// `server` announces this theme; what is asked then.
pub(super) fn announce(
    harness: &mut Harness,
    server: ServerId,
    theme: Option<ThemeId>,
) -> Vec<Command> {
    let event = ThemeEvent::ServerThemeChanged { theme };
    harness.message(server, ServerMessage::Theme(event))
}

/// Answer to the request `ticket`, then what the engine asks.
pub(super) fn answer(
    harness: &mut Harness,
    server: ServerId,
    ticket: u64,
    result: Result<Option<ServerTheme>, RequestError>,
) -> Vec<Command> {
    let result = result.map(|theme| {
        ServerMessage::Theme(ThemeEvent::ServerTheme {
            request_id: RequestId(7),
            theme,
        })
    });
    let asked = (Asked::ServerTheme(ticket), result);
    let mut commands = harness.model.reply_arrived(server, asked, &harness.states);
    commands.extend(harness.settle_themes());
    commands
}

/// The only effect: `server` is asked for its theme; the ticket.
#[track_caller]
pub(super) fn asked(server: ServerId, commands: &[Command]) -> u64 {
    match commands {
        [
            Command::Ask {
                server: at,
                message: ClientMessage::Theme(ThemeRequest::FetchServerTheme),
                asked: Asked::ServerTheme(ticket),
            },
        ] if *at == server => *ticket,
        other => panic!("a request expected: {other:?}"),
    }
}

/// `server` changes for this theme and gives it; what is asked next.
#[track_caller]
pub(super) fn give(harness: &mut Harness, server: ServerId, theme: &ServerTheme) -> Vec<Command> {
    let commands = announce(harness, server, Some(theme.id));
    let ticket = asked(server, &commands);
    answer(harness, server, ticket, Ok(Some(theme.clone())))
}

pub(super) fn parsed(theme: &ServerTheme) -> Theme {
    Theme::parse(theme.values.as_str().as_bytes()).unwrap()
}

/// Applied theme.
pub(super) fn applied(harness: &Harness) -> Theme {
    Theme::clone(&harness.view().theme)
}

pub(super) fn dark() -> Theme {
    BuiltIn::Dark.theme().unwrap()
}

/// `server` loses its connection.
pub(super) fn lose(harness: &mut Harness, server: ServerId) -> Vec<Command> {
    harness.event(
        server,
        ServerEventKind::Status(ConnectionStatus::Reconnecting {
            attempt: 1,
            retry_in: std::time::Duration::from_secs(1),
            cause: RetryCause::Lost,
        }),
    )
}

/// `server` is connected again, its theme that of its state.
pub(super) fn come_back(harness: &mut Harness, server: ServerId) -> Vec<Command> {
    let mut commands = harness.event(server, ServerEventKind::Synchronized);
    commands.extend(harness.event(server, ServerEventKind::Status(ConnectionStatus::Connected)));
    commands
}

/// What concerns the themes among `commands`.
pub(super) fn of_themes(commands: Vec<Command>) -> Vec<Command> {
    let mut commands = commands;
    commands.retain(|command| {
        matches!(
            command,
            Command::Ask {
                asked: Asked::ServerTheme(_),
                ..
            } | Command::FetchThemeImage(_)
                | Command::CancelThemeImage(..)
                | Command::ReadServerThemePicture(..)
                | Command::ReadThemePicture(_)
                | Command::ServerThemeDisk(_)
        )
    });
    commands
}

fn tab(harness: &Harness) -> AppearanceView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Appearance(view) => *view,
            other => panic!("appearance tab expected, got {other:?}"),
        },
        other => panic!("settings expected, got {other:?}"),
    }
}

/// Clicks on "Ignore server themes", over the screen shown, and comes back to
/// it; what is asked meanwhile.
pub(super) fn toggle_ignored(harness: &mut Harness) -> Vec<Command> {
    let mut commands = harness.intent(Intent::OpenSettings);
    commands.extend(harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance)));
    let intent = tab(harness).ignore_server_themes.intent;
    commands.extend(harness.intent(intent));
    commands.extend(harness.intent(Intent::Cancel));
    assert_eq!(harness.view().modal, None);
    of_themes(commands)
}

/// F507: values that are not a theme, or do not go with their image, are
/// ignored: the theme of the member stays, no copy is kept, and nothing is
/// asked again. The former theme of the server does not come back either.
#[test]
fn an_invalid_theme_leaves_that_of_the_member() {
    let invalid = |seed, text: &str| ServerTheme {
        values: ThemeValues::new(text).unwrap(),
        ..given(seed, None)
    };
    let mut harness = on_un();
    assert!(give(&mut harness, UN, &invalid(1, "du bruit")).is_empty());
    assert_eq!(applied(&harness), dark());

    let good = given(2, None);
    let kept = give(&mut harness, UN, &good);
    assert!(matches!(
        kept.as_slice(),
        [Command::ServerThemeDisk(DiskChange::Save(..))]
    ));
    assert_eq!(applied(&harness), parsed(&good));

    let missing_color = good.values.as_str().replacen("text =", "texte =", 1);
    assert_ne!(missing_color, good.values.as_str());
    let forgotten = give(&mut harness, UN, &invalid(3, &missing_color));
    assert!(matches!(
        forgotten.as_slice(),
        [Command::ServerThemeDisk(DiskChange::Forget(_))]
    ));
    assert_eq!(applied(&harness), dark());
    assert!(harness.settle_themes().is_empty());
}

/// F509: a theme already kept is applied without a request, connected or not;
/// a server that has none, or no longer, brings back that of the member.
#[test]
fn a_kept_theme_is_never_asked_again() {
    let mut harness = on_un();
    let theme = given(1, None);
    give(&mut harness, UN, &theme);
    assert!(announce(&mut harness, UN, Some(theme.id)).is_empty());

    assert!(of_themes(lose(&mut harness, UN)).is_empty());
    assert_eq!(applied(&harness), parsed(&theme), "out of line");
    harness.intent(Intent::OpenHome);
    assert_eq!(applied(&harness), dark());
    let back = of_themes(harness.intent(Intent::SelectServer(UN)));
    assert!(back.is_empty());
    assert_eq!(applied(&harness), parsed(&theme), "at once");
    assert!(of_themes(come_back(&mut harness, UN)).is_empty());
    assert_eq!(applied(&harness), parsed(&theme));

    let removed = announce(&mut harness, UN, None);
    assert!(matches!(
        removed.as_slice(),
        [Command::ServerThemeDisk(DiskChange::Forget(_))]
    ));
    assert_eq!(applied(&harness), dark());
}

/// F509: the former theme stays until the new one is there: no flash of that
/// of the member in between, nor if the request fails.
#[test]
fn the_former_theme_stays_until_the_new_one_is_there() {
    let mut harness = on_un();
    let (first, second) = (given(1, None), given(2, None));
    give(&mut harness, UN, &first);
    let ticket = asked(UN, &announce(&mut harness, UN, Some(second.id)));
    assert_eq!(applied(&harness), parsed(&first));
    answer(&mut harness, UN, ticket, Ok(Some(second.clone())));
    assert_eq!(applied(&harness), parsed(&second));

    let ticket = asked(UN, &announce(&mut harness, UN, Some(theme_id(3))));
    let lost = answer(&mut harness, UN, ticket, Err(RequestError::NotConnected));
    assert!(lost.is_empty());
    assert_eq!(applied(&harness), parsed(&second));
    // The next session asks again.
    lose(&mut harness, UN);
    asked(UN, &of_themes(come_back(&mut harness, UN)));
}

/// F509: the answer of a session that is over is dropped, the theme asked
/// again in the next one.
#[test]
fn the_answer_of_a_former_session_is_dropped() {
    let mut harness = on_un();
    let theme = given(1, None);
    let ticket = asked(UN, &announce(&mut harness, UN, Some(theme.id)));
    lose(&mut harness, UN);
    let late = answer(&mut harness, UN, ticket, Ok(Some(theme.clone())));
    assert!(late.is_empty());
    assert_eq!(applied(&harness), dark());
    let again = asked(UN, &of_themes(come_back(&mut harness, UN)));
    assert!(answer(&mut harness, UN, ticket, Ok(Some(theme.clone()))).is_empty());
    assert_eq!(applied(&harness), dark());
    answer(&mut harness, UN, again, Ok(Some(theme.clone())));
    assert_eq!(applied(&harness), parsed(&theme));
}

/// F509: a server forgotten takes its copy with it, even out of line, and an
/// answer that comes after brings nothing back. That of another server under
/// the same identifier stays.
#[test]
fn a_forgotten_server_takes_its_copy_with_it() {
    let mut harness = on_un();
    harness.connect_in_background(2, "Deux", Role::Member);
    let theme = given(1, None);
    give(&mut harness, UN, &theme);
    give(&mut harness, DEUX, &theme);
    let ticket = asked(UN, &announce(&mut harness, UN, Some(theme_id(2))));
    let address = harness.model.slot(UN).unwrap().saved.address.clone();
    lose(&mut harness, UN);
    harness.intent(Intent::RemoveServer(UN));
    let commands = of_themes(harness.intent(Intent::ConfirmRemoveServer));
    assert!(matches!(
        commands.as_slice(),
        [Command::ServerThemeDisk(DiskChange::Forget(at))] if *at == address
    ));
    let late = answer(&mut harness, UN, ticket, Ok(Some(given(2, None))));
    assert!(late.is_empty());
    assert_eq!(harness.model.themes.servers.get(&address), None);
    harness.intent(Intent::SelectServer(DEUX));
    assert_eq!(applied(&harness), parsed(&theme));
}

/// F510: ticked, the theme of the member applies at once everywhere and
/// nothing is asked of any server, whatever they announce; unticked, that of
/// the server is back without another launch.
#[test]
fn ignored_themes_are_neither_applied_nor_asked() {
    let mut harness = on_un();
    harness.spread = Drawn(0.0);
    harness.connect_in_background(2, "Deux", Role::Member);
    let theme = given(1, Some(b"image"));
    give(&mut harness, UN, &theme);
    assert_eq!(applied(&harness), parsed(&theme));

    let given_up = toggle_ignored(&mut harness);
    assert!(
        matches!(given_up.as_slice(), [Command::CancelThemeImage(UN, id)] if *id == theme.id),
        "{given_up:?}"
    );
    assert_eq!(applied(&harness), dark());
    for server in [UN, DEUX] {
        assert!(announce(&mut harness, server, Some(theme_id(4))).is_empty());
        assert!(of_themes(harness.intent(Intent::SelectServer(server))).is_empty());
        lose(&mut harness, server);
        assert!(of_themes(come_back(&mut harness, server)).is_empty());
        assert_eq!(applied(&harness), dark());
    }

    // "Un" is back to the theme that is kept: applied, and nothing asked.
    announce(&mut harness, UN, Some(theme.id));
    harness.intent(Intent::SelectServer(UN));
    let asked = toggle_ignored(&mut harness);
    assert_eq!(applied(&harness), parsed(&theme));
    let of_deux = asked
        .iter()
        .filter(|command| matches!(command, Command::Ask { server, .. } if *server == DEUX));
    assert_eq!(of_deux.count(), 1, "{asked:?}");
}

/// F510: a request on its way when the box is ticked brings nothing, and is
/// made again when it is unticked.
#[test]
fn an_answer_that_comes_once_ignored_is_dropped() {
    let mut harness = on_un();
    let theme = given(1, None);
    let ticket = asked(UN, &announce(&mut harness, UN, Some(theme.id)));
    assert!(toggle_ignored(&mut harness).is_empty());
    assert!(answer(&mut harness, UN, ticket, Ok(Some(theme.clone()))).is_empty());
    let again = asked(UN, &toggle_ignored(&mut harness));
    answer(&mut harness, UN, again, Ok(Some(theme.clone())));
    assert_eq!(applied(&harness), parsed(&theme));
}

/// F506, F507: the choice of the member is kept under the theme of the server.
#[test]
fn the_choice_of_the_member_is_kept() {
    let mut harness = on_un();
    give(&mut harness, UN, &given(1, None));
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
    harness.intent(Intent::SetTheme(ThemeChoice::Neon));
    assert_eq!(applied(&harness), BuiltIn::Neon.theme().unwrap());
    harness.intent(Intent::Cancel);
    assert_eq!(applied(&harness), parsed(&given(1, None)));
    harness.intent(Intent::OpenHome);
    assert_eq!(applied(&harness), BuiltIn::Neon.theme().unwrap());
}
