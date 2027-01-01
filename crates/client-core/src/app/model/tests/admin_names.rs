//! Pencil and trash of the categories and of the channels (F568, F569, F573,
//! F574), in the "Channels" tab.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{
    CategoryId, CategoryName, ChannelName, ClientMessage, ErrorCode, ServerMessage,
};

use super::admin_channels::{act, layout, open_settings, rows};
use super::admin_page_escape::{page, to_another_tab_and_back};
use super::storage::{A, TestClock, advance, panel};
use super::{BOB, DISCUSSION, Harness, SALON, channel, open_card};
use crate::app::arming::ArmTarget;
use crate::app::command::{Command, Purpose};
use crate::app::inline_edit::EditTarget;
use crate::app::intent::{
    AdminChannelIntent, AdminIntent, AdminTab, AdminTarget, Field, GestureIntent, Intent,
};
use crate::app::view::{AdminView, NameView};
use crate::servers::{ConnectionStatus, RequestError, ServerEventKind};

const JEUX: fn() -> AdminTarget = || AdminTarget::Category(CategoryId::new(1).unwrap());
const TALK: fn() -> AdminTarget = || AdminTarget::Channel(channel(DISCUSSION));

fn tab() -> Harness {
    let mut harness = page(AdminTab::Channels);
    harness.model.storage.clock = Arc::new(TestClock::stopped());
    harness
}

fn pencil(harness: &mut Harness, place: AdminTarget) {
    let edit = GestureIntent::EditName(EditTarget::Place(A, place));
    harness.intent(Intent::Gesture(edit));
}

fn typing(place: AdminTarget, name: &str) -> Harness {
    let mut harness = tab();
    pencil(&mut harness, place);
    harness.intent(Intent::Edit(Field::Rename, name.into()));
    harness
}

fn enter(harness: &mut Harness) -> Vec<Command> {
    harness.intent(Intent::Submit(Field::Rename))
}

/// The requests that left, with what each is for.
fn sent(commands: &[Command]) -> Vec<(ClientMessage, Purpose)> {
    let requests = commands.iter().filter_map(|command| match command {
        Command::Request {
            server: A,
            message,
            purpose,
        } => Some((message.clone(), purpose.clone())),
        _ => None,
    });
    requests.collect()
}

fn names(view: &AdminView) -> Vec<&NameView> {
    let categories = view.channels.groups.iter();
    let categories = categories.filter_map(|group| Some(&group.category.as_ref()?.name));
    let channels = rows(view).into_iter().map(|row| &row.name);
    categories.chain(channels).collect()
}

/// The name whose field is open.
fn edited(harness: &Harness) -> Option<String> {
    let view = panel(harness);
    let mut open = names(&view)
        .into_iter()
        .filter(|name| name.editing.is_some());
    let name = open.next().map(|name| name.text.clone());
    assert!(open.next().is_none(), "one field only");
    name
}

/// F573, F574: the pencil opens the name of a channel or of a category, and
/// Enter sends it; the field closes with the answer of the server.
#[test]
fn a_channel_and_a_category_are_renamed() {
    for (place, old) in [(TALK(), "discussion"), (JEUX(), "Jeux")] {
        let mut harness = typing(place, " Raids ");
        assert_eq!(edited(&harness).as_deref(), Some(old));
        let commands = enter(&mut harness);
        let mut requests = sent(&commands);
        assert_eq!(requests.len(), 1, "{commands:?}");
        let (message, purpose) = requests.remove(0);
        let expected = match place {
            AdminTarget::Channel(channel_id) => ClientMessage::RenameChannel {
                channel_id,
                name: ChannelName::new("Raids").unwrap(),
            },
            AdminTarget::Category(category_id) => ClientMessage::RenameCategory {
                category_id,
                name: CategoryName::new("Raids").unwrap(),
            },
        };
        assert_eq!(message, expected);
        assert!(edited(&harness).is_some(), "until the answer");
        harness
            .model
            .request_answered(A, purpose, Ok(()), &harness.states);
        assert_eq!(edited(&harness), None);
    }
}

