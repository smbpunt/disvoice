//! T165 (d), throwaway: a step of the audio thread with 16 voices and 3
//! share sounds, at the pace of the real thread. Run alone, in release:
//! `cargo test --release -p disvoice-client-core --features deepfilter --lib
//! proto_t165 -- --ignored --nocapture --test-threads=1`.

use std::time::Instant;

use super::*;
use crate::audio::codec::{STEREO_FRAME_SAMPLES, ShareAudioEncoder};

const LOOP_FRAMES: usize = 100;

/// Two seconds of a voice: tones that swell and fade, and some breath.
fn voice(index: usize) -> Vec<Arc<[u8]>> {
    let pitch = 110.0 + 14.0 * index as f32;
    let length = LOOP_FRAMES * FRAME_SAMPLES;
    let breath = white_noise(0.02, length, index as u64 + 1);
    let signal: Vec<f32> = [1.0, 2.0, 3.0, 5.0, 8.0]
        .iter()
        .map(|harmonic| sine_at(pitch * harmonic, 0.12 / harmonic, length, SAMPLE_RATE))
        .fold(breath, |sum, tone| sum.iter().zip(tone).map(|(a, b)| a + b).collect())
        .iter()
        .enumerate()
        .map(|(at, value)| value * (0.6 + 0.4 * (at as f32 / 9_000.0).sin()))
        .collect();
    let mut encoder = VoiceEncoder::new(Bitrate::DEFAULT).unwrap();
    signal
        .as_chunks::<FRAME_SAMPLES>()
        .0
        .iter()
        .map(|frame| Arc::from(encoder.encode(frame).unwrap()))
        .collect()
}

/// Two seconds of music-like stereo.
fn share(index: usize) -> Vec<Arc<[u8]>> {
    let length = LOOP_FRAMES * FRAME_SAMPLES;
    let left = sine_at(330.0 + 50.0 * index as f32, 0.2, length, SAMPLE_RATE);
    let right = sine_at(495.0, 0.2, length, SAMPLE_RATE);
    let hiss = white_noise(0.1, length, index as u64 + 50);
    let mut encoder = ShareAudioEncoder::new().unwrap();
    (0..LOOP_FRAMES)
        .map(|frame| {
            let mut stereo = [0.0; STEREO_FRAME_SAMPLES];
            for (at, pair) in stereo.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let at = frame * FRAME_SAMPLES + at;
                *pair = [left[at] + hiss[at], right[at] - hiss[at]];
            }
            Arc::from(encoder.encode(&stereo).unwrap())
        })
        .collect()
}

fn measure(name: &str, settings: AudioSettings, voices: usize, shares: usize, seconds: usize) {
    let mut rig = rig(settings, SAMPLE_RATE, 2);
    let voices: Vec<_> = (0..voices).map(voice).collect();
    let shares: Vec<_> = (0..shares).map(share).collect();
    let microphone = sine_at(180.0, 0.3, SAMPLE_RATE as usize, SAMPLE_RATE);
    let (mut all, mut busy) = (Vec::new(), Vec::new());
    let start = Instant::now();
    let mut clocked = Duration::ZERO;
    let mut heard = 0.0f32;
    for tick in 0..seconds * 100 {
        if tick % 2 == 0 {
            let number = tick / 2;
            let frame = |id: usize, packets: &Vec<Arc<[u8]>>| IncomingFrame {
                user_id: user(id as u64 + 1),
                rtp_time: (number * FRAME_SAMPLES) as u64,
                payload: Arc::clone(&packets[number % LOOP_FRAMES]),
            };
            for (id, packets) in voices.iter().enumerate() {
                rig.incoming.try_send(frame(id, packets)).unwrap();
            }
            for (id, packets) in shares.iter().enumerate() {
                rig.share.try_send(frame(100 + id, packets)).unwrap();
            }
        }
        let at = tick % 100 * 480;
        let interleaved: Vec<f32> = microphone[at..at + 480].iter().flat_map(|s| [*s, *s]).collect();
        rig.mic.write(&interleaved, identity);
        // Five steps of 2 ms, as the thread does.
        for step in 0..5u32 {
            let due = TICK * tick as u32 + POLL * step;
            let left = due.saturating_sub(start.elapsed());
            std::thread::sleep(left);
            let now = start.elapsed();
            rig.clock.advance(now - clocked);
            clocked = now;
            let queued = rig.worker.output.link.queued();
            let begin = Instant::now();
            assert_eq!(rig.worker.step(), Flow::Continue);
            let spent = begin.elapsed().as_secs_f64() * 1000.0;
            // The first second fills the buffers and the models.
            if tick >= 100 {
                all.push(spent);
                if rig.worker.output.link.queued() > queued {
                    busy.push(spent);
                }
            }
        }
        let mut out = [0.0; 960];
        rig.speaker.fill(&mut out, identity);
        heard = heard.max(rms(&out));
        while rig.outgoing.try_recv().is_ok() {}
    }
    for (kind, mut samples) in [("all steps", all), ("steps that mix", busy)] {
        samples.sort_by(f64::total_cmp);
        let at = |p: f64| samples[((samples.len() - 1) as f64 * p) as usize];
        println!(
            "{name}, {kind}: n={} p50={:.2} p95={:.2} p99={:.2} p99.9={:.2} max={:.2} ms",
            samples.len(), at(0.5), at(0.95), at(0.99), at(0.999), at(1.0)
        );
    }
    println!("   loudest 10 ms heard: rms {heard:.2}");
}

#[test]
#[ignore = "measure of T165, at real pace"]
fn a_step_with_three_shares_and_sixteen_voices() {
    let seconds = std::env::var("T165_SECONDS").map_or(30, |s| s.parse().unwrap());
    let with = |noise_reduction| AudioSettings {
        noise_reduction,
        echo_cancellation: Toggle::On,
        ..AudioSettings::default()
    };
    measure("16 voices, 1 share, standard", with(NoiseReduction::Standard), 16, 1, seconds);
    measure("16 voices, 3 shares, standard", with(NoiseReduction::Standard), 16, 3, seconds);
    // Witnesses: what the advanced reduction costs without the shares.
    #[cfg(feature = "deepfilter")]
    for (name, shares) in [
        ("16 voices, no share, advanced", 0),
        ("16 voices, 1 share, advanced", 1),
        ("16 voices, 3 shares, advanced", 3),
    ] {
        measure(name, with(NoiseReduction::Advanced), 16, shares, seconds);
    }
}
