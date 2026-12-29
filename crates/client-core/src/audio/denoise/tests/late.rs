//! "Advanced" late, given up, then tried again (F126), on a simulated machine
//! and a manual clock: nothing here waits for real.
//!
//! Both reducers are pure delays, those of the real ones: what comes out must
//! be what went in, 30 ms later, sample for sample. A hole, a block replayed
//! or taken from the wrong answer breaks that at once.

use std::time::Duration;

use super::*;
use crate::audio::clock::{Clock as _, ManualClock};
use crate::audio::denoise::advanced::Cause;
use crate::audio::denoise::fakes::Simulated;
use crate::audio::denoise::lateness::{LATE_LIMIT, LATE_SPAN, LATE_WINDOW};
use crate::audio::test_signals::{rms, white_noise};

const N: usize = BLOCK_SAMPLES;
const BLOCK: Duration = Duration::from_millis(10);

/// Delays of the reducers, in blocks: RNNoise and DeepFilterNet.
const STANDARD_DELAY: usize = 1;
const ADVANCED_DELAY: usize = 3;

/// Longer than any test.
const FOREVER: Duration = Duration::from_secs(1_000_000);

/// A microphone that delivers a block every 10 ms to the stage.
struct Call {
    stage: NoiseStage,
    machine: Simulated,
    clock: ManualClock,
    input: Vec<f32>,
    output: Vec<f32>,
    /// Most time by which the stage was behind the microphone.
    behind: Duration,
}

impl Call {
    /// "Advanced" chosen at the start of the chain.
    fn new(standard: BuildStandard, advanced: fn() -> Box<dyn Denoiser + Send>) -> Self {
        let clock = ManualClock::default();
        let machine = Simulated::new(clock.clone(), advanced);
        Self::on(machine, clock, standard)
    }

    fn on(machine: Simulated, clock: ManualClock, standard: BuildStandard) -> Self {
        Self {
            stage: NoiseStage::with(NoiseReduction::Advanced, standard, machine.advanced()),
            machine,
            clock,
            input: Vec::new(),
            output: Vec::new(),
            behind: Duration::ZERO,
        }
    }

    /// Pure delays, "Advanced" in service.
    fn delays() -> Self {
        let mut call = Self::starting();
        call.speak(10);
        assert_eq!(call.stage.applied(), NoiseReduction::Advanced);
        call
    }

    fn starting() -> Self {
        Self::new(
            || Box::new(Delayed::new(STANDARD_DELAY)),
            || Box::new(Delayed::new(ADVANCED_DELAY)),
        )
    }

    fn blocks(&self) -> usize {
        self.input.len() / N
    }

    fn block(&mut self, mut block: Block) {
        self.input.extend_from_slice(&block);
        let captured = BLOCK * u32::try_from(self.blocks()).unwrap();
        self.clock
            .advance(captured.saturating_sub(self.clock.now()));
        self.stage.process(&mut block);
        self.output.extend_from_slice(&block);
        self.behind = self.behind.max(self.clock.now() - captured);
    }

    /// `count` blocks of a noise that never repeats.
    fn speak(&mut self, count: usize) {
        for _ in 0..count {
            let noise = white_noise(0.5, N, self.blocks() as u64 + 1);
            self.block(noise.try_into().unwrap());
        }
    }

    /// One block takes `cost`, the next ones nothing.
    fn stall(&mut self, cost: Duration) {
        self.machine.takes(cost);
        self.speak(1);
        self.machine.takes(Duration::ZERO);
    }

    /// The output from block `from` on is the input, `delay` blocks earlier.
    fn assert_whole(&self, from: usize, delay: usize) {
        for index in from * N..self.output.len() {
            let (heard, said) = (self.output[index], self.input[index - delay * N]);
            assert!(
                (heard - said).abs() < 1e-5,
                "block {}, sample {}: {heard} for {said}",
                index / N,
                index % N
            );
        }
    }

