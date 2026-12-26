use super::*;
use KeyPosition::{Down, Up};

fn ptt() -> MicGate {
    MicGate::new(Activation::PushToTalk, MuteState::Open, AdminMute::Free)
}

/// One block with the key in `key`.
fn update(gate: &mut MicGate, key: KeyPosition) -> Transmit {
    gate.set_push_to_talk(key);
    gate.next_block()
}

/// Passes `blocks` blocks with the key in `key`.
fn run(gate: &mut MicGate, key: KeyPosition, blocks: u32) -> Vec<Transmit> {
    (0..blocks).map(|_| update(gate, key)).collect()
}

/// F102: push-to-talk gate table: closed without a press,
/// open on press, still 200 ms after the release.
#[test]
fn push_to_talk_opens_on_press_and_closes_200_ms_after_release() {
    let mut gate = ptt();
    assert!(
        run(&mut gate, Up, 50)
            .iter()
            .all(|t| *t == Transmit::Closed)
    );
    assert!(
        run(&mut gate, Down, 30)
            .iter()
            .all(|t| *t == Transmit::Open)
    );
    let after = run(&mut gate, Up, RELEASE_BLOCKS + 5);
    assert!(
        after[..RELEASE_BLOCKS as usize]
            .iter()
            .all(|t| *t == Transmit::Open)
    );
    assert!(
        after[RELEASE_BLOCKS as usize..]
            .iter()
            .all(|t| *t == Transmit::Closed)
    );
}

#[test]
fn a_new_press_during_the_hold_restarts_it() {
    let mut gate = ptt();
    run(&mut gate, Down, 1);
    run(&mut gate, Up, RELEASE_BLOCKS - 1);
    assert_eq!(update(&mut gate, Down), Transmit::Open);
    let after = run(&mut gate, Up, RELEASE_BLOCKS + 1);
    assert_eq!(after.iter().filter(|t| **t == Transmit::Open).count(), 20);
}

/// F20: in voice activation, voice detection decides, the key
/// has no effect.
#[test]
fn voice_activation_ignores_the_key() {
    let mut gate = MicGate::new(Activation::Voice, MuteState::Open, AdminMute::Free);
    assert_eq!(update(&mut gate, Up), Transmit::ByVoice);
    assert_eq!(update(&mut gate, Down), Transmit::ByVoice);
    gate.set_activation(Activation::PushToTalk);
    assert_eq!(update(&mut gate, Up), Transmit::Closed);
}

/// F102: muted microphone, muted headset, cut by an admin (and microphone
/// test, F127) take precedence over the key, and lifting them does not reopen a
/// microphone whose key is released.
#[test]
fn mutes_and_the_mic_test_take_priority_over_the_key() {
    type Block = fn(&mut MicGate);
    let blocks: [(Block, Block); 5] = [
        (
            |g| g.set_mute(MuteState::MicMuted),
            |g| g.set_mute(MuteState::Open),
        ),
        (
            |g| g.set_mute(MuteState::Deafened),
            |g| g.set_mute(MuteState::Open),
        ),
        (
            |g| g.set_admin(AdminMute::Muted),
            |g| g.set_admin(AdminMute::Free),
        ),
        (
            |g| g.set_testing(Testing::On),
            |g| g.set_testing(Testing::Off),
        ),
        (
            |g| g.set_announced(AnnouncedCut::Pending),
            |g| g.set_announced(AnnouncedCut::None),
        ),
    ];
    for (block, unblock) in blocks {
        for activation in Activation::ALL {
            let mut gate = MicGate::new(activation, MuteState::Open, AdminMute::Free);
            run(&mut gate, Down, 5);
            block(&mut gate);
            assert!(gate.blocked());
            assert_eq!(update(&mut gate, Down), Transmit::Closed);
            assert_eq!(update(&mut gate, Up), Transmit::Closed);
            unblock(&mut gate);
            assert!(!gate.blocked());
            let expected = match activation {
                Activation::Voice => Transmit::ByVoice,
                Activation::PushToTalk => Transmit::Closed,
            };
            assert_eq!(update(&mut gate, Up), expected);
        }
    }
}

