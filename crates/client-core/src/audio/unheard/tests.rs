//! The count and the rearming, block by block.

use super::*;
use crate::audio::vad::HOLD_BLOCKS;

const MUTED: Option<Silenced> = Some(Silenced::Muted);
const KEY_UP: Option<Silenced> = Some(Silenced::KeyUp);

const WATCHING: UnheardSettings = UnheardSettings {
    alert: Toggle::On,
    push_to_talk: Toggle::On,
    company: Company::Accompanied,
};

fn detector(settings: UnheardSettings) -> UnheardDetector {
    let mut detector = UnheardDetector::new(VoiceThreshold::default());
    detector.set(settings);
    detector
}

/// Passes `blocks` blocks, loud or silent; returns the rank of those that
/// alerted.
fn feed(
    detector: &mut UnheardDetector,
    amplitude: f32,
    blocks: usize,
    silenced: Option<Silenced>,
) -> Vec<usize> {
    let level = Level::of(&[amplitude]);
    (0..blocks)
        .filter(|_| detector.block(level, silenced).is_some())
        .collect()
}

/// No block alerted.
const NEVER: [usize; 0] = [];

const LOUD: f32 = 0.5;
const QUIET: f32 = 0.0;

/// F443: 1.5 s of voice alerts, at that very block, once.
#[test]
fn a_second_and_a_half_of_voice_alerts_once() {
    for silenced in [MUTED, KEY_UP] {
        let mut detector = detector(WATCHING);
        assert_eq!(feed(&mut detector, LOUD, ENOUGH - 1, silenced), NEVER);
        assert_eq!(feed(&mut detector, LOUD, 1, silenced), [0]);
        assert_eq!(feed(&mut detector, LOUD, 6_000, silenced), NEVER);
    }
}

/// F443, M1: a cough of 0.2 s counts for 0.5 s, hold included; three in 3 s
/// are not enough, the fourth is.
#[test]
fn a_cough_does_not_alert() {
    let mut detector = detector(WATCHING);
    for cough in 0..3 {
        assert_eq!(feed(&mut detector, LOUD, 20, MUTED), NEVER, "{cough}");
        assert_eq!(feed(&mut detector, QUIET, 55, MUTED), NEVER, "{cough}");
    }
    assert_eq!(detector.voiced, 3 * (20 + HOLD_BLOCKS as usize - 1));
    assert_eq!(feed(&mut detector, LOUD, 20, MUTED).len(), 1);

    let mut alone = self::detector(WATCHING);
    feed(&mut alone, LOUD, 20, MUTED);
    assert_eq!(feed(&mut alone, QUIET, 6_000, MUTED), NEVER);
}

/// F443: only the last 3 s count, however long one keeps coughing.
#[test]
fn voice_spread_over_more_than_three_seconds_does_not_alert() {
    let mut detector = detector(WATCHING);
    for _ in 0..20 {
        assert_eq!(feed(&mut detector, LOUD, 20, MUTED), NEVER);
        assert_eq!(feed(&mut detector, QUIET, 100, MUTED), NEVER);
    }
    feed(&mut detector, QUIET, WINDOW + 30, MUTED);
    assert_eq!(detector.voiced, 0);
}

/// F443: the threshold is the one of voice activation, changed live.
#[test]
fn a_voice_under_the_threshold_does_not_count() {
    let mut detector = detector(WATCHING);
    detector.set_threshold(VoiceThreshold::from_dbfs(-3.0).unwrap());
    assert_eq!(feed(&mut detector, LOUD, 600, MUTED), NEVER);
    detector.set_threshold(VoiceThreshold::from_dbfs(-40.0).unwrap());
    assert_eq!(feed(&mut detector, LOUD, 600, MUTED).len(), 1);
}

/// F444: a new cut starts from nothing, and alerts again.
#[test]
fn a_new_cut_starts_again_from_nothing() {
    let mut detector = detector(WATCHING);
    feed(&mut detector, LOUD, ENOUGH - 1, MUTED);
    detector.new_cut();
    assert_eq!(feed(&mut detector, LOUD, ENOUGH - 1, MUTED), NEVER);
    assert_eq!(feed(&mut detector, LOUD, 600, MUTED).len(), 1);
    detector.new_cut();
    assert_eq!(feed(&mut detector, LOUD, 600, MUTED).len(), 1);
}

/// F442, M4: alone, nothing is counted; the arrival of someone starts the
/// count but does not give a second alert.
#[test]
fn only_the_time_in_company_counts() {
    let alone = UnheardSettings {
        company: Company::Alone,
        ..WATCHING
    };
    let mut detector = detector(alone);
    assert_eq!(feed(&mut detector, LOUD, 600, MUTED), NEVER);
    detector.set(WATCHING);
    assert_eq!(feed(&mut detector, LOUD, ENOUGH - 1, MUTED), NEVER);
    assert_eq!(feed(&mut detector, LOUD, 1, MUTED), [0]);
    detector.set(alone);
    feed(&mut detector, LOUD, 600, MUTED);
    detector.set(WATCHING);
    assert_eq!(feed(&mut detector, LOUD, 600, MUTED), NEVER);
}

/// F446, M11: unticked, nothing runs, and nothing is left of what was
/// counted; "also in push-to-talk" unticked concerns the key alone.
#[test]
fn the_settings_turn_the_detection_off() {
    let off = UnheardSettings {
        alert: Toggle::Off,
        ..WATCHING
    };
    let mut detector = detector(WATCHING);
    feed(&mut detector, LOUD, ENOUGH - 1, MUTED);
    detector.set(off);
    assert_eq!(feed(&mut detector, LOUD, 600, MUTED), NEVER);
    assert_eq!((detector.voiced, detector.next), (0, ENOUGH - 1));
    detector.set(WATCHING);
    assert_eq!(feed(&mut detector, LOUD, ENOUGH - 1, MUTED), NEVER);

    let mut detector = self::detector(UnheardSettings {
        push_to_talk: Toggle::Off,
        ..WATCHING
    });
    assert_eq!(feed(&mut detector, LOUD, 600, KEY_UP), NEVER);
    assert_eq!(feed(&mut detector, LOUD, 600, MUTED).len(), 1);
}

/// Heard, or for a reason that is not watched: nothing is counted.
#[test]
fn a_voice_that_is_not_lost_does_not_count() {
    let mut detector = detector(WATCHING);
    assert_eq!(feed(&mut detector, LOUD, 600, None), NEVER);
    assert_eq!(detector.voiced, 0);
}
