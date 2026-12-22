//! F447: microphone closed, no frame reaches the send queue and no speech is
//! announced, however loud the voice; opened, the same voice goes out.

use super::unheard::IN_COMPANY;
use super::*;

/// 3 s of voice.
const LONG: usize = 3_000;

/// Speaks for `ms`: nothing goes out, "speaking" is not announced.
fn assert_closed(rig: &mut Rig, ms: usize, what: &str) {
    rig.speaking.borrow_and_update();
    rig.speak(440.0, 0.5, ms);
    assert_eq!(rig.sent().len(), 0, "{what}: frames sent");
    assert!(!rig.speaking.has_changed().unwrap(), "{what}: speech said");
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent, "{what}");
}

/// Witness: the same voice goes out, and is announced.
fn assert_open(rig: &mut Rig, what: &str) {
    rig.speak(440.0, 0.5, 500);
    let sent = rig.sent().len();
    assert!(sent >= 20, "{what}: {sent} frames in 500 ms");
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Speaking, "{what}");
}

/// The four closed cases, from the start of the chain, then opened. In
/// company, I alone am told that nobody hears me (F442), except when my
/// headset is muted; that alert sends and announces nothing either.
#[test]
fn a_closed_microphone_sends_nothing_and_never_speaks() {
    type Open = fn(&Rig);
    let settings = |mute, activation| AudioSettings {
        mute,
        activation,
        ..plain_settings()
    };
    let cases: [(&str, AudioSettings, AdminMute, u64, Open); 4] = [
        (
            "microphone muted",
            settings(MuteState::MicMuted, Activation::Voice),
            AdminMute::Free,
            1,
            |rig| rig.commands.send(Command::Mute(MuteState::Open)).unwrap(),
        ),
        (
            "headset muted",
            settings(MuteState::Deafened, Activation::Voice),
            AdminMute::Free,
            0,
            |rig| rig.commands.send(Command::Mute(MuteState::Open)).unwrap(),
        ),
        (
            "muted by an admin",
            settings(MuteState::Open, Activation::Voice),
            AdminMute::Muted,
            1,
            |rig| {
                let free = Command::AdminMute(AdminMute::Free);
                rig.commands.send(free).unwrap();
            },
        ),
        (
            "key not pressed",
            settings(MuteState::Open, Activation::PushToTalk),
            AdminMute::Free,
            1,
            |rig| rig.keys.push_to_talk.apply(InputEvent::Pressed),
        ),
    ];
    for (what, settings, admin, alerts, open) in cases {
        let mut rig = rig_muted(settings, admin, SAMPLE_RATE, 1);
        rig.commands.send(Command::Unheard(IN_COMPANY)).unwrap();
        assert_closed(&mut rig, LONG, what);
        assert_eq!(*rig.unheard.borrow(), alerts, "{what}: alerts");
        open(&rig);
        assert_open(&mut rig, what);
        assert_eq!(*rig.unheard.borrow(), alerts, "{what}: alert, open");
    }
}

/// Closed in the middle of a sentence, nothing more goes out: neither the
/// current frame nor the following ones.
#[test]
fn a_cut_stops_the_voice_at_once() {
    type Cut = fn(&Rig);
    let cuts: [(&str, Cut); 3] = [
        ("microphone muted", |rig| {
            let muted = Command::Mute(MuteState::MicMuted);
            rig.commands.send(muted).unwrap();
        }),
        ("headset muted", |rig| {
            let muted = Command::Mute(MuteState::Deafened);
            rig.commands.send(muted).unwrap();
        }),
        ("muted by an admin", |rig| {
            let muted = Command::AdminMute(AdminMute::Muted);
            rig.commands.send(muted).unwrap();
        }),
    ];
    for (what, cut) in cuts {
        let mut rig = rig(plain_settings(), SAMPLE_RATE, 1);
        assert_open(&mut rig, what);
        // Half a frame waiting.
        rig.speak(440.0, 0.5, 10);
        rig.sent();
        cut(&rig);
        assert_eq!(rig.worker.step(), Flow::Continue);
        assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent, "{what}");
        assert_closed(&mut rig, LONG, what);
    }
}

/// A cut announced from outside closes the microphone before any command
/// arrives, for as long as its ticket lives.
#[test]
fn an_announced_cut_holds_the_microphone_closed() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 1);
    assert_open(&mut rig, "before");
    let ticket = rig.keys.cuts().announce();
    assert_eq!(rig.worker.step(), Flow::Continue);
    assert_closed(&mut rig, LONG, "announced");
    // The result arrives, then the announcement ends: no gap in between.
    rig.commands
        .send(Command::Mute(MuteState::MicMuted))
        .unwrap();
    drop(ticket);
    assert_closed(&mut rig, 500, "applied");
    rig.commands.send(Command::Mute(MuteState::Open)).unwrap();
    assert_open(&mut rig, "after");
}

/// Chain started while already muted by an admin, the microphone's buffer
/// already full: nothing goes out. Witness: free, the voice that follows
/// does.
#[test]
fn a_chain_started_admin_muted_sends_nothing_of_a_full_buffer() {
    let start = |admin| {
        let mut rig = rig_muted(plain_settings(), admin, SAMPLE_RATE, 1);
        let voice = sine_at(440.0, 0.5, 200 * 48, SAMPLE_RATE);
        rig.clock.advance(Duration::from_millis(200));
        rig.mic.write(&voice, identity);
        assert_eq!(rig.worker.step(), Flow::Continue);
        assert_eq!(rig.sent().len(), 0, "{admin:?}: buffer sent");
        rig
    };
    assert_closed(&mut start(AdminMute::Muted), LONG, "muted by an admin");
    assert_open(&mut start(AdminMute::Free), "free");
}
