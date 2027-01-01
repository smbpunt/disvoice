//! When the settings are read: once at their opening, then each time they may
//! have changed, without losing what is under way in the panel.

use disvoice_protocol::ErrorCode;

use super::*;
use crate::app::intent::Field;
use crate::app::model::tests::admin_member_lists::due;
use crate::app::model::tests::admin_rights::left_with;
use crate::servers::{ConnectionStatus, RequestError, RetryCause, ServerEventKind};

/// The ticket and the place of the reading among these commands, if any.
fn asked(commands: &[Command]) -> Option<(u64, SettingsScope)> {
    let mut asked = commands.iter().filter_map(|command| match command {
        Command::Request {
            server: A,
            message: ClientMessage::Settings(SettingsRequest::FetchSettings { scope }),
            purpose: Purpose::ScopeSettings(ticket),
        } => Some((*ticket, *scope)),
        _ => None,
    });
    let first = asked.next();
    assert_eq!(asked.count(), 0, "one request at a time");
    first
}

fn place(commands: &[Command]) -> Option<SettingsScope> {
    asked(commands).map(|(_, scope)| scope)
}

fn refuse(harness: &mut Harness, ticket: u64, error: RequestError) -> Vec<Command> {
    let states = &harness.states;
    let purpose = Purpose::ScopeSettings(ticket);
    harness
        .model
        .request_answered(A, purpose, Err(error), states)
}

/// F611: the gear of each level reads its settings; the answer about another
/// place changes nothing.
#[test]
fn each_place_is_read_at_its_opening() {
    for scope in levels() {
        let mut harness = tab();
        assert_eq!(place(&open(&mut harness, scope)), Some(scope));
        let reading = Err("Lecture des réglages…".to_owned());
        assert_eq!(shown(&harness).content, reading);
        let other = of_channel(ANNONCES);
        answer(&mut harness, other, &all_from(SettingsScope::Server));
        assert_eq!(shown(&harness).content, reading);
        answer(&mut harness, scope, &all_from(SettingsScope::Server));
        assert!(shown(&harness).content.is_ok());
        assert_eq!(harness.model.members_due_in(), None, "nothing more to read");
    }
}

/// F611, F612: another admin changes a value while the panel is open: it is
/// read again and shown, the list unfolded, the part chosen and the name being
/// typed stay.
#[test]
fn a_change_of_another_admin_is_shown() {
    for scope in levels() {
        let mut settings = all_set(scope != SettingsScope::Server);
        let mut harness = opened(scope, &settings);
        harness.intent(Intent::Edit(Field::NewChannel, "pho".into()));
        boxes(&mut harness, 1);
        let changed = ServerMessage::Settings(SettingsEvent::SettingsChanged);
        assert_eq!(place(&harness.message(A, changed.clone())), None, "a pause");
        assert_eq!(place(&harness.message(A, changed)), None);
        assert!(shown(&harness).content.is_ok(), "the old values meanwhile");
        assert_eq!(place(&due(&mut harness)), Some(scope));
        list(&mut settings, ChannelAction::Write, own(ids(&[]), None));
        settings.history = own(HistoryMode::Full, None);
        answer(&mut harness, scope, &settings);
        let write = who(&mut harness).swap_remove(1).list;
        assert_eq!(write.value, "Admin seulement");
        assert!(write.rows.is_some(), "still unfolded");
        assert_eq!(panel(&harness).channels.new_channel.text, "pho");
        assert_eq!(others(&mut harness)[0].select.value, "Complet");
        assert_eq!(harness.model.members_due_in(), None);
    }
}

/// F612: a dropdown open on another setting stays open.
#[test]
fn an_open_dropdown_stays_open() {
    let scope = of_channel(SALON);
    let mut settings = all_set(true);
    let mut harness = opened(scope, &settings);
    let formatting = others(&mut harness).swap_remove(1).select;
    harness.intent(formatting.opening().unwrap());
    settings.history = own(HistoryMode::Full, Some(HistoryMode::SinceJoin));
    answer(&mut harness, scope, &settings);
    let PaneView::Others(view) = content(&harness).pane else {
        panic!("the other settings");
    };
    assert_eq!(view.history.select.value, "Complet");
    assert!(view.formatting.select.open.is_some());
}