/// F447: the opening is noted at the change of state, even when the cut
/// and its lifting leave no block between them; a gate that stays open or
/// closed notes nothing.
#[test]
fn every_passage_from_closed_to_open_is_an_opening() {
    let mut gate = MicGate::new(Activation::Voice, MuteState::Open, AdminMute::Free);
    assert_eq!(gate.take_opening(), Some(Opening), "chain start");
    gate.set_push_to_talk(Down);
    gate.set_mute(MuteState::Open);
    assert_eq!(gate.take_opening(), None);
    gate.set_mute(MuteState::MicMuted);
    assert_eq!(gate.take_opening(), None);
    gate.set_mute(MuteState::Open);
    assert_eq!(gate.take_opening(), Some(Opening));
    gate.set_admin(AdminMute::Muted);
    gate.set_announced(AnnouncedCut::Pending);
    gate.set_admin(AdminMute::Free);
    assert_eq!(gate.take_opening(), None, "still held by the other cut");
    gate.set_announced(AnnouncedCut::None);
    assert_eq!(gate.take_opening(), Some(Opening));
    gate.restart();
    assert_eq!(gate.take_opening(), Some(Opening), "new microphone");

    gate.set_activation(Activation::PushToTalk);
    assert_eq!(gate.take_opening(), None, "key still held");
    gate.set_push_to_talk(Up);
    gate.set_push_to_talk(Down);
    assert_eq!(gate.take_opening(), Some(Opening), "pressed again");
    run(&mut gate, Down, 1);
    run(&mut gate, Up, 5);
    gate.set_push_to_talk(Down);
    assert_eq!(gate.take_opening(), None, "within the hold");
}

/// F447: a chain that starts closed is closed from its first block, and
/// its start is not an opening.
#[test]
fn a_gate_built_closed_never_opens_by_itself() {
    let closed = [
        (Activation::Voice, MuteState::MicMuted, AdminMute::Free),
        (Activation::Voice, MuteState::Deafened, AdminMute::Free),
        (Activation::Voice, MuteState::Open, AdminMute::Muted),
        (Activation::PushToTalk, MuteState::Open, AdminMute::Free),
    ];
    for (activation, mute, admin) in closed {
        let mut gate = MicGate::new(activation, mute, admin);
        assert_eq!(gate.next_block(), Transmit::Closed);
        gate.restart();
        assert_eq!(gate.take_opening(), None);
    }
}

/// Gate with the right to speak with priority.
fn admin(activation: Activation) -> MicGate {
    let mut gate = MicGate::new(activation, MuteState::Open, AdminMute::Free);
    gate.set_priority_right(PriorityRight::Granted);
    gate
}

/// One block with the priority speaker key in `key`.
fn priority(gate: &mut MicGate, key: KeyPosition) -> Transmit {
    gate.set_priority_speaker(key);
    gate.next_block()
}

/// F430: in both modes, the key opens at the first block, and 200 ms after
/// the release the mode decides again; the priority ends at the same block.
#[test]
fn the_priority_key_opens_in_any_mode_until_200_ms_after_release() {
    for (activation, otherwise) in [
        (Activation::Voice, Transmit::ByVoice),
        (Activation::PushToTalk, Transmit::Closed),
    ] {
        let mut gate = admin(activation);
        assert_eq!(priority(&mut gate, Up), otherwise);
        assert_eq!(gate.priority_voice(), PriorityVoice::Off);
        for _ in 0..30 {
            assert_eq!(priority(&mut gate, Down), Transmit::Priority);
            assert_eq!(gate.priority_voice(), PriorityVoice::On { press: 1 });
        }
        for block in 1..=RELEASE_BLOCKS {
            let before = gate.priority_voice();
            assert_eq!(before, PriorityVoice::On { press: 1 }, "block {block}");
            assert_eq!(priority(&mut gate, Up), Transmit::Priority);
        }
        assert_eq!(gate.priority_voice(), PriorityVoice::Off);
        assert_eq!(priority(&mut gate, Up), otherwise);
    }
}

/// F430: push-to-talk held keeps the microphone open after the priority.
#[test]
fn push_to_talk_held_keeps_the_microphone_open_after_the_priority() {
    let mut gate = admin(Activation::PushToTalk);
    gate.set_push_to_talk(Down);
    priority(&mut gate, Down);
    for _ in 0..RELEASE_BLOCKS {
        assert_eq!(priority(&mut gate, Up), Transmit::Priority);
    }
    assert_eq!(priority(&mut gate, Up), Transmit::Open);
    gate.set_push_to_talk(Up);
    let after = run(&mut gate, Up, RELEASE_BLOCKS + 1);
    assert_eq!(after.iter().filter(|t| **t == Transmit::Open).count(), 20);
}

