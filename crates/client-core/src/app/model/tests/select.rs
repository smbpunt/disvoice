//! Dropdown (F484): opening on the current value, choice by click or Enter,
//! closing without effect, arrows, empty list, current value out of the
//! list, Escape before everything else, one list at a time.

use crate::state::Role;
use disvoice_protocol::ErrorCode;

use super::{BOB, Harness, open_card};
use crate::app::intent::{
    FilesIntent, Intent, PictureIntent, ProfileIntent, SelectId, SelectIntent,
};
use crate::app::interface_prefs::ThemeChoice;
use crate::app::view::{ModalView, OpenSelectView, SelectView};
use crate::servers::{ConnectionStatus, ServerEventKind, ServerId, StopReason};

const THEMES: [ThemeChoice; 3] = [ThemeChoice::System, ThemeChoice::Light, ThemeChoice::Dark];

/// "Appearance" tab, where a theme can be chosen; the current one is
/// `current`.
fn settings(current: ThemeChoice) -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(crate::app::SettingsTab::Appearance));
    harness.intent(Intent::SetTheme(current));
    harness
}

/// Dropdown `id` of the theme, offering `values`.
fn offering(harness: &Harness, id: &'static str, values: &[ThemeChoice]) -> SelectView {
    harness.model.select(
        SelectId::new(id),
        "Theme",
        &theme(harness),
        values.iter().copied(),
        |theme| format!("{theme:?}"),
        Intent::SetTheme,
    )
}

fn view(harness: &Harness) -> SelectView {
    offering(harness, "theme", &THEMES)
}

fn theme(harness: &Harness) -> ThemeChoice {
    harness.model.interface.theme
}

fn open(harness: &mut Harness) {
    let opening = view(harness).opening().expect("something to choose");
    harness.intent(opening);
}

fn act(harness: &mut Harness, action: SelectIntent) -> usize {
    harness.intent(Intent::Select(action)).len()
}

/// Highlighted place of the open list.
fn highlighted(harness: &Harness) -> Option<usize> {
    view(harness).open.expect("open").highlighted
}

fn settings_open(harness: &Harness) -> bool {
    matches!(harness.view().modal, Some(ModalView::Settings(_)))
}

/// F484: closed, the dropdown shows its value; a click opens it with that
/// value ticked and highlighted, and the list takes the keyboard.
#[test]
fn a_click_opens_the_list_on_the_current_value() {
    let mut harness = settings(ThemeChoice::Light);
    assert_eq!(harness.view().open_select, None);
    let closed = view(&harness);
    assert_eq!((closed.value.as_str(), closed.open), ("Light", None));
    open(&mut harness);
    let shown = view(&harness);
    let ticked: Vec<bool> = shown.options.iter().map(|option| option.chosen).collect();
    assert_eq!(ticked, [false, true, false]);
    let number = harness.view().open_select.expect("keyboard for the list");
    let highlighted = Some(1);
    assert_eq!(
        shown.open,
        Some(OpenSelectView {
            number,
            highlighted
        })
    );
}

/// F484: a click on a value sends exactly its action, and closes the list.
#[test]
fn a_click_on_a_value_chooses_it() {
    let mut harness = settings(ThemeChoice::Light);
    let mut direct = settings(ThemeChoice::Light);
    open(&mut harness);
    let sent = harness.intent(Intent::Select(SelectIntent::Choose(2)));
    let expected = direct.intent(Intent::SetTheme(ThemeChoice::Dark));
    assert!(!sent.is_empty());
    assert_eq!(format!("{sent:?}"), format!("{expected:?}"));
    assert_eq!(theme(&harness), ThemeChoice::Dark);
    assert_eq!(view(&harness).open, None);
    assert_eq!(harness.view().open_select, None);
}

/// F484: a click outside, Escape, or the current value again close the list
/// and change nothing.
#[test]
fn closing_changes_nothing() {
    for closing in [
        Intent::Select(SelectIntent::Close),
        Intent::Cancel,
        Intent::Select(SelectIntent::Choose(1)),
    ] {
        let mut harness = settings(ThemeChoice::Light);
        open(&mut harness);
        act(&mut harness, SelectIntent::Next);
        assert!(harness.intent(closing.clone()).is_empty(), "{closing:?}");
        assert_eq!(theme(&harness), ThemeChoice::Light);
        assert_eq!(harness.view().open_select, None);
        assert!(settings_open(&harness), "{closing:?}");
    }
}

/// F484: the arrows move the highlight without leaving the list, the
/// pointer moves it too, and Enter chooses.
#[test]
fn the_keyboard_moves_and_chooses() {
    let mut harness = settings(ThemeChoice::Light);
    open(&mut harness);
    for (action, place) in [
        (SelectIntent::Next, 2),
        (SelectIntent::Next, 2),
        (SelectIntent::Highlight(0), 0),
        (SelectIntent::Highlight(9), 0),
        (SelectIntent::Previous, 0),
        (SelectIntent::Next, 1),
        (SelectIntent::Next, 2),
    ] {
        act(&mut harness, action.clone());
        assert_eq!(highlighted(&harness), Some(place), "{action:?}");
        assert_eq!(theme(&harness), ThemeChoice::Light);
    }
    act(&mut harness, SelectIntent::Confirm);
    assert_eq!(theme(&harness), ThemeChoice::Dark);
    assert_eq!(harness.view().open_select, None);
    // Closed, the keys of the list do nothing.
    act(&mut harness, SelectIntent::Previous);
    act(&mut harness, SelectIntent::Confirm);
    assert_eq!(theme(&harness), ThemeChoice::Dark);
}

