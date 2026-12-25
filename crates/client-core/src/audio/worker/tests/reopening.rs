//! F447: what is captured with the microphone closed never goes out at the
//! reopening. A sound A plays until the microphone opens, a distinct sound B
//! follows; both are close to a voice, so that noise reduction lets them
//! through. The microphone delivers what it captures late, like a real one:
//! A keeps arriving after the opening, dated by the device. Echo
//! cancellation is on, a speaker playing.
//!
//! The frames sent are decoded, then compared with A and with B. Each check
//! has its witness: the same take without the rejection, where A is found.
//! A is searched by comparing with a take where it is inverted: the noise
//! reducers treat the start of B a little differently depending on what they
//! heard before, which is no trace of A.

use super::heard::Heard;
use super::scene::{Before, FAKE_BLOCKS, Reducers, Scene, Way};
use super::*;
use crate::audio::echo::DELAY as ECHO_DELAY;

/// Share of A above which it counts as heard: -30 dB, twice what the coding
/// noise and the end of the filters of echo cancellation leave.
const HEARD: f32 = 0.03;

/// Share of A found without the rejection, at least.
const LEAKED: f32 = 0.5;

/// Loudest 5 ms after an opening followed by silence, at most (A: 0.2).
const QUIET: f32 = 0.005;

const SCENE: Scene = Scene {
    level: NoiseReduction::Off,
    reducers: Reducers::Real,
    then: &[],
    way: Way::MicButton,
    rejection: true,
    before: Before::A,
    b: true,
};

/// Checks that nothing of A goes out, whether a sound or a silence follows,
/// and that it does without the rejection.
fn check_a(scene: Scene) {
    let trace = trace(scene);
    assert!(trace < HEARD, "{scene:?}: A heard at {trace}");
    let alone = Scene { b: false, ..scene }.play().loudest();
    assert!(alone < QUIET, "{scene:?}: {alone} before a silence");
    let leak = self::trace(without_rejection(scene));
    assert!(leak > LEAKED, "{scene:?}: witness, A only at {leak}");
}

/// Share of A heard. "Advanced" may still judge B otherwise in one of the two
/// takes, well after the opening: with it, A above the threshold is checked
/// against a take without A. A real leak is in both, with its own sign.
fn trace(scene: Scene) -> f32 {
    let play = |before| Scene { before, ..scene }.play();
    let (straight, inverted) = (scene.play(), play(Before::InvertedA));
    let trace = straight.trace_of_a(&inverted);
    if trace < HEARD || !is_advanced(scene.level) {
        return trace;
    }
    let without = play(Before::Silence);
    // Half the difference, where A is now on one side only.
    let straight = 2.0 * straight.trace_of_a(&without);
    let inverted = 2.0 * without.trace_of_a(&inverted);
    trace.min(straight).min(inverted)
}

fn is_advanced(level: NoiseReduction) -> bool {
    match level {
        NoiseReduction::Off | NoiseReduction::Standard => false,
        #[cfg(feature = "deepfilter")]
        NoiseReduction::Advanced => true,
    }
}

fn without_rejection(scene: Scene) -> Scene {
    Scene {
        rejection: false,
        ..scene
    }
}

/// Checks that B is there from the first frame that can hold it, no later
/// than without the rejection; `delay` is that of the noise reduction, in
/// samples.
fn check_b(scene: Scene, delay: usize) {
    let heard = scene.play();
    let delay = (ECHO_DELAY + delay) as i64;
    let first = heard.first_frame();
    let expected = delay - FRAME_SAMPLES as i64 + 1..=delay;
    assert!(
        expected.contains(&first),
        "{scene:?}: first frame at {first}"
    );
    let before = Before::Silence;
    let whole = Scene {
        before,
        ..without_rejection(scene)
    };
    let (late, likeness) = heard.delay_behind(&whole.play());
    assert!(late.abs() <= 3, "{scene:?}: B {late} samples late");
    assert!(likeness > 0.98, "{scene:?}: B found at {likeness}");
}

fn check_every_way(level: NoiseReduction, delay: usize) {
    for way in Way::ALL {
        let scene = Scene {
            level,
            way,
            ..SCENE
        };
        check_a(scene);
        check_b(scene, delay);
    }
}

#[test]
fn nothing_captured_before_an_opening_goes_out_without_noise_reduction() {
    check_every_way(NoiseReduction::Off, 0);
}

#[test]
fn nothing_captured_before_an_opening_goes_out_with_standard_noise_reduction() {
    check_every_way(NoiseReduction::Standard, 480);
}

