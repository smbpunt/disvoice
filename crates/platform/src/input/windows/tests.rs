use super::*;
use disvoice_client_core::{
    InputBinding, KeyName, KeyState, ModifierKey, MouseButton, Shortcut, ShortcutAction,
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

/// La fenêtre cachée se crée et s'arrête ; écouter puis arrêter
/// relâche la touche. Les vraies saisies s'essaient à la main.
#[test]
fn the_listener_watches_and_releases() {
    let mut listener = WindowsInput::start().unwrap();
    let key_state = KeyState::new();
    let (sink, _hits) = InputSink::new(key_state.clone());
    let list = WatchList {
        push_to_talk: Some(InputBinding::Mouse(MouseButton::Middle)),
        ..WatchList::default()
    };
    assert!(listener.watch(&list, sink.clone()).is_empty());
    key_state.apply(InputEvent::Pressed);
    listener.unwatch();
    assert!(!key_state.is_down(), "relâchée à l'arrêt");
    // Arrêt de l'écoute : plus rien n'est écrit ensuite.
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

/// Ctrl, Alt et Maj sont suivis côté par côté ; les autres touches
/// gardent leur code.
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

/// Relâcher un côté d'un modificateur (ou une des deux touches Windows) ne relâche pas la cible si
/// l'autre est encore enfoncée.
#[test]
fn a_release_waits_for_the_other_key() {
    assert_eq!(settle(InputEvent::Released, true), None);
    assert_eq!(
        settle(InputEvent::Released, false),
        Some(InputEvent::Released)
    );
    assert_eq!(settle(InputEvent::Pressed, true), Some(InputEvent::Pressed));
}

/// F143 : les modificateurs tenus se lisent par code virtuel, un côté
/// suffit.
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

/// F145 : la touche de push-to-talk et un raccourci sont suivis par la
/// même écoute, et le périphérique de chacun est inscrit.
#[test]
fn the_key_and_a_shortcut_share_the_listener() {
    let m = Shortcut::new(
        InputBinding::Key(KeyName::new("f14").unwrap()),
        Modifiers::from_keys([ModifierKey::Control]),
    )
    .unwrap();
    let list = WatchList {
        push_to_talk: Some(InputBinding::Mouse(MouseButton::Back)),
        mic: Some(m),
        deafen: None,
    };
    let (entries, refusals) = entries(&list);
    assert!(refusals.is_empty());
    let (sink, _hits) = InputSink::new(KeyState::new());
    let watched = Watched { entries, sink };
    assert_eq!(watched.usages(), [0x02, 0x06]);
    assert_eq!(
        watched.entries[1].line,
        ShortcutLine::Toggle(ShortcutAction::ToggleMic)
    );
}