/// F484: a list without a value shows the current one and does not open.
#[test]
fn an_empty_list_does_not_open() {
    let mut harness = settings(ThemeChoice::Light);
    let empty = offering(&harness, "theme", &[]);
    assert_eq!(empty.value, "Light");
    assert_eq!(empty.opening(), None);
    // The list became empty after it was drawn: it is not drawn open.
    open(&mut harness);
    assert_eq!(offering(&harness, "theme", &[]).open, None);
}

/// F484: a current value out of the list stays shown and unchanged; nothing
/// is ticked, Enter alone chooses nothing, and the arrows enter the list by
/// its ends.
#[test]
fn a_current_value_out_of_the_list_is_kept() {
    let others = [ThemeChoice::System, ThemeChoice::Dark];
    for (arrow, place) in [(SelectIntent::Next, 0), (SelectIntent::Previous, 1)] {
        let mut harness = settings(ThemeChoice::Light);
        let shown = offering(&harness, "theme", &others);
        assert_eq!(shown.value, "Light");
        assert!(shown.options.iter().all(|option| !option.chosen));
        harness.intent(shown.opening().expect("two values"));
        assert_eq!(act(&mut harness, SelectIntent::Confirm), 0);
        assert_eq!(theme(&harness), ThemeChoice::Light);
        let open = offering(&harness, "theme", &others).open;
        assert_eq!(open.map(|open| open.highlighted), Some(None));
        act(&mut harness, arrow);
        let open = offering(&harness, "theme", &others).open;
        assert_eq!(open.map(|open| open.highlighted), Some(Some(place)));
        harness.intent(Intent::Cancel);
        assert_eq!(offering(&harness, "theme", &others).value, "Light");
    }
}

/// F484: Escape closes the dropdown before any panel; a second one closes
/// the panel.
#[test]
fn escape_closes_the_dropdown_first() {
    let mut harness = settings(ThemeChoice::Light);
    open(&mut harness);
    harness.intent(Intent::Cancel);
    assert_eq!(harness.view().open_select, None);
    assert!(settings_open(&harness));
    harness.intent(Intent::Cancel);
    assert_eq!(harness.view().modal, None);
}

/// F484: one list at a time: another dropdown, or the status menu, takes the
/// place of the open one.
#[test]
fn one_dropdown_is_open_at_a_time() {
    let mut harness = settings(ThemeChoice::Light);
    open(&mut harness);
    let first = harness.view().open_select;
    let other = offering(&harness, "other", &THEMES).opening();
    harness.intent(other.expect("three values"));
    assert_eq!(view(&harness).open, None);
    assert!(offering(&harness, "other", &THEMES).open.is_some());
    assert_ne!(harness.view().open_select, first);

    harness.intent(Intent::Cancel);
    harness.intent(Intent::Cancel);
    harness.intent(Intent::Profile(ProfileIntent::ToggleStatusMenu));
    open(&mut harness);
    assert_eq!(harness.server_view().status_menu.choices, None);
    harness.intent(Intent::Profile(ProfileIntent::ToggleStatusMenu));
    assert_eq!(harness.view().open_select, None);
}

/// F484: a list whose values changed since it opened is not drawn open: a
/// click cannot choose something else than what it shows.
#[test]
fn a_list_that_changed_is_closed() {
    let mut harness = settings(ThemeChoice::Light);
    open(&mut harness);
    let shorter = [ThemeChoice::Light, ThemeChoice::Dark];
    assert_eq!(offering(&harness, "theme", &shorter).open, None);
    assert!(view(&harness).open.is_some());
}

/// F484: what is not a gesture leaves the list open; a window or a panel
/// that comes over it, even from a server, closes it.
#[test]
fn a_window_over_the_dropdown_closes_it() {
    let mut harness = settings(ThemeChoice::Light);
    open(&mut harness);
    harness.intent(Intent::SystemAppearance(crate::app::Appearance::Light));
    let gif = disvoice_protocol::FileId::new(1).expect("file");
    let hover = FilesIntent::Pictures(PictureIntent::Hover(gif));
    harness.intent(Intent::Files(hover));
    assert!(harness.view().open_select.is_some());
    let refused = StopReason::Refused(ErrorCode::PasswordRequired);
    let status = ServerEventKind::Status(ConnectionStatus::Stopped(refused));
    harness.event(ServerId(1), status);
    assert!(matches!(harness.view().modal, Some(ModalView::Password(_))));
    assert_eq!(harness.view().open_select, None);

    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    open(&mut harness);
    harness.intent(open_card(BOB));
    assert_eq!(harness.view().open_select, None);
}

/// F484: a click sent just before a window came over the dropdown does not
/// open it there, above the window and with its keyboard.
#[test]
fn a_dropdown_does_not_open_under_a_window() {
    let mut harness = settings(ThemeChoice::Light);
    let late = view(&harness).opening().expect("three values");
    let refused = StopReason::Refused(ErrorCode::PasswordRequired);
    let status = ServerEventKind::Status(ConnectionStatus::Stopped(refused));
    harness.event(ServerId(1), status);
    harness.intent(late);
    assert_eq!(harness.view().open_select, None);
}
