//! Voice end to end: two complete clients in a channel, the sound
//! generated at one is rendered at the other and the speech indicator
//! follows voice activation (F20, F25); a single active channel between two
//! servers (F07); software delay of the complete chain; entry
//! and exit sounds (F58, F59).

use std::time::{Duration, Instant};

use super::{Client, channel, server, server_on, shown};
use crate::app::intent::Intent;
use crate::app::view::{AppView, VoiceLinkView};
use crate::audio::fake_device::FakeStream;
use crate::audio::test_signals::{rising_zero_crossings, rms, sine};
use crate::audio::{CUE_SAMPLES, CaptureSink, CueKind, CueVolume, PlaybackSource, waveform};
use crate::servers::ServerId;

const RATE: usize = 48_000;

fn identity(sample: f32) -> f32 {
    sample
}

/// Simulated microphone and speaker, kept at real-time pace.
pub(super) struct Sound {
    pub(super) mic: CaptureSink,
    pub(super) speaker: PlaybackSource,
    start: Instant,
    written: usize,
    read: usize,
}

impl Sound {
    pub(super) async fn open(client: &Client) -> Self {
        let FakeStream::Input { sink: mic, .. } = client.stream().await else {
            panic!("micro attendu");
        };
        let FakeStream::Output {
            source: speaker, ..
        } = client.stream().await
        else {
            panic!("haut-parleur attendu");
        };
        Self {
            mic,
            speaker,
            start: Instant::now(),
            written: 0,
            read: 0,
        }
    }

    /// Writes the microphone and reads the speaker up to now.
    pub(super) fn tick(&mut self, voice: Option<f32>, heard: &mut Vec<f32>) {
        let due = (self.start.elapsed().as_secs_f64() * RATE as f64) as usize;
        let samples: Vec<f32> = (self.written..due)
            .map(|index| match voice {
                Some(amplitude) => {
                    amplitude * (std::f32::consts::TAU * 440.0 * index as f32 / RATE as f32).sin()
                }
                None => 0.0,
            })
            .collect();
        self.mic.write(&samples, identity);
        self.written = due;
        let mut out = vec![0.0; due - self.read];
        self.speaker.fill(&mut out, identity);
        self.read = due;
        heard.extend_from_slice(&out);
    }
}

pub(super) fn speaking(view: &AppView, nickname: &str) -> Option<bool> {
    channel(view, "salon")?
        .participants
        .iter()
        .find(|participant| participant.name == nickname)
        .map(|participant| participant.speaking.is_speaking())
}

pub(super) fn connected(view: &AppView) -> bool {
    view.voice
        .as_ref()
        .is_some_and(|bar| bar.link == VoiceLinkView::Connected)
}