    /// What the interface shows is what is applied.
    fn assert_shown(&self, status: NoiseStatus, applied: NoiseReduction) {
        assert_eq!(self.stage.status(), status);
        assert_eq!(status.applied(self.stage.level), applied);
        assert_eq!(self.stage.applied(), applied);
    }
}

/// F126: an isolated late, whatever its length, ends nothing and is not
/// heard: "Standard" stands in, then "Advanced" takes over again. Its answer,
/// when it comes, is played nowhere.
#[test]
fn an_isolated_late_block_is_covered_and_advanced_comes_back() {
    // Back for the next block, otherwise primed again after those skipped.
    for (late, away) in [(9, 1), (15, 5), (35, 7), (120, 15)] {
        let mut call = Call::delays();
        call.stall(Duration::from_millis(late));
        assert_eq!(call.stage.applied(), NoiseReduction::Standard, "{late} ms");
        assert_eq!(call.stage.status(), NoiseStatus::AsChosen);
        call.speak(away);
        call.assert_shown(NoiseStatus::AsChosen, NoiseReduction::Advanced);
        call.speak(100);
        call.assert_whole(ADVANCED_DELAY + 5, ADVANCED_DELAY);
        assert_eq!(call.machine.builds(), 1);
    }
}

/// An answer that comes on time is not late: nothing changes hands.
#[test]
fn an_answer_within_the_patience_is_used() {
    let mut call = Call::delays();
    call.machine.takes(lateness::REPLY_PATIENCE);
    for _ in 0..1_000 {
        call.speak(1);
        assert_eq!(call.stage.applied(), NoiseReduction::Advanced);
    }
    assert_eq!(call.behind, lateness::REPLY_PATIENCE);
}

/// The two reducers do not hand back the same level: no jump when one covers
/// the other, either way.
#[test]
fn standard_stands_in_without_a_jump() {
    let mut call = Call::new(|| Box::new(Scale(0.5)), || Box::new(Scale(0.25)));
    for block in 0..40 {
        let cost = if block == 20 { 35 } else { 0 };
        call.machine.takes(Duration::from_millis(cost));
        call.block([0.4; N]);
    }
    let around = &call.output[15 * N..];
    assert!(around.contains(&0.2) && around.contains(&0.1));
    assert!(largest_step(around) <= 0.1 / N as f32 + 1e-6);
}

/// F126: one late less than the limit in 5 seconds changes nothing; at the
/// limit, "Advanced" stops and the cause is known.
#[test]
fn advanced_stops_at_the_limit_of_late_blocks_not_before() {
    for lates in [LATE_LIMIT - 1, LATE_LIMIT] {
        let mut call = Call::delays();
        for _ in 0..lates {
            call.stall(Duration::from_millis(15));
            call.speak(29);
        }
        if lates < LATE_LIMIT {
            call.assert_shown(NoiseStatus::AsChosen, NoiseReduction::Advanced);
        } else {
            call.assert_shown(NoiseStatus::AdvancedTooSlow, NoiseReduction::Standard);
            assert!(matches!(call.stage.advanced.cause(), Some(Cause::TooSlow)));
        }
    }
}

/// F126: many more lates than the limit, never as many within 5 seconds.
#[test]
fn late_blocks_spread_over_more_than_five_seconds_do_not_stop_advanced() {
    let mut call = Call::delays();
    let gap = LATE_WINDOW.as_millis() as usize / 10 / (LATE_LIMIT - 1) + 1;
    for _ in 0..5 * LATE_LIMIT {
        call.stall(Duration::from_millis(15));
        call.speak(gap - 1);
        call.assert_shown(NoiseStatus::AsChosen, NoiseReduction::Advanced);
    }
    call.assert_whole(ADVANCED_DELAY + 5, ADVANCED_DELAY);
}

