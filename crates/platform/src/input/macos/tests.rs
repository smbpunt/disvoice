use super::*;
use disvoice_client_core::{
    InputBinding, InputEvent, KeyName, KeyState, ModifierKey, Modifiers, MouseButton, Shortcut,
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

/// Disposition QWERTY réduite : « a » (code 0), « m » (code 46), « 1 »
/// et « ! » (code 18).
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

/// Touche caractère : son code vient de la disposition active, sans appui
/// préalable ; un caractère absent de la disposition est refusé.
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

/// La disposition se lit sur le fil principal ; sans boucle d'événements
/// sur celui-ci (cas des tests), elle reste vide après le délai, sans
/// arrêter le programme. La lecture réelle s'essaie à la main.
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

/// Contrat d'`InputListener` : écoute perdue, touche relâchée.
#[test]
fn a_lost_tap_releases_the_key() {
    assert_eq!(
        event(&target("f13"), Seen::Lost),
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
    let (sink, _hits) = InputSink::new(key.clone());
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
        assert!(!key.is_down(), "relâchée à l'arrêt");
    }
}

fn context(target: MacTarget, key: &KeyState) -> TapContext {
    let (sink, _hits) = InputSink::new(key.clone());
    TapContext::new(
        vec![TapEntry::new(ShortcutLine::PushToTalk, target, None)],
        sink,
    )
}

/// Fin de l'écoute : « relâché », puis plus rien n'est écrit (contrat
/// d'`InputListener`).
#[test]
fn stopping_releases_then_writes_nothing() {
    let state = KeyState::new();
    let tap = context(target("f13"), &state);
    tap.handle(key(105, true));
    assert!(state.is_down());
    tap.release();
    assert!(!state.is_down(), "relâchée à l'arrêt");
    tap.handle(key(105, true));
    assert!(!state.is_down(), "plus rien après l'arrêt");
}

/// Garde-fou : une touche tenue que l'état réel ne voit plus enfoncée
/// est relâchée (ici F13, que personne ne tient pendant les tests).
#[test]
fn the_check_releases_a_key_no_longer_down() {
    let key = KeyState::new();
    let tap = context(target("f13"), &key);
    key.apply(InputEvent::Pressed);
    tap.check();
    assert!(!key.is_down());
}

/// Ce que le garde-fou relit, selon la cible.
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

/// F143 : les drapeaux de l'événement donnent les modificateurs tenus,
/// sans le verrouillage des majuscules ni « fn ».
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

/// F145 : la touche de push-to-talk et un raccourci sont suivis par la
/// même écoute ; le raccourci compte dès le premier appui, avec exactement
/// ses modificateurs, une fois par appui, et le push-to-talk ignore les
/// modificateurs comme avant.
#[test]
fn a_shortcut_and_the_key_share_one_tap() {
    let ptt = KeyState::new();
    let (sink, mut hits) = InputSink::new(ptt.clone());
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
    // « m » sans modificateur : pas d'appui.
    tap.handle(pressed_with(46, Modifiers::NONE));
    tap.handle(key(46, false));
    assert!(hits.try_recv().is_err());
    // Ctrl+Maj+M, répété par le clavier : un seul appui.
    for _ in 0..3 {
        tap.handle(pressed_with(46, ctrl_shift()));
    }
    assert_eq!(hits.try_recv(), Ok(ShortcutAction::ToggleMic));
    assert!(hits.try_recv().is_err());
    tap.handle(key(46, false));
    // Le push-to-talk avec des modificateurs tenus : appuyé.
    tap.handle(pressed_with(105, ctrl_shift()));
    assert!(ptt.is_down());
    tap.release();
    assert!(!ptt.is_down());
}

/// F143 : Ctrl ou Option sur une lettre marche dès le premier appui, sans
/// que la lettre ait été tapée seule avant.
#[test]
fn control_and_option_on_a_letter_work_on_the_first_press() {
    let (sink, mut hits) = InputSink::new(KeyState::new());
    let ctrl_alt = Modifiers::from_keys([ModifierKey::Control, ModifierKey::Alt]);
    let tap = TapContext::new(vec![TapEntry::new(MIC, target("m"), Some(ctrl_alt))], sink);
    tap.handle(pressed_with(46, ctrl_alt));
    assert_eq!(hits.try_recv(), Ok(ShortcutAction::ToggleMic));
}

/// F143, QWERTY : Ctrl+Maj+1, gardé « Ctrl+! » à la saisie, se déclenche
/// avec Ctrl et Maj sur la touche 1, pas avec Ctrl seul.
#[test]
fn a_shifted_character_needs_shift() {
    let (sink, mut hits) = InputSink::new(KeyState::new());
    let ctrl = Modifiers::from_keys([ModifierKey::Control]);
    let tap = TapContext::new(vec![TapEntry::new(MIC, target("!"), Some(ctrl))], sink);
    tap.handle(pressed_with(18, ctrl));
    tap.handle(key(18, false));
    assert!(hits.try_recv().is_err(), "Ctrl+1 sans Maj");
    tap.handle(pressed_with(18, ctrl_shift()));
    assert_eq!(hits.try_recv(), Ok(ShortcutAction::ToggleMic));
}
