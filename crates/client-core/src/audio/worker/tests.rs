//! Tests du thread de traitement, étape par étape, sur périphériques de
//! test et horloge manuelle.

use std::sync::{Arc, mpsc as std_mpsc};

use super::*;
use crate::audio::clock::ManualClock;
use crate::audio::codec::{VoiceDecoder, VoiceEncoder};
use crate::audio::device::{CaptureSink, InputDevices, OutputDevices, PlaybackSource};
use crate::audio::fake_device::{FakeDevices, FakeStream};
use crate::audio::input::{FakeInput, InputBinding, InputEvent, InputListener, MouseButton};
use crate::audio::test_signals::{rising_zero_crossings, rms, sine_at, white_noise};
use crate::audio::{CueVolume, DeviceChoice, FRAME_SAMPLES, MuteState};

const TICK: Duration = Duration::from_millis(10);

fn identity(sample: f32) -> f32 {
    sample
}

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

/// Réglages où un sinus passe tel quel (la réduction de bruit est testée à
/// part : elle atténue les sons purs).
fn plain_settings() -> AudioSettings {
    AudioSettings {
        noise_reduction: NoiseReduction::Off,
        echo_cancellation: Toggle::Off,
        ..AudioSettings::default()
    }
}

struct Rig {
    worker: Worker,
    clock: ManualClock,
    devices: FakeDevices,
    streams: std_mpsc::Receiver<FakeStream>,
    mic: CaptureSink,
    speaker: PlaybackSource,
    rate: u32,
    channels: u16,
    commands: mpsc::UnboundedSender<Command>,
    incoming: mpsc::Sender<IncomingFrame>,
    /// Son du partage regardé (tests de la fonctionnalité `share`).
    #[cfg_attr(not(feature = "share"), allow(dead_code))]
    share: mpsc::Sender<IncomingFrame>,
    outgoing: mpsc::Receiver<OutgoingFrame>,
    level: watch::Receiver<Level>,
    speaking: watch::Receiver<SpeakingState>,
    mic_test: watch::Receiver<MicTestPhase>,
    key: KeyState,
    /// Ce que le haut-parleur a joué (premier canal).
    played: Vec<f32>,
    /// Second canal joué, pour un haut-parleur stéréo.
    played_right: Vec<f32>,
}

fn rig(settings: AudioSettings, rate: u32, channels: u16) -> Rig {
    let (devices, streams) = FakeDevices::new(&["a", "b"], rate, channels);
    let (commands, commands_rx) = mpsc::unbounded_channel();
    let (outgoing_tx, outgoing) = mpsc::channel(1_000);
    let (incoming, incoming_rx) = mpsc::channel(1_000);
    let (share, share_rx) = mpsc::channel(1_000);
    let (level_tx, level) = watch::channel(Level::SILENCE);
    let (speaking_tx, speaking) = watch::channel(SpeakingState::Silent);
    let (mic_test_tx, mic_test) = watch::channel(MicTestPhase::Idle);
    let key = KeyState::new();
    let links = WorkerLinks {
        commands: commands_rx,
        incoming: incoming_rx,
        share: share_rx,
        outgoing: outgoing_tx,
        level: level_tx,
        speaking: speaking_tx,
        mic_test: mic_test_tx,
        key: key.clone(),
    };
    let clock = ManualClock::default();
    let input = devices.open_input(&DeviceChoice::SystemDefault).unwrap();
    let output = devices.open_output(&DeviceChoice::SystemDefault).unwrap();
    let worker = Worker::new(
        &settings,
        Bitrate::DEFAULT,
        (input, output),
        Box::new(clock.clone()),
        links,
    )
    .unwrap();
    let (mic, speaker) = opened(&streams);
    Rig {
        worker,
        clock,
        devices,
        streams,
        mic,
        speaker,
        rate,
        channels,
        commands,
        incoming,
        share,
        outgoing,
        level,
        speaking,
        mic_test,
        key,
        played: Vec::new(),
        played_right: Vec::new(),
    }
}

