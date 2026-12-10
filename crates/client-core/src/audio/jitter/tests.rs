//! Tests of the jitter buffer, on simulated streams.

use super::*;

fn ms(value: f64) -> Duration {
    Duration::from_secs_f64(value / 1000.0)
}

fn payload(index: u64) -> Arc<[u8]> {
    Arc::from(index.to_be_bytes().as_slice())
}

fn frame(index: u64) -> Playout {
    Playout::Frame(payload(index))
}

/// Simulated stream: frame `i` leaves at `i × period` ms and arrives `delay(i)` ms
/// later; the player draws a frame every 20 ms. Returns what was
/// played and the largest number of frames kept.
fn simulate(
    buffer: &mut JitterBuffer,
    count: u64,
    period: f64,
    delay: impl Fn(u64) -> f64,
) -> (Vec<Playout>, usize) {
    let mut arrivals: Vec<(f64, u64)> = (0..count)
        .map(|index| (index as f64 * period + delay(index), index))
        .collect();
    arrivals.sort_by(|a, b| a.0.total_cmp(&b.0));
    let end = arrivals.last().map_or(0.0, |last| last.0) + 200.0;
    let (mut played, mut peak, mut next) = (Vec::new(), 0, 0);
    let mut tick = 0.0;
    while tick < end {
        while next < arrivals.len() && arrivals[next].0 <= tick {
            let (time, index) = arrivals[next];
            buffer.push(index, payload(index), ms(time));
            next += 1;
        }
        peak = peak.max(buffer.buffered());
        played.push(buffer.pop(ms(tick)));
        tick += 20.0;
    }
    (played, peak)
}

/// Reproducible pseudo-random noise in [0, 1).
fn noise(index: u64) -> f64 {
    let mixed = index.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(17);
    (mixed >> 11) as f64 / (1u64 << 53) as f64
}

fn count_frames(played: &[Playout]) -> usize {
    played
        .iter()
        .filter(|playout| matches!(playout, Playout::Frame(_)))
        .count()
}

#[test]
fn low_jitter_targets_20_ms_and_plays_everything() {
    let mut buffer = JitterBuffer::new();
    let (played, _) = simulate(&mut buffer, 500, 20.0, |index| 40.0 + noise(index));
    assert_eq!(buffer.target_delay(), Duration::from_millis(20));
    assert_eq!(count_frames(&played), 500);
}

#[test]
fn high_jitter_raises_the_target_without_exceeding_60_ms() {
    let mut buffer = JitterBuffer::new();
    let (played, _) = simulate(&mut buffer, 500, 20.0, |index| 40.0 + 60.0 * noise(index));
    assert_eq!(buffer.target_delay(), Duration::from_millis(60));
    // Despite a 60 ms jitter, almost everything is played.
    assert!(count_frames(&played) > 450, "{}", count_frames(&played));

    // Average jitter: intermediate target.
    let mut buffer = JitterBuffer::new();
    simulate(&mut buffer, 500, 20.0, |index| 40.0 + 20.0 * noise(index));
    assert_eq!(buffer.target_delay(), Duration::from_millis(40));
}

#[test]
fn missing_frames_are_reported_lost() {
    let mut buffer = JitterBuffer::new();
    for index in [0, 1, 3, 4] {
        buffer.push(index, payload(index), Duration::ZERO);
    }
    let played: Vec<Playout> = (0..7).map(|_| buffer.pop(Duration::ZERO)).collect();
    let expected = [frame(0), frame(1), Playout::Lost, frame(3), frame(4)];
    assert_eq!(played[..5], expected);
    // Empty buffer: one concealed frame, then silence.
    assert_eq!(played[5..], [Playout::Lost, Playout::Idle]);
}

#[test]
fn out_of_order_frames_are_put_back_in_order() {
    let mut buffer = JitterBuffer::new();
    for index in [12, 10, 11] {
        buffer.push(index, payload(index), Duration::ZERO);
    }
    assert_eq!(buffer.pop(Duration::ZERO), frame(10));
    buffer.push(14, payload(14), Duration::ZERO);
    buffer.push(13, payload(13), Duration::ZERO);
    let played: Vec<Playout> = (0..4).map(|_| buffer.pop(Duration::ZERO)).collect();
    assert_eq!(played, [frame(11), frame(12), frame(13), frame(14)]);
}

#[test]
fn duplicates_and_late_frames_are_dropped() {
    let mut buffer = JitterBuffer::new();
    buffer.push(0, payload(0), Duration::ZERO);
    buffer.push(0, payload(0), Duration::ZERO);
    buffer.push(2, payload(2), Duration::ZERO);
    assert_eq!(buffer.pop(Duration::ZERO), frame(0));
    assert_eq!(buffer.pop(Duration::ZERO), Playout::Lost);
    // Frame 1 arrives after being concealed: too late.
    buffer.push(1, payload(1), Duration::ZERO);
    buffer.push(0, payload(0), Duration::ZERO);
    assert_eq!(buffer.pop(Duration::ZERO), frame(2));
    assert_eq!(buffer.pop(Duration::ZERO), Playout::Lost);
    assert_eq!(buffer.pop(Duration::ZERO), Playout::Idle);
}

#[test]
fn a_short_burst_is_played_after_the_target_delay() {
    let mut buffer = JitterBuffer::new();
    // Strong jitter: the target goes to 60 ms.
    simulate(&mut buffer, 300, 20.0, |index| 60.0 * noise(index));
    assert_eq!(buffer.target_delay(), Duration::from_millis(60));
    // A single frame arrives: it is played after 60 ms of waiting.
    let start = ms(300.0 * 20.0 + 30.0);
    buffer.push(300, payload(300), start);
    assert_eq!(buffer.pop(start), Playout::Idle);
    assert_eq!(buffer.pop(start + ms(40.0)), Playout::Idle);
    assert_eq!(buffer.pop(start + ms(60.0)), frame(300));
}

#[test]
fn memory_stays_bounded_and_jumps_restart_the_stream() {
    let mut buffer = JitterBuffer::new();
    for index in 0..1_000 {
        buffer.push(index, payload(index), Duration::ZERO);
        assert!(buffer.buffered() <= SLOTS);
    }
    assert!(matches!(buffer.pop(Duration::ZERO), Playout::Frame(_)));

    // Nouveau flux, horodatages repartis de plus bas (nouvelle session).
    buffer.push(5, payload(5), Duration::ZERO);
    assert_eq!(buffer.buffered(), 1);
    assert_eq!(buffer.pop(Duration::ZERO), frame(5));
}

#[test]
fn clock_drift_is_absorbed_by_skipping_frames() {
    // The sender is 2% faster than our playback.
    let mut buffer = JitterBuffer::new();
    let (played, peak) = simulate(&mut buffer, 2_000, 19.6, |index| 30.0 + noise(index));
    assert!(peak <= 4, "{peak} frames kept");
    let lost = played
        .iter()
        .filter(|playout| **playout == Playout::Lost)
        .count();
    assert!(lost <= 1, "{lost} frames concealed");
    // The skipped frames make up for the lead: about 2%.
    let frames = count_frames(&played);
    assert!((1_920..2_000).contains(&frames), "{frames} frames played");

    // The sender is slower: the buffer empties and fills up again,
    // without growing.
    let mut buffer = JitterBuffer::new();
    let (played, peak) = simulate(&mut buffer, 1_000, 21.0, |index| 30.0 + noise(index));
    assert!(peak <= 3, "{peak} frames kept");
    assert_eq!(count_frames(&played), 1_000);
}
