//! Voice sent and received, cuts, echo, device change, stop.

use super::*;

#[test]
fn speech_produces_frames_level_and_speaking_events() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 1);
    rig.speak(440.0, 0.0, 100);
    assert!(rig.sent().is_empty());
    assert_eq!(*rig.level.borrow(), Level::SILENCE);

    rig.speak(440.0, 0.3, 200);
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Speaking);
    assert!((rig.level.borrow().dbfs() + 13.5).abs() < 1.0);
    let sequences: Vec<u64> = rig.sent().iter().map(|frame| frame.sequence).collect();
    assert_eq!(sequences, (5..15).collect::<Vec<_>>());

    rig.speak(440.0, 0.0, 600);
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);
    assert_eq!(rig.sent().len(), 15, "maintien de 300 ms");
}

#[test]
fn devices_at_other_rates_and_channel_counts_are_converted() {
    let mut rig = rig(plain_settings(), 44_100, 2);
    rig.speak(440.0, 0.3, 1_000);
    let frames = rig.sent();
    assert!((49..=50).contains(&frames.len()), "{} trames", frames.len());
    let mut decoder = VoiceDecoder::new().unwrap();
    let mut decoded = Vec::new();
    for frame in &frames {
        let mut pcm = [0.0; FRAME_SAMPLES];
        decoder.decode(&frame.payload, &mut pcm).unwrap();
        decoded.extend_from_slice(&pcm);
    }
    let tail = &decoded[9_600..];
    let expected = 440.0 * tail.len() as f32 / SAMPLE_RATE as f32;
    let crossings = rising_zero_crossings(tail) as f32;
    assert!(
        (crossings - expected).abs() <= 3.0,
        "{crossings} / {expected}"
    );
}

#[test]
fn mute_and_deafen_apply_while_running() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 1);
    rig.speak(440.0, 0.3, 100);
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Speaking);
    rig.commands
        .send(Command::Mute(MuteState::MicMuted))
        .unwrap();
    rig.sent();
    rig.speak(440.0, 0.3, 300);
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);
    assert!(rig.sent().is_empty());

    rig.commands.send(Command::Mute(MuteState::Open)).unwrap();
    rig.speak(440.0, 0.3, 100);
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Speaking);
    assert_eq!(rig.sent().len(), 5);

    rig.commands
        .send(Command::Mute(MuteState::Deafened))
        .unwrap();
    rig.speak(440.0, 0.3, 100);
    assert!(rig.sent().is_empty());
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);
}

/// Another participant sends `far` (mono 48 kHz) while the microphone
/// picks up `echo × what the speaker plays`; returns the frames sent
/// during the last second.
fn talk_over_speaker(rig: &mut Rig, far: &[f32], echo: f32) -> usize {
    let mut encoder = VoiceEncoder::new(Bitrate::DEFAULT).unwrap();
    let mut last_second = 0;
    let total = far.len() / FRAME_SAMPLES;
    for (index, frame) in far.as_chunks::<FRAME_SAMPLES>().0.iter().enumerate() {
        let payload = Arc::from(encoder.encode(frame).unwrap());
        let incoming = IncomingFrame {
            user_id: user(2),
            rtp_time: index as u64 * FRAME_SAMPLES as u64,
            payload,
        };
        rig.incoming.try_send(incoming).unwrap();
        for _ in 0..2 {
            let heard: Vec<f32> = rig.played[rig.played.len().saturating_sub(480)..]
                .iter()
                .map(|sample| sample * echo)
                .collect();
            rig.tick(&heard);
        }
        let sent = rig.sent().len();
        if index + 50 >= total {
            last_second += sent;
        }
    }
    last_second
}

#[test]
fn received_voices_are_played_with_their_volume() {
    let far = sine_at(300.0, 0.4, 48_000, SAMPLE_RATE);
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 1);
    talk_over_speaker(&mut rig, &far, 0.0);
    assert!(
        rms(&rig.played[24_000..]) > 0.2,
        "{}",
        rms(&rig.played[24_000..])
    );

    rig.commands
        .send(Command::UserVolume(
            user(2),
            UserVolume::from_percent(0).unwrap(),
        ))
        .unwrap();
    rig.played.clear();
    talk_over_speaker(&mut rig, &far, 0.0);
    assert_eq!(rms(&rig.played[4_800..]), 0.0);
}

#[test]
fn echo_of_the_speaker_is_not_sent_back() {
    // Simulated far-end speech: modulated noise, more realistic than a pure tone.
    let far: Vec<f32> = white_noise(0.4, 4 * 48_000, 9)
        .iter()
        .enumerate()
        .map(|(index, sample)| sample * (0.6 + 0.4 * (index as f32 / 3_000.0).sin()))
        .collect();
    // The echo reaches the microphone at about -20 dBFS; activation threshold at -40.
    let threshold = VoiceThreshold::from_dbfs(-40.0).unwrap();
    let settings = AudioSettings {
        threshold,
        ..plain_settings()
    };
    let mut without = rig(settings.clone(), SAMPLE_RATE, 1);
    let echoed = talk_over_speaker(&mut without, &far, 0.5);
    assert!(
        echoed >= 45,
        "without cancellation, the echo goes out: {echoed} frames"
    );

    let settings = AudioSettings {
        echo_cancellation: Toggle::On,
        ..settings
    };
    let mut with = rig(settings, SAMPLE_RATE, 1);
    let cancelled = talk_over_speaker(&mut with, &far, 0.5);
    assert!(cancelled <= 5, "with cancellation: {cancelled} frames");
}