/// Runs the two audio chains until `done` is true on
/// Bob's screen.
pub(super) async fn play_until(
    alice: &mut Sound,
    bob: (&mut Sound, &mut Client),
    voice: Option<f32>,
    heard: &mut Vec<f32>,
    done: impl Fn(&AppView, &[f32]) -> bool,
) {
    let (bob_sound, bob_client) = bob;
    let deadline = Instant::now() + super::WAIT;
    let mut discarded = Vec::new();
    loop {
        alice.tick(voice, &mut discarded);
        bob_sound.tick(None, heard);
        discarded.clear();
        if done(&bob_client.views.borrow(), heard) {
            return;
        }
        assert!(Instant::now() < deadline, "wait exceeded");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Alice's voice arrives at Bob's: level and pitch of the last
/// half-second heard, and of each tenth of a second in it. Over the whole
/// alone, one of Bob's interface sounds followed by the near silence of the
/// first decoded frames has the same level and as many crossings.
pub(super) fn hears_alice(heard: &[f32]) -> bool {
    let Some(tail) = heard.get(heard.len().saturating_sub(RATE / 2)..) else {
        return false;
    };
    let pitched = |part: &[f32], expected: i64, tolerance: i64| {
        let crossings = rising_zero_crossings(part) as i64;
        rms(part) > 0.05 && (crossings - expected).abs() <= tolerance
    };
    tail.len() == RATE / 2
        && pitched(tail, 220, 20)
        && tail.chunks(RATE / 10).all(|part| pitched(part, 44, 9))
}

/// An interface sound heard by Bob is not Alice's voice, even followed by
/// the faint noise that decoding starts with (some 140 crossings in 40 ms,
/// as measured in a run of `closed_mic` that failed).
#[test]
fn an_interface_sound_is_not_alice_s_voice() {
    let voice = sine(440.0, 0.3, RATE / 2);
    assert!(hears_alice(&voice));
    for kind in CueKind::ALL {
        let mut heard = vec![0.0; RATE / 2];
        heard.extend(waveform(kind));
        heard.extend(sine(3_400.0, 1e-3, RATE / 25));
        assert!(!hears_alice(&heard), "{kind:?}");
        // Nor its end with less than half a second of her voice.
        heard.extend(&voice[..RATE / 4]);
        assert!(!hears_alice(&heard), "{kind:?}, then the voice");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn voice_from_one_client_is_heard_by_the_other_with_speaking_indicator() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    let view = alice
        .wait("salon", |view| channel(view, "salon").is_some())
        .await;
    let salon = channel(&view, "salon").expect("salon").id;
    // Outside voice, the audio chain does not run (microphone closed).
    assert!(alice.streams.try_recv().is_err());

    alice.send(Intent::JoinVoice(salon));
    let mut alice_sound = Sound::open(&alice).await;
    bob.send(Intent::JoinVoice(salon));
    let mut bob_sound = Sound::open(&bob).await;
    alice.wait("Alice connected to voice", connected).await;
    bob.wait("Bob connected to voice", connected).await;

    let mut heard = Vec::new();
    play_until(
        &mut alice_sound,
        (&mut bob_sound, &mut bob),
        Some(0.3),
        &mut heard,
        |view, heard| speaking(view, "alice") == Some(true) && hears_alice(heard),
    )
    .await;
    // Alice goes quiet: voice activation drops, the indicator goes out.
    play_until(
        &mut alice_sound,
        (&mut bob_sound, &mut bob),
        None,
        &mut heard,
        |view, _| speaking(view, "alice") == Some(false),
    )
    .await;

    hang_up(&mut alice, &mut bob).await;
    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// Plays `voice` at Alice's during `span`; Bob listens.
pub(super) async fn run_for(
    alice: &mut Sound,
    bob: &mut Sound,
    voice: Option<f32>,
    span: Duration,
    heard: &mut Vec<f32>,
) {
    let end = Instant::now() + span;
    let mut discarded = Vec::new();
    while Instant::now() < end {
        alice.tick(voice, &mut discarded);
        bob.tick(None, heard);
        discarded.clear();
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// Delay between the start of a sound at Alice's microphone and its arrival at
/// Bob's speaker, in ms: capture → voice activation → Opus → RTP →
/// server relay → jitter buffer → decoding → mixing → playback.
async fn onset_delay_ms(alice: &mut Sound, bob: &mut Sound, heard: &mut Vec<f32>) -> f64 {
    // Silence: end of speech and jitter buffer emptied.
    run_for(alice, bob, None, Duration::from_millis(700), heard).await;
    let onset = alice.start + Duration::from_secs_f64(alice.written as f64 / RATE as f64);
    let from = heard.len();
    run_for(alice, bob, Some(0.3), Duration::from_millis(400), heard).await;
    let arrival = heard[from..]
        .iter()
        .position(|sample| sample.abs() > 0.05)
        .expect("voix d'Alice entendue");
    let arrived = bob.start + Duration::from_secs_f64((from + arrival) as f64 / RATE as f64);
    arrived.duration_since(onset).as_secs_f64() * 1000.0
}

/// End-to-end software delay on the loopback, test devices
/// read and written in 5 ms steps (the granularity of a real audio
/// callback). Spec target: mouth-to-ear < 80 ms on a local network; the
/// hardware latency (sound card, driver) is not counted here.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn software_delay_of_the_voice_chain_stays_under_80_ms() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    let view = alice
        .wait("salon", |view| channel(view, "salon").is_some())
        .await;
    let salon = channel(&view, "salon").expect("salon").id;
    alice.send(Intent::JoinVoice(salon));
    let mut alice_sound = Sound::open(&alice).await;
    bob.send(Intent::JoinVoice(salon));
    let mut bob_sound = Sound::open(&bob).await;
    alice.wait("Alice connected to voice", connected).await;
    bob.wait("Bob connected to voice", connected).await;

    let mut heard = Vec::new();
    let mut delays = Vec::new();
    for _ in 0..7 {
        delays.push(onset_delay_ms(&mut alice_sound, &mut bob_sound, &mut heard).await);
    }
    delays.sort_by(f64::total_cmp);
    let median = delays[delays.len() / 2];
    eprintln!("software end-to-end delay (ms, sorted): {delays:.1?}; median {median:.1}");
    assert!(median < 80.0, "median {median:.1} ms: {delays:.1?}");

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// Alice then Bob hang up; Bob sees Alice leave the room.
async fn hang_up(alice: &mut Client, bob: &mut Client) {
    alice.send(Intent::LeaveVoice);
    alice
        .wait("Alice hung up", |view| view.voice.is_none())
        .await;
    bob.wait("Alice is no longer in the room", |view| {
        speaking(view, "alice").is_none()
    })
    .await;
    bob.send(Intent::LeaveVoice);
    bob.wait("Bob hung up", |view| view.voice.is_none()).await;
}

/// Joins the displayed server's room and waits for the link to be established;
/// returns the server.
pub(super) async fn join_salon(client: &mut Client) -> ServerId {
    let view = client
        .wait("salon", |view| channel(view, "salon").is_some())
        .await;
    let server = shown(&view).expect("serveur").id;
    client.send(Intent::JoinVoice(
        channel(&view, "salon").expect("salon").id,
    ));
    client
        .wait("in the room", |view| {
            connected(view) && view.voice.as_ref().is_some_and(|bar| bar.server == server)
        })
        .await;
    server
}

/// F07: joining another server's channel leaves the previous one; the
/// audio chain stays single.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_voice_channel_across_two_servers() {
    let (first_data, second_data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = server(first_data.path()).await;
    let second = server(second_data.path()).await;
    let mut alice = Client::launch().await;
    alice.add_server(&first, "alice").await;
    let first_id = join_salon(&mut alice).await;
    alice.add_server(&second, "alice").await;
    alice
        .wait("second server displayed", |view| {
            shown(view).is_some_and(|server| server.id != first_id)
        })
        .await;
    let second_id = join_salon(&mut alice).await;
    let view = alice.views.borrow().clone();
    assert!(
        view.servers
            .iter()
            .all(|item| item.in_voice == (item.id == second_id))
    );
    alice.send(Intent::SelectServer(first_id));
    alice
        .wait("nobody left in the first room", |view| {
            shown(view).is_some_and(|server| server.id == first_id)
                && channel(view, "salon").is_some_and(|salon| salon.participants.is_empty())
        })
        .await;

    alice.shutdown().await;
    first.shutdown().await;
    second.shutdown().await;
}

/// F08: after a cut (server restarted), the client reconnects
/// by itself, returns to the room and the audio chain continues.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn back_in_the_voice_channel_after_a_cut() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let first = server(data.path()).await;
    let port = first.local_addr().port();
    let mut alice = Client::launch().await;
    alice.add_server(&first, "alice").await;
    join_salon(&mut alice).await;
    first.shutdown().await;
    alice
        .wait("liaison vocale perdue", |view| {
            !connected(view) && view.voice.is_some()
        })
        .await;

    let again = server_on(data.path(), port).await;
    alice
        .wait("back in the room, present server side", |view| {
            connected(view)
                && channel(view, "salon")
                    .is_some_and(|salon| salon.participants.iter().any(|p| p.me))
        })
        .await;
    // The audio chain was not reopened: a single microphone since the start.
    let _ = alice.stream().await;
    let _ = alice.stream().await;
    assert!(alice.streams.try_recv().is_err());
    alice.shutdown().await;
    again.shutdown().await;
}

/// Listens to the speaker in 5 ms calls, like an audio callback,
/// until a whole interface sound has been heard; returns that sound, from
/// its first sample, followed by 50 ms. On a loaded machine, the audio chain
/// comes late: only what it has written is read, without a hole. This test comes
/// late too, and catches up: a chain that stops waits one second at most for its
/// last sound to be read.
pub(super) async fn next_cue(sound: &mut Sound) -> Vec<f32> {
    let began = Instant::now();
    let mut heard = Vec::new();
    loop {
        let mut block = [0.0; RATE / 200];
        let due = (began.elapsed().as_secs_f64() * RATE as f64) as usize;
        while heard.len() <= due && sound.speaker.fill_written(&mut block) {
            heard.extend_from_slice(&block);
        }
        // A sound starts with a zero (click-free ramp).
        let start = heard.iter().position(|sample| *sample != 0.0);
        if let Some(start) = start.map(|index| index - 1)
            && heard.len() - start >= CUE_SAMPLES + RATE / 20
        {
            return heard.split_off(start);
        }
        assert!(began.elapsed() < super::WAIT, "interface sound expected");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// The heard sound is exactly `kind` at the default volume, in full,
/// followed by silence.
fn assert_cue(heard: &[f32], kind: CueKind) {
    let factor = CueVolume::default().factor();
    let expected = waveform(kind);
    for (index, wanted) in expected.iter().enumerate() {
        let gap = (heard[index] - wanted * factor).abs();
        assert!(gap < 1e-5, "{kind:?} [{index}]: gap {gap}");
    }
    assert!(heard[CUE_SAMPLES..].iter().all(|sample| *sample == 0.0));
}

/// F58, F59: at Alice's, entry sound when she joins and when Bob
/// joins her; when she hangs up, the leaving sound is played in full
/// before the audio chain stops. None of this goes out at Bob's.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn arrival_and_departure_cues_are_played_locally_in_full() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    join_salon(&mut alice).await;
    let mut alice_sound = Sound::open(&alice).await;
    assert_cue(&next_cue(&mut alice_sound).await, CueKind::Joined);

    let view = bob
        .wait("salon", |view| channel(view, "salon").is_some())
        .await;
    bob.send(Intent::JoinVoice(
        channel(&view, "salon").expect("salon").id,
    ));
    let mut bob_sound = Sound::open(&bob).await;
    assert_cue(&next_cue(&mut alice_sound).await, CueKind::Joined);
    // Bob hears only his own entry sound, then Alice's departure:
    // nothing played at Alice's comes through to him.
    assert_cue(&next_cue(&mut bob_sound).await, CueKind::Joined);

    alice.send(Intent::LeaveVoice);
    assert_cue(&next_cue(&mut alice_sound).await, CueKind::Left);
    alice
        .wait("Alice hung up", |view| view.voice.is_none())
        .await;
    assert_cue(&next_cue(&mut bob_sound).await, CueKind::Left);

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