/// F126: a slowness that lasts stops "Advanced". Meanwhile the processing
/// thread is never further behind the microphone than one wait, and the voice
/// goes on.
#[test]
fn a_lasting_slowness_never_delays_the_voice_further_then_stops_advanced() {
    let patience = lateness::REPLY_PATIENCE;
    for cost in [patience + Duration::from_millis(1), 3 * BLOCK, FOREVER] {
        let mut call = Call::delays();
        call.machine.takes(cost);
        let start = call.blocks();
        while call.stage.status() == NoiseStatus::AsChosen {
            call.speak(1);
            assert!(call.blocks() < start + 200, "{cost:?}: never given up");
        }
        assert!(call.behind <= patience, "{cost:?}: {:?}", call.behind);
        // The last of the late spans, and no sooner.
        let lasted = BLOCK * u32::try_from(call.blocks() - start).unwrap();
        assert!(lasted > LATE_SPAN * (LATE_LIMIT as u32 - 1), "{lasted:?}");
        call.assert_whole(ADVANCED_DELAY + 5, ADVANCED_DELAY);
        call.speak(20);
        call.assert_shown(NoiseStatus::AdvancedTooSlow, NoiseReduction::Standard);
    }
}

/// A frozen reducer is awaited once, not at each block.
#[test]
fn a_frozen_reducer_costs_one_wait() {
    let mut call = Call::delays();
    let before = call.machine.waited();
    call.machine.takes(FOREVER);
    call.speak(100);
    assert_eq!(call.machine.waited() - before, lateness::REPLY_PATIENCE);
}

/// "Standard" takes over from an "Advanced" given up without a hole, at its
/// own delay.
fn assert_relayed(call: &mut Call) {
    let relayed = call.blocks();
    call.speak(50);
    // One crossfade, from one delay to the other.
    call.assert_whole(relayed + 1, STANDARD_DELAY);
    for slice in call.output[(relayed - 5) * N..].chunks(N / 4) {
        assert!(rms(slice) > 0.15, "hole: {}", rms(slice));
    }
    assert_eq!(call.stage.delay(), STANDARD_DELAY * N);
}

#[test]
fn standard_takes_over_from_a_slow_advanced_without_a_hole() {
    let mut call = Call::delays();
    call.machine.takes(FOREVER);
    while call.stage.status() == NoiseStatus::AsChosen {
        call.speak(1);
    }
    assert_relayed(&mut call);
}

/// F126: the thread of the reducer dies during a call.
#[test]
fn standard_takes_over_from_a_dead_reducer_without_a_hole() {
    let mut call = Call::delays();
    call.machine.kill();
    call.speak(1);
    call.assert_shown(NoiseStatus::AdvancedFailed, NoiseReduction::Standard);
    call.assert_whole(ADVANCED_DELAY + 5, ADVANCED_DELAY);
    assert_relayed(&mut call);
    assert_eq!(call.machine.builds(), 1, "not tried again by itself");
}

/// F126: "Advanced" that cannot start leaves "Standard", at its own delay.
#[test]
fn an_advanced_that_does_not_start_leaves_standard() {
    let mut call = Call::starting();
    call.machine.breaks_the_model(true);
    call.speak(100);
    call.assert_shown(NoiseStatus::AdvancedFailed, NoiseReduction::Standard);
    call.assert_whole(STANDARD_DELAY, STANDARD_DELAY);
    assert_eq!(call.machine.builds(), 1, "not tried again by itself");
}

/// F126: choosing "Advanced" again tries it again, and it works; the lates of
/// before are forgotten.
#[test]
fn a_new_attempt_that_succeeds_brings_advanced_back() {
    let mut call = Call::delays();
    call.machine.takes(FOREVER);
    call.speak(100);
    call.assert_shown(NoiseStatus::AdvancedTooSlow, NoiseReduction::Standard);

    call.machine.takes(Duration::ZERO);
    call.stage.set(NoiseReduction::Advanced);
    assert_eq!(call.stage.status(), NoiseStatus::AsChosen);
    call.speak(10);
    call.assert_shown(NoiseStatus::AsChosen, NoiseReduction::Advanced);
    assert_eq!(call.machine.builds(), 2);
    call.stall(Duration::from_millis(15));
    call.speak(10);
    call.assert_shown(NoiseStatus::AsChosen, NoiseReduction::Advanced);

    call.stage.set(NoiseReduction::Advanced);
    call.speak(10);
    assert_eq!(call.machine.builds(), 2, "nothing to try again");
}

