//! Tests of the codec: round trip, lost frames, share sound, and the change of
//! encoder with the bitrate of the channel.

use super::*;
use crate::audio::test_signals::{rising_zero_crossings, rms, sine};

fn frames(signal: &[f32]) -> impl Iterator<Item = [f32; FRAME_SAMPLES]> + '_ {
    signal.as_chunks::<FRAME_SAMPLES>().0.iter().copied()
}

#[test]
fn opus_round_trip_keeps_level_and_pitch() {
    let input = sine(440.0, 0.5, 48_000);
    let mut encoder = VoiceEncoder::new(Bitrate::DEFAULT).unwrap();
    let mut decoder = VoiceDecoder::new().unwrap();
    let mut output = Vec::new();
    for frame in frames(&input) {
        let packet = encoder.encode(&frame).unwrap().to_vec();
        assert!(!packet.is_empty() && packet.len() <= MAX_PACKET);
        let mut decoded = [0.0; FRAME_SAMPLES];
        decoder.decode(&packet, &mut decoded).unwrap();
        output.extend_from_slice(&decoded);
    }
    // After the codec warms up, same level and same pitch.
    let (input, output) = (&input[9_600..], &output[9_600..]);
    let ratio = rms(output) / rms(input);
    assert!((0.8..1.2).contains(&ratio), "level ratio {ratio}");
    let crossings = rising_zero_crossings(output) as i64;
    assert!((crossings - rising_zero_crossings(input) as i64).abs() <= 2);
}

#[test]
fn bitrate_follows_the_channel_setting() {
    let input = sine(440.0, 0.5, 48_000);
    let size = |kbps| {
        let mut encoder = VoiceEncoder::new(Bitrate::from_kbps(kbps).unwrap()).unwrap();
        frames(&input)
            .map(|frame| encoder.encode(&frame).unwrap().len())
            .sum::<usize>()
    };
    let (low, high) = (size(32), size(128));
    // One second of signal: about 4 KB at 32 kbit/s, 16 KB at 128.
    assert!(low < 5_000, "{low} bytes at 32 kbit/s");
    assert!(high > 2 * low, "{high} bytes at 128 kbit/s");
    let mut encoder = VoiceEncoder::new(Bitrate::from_kbps(32).unwrap()).unwrap();
    encoder
        .set_bitrate(Bitrate::from_kbps(128).unwrap())
        .unwrap();
}

/// At every way of encoding (F26).
#[test]
fn lost_frames_are_concealed() {
    for bitrate in [Bitrate::DEFAULT, kbps(96)] {
        let mut encoder = VoiceEncoder::new(bitrate).unwrap();
        let mut decoder = VoiceDecoder::new().unwrap();
        let mut frame = [0.0; FRAME_SAMPLES];
        for input in frames(&sine(440.0, 0.5, 9_600)) {
            let packet = encoder.encode(&input).unwrap().to_vec();
            decoder.decode(&packet, &mut frame).unwrap();
        }
        // The lost frame is extrapolated: neither abrupt silence nor saturation.
        decoder.conceal(&mut frame).unwrap();
        assert!(rms(&frame) > 0.05, "concealment {}", rms(&frame));
        assert!(frame.iter().all(|sample| sample.abs() <= 1.0));
        assert!(decoder.decode(&[0xFF; 3], &mut frame).is_err());
    }
}