/// F613: a channel moved while its settings are open: they are read again, and
/// the first choice is that of its new place.
#[test]
fn a_moved_channel_follows_its_new_place() {
    let scope = of_channel(SALON);
    let mut harness = opened(scope, &all_from(of_category(JEUX)));
    let first =
        |harness: &mut Harness| others(harness).swap_remove(0).select.options.swap_remove(0);
    assert_eq!(
        first(&mut harness).label,
        "Comme la catégorie (Depuis l'arrivée)"
    );
    let state = &harness.states.servers[&A];
    let categories = state.categories().to_vec();
    let mut channels = state.channels().to_vec();
    for info in &mut channels {
        info.category_id = None;
    }
    harness.message(
        A,
        ServerMessage::LayoutChanged {
            categories,
            channels,
        },
    );
    assert_eq!(place(&due(&mut harness)), Some(scope));
    let mut settings = all_from(SettingsScope::Server);
    settings.history = follows(HistoryMode::Full, SettingsScope::Server);
    answer(&mut harness, scope, &settings);
    assert_eq!(first(&mut harness).label, "Comme le serveur (Complet)");
    assert_eq!(shown(&harness).place, "Canal vocal · Hors catégorie");
}

/// What I change is read as soon as the server has applied it, without a
/// pause; refused, nothing is undone on screen and the refusal is said.
#[test]
fn a_change_is_read_back_at_once() {
    let scope = of_category(JEUX);
    let mut harness = opened(scope, &all_from(SettingsScope::Server));
    let history = others(&mut harness).swap_remove(0);
    let commands = harness.choose(&history.select, "Complet");
    let [Command::Request { purpose, .. }] = &commands[..] else {
        panic!("one change expected, got {commands:?}");
    };
    assert!(purpose.wants_ack(), "or nothing would be read back");
    let states = &harness.states;
    let applied = harness
        .model
        .request_answered(A, purpose.clone(), Ok(()), states);
    assert_eq!(place(&applied), Some(scope));
}

/// The server could not answer: it is said, then asked again later; cut, it is
/// asked again without a word. Read once, the values stay.
#[test]
fn a_failed_reading_is_said_and_tried_again() {
    let scope = SettingsScope::Server;
    let mut harness = tab();
    let (ticket, _) = asked(&open(&mut harness, scope)).expect("read");
    refuse(&mut harness, ticket, RequestError::Interrupted);
    let reading = Err("Lecture des réglages…".to_owned());
    assert_eq!(shown(&harness).content, reading);
    let (ticket, _) = asked(&due(&mut harness)).expect("again");
    let error = || RequestError::Rejected(ErrorCode::Internal);
    refuse(&mut harness, ticket, error());
    let said = shown(&harness).content.expect_err("said");
    assert!(
        said.starts_with("Les réglages n'ont pas pu être lus : "),
        "{said}"
    );
    let (ticket, _) = asked(&due(&mut harness)).expect("again");
    answer(&mut harness, scope, &all_set(false));
    refuse(&mut harness, ticket, error());
    assert!(shown(&harness).content.is_ok(), "an old refusal");
}

/// While the server is away nothing is sent, and the two parts still open;
/// back, the settings are read again.
#[test]
fn the_settings_are_read_again_after_a_cut() {
    let scope = of_category(JEUX);
    let mut harness = opened(scope, &all_from(SettingsScope::Server));
    let away = ServerEventKind::Status(ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    });
    harness.event(A, away);
    let value = SettingValue::History {
        history: HistoryMode::Full,
    };
    let change = act(AdminChannelIntent::Set(scope, value));
    assert!(harness.intent(change).is_empty());
    assert_eq!(others(&mut harness).len(), 5, "the other part");
    let back = harness.event(A, ServerEventKind::Synchronized);
    assert_eq!(place(&back), Some(scope));
}

/// F583, F601: the settings go with their category, and with my role; those of
/// the server stay whatever the list becomes.
#[test]
fn the_settings_go_with_their_place() {
    let gone = |scope| {
        let mut harness = opened(scope, &all_from(SettingsScope::Server));
        let history = others(&mut harness).swap_remove(0);
        harness.intent(history.select.opening().unwrap());
        layout(&mut harness, |categories, channels| {
            categories.clear();
            for info in channels {
                info.category_id = None;
            }
        });
        let open = panel(&harness).channels.settings.is_some();
        assert_eq!(harness.view().open_select.is_some(), open);
        !open
    };
    assert!(gone(of_category(JEUX)));
    assert!(!gone(SettingsScope::Server));
    for scope in levels() {
        let mut harness = opened(scope, &all_from(SettingsScope::Server));
        left_with(
            &mut harness,
            &[disvoice_protocol::ServerRight::ManageChannels],
        );
        let view = panel(&harness).channels;
        assert!(view.settings.is_none() && view.all.is_none());
        let mut groups = view.groups.iter();
        assert!(groups.all(|group| group.category.as_ref().is_none_or(|row| row.gear.is_none())));
        assert!(open(&mut harness, scope).is_empty(), "nor opened again");
        assert!(panel(&harness).channels.settings.is_none());
    }
}