/// F126: the new attempt fails, for another reason: it is the one shown.
#[test]
fn a_new_attempt_that_fails_says_why() {
    let mut call = Call::delays();
    call.machine.takes(FOREVER);
    call.speak(100);
    call.assert_shown(NoiseStatus::AdvancedTooSlow, NoiseReduction::Standard);

    call.machine.breaks_the_model(true);
    call.stage.set(NoiseReduction::Advanced);
    call.speak(10);
    call.assert_shown(NoiseStatus::AdvancedFailed, NoiseReduction::Standard);
    assert_eq!(call.machine.builds(), 2);
    call.assert_whole(call.blocks() - 10, STANDARD_DELAY);
}

/// F126: the next start of the microphone, at the next launch or on another
/// device, tries again.
#[test]
fn the_next_start_of_the_microphone_tries_again() {
    let mut call = Call::delays();
    call.machine.takes(FOREVER);
    call.speak(100);
    call.assert_shown(NoiseStatus::AdvancedTooSlow, NoiseReduction::Standard);
    call.machine.takes(Duration::ZERO);

    let standard: BuildStandard = || Box::new(Delayed::new(STANDARD_DELAY));
    let mut relaunched = Call::on(call.machine.clone(), ManualClock::default(), standard);
    relaunched.speak(10);
    relaunched.assert_shown(NoiseStatus::AsChosen, NoiseReduction::Advanced);

    call.stage.retry();
    call.speak(10);
    call.assert_shown(NoiseStatus::AsChosen, NoiseReduction::Advanced);
    assert_eq!(call.machine.builds(), 3);
}

/// Another level chosen while "Standard" stands in: it applies at its own
/// delay, and the late reducer is returned.
#[test]
fn a_level_chosen_during_a_late_block_applies() {
    let levels = [
        (NoiseReduction::Off, 0),
        (NoiseReduction::Standard, STANDARD_DELAY),
    ];
    for (level, delay) in levels {
        let mut call = Call::delays();
        call.machine.takes(FOREVER);
        call.speak(3);
        call.stage.set(level);
        call.speak(20);
        call.assert_shown(NoiseStatus::AsChosen, level);
        call.assert_whole(call.blocks() - 19, delay);
        assert!(!call.stage.advanced.is_ready());
    }
}

/// F447: the microphone opens while "Advanced" is late, or late because it is
/// forgetting: nothing from before comes back, and what follows is whole from
/// its first sample.
#[test]
fn an_opening_while_advanced_is_late_loses_nothing_and_brings_nothing_back() {
    for stalled in [false, true] {
        let mut call = Call::delays();
        call.machine.forgets_in(Duration::from_millis(20));
        if stalled {
            call.stall(Duration::from_millis(35));
        }
        call.stage.forget();
        let opened = call.blocks();
        call.speak(50);
        call.assert_whole(opened + ADVANCED_DELAY, ADVANCED_DELAY);
        let before = &call.output[opened * N..(opened + ADVANCED_DELAY) * N];
        let loudest = before.iter().fold(0.0_f32, |most, x| most.max(x.abs()));
        assert!(loudest <= FORGET_AMPLITUDE, "{stalled}: {loudest}");
        call.assert_shown(NoiseStatus::AsChosen, NoiseReduction::Advanced);
    }
}

/// Opening the microphone often on a machine slow to forget is not slowness.
#[test]
fn forgetting_does_not_count_as_a_late_block() {
    let mut call = Call::delays();
    call.machine.forgets_in(Duration::from_millis(20));
    for _ in 0..5 * LATE_LIMIT {
        call.stage.forget();
        call.speak(10);
        call.assert_shown(NoiseStatus::AsChosen, NoiseReduction::Advanced);
    }
}
