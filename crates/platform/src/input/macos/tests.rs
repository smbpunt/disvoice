use super::*;
use disvoice_client_core::{
    InputBinding, InputEvent, KeyName, MicKeys, ModifierKey, Modifiers, MouseButton, Shortcut,
    ShortcutAction, ShortcutLine,
};
use objc2_core_graphics::CGEventFlags;
use target::{Probe, Seen, decide, modifiers_of};

use super::super::layer::{KeyChars, Layer};

fn key(code: u16, down: bool) -> Seen {
    Seen::Key {
        code,
        down,
        held: Modifiers::NONE,
    }
}

const MIC: ShortcutLine = ShortcutLine::Toggle(ShortcutAction::ToggleMic);

/// Reduced QWERTY layout: "a" (code 0), "m" (code 46), "1"
/// and "!" (code 18).
fn qwerty() -> Vec<KeyChars> {
    [(0, 'a', 'A'), (46, 'm', 'M'), (18, '1', '!')]
        .into_iter()
        .map(|(code, base, shifted)| KeyChars {
            code,
            base: Some(base),
            shifted: Some(shifted),
        })
        .collect()
}

fn target(name: &str) -> MacTarget {
    MacTarget::of(&InputBinding::Key(KeyName::new(name).unwrap()), &qwerty()).unwrap()
}

fn event(target: &MacTarget, seen: Seen) -> Option<InputEvent> {
    decide(target, seen).map(|(event, _)| event)
}

#[test]
fn named_keys_follow_their_code() {
    let f13 = target("f13");
    assert_eq!(event(&f13, key(105, true)), Some(InputEvent::Pressed));
    assert_eq!(event(&f13, key(105, false)), Some(InputEvent::Released));
    assert_eq!(event(&f13, key(0, true)), None);
    assert_eq!(
        MacTarget::of(&InputBinding::Key(KeyName::new("f24").unwrap()), &qwerty()),
        Err(InputError::InvalidKey)
    );
}

/// Character key: its code comes from the active layout, without a prior
/// press; a character absent from the layout is refused.
#[test]
fn a_character_key_is_found_on_the_layout() {
    let a = target("a");
    assert_eq!(a, MacTarget::Keys(vec![(0, Layer::Base)]));
    assert_eq!(event(&a, key(0, true)), Some(InputEvent::Pressed));
    assert_eq!(event(&a, key(0, false)), Some(InputEvent::Released));
    assert_eq!(event(&a, key(12, true)), None);
    assert_eq!(target("!"), MacTarget::Keys(vec![(18, Layer::Shift)]));
    assert_eq!(
        MacTarget::of(&InputBinding::Key(KeyName::new("é").unwrap()), &qwerty()),
        Err(InputError::InvalidKey)
    );
}

/// The layout is read on the main thread; without an event loop
/// on it (the case in tests), it stays empty after the timeout, without
/// stopping the program. Real reading is tried by hand.
#[test]
fn the_layout_waits_for_the_main_thread() {
    assert!(layout::current().is_empty());
}

#[test]
fn modifiers_and_mouse_buttons() {
    let shift = target("shift");
    let with = Seen::Flags(CGEventFlags::MaskShift | CGEventFlags::MaskCommand);
    assert_eq!(event(&shift, with), Some(InputEvent::Pressed));
    let without = Seen::Flags(CGEventFlags::MaskCommand);
    assert_eq!(event(&shift, without), Some(InputEvent::Released));

    let back = MacTarget::of(&InputBinding::Mouse(MouseButton::Back), &[]).unwrap();
    let press = Seen::Mouse {
        button: 3,
        down: true,
        held: Modifiers::NONE,
    };
    assert_eq!(event(&back, press), Some(InputEvent::Pressed));
    let other = Seen::Mouse {
        button: 4,
        down: true,
        held: Modifiers::NONE,
    };
    assert_eq!(event(&back, other), None);
    assert!(!back.needs_permission() && shift.needs_permission());
}

/// `InputListener` contract: tap lost, key released.
#[test]
fn a_lost_tap_releases_the_key() {
    assert_eq!(
        event(&target("f13"), Seen::Lost),
        Some(InputEvent::Released)
    );
}

/// The loop thread starts and stops; without a followed key, nothing
/// is written. Real listening to a key requires the system's
/// permission: it is tried by hand.
#[test]
fn the_listener_starts_and_stops_without_watching() {
    let mut listener = MacInput::start().unwrap();
    listener.unwatch();
    drop(listener);
}

/// Following a mouse button does not require input monitoring,
/// but the system may refuse the tap: both outcomes are accepted,
/// never a panic. Real clicks are tried by hand.
#[test]
fn watching_a_mouse_button_creates_a_tap_or_reports_the_refusal() {
    let mut listener = MacInput::start().unwrap();
    let keys = MicKeys::new();
    let key = keys.push_to_talk.clone();
    let (sink, _hits) = InputSink::new(keys);
    let list = WatchList {
        push_to_talk: Some(InputBinding::Mouse(MouseButton::Back)),
        ..WatchList::default()
    };
    let refusals = listener.watch(&list, sink);
    assert!(
        matches!(
            refusals.as_slice(),
            [] | [(ShortcutLine::PushToTalk, InputError::PermissionDenied)]
        ),
        "{refusals:?}"
    );
    key.apply(InputEvent::Pressed);
    listener.unwatch();
    if refusals.is_empty() {
        assert!(!key.is_down(), "released on stop");
    }
}

