//! Priority speaker key through the whole chain (F430, F431, F444): when it
//! opens the microphone, when it does nothing, and what the engine is told.

use super::unheard::IN_COMPANY;
use super::*;
use crate::audio::MicTestAction;

const ON: PriorityVoice = PriorityVoice::On { press: 1 };

/// Voice under the detection threshold.
const FAINT: f32 = 0.001;

fn chain(activation: Activation, right: PriorityRight) -> Rig {
    let settings = AudioSettings {
        activation,
        ..plain_settings()
    };
    let rig = rig(settings, SAMPLE_RATE, 1);
    rig.commands.send(Command::PriorityRight(right)).unwrap();
    rig.commands.send(Command::Unheard(IN_COMPANY)).unwrap();
    rig
}

impl Rig {
    fn priority_key(&self, event: InputEvent) {
        self.keys.priority_speaker.apply(event);
    }
}

/// F430: voice activation under its threshold, or push-to-talk without its
/// key: nothing goes out without the priority speaker key, everything does
/// with it, up to 200 ms after its release.
#[test]
fn the_key_opens_the_microphone_in_both_modes_and_closes_it_200_ms_after() {
    for activation in Activation::ALL {
        let mut rig = chain(activation, PriorityRight::Granted);
        rig.speak(440.0, FAINT, 500);
        assert_eq!(rig.sent().len(), 0, "{activation:?}: witness");

        rig.priority_key(InputEvent::Pressed);
        rig.speak(440.0, FAINT, 400);
        assert_eq!(rig.sent().len(), 20, "{activation:?}");
        assert_eq!(*rig.speaking.borrow(), SpeakingState::Speaking);
        assert_eq!(*rig.priority.borrow(), ON);

        rig.priority_key(InputEvent::Released);
        rig.speak(440.0, FAINT, 190);
        assert_eq!(*rig.priority.borrow(), ON, "{activation:?}: hold");
        rig.speak(440.0, FAINT, 10);
        assert_eq!(*rig.priority.borrow(), PriorityVoice::Off);
        rig.speak(440.0, FAINT, 500);
        assert_eq!(rig.sent().len(), 10, "{activation:?}: 200 ms of hold");
        assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);
    }
}

/// F430: the mode keeps the microphone open after the priority, voice
/// detected or push-to-talk key held.
#[test]
fn the_mode_may_keep_the_microphone_open_after_the_priority() {
    for activation in Activation::ALL {
        let mut rig = chain(activation, PriorityRight::Granted);
        rig.keys.push_to_talk.apply(InputEvent::Pressed);
        rig.priority_key(InputEvent::Pressed);
        rig.speak(440.0, 0.5, 200);
        rig.priority_key(InputEvent::Released);
        rig.speak(440.0, 0.5, 200);
        assert_eq!(*rig.priority.borrow(), PriorityVoice::Off);
        rig.sent();
        rig.speaking.borrow_and_update();
        rig.speak(440.0, 0.5, 400);
        assert_eq!(rig.sent().len(), 20, "{activation:?}");
        assert!(!rig.speaking.has_changed().unwrap(), "{activation:?}");
    }
}

/// F431, F447: microphone or headset muted, muted by an admin, microphone
/// test or not an admin: the key sends no frame, says no speech and asks for
/// no priority. Witness: the obstacle removed, the same voice goes out.
#[test]
fn the_key_does_nothing_against_a_cut_or_without_the_right() {
    use PriorityRight::{Denied, Granted};
    let mute = Command::Mute;
    let cases: [(&str, Command, Command); 5] = [
        (
            "microphone muted",
            mute(MuteState::MicMuted),
            mute(MuteState::Open),
        ),
        (
            "headset muted",
            mute(MuteState::Deafened),
            mute(MuteState::Open),
        ),
        (
            "muted by an admin",
            Command::AdminMute(AdminMute::Muted),
            Command::AdminMute(AdminMute::Free),
        ),
        (
            "microphone test",
            Command::MicTest(MicTestAction::Start),
            Command::MicTest(MicTestAction::Stop),
        ),
        (
            "not an admin",
            Command::PriorityRight(Denied),
            Command::PriorityRight(Granted),
        ),
    ];
    for (what, obstacle, lift) in cases {
        let mut rig = chain(Activation::PushToTalk, Granted);
        rig.commands.send(obstacle).unwrap();
        rig.priority_key(InputEvent::Pressed);
        rig.speak(440.0, 0.5, 1_000);
        assert_eq!(rig.sent().len(), 0, "{what}: frames sent");
        assert!(!rig.speaking.has_changed().unwrap(), "{what}: speech said");
        assert!(!rig.priority.has_changed().unwrap(), "{what}: asked for");

        rig.commands.send(lift).unwrap();
        // The recording of the test is replayed first.
        rig.speak(440.0, 0.5, 1_500);
        assert!(rig.sent().len() >= 20, "{what}: witness");
    }
}

