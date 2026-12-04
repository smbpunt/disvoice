use super::*;
use disvoice_client_core::{KeyName, MouseButton};
use objc2_core_graphics::CGEventFlags;

fn key(code: u16, down: bool, text: Option<char>) -> Seen {
    Seen::Key { code, down, text }
}

fn target(name: &str) -> MacTarget {
    MacTarget::of(&InputBinding::Key(KeyName::new(name).unwrap())).unwrap()
}

#[test]
fn named_keys_follow_their_code() {
    let f13 = target("f13");
    assert_eq!(
        decide(f13, key(105, true, None), None).0,
        Some(InputEvent::Pressed)
    );
    assert_eq!(
        decide(f13, key(105, false, None), None).0,
        Some(InputEvent::Released)
    );
    assert_eq!(decide(f13, key(0, true, None), None).0, None);
    assert_eq!(
        MacTarget::of(&InputBinding::Key(KeyName::new("f24").unwrap())),
        Err(InputError::InvalidKey)
    );
}

/// Touche caractère : code appris au premier appui qui produit le
/// caractère, puis suivi par son code, avec ou sans modificateur.
#[test]
fn a_character_key_is_learned_then_followed_by_code() {
    let a = target("a");
    assert_eq!(decide(a, key(12, true, Some('q')), None), (None, None));
    let (event, learned) = decide(a, key(12, true, Some('a')), None);
    assert_eq!((event, learned), (Some(InputEvent::Pressed), Some(12)));
    assert_eq!(
        decide(a, key(12, false, None), learned).0,
        Some(InputEvent::Released)
    );
    // Avec Maj : le caractère change, le code reste.
    assert_eq!(
        decide(a, key(12, true, Some('à')), learned).0,
        Some(InputEvent::Pressed)
    );
    assert_eq!(decide(a, key(13, false, None), learned).0, None);
}

#[test]
fn modifiers_and_mouse_buttons() {
    let shift = target("shift");
    let with = Seen::Flags(CGEventFlags::MaskShift | CGEventFlags::MaskCommand);
    assert_eq!(decide(shift, with, None).0, Some(InputEvent::Pressed));
    let without = Seen::Flags(CGEventFlags::MaskCommand);
    assert_eq!(decide(shift, without, None).0, Some(InputEvent::Released));

    let back = MacTarget::of(&InputBinding::Mouse(MouseButton::Back)).unwrap();
    let press = Seen::Mouse {
        button: 3,
        down: true,
    };
    assert_eq!(decide(back, press, None).0, Some(InputEvent::Pressed));
    let other = Seen::Mouse {
        button: 4,
        down: true,
    };
    assert_eq!(decide(back, other, None).0, None);
    assert!(!back.needs_permission() && shift.needs_permission());
}

/// Contrat d'`InputListener` : écoute perdue, touche relâchée.
#[test]
fn a_lost_tap_releases_the_key() {
    assert_eq!(
        decide(target("f13"), Seen::Lost, None).0,
        Some(InputEvent::Released)
    );
}

/// Le fil de la boucle démarre et s'arrête ; sans touche suivie, rien
/// n'est écrit. L'écoute réelle d'une touche demande l'autorisation
/// du système : elle s'essaie à la main.
#[test]
fn the_listener_starts_and_stops_without_watching() {
    let mut listener = MacInput::start().unwrap();
    listener.unwatch();
    drop(listener);
}

/// Suivre un bouton de souris ne demande pas la surveillance des saisies,
/// mais le système peut refuser le tap : les deux issues sont admises,
/// jamais une panique. Les vrais clics s'essaient à la main.
#[test]
fn watching_a_mouse_button_creates_a_tap_or_reports_the_refusal() {
    let mut listener = MacInput::start().unwrap();
    let key = KeyState::new();
    let watched = listener.watch(&InputBinding::Mouse(MouseButton::Back), key.clone());
    assert!(
        matches!(watched, Ok(()) | Err(InputError::PermissionDenied)),
        "{watched:?}"
    );
    key.apply(InputEvent::Pressed);
    listener.unwatch();
    if watched.is_ok() {
        assert!(!key.is_down(), "relâchée à l'arrêt");
    }
}

fn key_seen(code: u16, down: bool) -> Seen {
    key(code, down, None)
}

fn context(target: MacTarget, key: &KeyState) -> TapContext {
    TapContext {
        target,
        key: Mutex::new(Some(key.clone())),
        learned: AtomicU32::new(NO_CODE),
        port: AtomicPtr::new(std::ptr::null_mut()),
    }
}

/// Fin de l'écoute : « relâché », puis plus rien n'est écrit (contrat
/// d'`InputListener`).
#[test]
fn stopping_releases_then_writes_nothing() {
    let key = KeyState::new();
    let tap = context(target("f13"), &key);
    tap.handle(key_seen(105, true));
    assert!(key.is_down());
    tap.release();
    assert!(!key.is_down(), "relâchée à l'arrêt");
    tap.handle(key_seen(105, true));
    assert!(!key.is_down(), "plus rien après l'arrêt");
}

/// Garde-fou : une touche tenue que l'état réel ne voit plus enfoncée
/// est relâchée. Ici la touche caractère n'a jamais eu de code appris :
/// rien à relire, donc pas enfoncée.
#[test]
fn the_check_releases_a_key_no_longer_down() {
    let key = KeyState::new();
    let tap = context(target("a"), &key);
    key.apply(InputEvent::Pressed);
    tap.check();
    assert!(!key.is_down());
}

/// Ce que le garde-fou relit, selon la cible.
#[test]
fn the_probe_follows_the_target() {
    assert_eq!(target("f13").probe(None), Probe::Keys(&[105]));
    assert_eq!(target("a").probe(None), Probe::Nothing);
    assert_eq!(target("a").probe(Some(12)), Probe::Key(12));
    assert_eq!(
        target("shift").probe(None),
        Probe::Flag(CGEventFlags::MaskShift)
    );
    let back = MacTarget::of(&InputBinding::Mouse(MouseButton::Back)).unwrap();
    assert_eq!(back.probe(None), Probe::Button(3));
}