/// Micro et haut-parleur ouverts au démarrage.
fn opened(streams: &std_mpsc::Receiver<FakeStream>) -> (CaptureSink, PlaybackSource) {
    let Ok(FakeStream::Input { sink, .. }) = streams.try_recv() else {
        panic!("micro attendu");
    };
    let Ok(FakeStream::Output { source, .. }) = streams.try_recv() else {
        panic!("haut-parleur attendu");
    };
    (sink, source)
}

impl Rig {
    fn samples_per_tick(&self) -> usize {
        self.rate as usize / 100
    }

    /// 10 ms : le micro capte `mic` (mono), une étape, le haut-parleur
    /// consomme 10 ms.
    fn tick(&mut self, mic: &[f32]) {
        let channels = usize::from(self.channels);
        let interleaved: Vec<f32> = mic
            .iter()
            .flat_map(|&sample| std::iter::repeat_n(sample, channels))
            .collect();
        self.mic.write(&interleaved, identity);
        self.clock.advance(TICK);
        assert_eq!(self.worker.step(), Flow::Continue);
        let mut out = vec![0.0; self.samples_per_tick() * channels];
        self.speaker.fill(&mut out, identity);
        self.played.extend(out.iter().step_by(channels));
        if channels > 1 {
            self.played_right
                .extend(out.iter().skip(1).step_by(channels));
        }
    }

    /// Le micro capte un sinus pendant `ms` millisecondes.
    fn speak(&mut self, frequency: f32, amplitude: f32, ms: usize) {
        let signal = sine_at(
            frequency,
            amplitude,
            self.rate as usize * ms / 1000,
            self.rate,
        );
        for chunk in signal.chunks(self.samples_per_tick()) {
            self.tick(chunk);
        }
    }

    fn sent(&mut self) -> Vec<OutgoingFrame> {
        std::iter::from_fn(|| self.outgoing.try_recv().ok()).collect()
    }
}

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

/// Un autre participant envoie `far` (mono 48 kHz) pendant que le micro
/// capte `echo × ce que joue le haut-parleur` ; rend les trames envoyées
/// pendant la dernière seconde.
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
    // Parole lointaine simulée : bruit modulé, plus réaliste qu'un son pur.
    let far: Vec<f32> = white_noise(0.4, 4 * 48_000, 9)
        .iter()
        .enumerate()
        .map(|(index, sample)| sample * (0.6 + 0.4 * (index as f32 / 3_000.0).sin()))
        .collect();
    // L'écho arrive au micro vers -20 dBFS ; seuil d'activation à -40.
    let threshold = VoiceThreshold::from_dbfs(-40.0).unwrap();
    let settings = AudioSettings {
        threshold,
        ..plain_settings()
    };
    let mut without = rig(settings.clone(), SAMPLE_RATE, 1);
    let echoed = talk_over_speaker(&mut without, &far, 0.5);
    assert!(
        echoed >= 45,
        "sans annulation, l'écho part : {echoed} trames"
    );

    let settings = AudioSettings {
        echo_cancellation: Toggle::On,
        ..settings
    };
    let mut with = rig(settings, SAMPLE_RATE, 1);
    let cancelled = talk_over_speaker(&mut with, &far, 0.5);
    assert!(cancelled <= 5, "avec annulation : {cancelled} trames");
}

#[test]
fn devices_are_switched_while_running() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 1);
    let second = DeviceChoice::Device("fake:b".into());
    let link = rig.devices.open_input(&second).unwrap();
    rig.commands.send(Command::Input(link)).unwrap();
    let Ok(FakeStream::Input { device, sink }) = rig.streams.try_recv() else {
        panic!("micro attendu");
    };
    assert_eq!(device, "b");
    // L'ancien micro n'est plus écouté, le nouveau l'est.
    rig.speak(440.0, 0.3, 100);
    assert!(rig.sent().is_empty());
    rig.mic = sink;
    rig.speak(440.0, 0.3, 100);
    assert_eq!(rig.sent().len(), 5);

    let link = rig.devices.open_output(&second).unwrap();
    rig.commands.send(Command::Output(link)).unwrap();
    let Ok(FakeStream::Output { source, .. }) = rig.streams.try_recv() else {
        panic!("haut-parleur attendu");
    };
    rig.speaker = source;
    rig.tick(&[]);
}

