//! Push-to-talk et coupure par un admin (F99, F102).

use super::*;

/// F102 : en push-to-talk, aucune trame sortante sans appui, même en
/// parlant fort ; la touche, lue dans l'atomique à chaque bloc, ouvre le
/// micro, qui se ferme 200 ms après le relâchement.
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

    rig.key.apply(InputEvent::Pressed);
    rig.speak(440.0, 0.5, 400);
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Speaking);
    assert_eq!(rig.sent().len(), 20);

    rig.key.apply(InputEvent::Released);
    rig.speak(440.0, 0.5, 600);
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);
    assert_eq!(rig.sent().len(), 10, "maintien de 200 ms");

    // Le mode se change à chaud.
    rig.commands
        .send(Command::Activation(Activation::Voice))
        .unwrap();
    rig.speak(440.0, 0.5, 100);
    assert_eq!(rig.sent().len(), 5);
}

/// F102 : la coupure par un admin passe avant la touche.
#[test]
fn an_admin_mute_overrides_the_key() {
    let settings = AudioSettings {
        activation: Activation::PushToTalk,
        ..plain_settings()
    };
    let mut rig = rig(settings, SAMPLE_RATE, 1);
    rig.key.apply(InputEvent::Pressed);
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

/// Contrat de l'écoute : perdue en plein appui (autorisation retirée), elle
/// relâche la touche, et le micro se ferme après le maintien.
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
    let (sink, _hits) = InputSink::new(rig.key.clone());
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