/// F568: a name the protocol refuses stays in its field with the rule; the
/// refusal of the server too, or in the banner once the field is gone.
#[test]
fn a_refused_name_says_why() {
    let mut harness = typing(TALK(), "  ");
    assert!(sent(&enter(&mut harness)).is_empty());
    let why = |harness: &Harness| {
        let view = panel(harness);
        let open = names(&view)
            .into_iter()
            .find_map(|name| name.editing.clone());
        open.and_then(|field| field.error)
    };
    assert_eq!(
        why(&harness).as_deref(),
        Some("Le nom fait de 1 à 64 caractères, sur une ligne")
    );
    for closed in [false, true] {
        let mut harness = typing(TALK(), "raid");
        let (_, purpose) = sent(&enter(&mut harness)).remove(0);
        if closed {
            harness.intent(Intent::Cancel);
        }
        let refused = Err(RequestError::Rejected(ErrorCode::Forbidden));
        harness
            .model
            .request_answered(A, purpose, refused, &harness.states);
        assert_eq!(why(&harness).is_some(), !closed);
        let said = harness.view().said().map(str::to_owned);
        assert_eq!(said.is_some(), closed);
        assert!(said.is_none_or(|said| said.starts_with("Renommage : ")));
        assert_eq!(panel(&harness).error, None);
    }
}

/// F568: another tab saves what was typed, as a press elsewhere; a card over
/// the page too.
#[test]
fn a_row_that_leaves_the_screen_saves_its_name() {
    let mut harness = typing(TALK(), "raid");
    let tab = AdminIntent::ShowTab(AdminTab::Members);
    let commands = harness.intent(Intent::Admin(tab));
    assert_eq!(sent(&commands).len(), 1, "{commands:?}");
    assert!(harness.view().renaming.is_none());
    let mut harness = typing(TALK(), "raid");
    assert_eq!(sent(&harness.intent(open_card(BOB))).len(), 1);
}

/// F579, X174: the connection cut, the field and its text stay, and nothing
/// leaves; back, Enter sends the name.
#[test]
fn a_cut_connection_keeps_the_field() {
    let mut harness = typing(TALK(), "raid");
    let status = |status| ServerEventKind::Status(status);
    harness.event(A, status(ConnectionStatus::Connecting));
    let leave = GestureIntent::LeaveName(EditTarget::Place(A, TALK()));
    for action in [Intent::Submit(Field::Rename), Intent::Gesture(leave)] {
        assert!(sent(&harness.intent(action)).is_empty());
        let text = harness.view().renaming.expect("the field").field.text;
        assert_eq!(text, "raid");
    }
    harness.event(A, status(ConnectionStatus::Connected));
    assert_eq!(sent(&enter(&mut harness)).len(), 1);
}

/// F568, F579: left while the server is away, the name cannot go: it is said.
/// Nothing is when nothing was changed.
#[test]
fn a_name_that_could_not_leave_is_said() {
    let tab = || Intent::Admin(AdminIntent::ShowTab(AdminTab::Members));
    for (name, said) in [("raid", true), ("discussion", false)] {
        let mut harness = typing(TALK(), name);
        harness.event(A, ServerEventKind::Status(ConnectionStatus::Connecting));
        assert!(sent(&harness.intent(tab())).is_empty());
        let unsaved = "Serveur injoignable : le nouveau nom n'a pas été enregistré.";
        assert_eq!(harness.view().said(), said.then_some(unsaved));
    }
    let mut harness = typing(TALK(), "raid");
    harness.intent(tab());
    assert_eq!(harness.view().said(), None, "it left");
}

/// F568: deleted while it is renamed, the field closes and the banner says so.
#[test]
fn a_gone_channel_closes_its_field() {
    let mut harness = typing(TALK(), "raid");
    layout(&mut harness, |_, channels| {
        channels.retain(|info| info.id != channel(DISCUSSION));
    });
    assert!(harness.view().renaming.is_none());
    assert_eq!(
        harness.view().said(),
        Some("Ce que vous renommiez n'existe plus : rien n'a été enregistré.")
    );
}

fn press(harness: &mut Harness, place: AdminTarget) -> Vec<Command> {
    let target = ArmTarget::Place(A, place);
    harness.intent(Intent::Gesture(GestureIntent::Arm(target)))
}

/// What waits for its second press.
fn armed(harness: &Harness) -> usize {
    let view = panel(harness);
    let categories = view.channels.groups.iter();
    let categories = categories.filter_map(|group| Some(&group.category.as_ref()?.delete));
    let channels = rows(&view).into_iter().map(|row| &row.delete);
    let all = categories.chain(channels);
    all.filter(|trash| trash.armed).count()
}