/// F431: without the right, the key opens nothing and asks for nothing.
#[test]
fn the_priority_key_does_nothing_without_the_right() {
    let mut gate = admin(Activation::PushToTalk);
    gate.set_priority_right(PriorityRight::Denied);
    assert_eq!(priority(&mut gate, Down), Transmit::Closed);
    assert_eq!(gate.priority_voice(), PriorityVoice::Off);
    assert_eq!(gate.silenced(), Some(Silenced::KeyUp));
    assert_eq!(gate.take_opening(), None);
}

/// F431, F441: a cut closes despite the key and interrupts the priority;
/// lifted with the key still held, the key only keeps the microphone open
/// until a new press.
#[test]
fn a_cut_interrupts_the_priority_until_a_new_press() {
    type Change = fn(&mut MicGate);
    let cuts: [(Change, Change); 5] = [
        (
            |g| g.set_mute(MuteState::MicMuted),
            |g| g.set_mute(MuteState::Open),
        ),
        (
            |g| g.set_mute(MuteState::Deafened),
            |g| g.set_mute(MuteState::Open),
        ),
        (
            |g| g.set_admin(AdminMute::Muted),
            |g| g.set_admin(AdminMute::Free),
        ),
        (
            |g| g.set_testing(Testing::On),
            |g| g.set_testing(Testing::Off),
        ),
        (
            |g| g.set_priority_right(PriorityRight::Denied),
            |g| g.set_priority_right(PriorityRight::Granted),
        ),
    ];
    for (cut, lift) in cuts {
        let mut gate = admin(Activation::PushToTalk);
        priority(&mut gate, Down);
        gate.take_opening();
        cut(&mut gate);
        assert_eq!(gate.priority_voice(), PriorityVoice::Off);
        assert_eq!(priority(&mut gate, Down), Transmit::Closed);
        lift(&mut gate);
        assert_eq!(gate.take_opening(), Some(Opening));
        assert_eq!(priority(&mut gate, Down), Transmit::Priority);
        assert_eq!(gate.priority_voice(), PriorityVoice::Off);
        priority(&mut gate, Up);
        priority(&mut gate, Down);
        assert_eq!(gate.priority_voice(), PriorityVoice::On { press: 2 });

        cut(&mut gate);
        gate.set_priority_speaker(Up);
        lift(&mut gate);
        assert_eq!(gate.next_block(), Transmit::Closed, "released during it");
    }
}

/// F431: pressed during a cut, the key does nothing until its end.
#[test]
fn a_press_during_a_cut_waits_for_its_end() {
    let mut gate = admin(Activation::Voice);
    gate.set_mute(MuteState::MicMuted);
    assert_eq!(priority(&mut gate, Down), Transmit::Closed);
    assert_eq!(gate.priority_voice(), PriorityVoice::Off);
    gate.set_mute(MuteState::Open);
    assert_eq!(gate.priority_voice(), PriorityVoice::On { press: 1 });
}

/// F444: a press of the key that opens the microphone ends the cut.
#[test]
fn the_priority_key_that_opens_makes_a_new_cut() {
    let mut gate = admin(Activation::PushToTalk);
    assert_eq!(gate.silenced(), Some(Silenced::KeyUp));
    assert_eq!(gate.take_new_cut(), None);
    priority(&mut gate, Down);
    assert_eq!(gate.silenced(), None);
    assert_eq!(gate.take_new_cut(), Some(NewCut));
    assert_eq!(gate.take_opening(), Some(Opening));
}

/// Only the muted headset makes the microphone useless: any other closing may
/// have to warn me, and the test uses it.
#[test]
fn only_a_muted_headset_makes_the_microphone_useless() {
    let mut gate = MicGate::new(Activation::PushToTalk, MuteState::Open, AdminMute::Muted);
    assert!(!gate.useless());
    gate.set_mute(MuteState::MicMuted);
    assert!(!gate.useless());
    gate.set_mute(MuteState::Deafened);
    assert!(gate.useless());
    gate.set_testing(Testing::On);
    assert!(!gate.useless());
}