#[test]
fn the_worker_stops_on_command_or_when_the_engine_is_gone() {
    let mut stopped = rig(plain_settings(), SAMPLE_RATE, 1);
    stopped.commands.send(Command::Stop).unwrap();
    assert_eq!(stopped.worker.step(), Flow::Stop);

    // Le moteur a disparu : plus aucun émetteur de commandes.
    let mut orphaned = rig(plain_settings(), SAMPLE_RATE, 1);
    let (orphan, _) = mpsc::unbounded_channel();
    drop(std::mem::replace(&mut orphaned.commands, orphan));
    assert_eq!(orphaned.worker.step(), Flow::Stop);

    // Arrêt après le son (F58) : il va au bout, le micro n'est plus écouté.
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
    assert!((15..30).contains(&steps), "{steps} étapes");
    assert!(finishing.sent().is_empty());
}

/// Lance un son puis fait tourner 300 ms, micro silencieux. Rend ce qui a
/// été joué et le nombre de trames envoyées.
fn cue_heard(rig: &mut Rig, kind: CueKind) -> (Vec<f32>, usize) {
    rig.sent();
    rig.played.clear();
    rig.commands.send(Command::Cue(kind)).unwrap();
    for _ in 0..30 {
        rig.tick(&[0.0; 480]);
    }
    (std::mem::take(&mut rig.played), rig.sent().len())
}

/// F59 : le son est mixé localement et ne rejoint jamais la chaîne
/// d'émission : ni niveau du micro, ni activation vocale, ni trame, avec
/// ou sans annulation d'écho (dont il est la référence).
#[test]
fn a_cue_is_played_locally_and_never_sent() {
    for echo_cancellation in [Toggle::Off, Toggle::On] {
        let settings = AudioSettings {
            echo_cancellation,
            ..plain_settings()
        };
        let mut rig = rig(settings, SAMPLE_RATE, 1);
        for kind in [CueKind::Joined, CueKind::Left] {
            let (played, sent) = cue_heard(&mut rig, kind);
            assert!(rms(&played) > 0.05, "{}", rms(&played));
            assert_eq!(sent, 0, "{kind:?}");
            assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);
            assert!(rig.level.borrow().dbfs() < -90.0);
        }
    }
}

/// F60 : case décochée ou casque coupé, aucun son ; le volume s'applique.
#[test]
fn no_cue_when_cues_are_off_or_deafened() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 1);
    rig.commands
        .send(Command::CuesEnabled(Toggle::Off))
        .unwrap();
    assert_eq!(rms(&cue_heard(&mut rig, CueKind::Joined).0), 0.0);
    rig.commands.send(Command::CuesEnabled(Toggle::On)).unwrap();
    rig.commands
        .send(Command::Mute(MuteState::Deafened))
        .unwrap();
    assert_eq!(rms(&cue_heard(&mut rig, CueKind::Left).0), 0.0);
    rig.commands
        .send(Command::Mute(MuteState::MicMuted))
        .unwrap();
    let low = CueVolume::from_percent(10).unwrap();
    rig.commands.send(Command::CueVolume(low)).unwrap();
    let quiet = rms(&cue_heard(&mut rig, CueKind::Left).0);
    let normal = CueVolume::default();
    rig.commands.send(Command::CueVolume(normal)).unwrap();
    let loud = rms(&cue_heard(&mut rig, CueKind::Left).0);
    assert!(
        quiet > 0.0 && (loud / quiet - 5.0).abs() < 0.01,
        "{quiet} / {loud}"
    );
}

/// F102 : en push-to-talk, aucune trame sortante sans appui, même en
/// parlant fort ; la touche, lue dans l'atomique à chaque bloc, ouvre le
/// micro, qui se ferme 200 ms après le relâchement.
#[test]
fn push_to_talk_sends_no_frame_without_the_key() {
    let settings = AudioSettings {
        activation: Activation::PushToTalk,
        ..plain_settings()
    };
    let mut rig = rig(settings, SAMPLE_RATE, 1);
    rig.speak(440.0, 0.5, 2_000);
    assert!(rig.sent().is_empty());
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);

    rig.key.apply(InputEvent::Pressed);
    rig.speak(440.0, 0.5, 400);
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Speaking);
    assert_eq!(rig.sent().len(), 20);

    rig.key.apply(InputEvent::Released);
    rig.speak(440.0, 0.5, 600);
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);
    assert_eq!(rig.sent().len(), 10, "maintien de 200 ms");

    // Le mode se change à chaud.
    rig.commands
        .send(Command::Activation(Activation::Voice))
        .unwrap();
    rig.speak(440.0, 0.5, 100);
    assert_eq!(rig.sent().len(), 5);
}

