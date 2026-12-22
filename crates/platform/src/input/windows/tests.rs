use super::*;
use disvoice_client_core::{
    InputBinding, KeyName, MicKeys, ModifierKey, MouseButton, Shortcut, ShortcutAction,
};
use disvoice_client_core::{InputEvent, Modifiers, ShortcutLine};
use target::{WinTarget, decide, modifiers_from, settle};

fn key(name: &str) -> WinTarget {
    WinTarget::of(&InputBinding::Key(KeyName::new(name).unwrap())).unwrap()
}

#[test]
fn keys_follow_their_virtual_code() {
    let f13 = key("f13");
    let press = Seen::Key {
        vk: 0x7C,
        down: true,
    };
    assert_eq!(decide(&f13, press), Some(InputEvent::Pressed));
    let release = Seen::Key {
        vk: 0x7C,
        down: false,
    };
    assert_eq!(decide(&f13, release), Some(InputEvent::Released));
    assert_eq!(
        decide(
            &f13,
            Seen::Key {
                vk: 0x41,
                down: true
            }
        ),
        None
    );
    let windows_key = key("cmd");
    assert_eq!(
        decide(
            &windows_key,
            Seen::Key {
                vk: 0x5C,
                down: true
            }
        ),
        Some(InputEvent::Pressed)
    );
}

#[test]
fn mouse_buttons_follow_their_flags() {
    let back = WinTarget::of(&InputBinding::Mouse(MouseButton::Back)).unwrap();
    assert_eq!(
        decide(&back, Seen::Mouse { flags: 0x0040 }),
        Some(InputEvent::Pressed)
    );
    assert_eq!(
        decide(&back, Seen::Mouse { flags: 0x0080 }),
        Some(InputEvent::Released)
    );
    assert_eq!(decide(&back, Seen::Mouse { flags: 0x0010 }), None);
}

/// The hidden window is created and stops; listening then stopping
/// releases the key. Real inputs are tried by hand.
#[test]
fn the_listener_watches_and_releases() {
    let mut listener = WindowsInput::start().unwrap();
    let keys = MicKeys::new();
    let key_state = keys.push_to_talk.clone();
    let (sink, _hits) = InputSink::new(keys);
    let list = WatchList {
        push_to_talk: Some(InputBinding::Mouse(MouseButton::Middle)),
        ..WatchList::default()
    };
    assert!(listener.watch(&list, sink.clone()).is_empty());
    key_state.apply(InputEvent::Pressed);
    listener.unwatch();
    assert!(!key_state.is_down(), "released on stop");
    // Listening stopped: nothing is written afterwards.
    key_state.apply(InputEvent::Pressed);
    listener.unwatch();
    assert!(key_state.is_down());
    key_state.apply(InputEvent::Released);
    let unknown = WatchList {
        push_to_talk: Some(InputBinding::Key(KeyName::new("f25").unwrap())),
        ..WatchList::default()
    };
    assert_eq!(
        listener.watch(&unknown, sink),
        vec![(ShortcutLine::PushToTalk, InputError::InvalidKey)]
    );
}

/// Ctrl, Alt and Shift are followed side by side; the other keys
/// keep their code.
#[test]
fn modifiers_are_followed_side_by_side() {
    assert_eq!(side_vk(0x10, 0x2A, false), 0xA0);
    assert_eq!(side_vk(0x10, 0x36, false), 0xA1);
    assert_eq!(side_vk(0x11, 0x1D, false), 0xA2);
    assert_eq!(side_vk(0x11, 0x1D, true), 0xA3);
    assert_eq!(side_vk(0x12, 0x38, true), 0xA5);
    assert_eq!(side_vk(0x7C, 0x64, false), 0x7C);
    let shift = key("shift");
    assert_eq!(
        decide(
            &shift,
            Seen::Key {
                vk: 0xA1,
                down: true
            }
        ),
        Some(InputEvent::Pressed)
    );
    assert_eq!(shift.usage(), 0x06);
}

/// Releasing one side of a modifier (or one of the two Windows keys) does not release the target if
/// the other is still pressed.
#[test]
fn a_release_waits_for_the_other_key() {
    assert_eq!(settle(InputEvent::Released, true), None);
    assert_eq!(
        settle(InputEvent::Released, false),
        Some(InputEvent::Released)
    );
    assert_eq!(settle(InputEvent::Pressed, true), Some(InputEvent::Pressed));
}

/// F143: held modifiers are read by virtual code, one side
/// is enough.
#[test]
fn held_modifiers_come_from_the_virtual_codes() {
    let held = |codes: &[u16]| modifiers_from(|code| codes.contains(&code));
    assert_eq!(held(&[]), Modifiers::NONE);
    assert_eq!(
        held(&[0x11, 0x10]),
        Modifiers::from_keys([ModifierKey::Control, ModifierKey::Shift])
    );
    assert_eq!(held(&[0x5C]), Modifiers::from_keys([ModifierKey::Command]));
    assert_eq!(held(&[0x12]), Modifiers::from_keys([ModifierKey::Alt]));
}

/// F145: the push-to-talk key and a shortcut are followed by the
/// same listener, and each one's device is registered.
#[test]
fn the_key_and_a_shortcut_share_the_listener() {
    let m = Shortcut::new(
        InputBinding::Key(KeyName::new("f14").unwrap()),
        Modifiers::from_keys([ModifierKey::Control]),
    )
    .unwrap();
    let list = WatchList {
        push_to_talk: Some(InputBinding::Mouse(MouseButton::Back)),
        priority_speaker: None,
        mic: Some(m),
        deafen: None,
    };
    let (entries, refusals) = entries(&list);
    assert!(refusals.is_empty());
    let (sink, _hits) = InputSink::new(MicKeys::new());
    let watched = Watched { entries, sink };
    assert_eq!(watched.usages(), [0x02, 0x06]);
    assert_eq!(
        watched.entries[1].line,
        ShortcutLine::Toggle(ShortcutAction::ToggleMic)
    );
}
