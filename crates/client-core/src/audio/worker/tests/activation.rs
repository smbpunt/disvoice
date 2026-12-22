//! Push-to-talk and cut by an admin (F99, F102).

use super::*;

/// F102: in push-to-talk, no outgoing frame without a press, even when
/// speaking loudly; the key, read in the atomic at each block, opens the
/// microphone, which closes 200 ms after the release.
#[test]
fn push_to_talk_sends_no_frame_without_the_key() {
    let settings = AudioSettings {
        activation: Activation::PushToTalk,
        ..plain_settings()
    };
    let mut rig = rig(settings, SAMPLE_RATE, 1);
    rig.speak(440.0, 0.5, 2_000);
    assert!(rig.sent().is_empty());
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);

    rig.keys.push_to_talk.apply(InputEvent::Pressed);
    rig.speak(440.0, 0.5, 400);
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Speaking);
    assert_eq!(rig.sent().len(), 20);

    rig.keys.push_to_talk.apply(InputEvent::Released);
    rig.speak(440.0, 0.5, 600);
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);
    assert_eq!(rig.sent().len(), 10, "maintien de 200 ms");

    // The mode changes live.
    rig.commands
        .send(Command::Activation(Activation::Voice))
        .unwrap();
    rig.speak(440.0, 0.5, 100);
    assert_eq!(rig.sent().len(), 5);
}

/// F102: the cut by an admin takes precedence over the key.
#[test]
fn an_admin_mute_overrides_the_key() {
    let settings = AudioSettings {
        activation: Activation::PushToTalk,
        ..plain_settings()
    };
    let mut rig = rig(settings, SAMPLE_RATE, 1);
    rig.keys.push_to_talk.apply(InputEvent::Pressed);
    rig.speak(440.0, 0.5, 100);
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Speaking);
    rig.commands
        .send(Command::AdminMute(AdminMute::Muted))
        .unwrap();
    rig.sent();
    rig.speak(440.0, 0.5, 500);
    assert!(rig.sent().is_empty());
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);
    rig.commands
        .send(Command::AdminMute(AdminMute::Free))
        .unwrap();
    rig.speak(440.0, 0.5, 100);
    assert_eq!(rig.sent().len(), 5);
}

/// Listener contract: lost in the middle of a press (permission removed), it
/// releases the key, and the microphone closes after the hold.
#[test]
fn losing_the_listener_while_pressed_closes_the_microphone() {
    let settings = AudioSettings {
        activation: Activation::PushToTalk,
        ..plain_settings()
    };
    let mut rig = rig(settings, SAMPLE_RATE, 1);
    let mut fake = FakeInput::default();
    let list = WatchList {
        push_to_talk: Some(InputBinding::Mouse(MouseButton::Back)),
        ..WatchList::default()
    };
    let (sink, _hits) = InputSink::new(rig.keys.clone());
    assert!(fake.watch(&list, sink).is_empty());
    fake.send(InputEvent::Pressed);
    rig.speak(440.0, 0.5, 200);
    assert_eq!(rig.sent().len(), 10);
    fake.lose();
    rig.speak(440.0, 0.5, 300);
    rig.sent();
    rig.speak(440.0, 0.5, 500);
    assert!(rig.sent().is_empty());
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);
}