/// F102 : la coupure par un admin passe avant la touche.
#[test]
fn an_admin_mute_overrides_the_key() {
    let settings = AudioSettings {
        activation: Activation::PushToTalk,
        ..plain_settings()
    };
    let mut rig = rig(settings, SAMPLE_RATE, 1);
    rig.key.apply(InputEvent::Pressed);
    rig.speak(440.0, 0.5, 100);
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Speaking);
    rig.commands
        .send(Command::AdminMute(AdminMute::Muted))
        .unwrap();
    rig.sent();
    rig.speak(440.0, 0.5, 500);
    assert!(rig.sent().is_empty());
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);
    rig.commands
        .send(Command::AdminMute(AdminMute::Free))
        .unwrap();
    rig.speak(440.0, 0.5, 100);
    assert_eq!(rig.sent().len(), 5);
}

/// F127 : le test du micro enregistre sans rien envoyer, puis rejoue
/// l'enregistrement au haut-parleur ; son étape est publiée.
#[test]
fn the_mic_test_is_replayed_locally_and_never_sent() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 1);
    rig.commands
        .send(Command::MicTest(MicTestAction::Start))
        .unwrap();
    rig.speak(440.0, 0.3, 1_000);
    assert_eq!(*rig.mic_test.borrow(), MicTestPhase::Recording);
    assert!(rig.sent().is_empty());
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);
    assert_eq!(rms(&rig.played), 0.0);

    rig.commands
        .send(Command::MicTest(MicTestAction::Stop))
        .unwrap();
    rig.speak(440.0, 0.0, 1_200);
    assert_eq!(*rig.mic_test.borrow(), MicTestPhase::Idle);
    assert!(rig.sent().is_empty());
    // Une seconde de sinus rejouée, à son niveau.
    let loud = rig
        .played
        .iter()
        .filter(|sample| sample.abs() > 0.2)
        .count();
    assert!(
        (20_000..=40_000).contains(&loud),
        "{loud} échantillons forts"
    );

    // Le test terminé, la voix repart.
    rig.speak(440.0, 0.3, 100);
    assert_eq!(rig.sent().len(), 5);
}

/// Contrat de l'écoute : perdue en plein appui (autorisation retirée), elle
/// relâche la touche, et le micro se ferme après le maintien.
#[test]
fn losing_the_listener_while_pressed_closes_the_microphone() {
    let settings = AudioSettings {
        activation: Activation::PushToTalk,
        ..plain_settings()
    };
    let mut rig = rig(settings, SAMPLE_RATE, 1);
    let mut fake = FakeInput::default();
    let binding = InputBinding::Mouse(MouseButton::Back);
    fake.watch(&binding, rig.key.clone()).unwrap();
    fake.send(InputEvent::Pressed);
    rig.speak(440.0, 0.5, 200);
    assert_eq!(rig.sent().len(), 10);
    fake.lose();
    rig.speak(440.0, 0.5, 300);
    rig.sent();
    rig.speak(440.0, 0.5, 500);
    assert!(rig.sent().is_empty());
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);
}

/// F127 : un test abandonné (réglages quittés) s'arrête sans relecture, et
/// la voix repart.
#[test]
fn a_cancelled_mic_test_is_not_replayed() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 1);
    rig.commands
        .send(Command::MicTest(MicTestAction::Start))
        .unwrap();
    rig.speak(440.0, 0.3, 500);
    rig.commands
        .send(Command::MicTest(MicTestAction::Cancel))
        .unwrap();
    rig.speak(440.0, 0.0, 600);
    assert_eq!(*rig.mic_test.borrow(), MicTestPhase::Idle);
    assert_eq!(rms(&rig.played), 0.0);
    assert!(rig.sent().is_empty());
    rig.speak(440.0, 0.3, 100);
    assert_eq!(rig.sent().len(), 5);
}