#[cfg(feature = "share")]
#[test]
fn share_audio_keeps_left_and_right_apart() {
    let (left, right) = (sine(440.0, 0.4, 48_000), sine(1_000.0, 0.2, 48_000));
    let mut encoder = ShareAudioEncoder::new().unwrap();
    let mut decoder = ShareAudioDecoder::new().unwrap();
    let (mut decoded_left, mut decoded_right) = (Vec::new(), Vec::new());
    for (left, right) in frames(&left).zip(frames(&right)) {
        let mut stereo = [0.0; STEREO_FRAME_SAMPLES];
        for (index, pair) in stereo.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            pair.copy_from_slice(&[left[index], right[index]]);
        }
        let packet = encoder.encode(&stereo).unwrap().to_vec();
        // 128 kbit/s: about 320 bytes per 20 ms frame.
        assert!(packet.len() <= MAX_PACKET);
        let mut out = [0.0; STEREO_FRAME_SAMPLES];
        decoder.decode(&packet, &mut out).unwrap();
        decoded_left.extend(out.iter().step_by(2));
        decoded_right.extend(out.iter().skip(1).step_by(2));
    }
    // After the codec warms up: each channel keeps its pitch
    // and its level.
    let (decoded_left, decoded_right) = (&decoded_left[9_600..], &decoded_right[9_600..]);
    let crossings = |signal: &[f32]| rising_zero_crossings(signal) as i64;
    assert!((crossings(decoded_left) - crossings(&left[9_600..])).abs() <= 2);
    assert!((crossings(decoded_right) - crossings(&right[9_600..])).abs() <= 2);
    assert!(rms(decoded_left) > 1.5 * rms(decoded_right));
    // Lost frame: concealed, without saturation.
    let mut out = [0.0; STEREO_FRAME_SAMPLES];
    decoder.decode(&[], &mut out).unwrap();
    assert!(out.iter().all(|sample| sample.abs() <= 1.0));
}

fn kbps(kbps: u32) -> Bitrate {
    Bitrate::from_kbps(kbps).unwrap()
}

/// What a listener hears of `input`, the bitrate set before some frames.
fn heard(input: &[f32], start: Bitrate, changes: &[(usize, Bitrate)]) -> Vec<f32> {
    let mut encoder = VoiceEncoder::new(start).unwrap();
    let mut decoder = VoiceDecoder::new().unwrap();
    let mut output = Vec::new();
    for (index, frame) in frames(input).enumerate() {
        if let Some((_, bitrate)) = changes.iter().find(|(at, _)| *at == index) {
            encoder.set_bitrate(*bitrate).unwrap();
        }
        let mut decoded = [0.0; FRAME_SAMPLES];
        let packet = encoder.encode(&frame).unwrap();
        decoder.decode(packet, &mut decoded).unwrap();
        output.extend_from_slice(&decoded);
    }
    output
}

/// Delay of the codec, measured on a click, in samples.
fn delay(start: Bitrate, changes: &[(usize, Bitrate)]) -> usize {
    let click = 10 * FRAME_SAMPLES + 100;
    let mut input = vec![0.0; 20 * FRAME_SAMPLES];
    input[click] = 0.9;
    let output = heard(&input, start, changes);
    let loudest = (0..output.len()).max_by(|a, b| output[*a].abs().total_cmp(&output[*b].abs()));
    loudest.unwrap() - click
}

/// 6.5 ms below 96 kbit/s, 2.5 from there on, in both ways of getting there.
#[test]
fn the_voice_comes_4_ms_sooner_from_96_kbps() {
    for (bitrate, expected) in [(64, 312), (95, 312), (96, 120), (128, 120)] {
        assert_eq!(delay(kbps(bitrate), &[]), expected, "{bitrate} kbit/s");
    }
    assert_eq!(delay(kbps(64), &[(5, kbps(96))]), 120);
    assert_eq!(delay(kbps(64), &[(3, kbps(96)), (6, kbps(64))]), 312);
}