/// F569, F574: the first press sends nothing, nor a double click; the second
/// one deletes.
#[test]
fn the_second_press_deletes() {
    let category_id = CategoryId::new(1).unwrap();
    let channel_id = channel(DISCUSSION);
    for (place, expected) in [
        (
            JEUX(),
            ClientMessage::DeleteCategory {
                category_id,
                confirmed: None,
            },
        ),
        (TALK(), ClientMessage::DeleteChannel { channel_id }),
    ] {
        let mut harness = tab();
        assert!(press(&mut harness, place).is_empty());
        assert!(press(&mut harness, place).is_empty(), "a double click");
        assert_eq!(armed(&harness), 1);
        advance(&mut harness, Duration::from_millis(500));
        let commands = press(&mut harness, place);
        assert_eq!(sent(&commands).remove(0).0, expected);
        assert_eq!(armed(&harness), 0);
    }
}

/// F569: another admin deleted it first: not an error. Any other refusal is.
#[test]
fn already_deleted_is_no_error() {
    for (code, said) in [(ErrorCode::NotFound, false), (ErrorCode::Forbidden, true)] {
        for place in [TALK(), JEUX()] {
            let mut harness = tab();
            press(&mut harness, place);
            advance(&mut harness, Duration::from_millis(500));
            let (_, purpose) = sent(&press(&mut harness, place)).remove(0);
            let refused = Err(RequestError::Rejected(code.clone()));
            harness
                .model
                .request_answered(A, purpose, refused, &harness.states);
            assert_eq!(panel(&harness).error.is_some(), said);
        }
    }
}

/// F569, F579: another tab, a card, the cut or the end of the channel give up
/// what waits; while the server is away, nothing waits.
#[test]
fn what_waits_goes_with_the_screen() {
    let away = || ServerEventKind::Status(ConnectionStatus::Connecting);
    let leaves: [fn(&mut Harness); 3] = [
        to_another_tab_and_back,
        |harness| {
            harness.intent(open_card(BOB));
            harness.intent(Intent::Cancel);
        },
        |harness| {
            layout(harness, |_, channels| {
                channels.retain(|info| info.id != channel(DISCUSSION));
            });
        },
    ];
    for leave in leaves {
        let mut harness = tab();
        press(&mut harness, TALK());
        assert_eq!(armed(&harness), 1);
        leave(&mut harness);
        assert_eq!(armed(&harness), 0);
    }
    let mut harness = tab();
    press(&mut harness, TALK());
    harness.event(A, away());
    assert_eq!(armed(&harness), 0);
    press(&mut harness, TALK());
    assert_eq!(armed(&harness), 0);
}

/// F578: dropdown, field, what waits, then the settings, then the page.
#[test]
fn escape_goes_from_the_field_to_the_settings() {
    for new_category in [false, true] {
        let mut harness = tab();
        let history = open_settings(&mut harness, SALON).history;
        if new_category {
            harness.intent(act(AdminChannelIntent::NewCategory));
        } else {
            pencil(&mut harness, JEUX());
        }
        harness.intent(history.opening().expect("a choice"));
        press(&mut harness, TALK());
        let state = |harness: &Harness| {
            let field =
                harness.view().renaming.is_some() || panel(harness).channels.new_category.is_some();
            let settings = panel(harness).channels.settings.is_some();
            let list = harness.view().open_select.is_some();
            (list, field, armed(harness), settings)
        };
        assert_eq!(state(&harness), (true, true, 1, true));
        for left in [
            (false, true, 1, true),
            (false, false, 1, true),
            (false, false, 0, true),
            (false, false, 0, false),
        ] {
            harness.intent(Intent::Cancel);
            assert_eq!(state(&harness), left);
        }
        harness.intent(Intent::Cancel);
        assert!(harness.view().modal.is_none());
    }
}

/// The page closes with the role while a name is typed.
#[test]
fn the_field_leaves_with_the_page() {
    let mut harness = typing(TALK(), "raid");
    let member = super::alerts::role(super::ME, crate::state::Role::Member);
    let member: ServerMessage = member;
    harness.message(A, member);
    let view = harness.view();
    assert!(view.modal.is_none() && view.renaming.is_none());
}