/// Le partage de `sharer` joue deux secondes stéréo à partir de la trame
/// `first` : 440 Hz à gauche, rien à droite, pendant que le micro capte
/// `echo × ce que joue le haut-parleur` ; rend les trames de voix envoyées.
#[cfg(feature = "share")]
fn share_over_speaker(rig: &mut Rig, sharer: UserId, first: u64, echo: f32) -> usize {
    use crate::audio::codec::{STEREO_FRAME_SAMPLES, ShareAudioEncoder};
    let left = sine_at(440.0, 0.5, 2 * 48_000, SAMPLE_RATE);
    let mut encoder = ShareAudioEncoder::new().unwrap();
    let mut sent = 0;
    for (index, frame) in left.as_chunks::<FRAME_SAMPLES>().0.iter().enumerate() {
        let mut stereo = [0.0; STEREO_FRAME_SAMPLES];
        for (pair, sample) in stereo.as_chunks_mut::<2>().0.iter_mut().zip(frame) {
            pair[0] = *sample;
        }
        let incoming = IncomingFrame {
            user_id: sharer,
            rtp_time: (first + index as u64) * FRAME_SAMPLES as u64,
            payload: Arc::from(encoder.encode(&stereo).unwrap()),
        };
        rig.share.try_send(incoming).unwrap();
        for _ in 0..2 {
            let heard: Vec<f32> = rig.played[rig.played.len().saturating_sub(480)..]
                .iter()
                .map(|sample| sample * echo)
                .collect();
            rig.tick(&heard);
        }
        sent += rig.sent().len();
    }
    sent
}

#[cfg(feature = "share")]
#[test]
fn the_share_is_played_in_stereo_at_its_own_volume_and_cut_when_deafened() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 2);
    share_over_speaker(&mut rig, user(7), 0, 0.0);
    let (left, right) = (&rig.played[24_000..], &rig.played_right[24_000..]);
    assert!(rms(left) > 0.25, "gauche {}", rms(left));
    assert!(rms(right) < 0.02, "droite {}", rms(right));
    assert!((rising_zero_crossings(left) as i64 - 660).abs() <= 3);

    // Volume du partage à 50 % : le volume des voix n'y change rien.
    rig.commands
        .send(Command::UserVolume(
            user(7),
            UserVolume::from_percent(0).unwrap(),
        ))
        .unwrap();
    rig.commands
        .send(Command::ShareVolume(UserVolume::from_percent(50).unwrap()))
        .unwrap();
    let full = rms(left);
    rig.played.clear();
    rig.played_right.clear();
    share_over_speaker(&mut rig, user(7), 100, 0.0);
    let half = rms(&rig.played[24_000..]);
    assert!((half / full - 0.5).abs() < 0.05, "{half} / {full}");

    // Casque coupé : plus rien du partage.
    rig.commands
        .send(Command::Mute(MuteState::Deafened))
        .unwrap();
    rig.played.clear();
    rig.played_right.clear();
    share_over_speaker(&mut rig, user(7), 200, 0.0);
    assert_eq!(rms(&rig.played[4_800..]), 0.0);
    assert_eq!(rms(&rig.played_right[4_800..]), 0.0);
}

#[cfg(feature = "share")]
#[test]
fn the_share_heard_by_the_microphone_is_cancelled_like_a_voice() {
    // Le son du partage n'est pas traité, mais il sert de référence à
    // l'annulation d'écho : un spectateur sur haut-parleurs ne le renvoie
    // pas dans le vocal.
    let threshold = VoiceThreshold::from_dbfs(-40.0).unwrap();
    let settings = AudioSettings {
        threshold,
        echo_cancellation: Toggle::On,
        ..plain_settings()
    };
    let mut with = rig(settings.clone(), SAMPLE_RATE, 2);
    let cancelled = share_over_speaker(&mut with, user(7), 0, 0.5);
    let settings = AudioSettings {
        echo_cancellation: Toggle::Off,
        ..settings
    };
    let mut without = rig(settings, SAMPLE_RATE, 2);
    let echoed = share_over_speaker(&mut without, user(7), 0, 0.5);
    assert!(echoed >= 80, "sans annulation : {echoed} trames");
    assert!(
        cancelled * 4 <= echoed,
        "avec annulation : {cancelled} trames sur {echoed}"
    );
}
