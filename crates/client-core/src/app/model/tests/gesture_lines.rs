//! What goes in two presses outside the "Channels" and "GIF" tabs of the
//! administration (F569, F570), one line of the specification at a time: one press sends nothing, the second
//! one sends once, and nothing goes once it was given up or is gone.

mod table;
mod tabs;

use std::time::Duration;

use table::{bob_card, lines};

use super::member_card::SERVER;
use super::member_card_admin::admin;
use super::storage::advance;
use super::{Harness, profile_autosave, profile_page, themes};
use crate::app::arming::ArmTarget;
use crate::app::command::Command;
use crate::app::intent::{
    GestureIntent, Intent, ServerPhotoIntent, SettingsTab, ShortcutAction, ShortcutLine,
};
use crate::app::view::ConfirmView;
use crate::app::view::on_screen::TabGround;

/// One press on what `target` takes away.
pub(super) fn press(harness: &mut Harness, target: &ArmTarget) -> Vec<Command> {
    harness.intent(Intent::Gesture(GestureIntent::Arm(target.clone())))
}

pub(super) fn wait(harness: &mut Harness, millis: u64) {
    advance(harness, Duration::from_millis(millis));
}

/// Both presses on `shown`: the first one and a double click send nothing, the
/// commands are those of the second one, 500 ms later.
pub(super) fn press_twice(harness: &mut Harness, shown: &ConfirmView) -> Vec<Command> {
    wait(harness, 0);
    assert!(!shown.armed, "at rest");
    assert!(press(harness, &shown.target).is_empty());
    assert!(harness.view().confirming, "{:?} waits", shown.target);
    wait(harness, 499);
    assert!(press(harness, &shown.target).is_empty());
    wait(harness, 1);
    let commands = press(harness, &shown.target);
    assert!(!harness.view().confirming);
    commands
}

/// F569, F570: one press sends nothing and only changes the text; the second
/// one sends once. A menu is open in between, and closes at the end.
#[test]
fn one_press_sends_nothing_and_the_second_sends_once() {
    for line in lines() {
        let name = line.name;
        let mut harness = (line.ready)();
        wait(&mut harness, 0);
        let rest = (line.shown)(&harness).unwrap_or_else(|| panic!("{name}: not offered"));
        assert!(!rest.armed && !rest.hint.is_empty(), "{name}");
        assert!(harness.view().tab_moves(), "{name}: out of reach (F572)");
        assert!(press(&mut harness, &rest.target).is_empty(), "{name}");
        let armed = (line.shown)(&harness).unwrap_or_else(|| panic!("{name}: closed"));
        assert_eq!((armed.armed, armed.text()), (true, line.question), "{name}");
        wait(&mut harness, 499);
        assert!(
            press(&mut harness, &rest.target).is_empty(),
            "{name}: too soon"
        );
        wait(&mut harness, 1);
        let commands = press(&mut harness, &rest.target);
        let gone = commands.iter().filter(|command| (line.goes)(command));
        assert_eq!(gone.count(), 1, "{name}: {commands:?}");
        assert!(!harness.view().confirming, "{name}");
        if line.in_menu {
            assert_eq!((line.shown)(&harness), None, "{name}: menu closed");
        }
        // The key held, or one press too many.
        let again = press(&mut harness, &rest.target);
        assert!(!again.iter().any(line.goes), "{name}: {again:?}");
    }
}

/// A way of giving up what waits.
type GiveUp = fn(&mut Harness, &ArmTarget);

/// F569: Escape, a press elsewhere and 4 s put it back to normal, close
/// nothing, and the next press is a first one.
#[test]
fn what_was_given_up_is_pressed_twice_again() {
    let ways: [(&str, GiveUp); 3] = [
        ("Escape", |harness, _| {
            harness.intent(Intent::Cancel);
        }),
        ("elsewhere", |harness, target| {
            harness.intent(Intent::Gesture(GestureIntent::Disarm(target.clone())));
        }),
        ("4 s", |harness, _| wait(harness, 4_000)),
    ];
    for line in lines() {
        for (way, give_up) in ways {
            let name = format!("{}, {way}", line.name);
            let mut harness = (line.ready)();
            wait(&mut harness, 0);
            let rest = (line.shown)(&harness).expect("offered");
            press(&mut harness, &rest.target);
            give_up(&mut harness, &rest.target);
            assert_eq!((line.shown)(&harness).as_ref(), Some(&rest), "{name}");
            wait(&mut harness, 1_000);
            assert!(press(&mut harness, &rest.target).is_empty(), "{name}");
            assert!(harness.view().confirming, "{name}");
        }
    }
}

/// F569: gone, replaced by another, or no longer mine to take away: nothing
/// waits, and what was asked about is not what goes.
#[test]
fn what_is_gone_waits_no_more() {
    for line in lines() {
        let name = line.name;
        let mut harness = (line.ready)();
        wait(&mut harness, 0);
        let target = (line.shown)(&harness).expect("offered").target;
        press(&mut harness, &target);
        (line.gone)(&mut harness);
        assert!(!harness.view().confirming, "{name}");
        wait(&mut harness, 500);
        assert!(press(&mut harness, &target).is_empty(), "{name}");
        assert!(!harness.view().confirming, "{name}: nothing to ask about");
    }
}

/// F569: another action of mine, a tab of the settings left, gives it up.
#[test]
fn a_tab_left_keeps_nothing_armed() {
    for ready in [profile_autosave::with_photo, themes::with_a_theme] {
        let mut harness = ready();
        let photo = |harness: &Harness| profile_page::mine(harness).photo?.remove;
        let shown = if harness.model.removable_photo(&harness.states).is_some() {
            photo(&harness)
        } else {
            themes::tab(&harness).imported[0].remove.clone()
        };
        press(&mut harness, &shown.expect("offered").target);
        assert!(harness.view().confirming);
        harness.intent(Intent::ShowSettingsTab(SettingsTab::Audio));
        assert_eq!(harness.model.arming_ends_in(), None);
    }
}

/// F572: Tab stays on the card and in the dialog of the picture, and reaches
/// the crosses of the shortcuts, but not while a key is awaited there.
#[test]
fn tab_reaches_what_takes_away() {
    let ground = |harness: &Harness| harness.view().tab_stays_in();
    assert_eq!(ground(&bob_card()), Some(TabGround::Card));
    let mut harness = admin();
    harness.intent(Intent::ServerPhoto(ServerPhotoIntent::Open(SERVER)));
    assert_eq!(ground(&harness), Some(TabGround::ServerPhoto));
    harness.intent(Intent::Cancel);
    harness.intent(Intent::OpenSettings);
    assert_eq!(ground(&harness), None, "nothing to reach there");
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Shortcuts));
    assert_eq!(ground(&harness), Some(TabGround::Settings));
    harness.intent(Intent::EditShortcut(ShortcutLine::Toggle(
        ShortcutAction::ToggleMic,
    )));
    assert!(harness.view().captures_input());
    assert_eq!(ground(&harness), None);
    assert!(!harness.view().tab_moves());
}