fn context(target: MacTarget, keys: &MicKeys) -> TapContext {
    let (sink, _hits) = InputSink::new(keys.clone());
    TapContext::new(
        vec![TapEntry::new(ShortcutLine::PushToTalk, target, None)],
        sink,
    )
}

/// End of the tap: "released", then nothing is written anymore (`InputListener`
/// contract).
#[test]
fn stopping_releases_then_writes_nothing() {
    let keys = MicKeys::new();
    let state = keys.push_to_talk.clone();
    let tap = context(target("f13"), &keys);
    tap.handle(key(105, true));
    assert!(state.is_down());
    tap.release();
    assert!(!state.is_down(), "released on stop");
    tap.handle(key(105, true));
    assert!(!state.is_down(), "nothing after stop");
}

/// Safety net: a held key that the real state no longer sees as pressed
/// is released (here F13, which nobody holds during the tests).
#[test]
fn the_check_releases_a_key_no_longer_down() {
    let keys = MicKeys::new();
    let key = keys.push_to_talk.clone();
    let tap = context(target("f13"), &keys);
    key.apply(InputEvent::Pressed);
    tap.check();
    assert!(!key.is_down());
}

/// What the safety net reads again, depending on the target.
#[test]
fn the_probe_follows_the_target() {
    assert_eq!(target("f13").probe(), Probe::Keys(vec![105]));
    assert_eq!(target("a").probe(), Probe::Keys(vec![0]));
    assert_eq!(
        target("shift").probe(),
        Probe::Flag(CGEventFlags::MaskShift)
    );
    let back = MacTarget::of(&InputBinding::Mouse(MouseButton::Back), &[]).unwrap();
    assert_eq!(back.probe(), Probe::Button(3));
}

fn ctrl_shift() -> Modifiers {
    Modifiers::from_keys([ModifierKey::Control, ModifierKey::Shift])
}

fn pressed_with(code: u16, held: Modifiers) -> Seen {
    Seen::Key {
        code,
        down: true,
        held,
    }
}

/// F143: the event's flags give the held modifiers,
/// without caps lock or "fn".
#[test]
fn the_flags_give_the_held_modifiers() {
    let flags = CGEventFlags::MaskCommand
        | CGEventFlags::MaskShift
        | CGEventFlags::MaskAlphaShift
        | CGEventFlags::MaskSecondaryFn;
    assert_eq!(
        modifiers_of(flags),
        Modifiers::from_keys([ModifierKey::Command, ModifierKey::Shift])
    );
    assert_eq!(modifiers_of(CGEventFlags::empty()), Modifiers::NONE);
}

/// F145: the push-to-talk key and a shortcut are followed by the
/// same tap; the shortcut counts from the first press, with exactly
/// its modifiers, once per press, and push-to-talk ignores
/// modifiers as before.
#[test]
fn a_shortcut_and_the_key_share_one_tap() {
    let keys = MicKeys::new();
    let ptt = keys.push_to_talk.clone();
    let (sink, mut hits) = InputSink::new(keys);
    let m = Shortcut::new(InputBinding::Key(KeyName::new("m").unwrap()), ctrl_shift()).unwrap();
    let tap = TapContext::new(
        vec![
            TapEntry::new(ShortcutLine::PushToTalk, target("f13"), None),
            TapEntry::new(
                MIC,
                MacTarget::of(m.key(), &qwerty()).unwrap(),
                Some(m.modifiers()),
            ),
        ],
        sink,
    );
    // "m" without modifier: no press.
    tap.handle(pressed_with(46, Modifiers::NONE));
    tap.handle(key(46, false));
    assert!(hits.try_recv().is_err());
    // Ctrl+Shift+M, repeated by the keyboard: a single press.
    for _ in 0..3 {
        tap.handle(pressed_with(46, ctrl_shift()));
    }
    assert_eq!(hits.try_recv(), Ok(ShortcutAction::ToggleMic));
    assert!(hits.try_recv().is_err());
    tap.handle(key(46, false));
    // Push-to-talk with held modifiers: pressed.
    tap.handle(pressed_with(105, ctrl_shift()));
    assert!(ptt.is_down());
    tap.release();
    assert!(!ptt.is_down());
}

/// F143: Ctrl or Option on a letter works from the first press, without
/// the letter having been typed alone beforehand.
#[test]
fn control_and_option_on_a_letter_work_on_the_first_press() {
    let (sink, mut hits) = InputSink::new(MicKeys::new());
    let ctrl_alt = Modifiers::from_keys([ModifierKey::Control, ModifierKey::Alt]);
    let tap = TapContext::new(vec![TapEntry::new(MIC, target("m"), Some(ctrl_alt))], sink);
    tap.handle(pressed_with(46, ctrl_alt));
    assert_eq!(hits.try_recv(), Ok(ShortcutAction::ToggleMic));
}

/// F143, QWERTY: Ctrl+Shift+1, kept as "Ctrl+!" on capture, triggers
/// with Ctrl and Shift on key 1, not with Ctrl alone.
#[test]
fn a_shifted_character_needs_shift() {
    let (sink, mut hits) = InputSink::new(MicKeys::new());
    let ctrl = Modifiers::from_keys([ModifierKey::Control]);
    let tap = TapContext::new(vec![TapEntry::new(MIC, target("!"), Some(ctrl))], sink);
    tap.handle(pressed_with(18, ctrl));
    tap.handle(key(18, false));
    assert!(hits.try_recv().is_err(), "Ctrl+1 without Shift");
    tap.handle(pressed_with(18, ctrl_shift()));
    assert_eq!(hits.try_recv(), Ok(ShortcutAction::ToggleMic));
}