/// 64 → 96 → 64 kbit/s in the middle of a sound: the level holds, over each
/// 4 ms. That is the time gained then given back, and one period of the sine:
/// the sound that follows fits the one before.
#[test]
fn a_change_of_encoder_is_not_heard() {
    let input = sine(250.0, 0.3, 48_000);
    let output = heard(&input, kbps(64), &[(20, kbps(96)), (35, kbps(64))]);
    let expected = rms(&input);
    let joins = [20, 35].map(|frame| frame * FRAME_SAMPLES / 192);
    for (index, period) in output.as_chunks::<192>().0.iter().enumerate().skip(25) {
        let level = 20.0 * (rms(period) / expected).log10();
        // The first 4 ms mix the last sound of an encoder with the first of
        // the other.
        let limit = if joins.contains(&index) { 3.0 } else { 0.5 };
        assert!(level.abs() < limit, "{level} dB at {} ms", index * 4);
    }
}

/// The hum of the mains and the thumps on a desk are as faint from 96 kbit/s,
/// where Opus no longer takes them out, as just below.
#[test]
fn low_noise_is_reduced_alike_at_every_bitrate() {
    for hertz in [20.0, 30.0, 50.0, 60.0, 100.0, 200.0] {
        let input = sine(hertz, 0.3, 96_000);
        let level = |bitrate| {
            let output = heard(&input, bitrate, &[]);
            20.0 * (rms(&output[48_000..]) / rms(&input)).log10()
        };
        let (below, above) = (level(kbps(95)), level(kbps(96)));
        assert!((below - above).abs() < 0.5, "{hertz} Hz: {below}, {above}");
    }
}

/// Only the bitrate and the application change: the rest stays as Opus sets it.
#[test]
fn the_other_settings_outlive_a_change_of_encoder() {
    let settings = |encoder: &mut VoiceEncoder| {
        let encoder = &mut encoder.encoder;
        (
            (
                encoder.get_inband_fec().unwrap(),
                encoder.get_dtx().unwrap(),
            ),
            encoder.get_packet_loss_perc().unwrap(),
            encoder.get_complexity().unwrap(),
            encoder.get_signal().unwrap(),
            (
                encoder.get_vbr().unwrap(),
                encoder.get_vbr_constraint().unwrap(),
            ),
            encoder.get_prediction_disabled().unwrap(),
        )
    };
    let mut encoder = VoiceEncoder::new(kbps(64)).unwrap();
    let before = settings(&mut encoder);
    let frame = [0.1; FRAME_SAMPLES];
    for (bitrate, application) in [
        (kbps(96), Application::LowDelay),
        (kbps(128), Application::LowDelay),
        (kbps(64), Application::Voip),
    ] {
        encoder.encode(&frame).unwrap();
        encoder.set_bitrate(bitrate).unwrap();
        encoder.encode(&frame).unwrap();
        assert_eq!(encoder.encoder.get_application().unwrap(), application);
        assert_eq!(settings(&mut encoder), before);
        let bits = i32::try_from(bitrate.kbps() * 1000).unwrap();
        assert_eq!(
            encoder.encoder.get_bitrate().unwrap(),
            opus::Bitrate::Bits(bits)
        );
    }
}

/// F447: the frame kept for the next encoder is forgotten with the rest, before
/// or after the change.
#[test]
fn nothing_said_before_a_fresh_start_goes_through_a_change_of_encoder() {
    let loud = sine(440.0, 0.8, FRAME_SAMPLES);
    let loud = loud.as_chunks::<FRAME_SAMPLES>().0[0];
    for reset_first in [true, false] {
        let mut encoder = VoiceEncoder::new(kbps(64)).unwrap();
        encoder.encode(&loud).unwrap();
        if reset_first {
            encoder.reset().unwrap();
            encoder.set_bitrate(kbps(96)).unwrap();
        } else {
            encoder.set_bitrate(kbps(96)).unwrap();
            encoder.reset().unwrap();
        }
        let packet = encoder.encode(&[0.0; FRAME_SAMPLES]).unwrap();
        let mut decoded = [0.0; FRAME_SAMPLES];
        let mut decoder = VoiceDecoder::new().unwrap();
        decoder.decode(packet, &mut decoded).unwrap();
        assert!(rms(&decoded) < 1e-4, "{} heard", rms(&decoded));
    }
}