/// F441: interrupted by a cut, the priority does not come back by itself, the
/// key held only keeps the microphone open; a new press asks for it again.
#[test]
fn after_a_cut_the_key_must_be_pressed_again() {
    let mut rig = chain(Activation::PushToTalk, PriorityRight::Granted);
    rig.priority_key(InputEvent::Pressed);
    rig.speak(440.0, 0.5, 100);
    let muted = Command::AdminMute(AdminMute::Muted);
    rig.commands.send(muted).unwrap();
    rig.speak(440.0, 0.5, 100);
    assert_eq!(*rig.priority.borrow_and_update(), PriorityVoice::Off);
    rig.sent();

    let free = Command::AdminMute(AdminMute::Free);
    rig.commands.send(free).unwrap();
    rig.speak(440.0, 0.5, 400);
    assert!(rig.sent().len() >= 19, "microphone open");
    assert!(!rig.priority.has_changed().unwrap());

    rig.priority_key(InputEvent::Released);
    rig.speak(440.0, 0.5, 50);
    rig.priority_key(InputEvent::Pressed);
    rig.speak(440.0, 0.5, 50);
    assert_eq!(*rig.priority.borrow(), PriorityVoice::On { press: 2 });
}

/// F430: unplugged with the key held, the microphone delivers nothing more to
/// count the hold with: the priority still ends 200 ms after the release.
#[test]
fn the_priority_ends_even_if_the_microphone_has_stopped() {
    let mut rig = chain(Activation::Voice, PriorityRight::Granted);
    rig.priority_key(InputEvent::Pressed);
    rig.speak(440.0, FAINT, 100);
    let idle = |rig: &mut Rig, ms: u64| {
        rig.clock.advance(Duration::from_millis(ms));
        assert_eq!(rig.worker.step(), Flow::Continue);
    };
    idle(&mut rig, 1_000);
    assert_eq!(*rig.priority.borrow(), ON, "key held");
    rig.priority_key(InputEvent::Released);
    idle(&mut rig, 200);
    assert_eq!(*rig.priority.borrow(), PriorityVoice::Off);
}

/// F431, F447: the loss of the right announced closes the microphone to the
/// key at once, and to nothing else.
#[test]
fn an_announced_loss_of_the_right_only_stops_the_key() {
    for activation in Activation::ALL {
        let mut rig = chain(activation, PriorityRight::Granted);
        rig.priority_key(InputEvent::Pressed);
        rig.speak(440.0, FAINT, 200);
        assert!(rig.sent().len() >= 9, "{activation:?}: witness");
        let ticket = rig.keys.cuts().announce_priority_loss();
        rig.speak(440.0, FAINT, 1_000);
        assert_eq!(rig.sent().len(), 0, "{activation:?}");
        assert_eq!(*rig.priority.borrow(), PriorityVoice::Off);
        rig.keys.push_to_talk.apply(InputEvent::Pressed);
        rig.speak(440.0, 0.5, 200);
        assert_eq!(rig.sent().len(), 10, "{activation:?}: the mode still opens");
        drop(ticket);
    }
}

/// F442, F444: no alert while the key holds the microphone open; the press
/// makes a new cut, which alerts again. Without the right, it does not.
#[test]
fn the_key_rearms_the_unheard_alert() {
    for (right, again) in [(PriorityRight::Granted, 1), (PriorityRight::Denied, 0)] {
        let mut rig = chain(Activation::PushToTalk, right);
        assert_eq!(rig.alerts(3_000), 1);
        rig.priority_key(InputEvent::Pressed);
        assert_eq!(rig.alerts(3_000), 0, "{right:?}: key held");
        rig.priority_key(InputEvent::Released);
        assert_eq!(rig.alerts(3_000), again, "{right:?}");
    }
}