#[test]
fn devices_are_switched_while_running() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 1);
    let second = DeviceChoice::Device("fake:b".into());
    let clock = Arc::new(rig.clock.clone());
    let link = rig
        .devices
        .open_input(&second, clock, CallLength::System)
        .unwrap();
    rig.commands.send(Command::Input(link)).unwrap();
    let Ok(FakeStream::Input { device, sink, .. }) = rig.streams.try_recv() else {
        panic!("microphone expected");
    };
    assert_eq!(device, "b");
    // The old microphone is no longer listened to, the new one is.
    rig.speak(440.0, 0.3, 100);
    assert!(rig.sent().is_empty());
    rig.mic = sink;
    rig.speak(440.0, 0.3, 100);
    assert_eq!(rig.sent().len(), 5);

    let link = rig
        .devices
        .open_output(&second, CallLength::System)
        .unwrap();
    rig.commands.send(Command::Output(link)).unwrap();
    let Ok(FakeStream::Output { source, .. }) = rig.streams.try_recv() else {
        panic!("speaker expected");
    };
    rig.speaker = source;
    rig.tick(&[]);
}

/// F20: after each step, the speaker has its next call ready and 10 ms more:
/// a step that comes a little late leaves no hole in what is played. The real
/// thread steps several times within these 10 ms.
#[test]
fn the_speaker_finds_its_next_call_and_a_margin_ready() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 1);
    for call in 0..50 {
        rig.tick(&[0.0; 480]);
        assert_eq!(rig.worker.step(), Flow::Continue);
        let ready = rig.worker.output.link.queued();
        assert!(ready >= 960, "{ready} samples ready after call {call}");
    }
    assert!(POLL * 4 <= TICK, "{POLL:?} between two steps");
}

/// F20, F22: a speaker callback so late that it asks for more than its buffer
/// holds does not stop the processing thread: the voice still goes out, and
/// sounds are still played. In a thread of its own: a step that never ends
/// must fail the test, not hang it.
#[test]
fn a_speaker_call_longer_than_its_buffer_does_not_stop_the_voice() {
    for (rate, late_ms) in [(48_000, 191), (48_000, 1_000), (44_100, 250)] {
        let (running, finished) = std_mpsc::channel::<()>();
        let thread = std::thread::spawn(move || {
            let _running = running;
            let mut rig = rig(plain_settings(), rate, 1);
            rig.speak(440.0, 0.3, 100);
            let mut late = vec![0.0; rate as usize * late_ms / 1000];
            rig.speaker.fill(&mut late, identity);
            rig.sent();
            rig.commands.send(Command::Cue(CueKind::Joined)).unwrap();
            rig.played.clear();
            rig.speak(440.0, 0.3, 500);
            (rig.sent().len(), rms(&rig.played))
        });
        let ended = finished.recv_timeout(Duration::from_secs(20));
        let stuck = ended == Err(std_mpsc::RecvTimeoutError::Timeout);
        assert!(!stuck, "processing thread stuck");
        let (frames, played) = thread.join().expect("test thread");
        assert!((24..=25).contains(&frames), "{rate} Hz: {frames} frames");
        assert!(played > 0.02, "{rate} Hz: cue not played, {played}");
    }
}

/// The lead taken for one long call, at the opening or after a hitch, does not
/// delay the voice for good, and the speaker never misses a sample while it is
/// given back.
#[test]
fn the_lead_taken_for_a_long_call_is_given_back_without_a_gap() {
    // Regular calls of 480 frames, 10 ms of margin, frames of 960.
    let usual = 480 + 480 + FRAME_SAMPLES;
    for (ticks_before, long_call) in [(0, 1_056), (100, 1_056), (100, 4_800)] {
        let mut rig = rig(plain_settings(), SAMPLE_RATE, 1);
        for _ in 0..ticks_before {
            rig.tick(&[]);
        }
        rig.speaker.fill(&mut vec![0.0; long_call], identity);
        let mut most = 0;
        for tick in 0..400 {
            assert_eq!(rig.worker.step(), Flow::Continue);
            let queued = rig.worker.output.link.queued();
            assert!(queued >= 480, "gap at tick {tick} after {long_call}");
            rig.tick(&[]);
            if tick >= 300 {
                most = most.max(queued);
            }
        }
        assert!(most < usual, "{most} frames kept after {long_call}");
    }
}

#[test]
fn the_worker_stops_on_command_or_when_the_engine_is_gone() {
    let mut stopped = rig(plain_settings(), SAMPLE_RATE, 1);
    stopped.commands.send(Command::Stop).unwrap();
    assert_eq!(stopped.worker.step(), Flow::Stop);

    // The engine is gone: no more command senders.
    let mut orphaned = rig(plain_settings(), SAMPLE_RATE, 1);
    let (orphan, _) = mpsc::unbounded_channel();
    drop(std::mem::replace(&mut orphaned.commands, orphan));
    assert_eq!(orphaned.worker.step(), Flow::Stop);

    // Stop after the sound (F58): it goes to the end, the microphone is no longer listened to.
    let mut finishing = rig(plain_settings(), SAMPLE_RATE, 1);
    finishing
        .commands
        .send(Command::Cue(CueKind::Left))
        .unwrap();
    finishing.commands.send(Command::Finish).unwrap();
    let voice = sine_at(440.0, 0.3, 480, SAMPLE_RATE);
    let mut steps = 0;
    while finishing.worker.step() == Flow::Continue {
        finishing.mic.write(&voice, identity);
        finishing.clock.advance(TICK);
        finishing.speaker.fill(&mut [0.0; 480], identity);
        steps += 1;
    }
    assert!((15..30).contains(&steps), "{steps} steps");
    assert!(finishing.sent().is_empty());
}
