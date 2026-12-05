//! Vocal de bout en bout : deux clients complets dans un canal, le son
//! généré chez l'un est restitué chez l'autre et l'indicateur de parole
//! suit l'activation vocale (F20, F25) ; un seul canal actif entre deux
//! serveurs (F07) ; délai logiciel de la chaîne complète ; sons d'entrée
//! et de sortie (F58, F59).

use std::time::{Duration, Instant};

use super::{Client, channel, server, server_on, shown};
use crate::app::intent::Intent;
use crate::app::view::{AppView, VoiceLinkView};
use crate::audio::fake_device::FakeStream;
use crate::audio::test_signals::{rising_zero_crossings, rms};
use crate::audio::{CUE_SAMPLES, CaptureSink, CueKind, CueVolume, PlaybackSource, waveform};
use crate::servers::ServerId;

const RATE: usize = 48_000;

fn identity(sample: f32) -> f32 {
    sample
}

/// Micro et haut-parleur simulés, tenus au rythme du temps réel.
pub(super) struct Sound {
    mic: CaptureSink,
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

    /// Écrit le micro et lit le haut-parleur jusqu'à maintenant.
    fn tick(&mut self, voice: Option<f32>, heard: &mut Vec<f32>) {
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
        .map(|participant| participant.speaking)
}

pub(super) fn connected(view: &AppView) -> bool {
    view.voice
        .as_ref()
        .is_some_and(|bar| bar.link == VoiceLinkView::Connected)
}

/// Fait tourner les deux chaînes audio jusqu'à ce que `done` soit vrai sur
/// l'écran de Bob.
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
        assert!(Instant::now() < deadline, "attente dépassée");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// La voix d'Alice arrive chez Bob : niveau et hauteur du dernier
/// demi-seconde entendu.
pub(super) fn hears_alice(heard: &[f32]) -> bool {
    let Some(tail) = heard.get(heard.len().saturating_sub(RATE / 2)..) else {
        return false;
    };
    let crossings = rising_zero_crossings(tail) as i64;
    tail.len() == RATE / 2 && rms(tail) > 0.05 && (crossings - 220).abs() <= 20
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
    // Hors du vocal, la chaîne audio ne tourne pas (micro fermé).
    assert!(alice.streams.try_recv().is_err());

    alice.send(Intent::JoinVoice(salon));
    let mut alice_sound = Sound::open(&alice).await;
    bob.send(Intent::JoinVoice(salon));
    let mut bob_sound = Sound::open(&bob).await;
    alice.wait("Alice connectée au vocal", connected).await;
    bob.wait("Bob connecté au vocal", connected).await;

    let mut heard = Vec::new();
    play_until(
        &mut alice_sound,
        (&mut bob_sound, &mut bob),
        Some(0.3),
        &mut heard,
        |view, heard| speaking(view, "alice") == Some(true) && hears_alice(heard),
    )
    .await;
    // Alice se tait : l'activation vocale retombe, l'indicateur s'éteint.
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

/// Joue `voice` chez Alice pendant `span` ; Bob écoute.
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

/// Délai entre le début d'un son au micro d'Alice et son arrivée au
/// haut-parleur de Bob, en ms : capture → activation vocale → Opus → RTP →
/// relais du serveur → tampon de gigue → décodage → mixage → lecture.
async fn onset_delay_ms(alice: &mut Sound, bob: &mut Sound, heard: &mut Vec<f32>) -> f64 {
    // Silence : fin de parole et tampon de gigue vidé.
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

/// Délai logiciel de bout en bout sur la boucle locale, périphériques de
/// test lus et écrits par pas de 5 ms (la granularité d'un vrai rappel
/// audio). Cible de la spec : bouche-oreille < 80 ms en réseau local ; la
/// latence matérielle (carte son, pilote) n'est pas comptée ici.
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
    alice.wait("Alice connectée au vocal", connected).await;
    bob.wait("Bob connecté au vocal", connected).await;

    let mut heard = Vec::new();
    let mut delays = Vec::new();
    for _ in 0..7 {
        delays.push(onset_delay_ms(&mut alice_sound, &mut bob_sound, &mut heard).await);
    }
    delays.sort_by(f64::total_cmp);
    let median = delays[delays.len() / 2];
    eprintln!("délai logiciel bout en bout (ms, triés) : {delays:.1?} ; médiane {median:.1}");
    assert!(median < 80.0, "médiane {median:.1} ms : {delays:.1?}");

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// Alice puis Bob raccrochent ; Bob voit Alice quitter le salon.
async fn hang_up(alice: &mut Client, bob: &mut Client) {
    alice.send(Intent::LeaveVoice);
    alice
        .wait("Alice a raccroché", |view| view.voice.is_none())
        .await;
    bob.wait("Alice n'est plus dans le salon", |view| {
        speaking(view, "alice").is_none()
    })
    .await;
    bob.send(Intent::LeaveVoice);
    bob.wait("Bob a raccroché", |view| view.voice.is_none())
        .await;
}

/// Rejoint le salon du serveur affiché et attend la liaison établie ;
/// rend le serveur.
pub(super) async fn join_salon(client: &mut Client) -> ServerId {
    let view = client
        .wait("salon", |view| channel(view, "salon").is_some())
        .await;
    let server = shown(&view).expect("serveur").id;
    client.send(Intent::JoinVoice(
        channel(&view, "salon").expect("salon").id,
    ));
    client
        .wait("dans le salon", |view| {
            connected(view) && view.voice.as_ref().is_some_and(|bar| bar.server == server)
        })
        .await;
    server
}

/// F07 : rejoindre le canal d'un autre serveur quitte le précédent ; la
/// chaîne audio reste unique.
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
        .wait("second serveur affiché", |view| {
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
        .wait("plus personne dans le premier salon", |view| {
            shown(view).is_some_and(|server| server.id == first_id)
                && channel(view, "salon").is_some_and(|salon| salon.participants.is_empty())
        })
        .await;

    alice.shutdown().await;
    first.shutdown().await;
    second.shutdown().await;
}

/// F08 : après une coupure (serveur redémarré), le client se reconnecte
/// seul, revient dans le salon et la chaîne audio continue.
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
        .wait("de retour dans le salon, présent côté serveur", |view| {
            connected(view)
                && channel(view, "salon")
                    .is_some_and(|salon| salon.participants.iter().any(|p| p.me))
        })
        .await;
    // La chaîne audio n'a pas été rouverte : un seul micro depuis le début.
    let _ = alice.stream().await;
    let _ = alice.stream().await;
    assert!(alice.streams.try_recv().is_err());
    alice.shutdown().await;
    again.shutdown().await;
}

/// Écoute le haut-parleur par appels de 5 ms, comme un rappel audio,
/// jusqu'à avoir entendu un son d'interface entier ; rend ce son, depuis
/// son premier échantillon, suivi de 50 ms.
pub(super) async fn next_cue(sound: &mut Sound) -> Vec<f32> {
    let deadline = Instant::now() + super::WAIT;
    let mut heard = Vec::new();
    loop {
        let mut block = [0.0; RATE / 200];
        sound.speaker.fill(&mut block, identity);
        heard.extend_from_slice(&block);
        // Un son commence par un zéro (montée sans clic).
        let start = heard.iter().position(|sample| *sample != 0.0);
        if let Some(start) = start.map(|index| index - 1)
            && heard.len() - start >= CUE_SAMPLES + RATE / 20
        {
            return heard.split_off(start);
        }
        assert!(Instant::now() < deadline, "son d'interface attendu");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// Le son entendu est exactement `kind` au volume par défaut, en entier,
/// suivi du silence.
fn assert_cue(heard: &[f32], kind: CueKind) {
    let factor = CueVolume::default().factor();
    let expected = waveform(kind);
    for (index, wanted) in expected.iter().enumerate() {
        let gap = (heard[index] - wanted * factor).abs();
        assert!(gap < 1e-5, "{kind:?} [{index}] : écart {gap}");
    }
    assert!(heard[CUE_SAMPLES..].iter().all(|sample| *sample == 0.0));
}

/// F58, F59 : chez Alice, son d'entrée quand elle rejoint et quand Bob la
/// rejoint ; quand elle raccroche, le son de départ est joué en entier
/// avant l'arrêt de la chaîne audio. Rien de cela ne part chez Bob.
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
    // Bob n'entend que son propre son d'entrée, puis le départ d'Alice :
    // rien de ce qui est joué chez Alice ne lui parvient.
    assert_cue(&next_cue(&mut bob_sound).await, CueKind::Joined);

    alice.send(Intent::LeaveVoice);
    assert_cue(&next_cue(&mut alice_sound).await, CueKind::Left);
    alice
        .wait("Alice a raccroché", |view| view.voice.is_none())
        .await;
    assert_cue(&next_cue(&mut bob_sound).await, CueKind::Left);

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