#[cfg(feature = "deepfilter")]
#[test]
fn nothing_captured_before_an_opening_goes_out_with_advanced_noise_reduction() {
    check_every_way(NoiseReduction::Advanced, 1_440);
}

/// A reducer that hands back untouched everything it heard.
#[test]
fn nothing_captured_before_an_opening_goes_out_of_a_reducer_that_only_delays() {
    let scene = Scene {
        level: NoiseReduction::Standard,
        reducers: Reducers::Delaying,
        ..SCENE
    };
    for way in Way::ALL {
        let scene = Scene { way, ..scene };
        check_a(scene);
        check_b(scene, FAKE_BLOCKS * BLOCK_SAMPLES);
    }
}

/// The level changes just after the opening: the reducer that takes over does
/// not bring back what it, or the previous one, heard before.
#[test]
fn a_noise_level_change_just_after_the_opening_brings_nothing_back() {
    use NoiseReduction::{Off, Standard};
    let changes: &[(NoiseReduction, &'static [NoiseReduction])] = &[
        (Off, &[Standard]),
        (Standard, &[Off]),
        #[cfg(feature = "deepfilter")]
        (Standard, &[NoiseReduction::Advanced]),
        #[cfg(feature = "deepfilter")]
        (NoiseReduction::Advanced, &[Standard]),
        #[cfg(feature = "deepfilter")]
        (Standard, &[NoiseReduction::Advanced, Standard]),
    ];
    for (level, then) in changes.iter().copied() {
        check_a(Scene {
            level,
            then,
            ..SCENE
        });
    }
}

/// Delay of a noise reduction level, in samples.
fn delay_of(level: NoiseReduction) -> usize {
    match level {
        NoiseReduction::Off => 0,
        NoiseReduction::Standard => 480,
        #[cfg(feature = "deepfilter")]
        NoiseReduction::Advanced => 1_440,
    }
}

/// Whatever level takes over just after the opening, the sound that follows
/// is there from the first frame, no later than the delay of the levels gone
/// through.
#[test]
fn a_noise_level_change_just_after_the_opening_loses_nothing_of_what_follows() {
    use NoiseReduction::{Off, Standard};
    let changes: &[(NoiseReduction, &'static [NoiseReduction])] = &[
        (Off, &[Standard]),
        (Standard, &[Off]),
        #[cfg(feature = "deepfilter")]
        (Standard, &[NoiseReduction::Advanced]),
        #[cfg(feature = "deepfilter")]
        (Standard, &[NoiseReduction::Advanced, Standard]),
    ];
    for (level, then) in changes.iter().copied() {
        let scene = Scene {
            level,
            then,
            ..SCENE
        };
        let heard = scene.play();
        let delays = then.iter().chain([&level]).map(|level| delay_of(*level));
        let latest = (ECHO_DELAY + delays.max().unwrap()) as i64;
        let first = heard.first_frame();
        assert!(first <= latest, "{scene:?}: first frame at {first}");
        let whole = Scene {
            before: Before::Silence,
            ..without_rejection(scene)
        };
        let (late, likeness) = heard.delay_behind(&whole.play());
        assert!(late.abs() <= 3, "{scene:?}: B {late} samples late");
        assert!(likeness > 0.98, "{scene:?}: B found at {likeness}");
    }
}

/// The delay each level adds to the chain, echo cancellation on, is the one
/// the rejection counts on; that of echo cancellation is measured in `echo`.
#[test]
fn the_delay_of_the_chain_at_each_noise_level_is_the_one_announced() {
    let take = |level, reducers| -> Heard {
        Scene {
            level,
            reducers,
            before: Before::Silence,
            ..SCENE
        }
        .play()
    };
    let without = take(NoiseReduction::Off, Reducers::Real);
    let expected = [
        (NoiseReduction::Standard, Reducers::Real, 480),
        (NoiseReduction::Standard, Reducers::Delaying, 1_440),
        #[cfg(feature = "deepfilter")]
        (NoiseReduction::Advanced, Reducers::Real, 1_440),
    ];
    for (level, reducers, delay) in expected {
        let (measured, likeness) = take(level, reducers).delay_behind(&without);
        println!("{level:?} {reducers:?}: {measured} samples, likeness {likeness}");
        assert!((measured - delay).abs() <= 4, "{level:?}: {measured}");
        assert!(likeness > 0.9, "{level:?}: {likeness}");
    }
}
