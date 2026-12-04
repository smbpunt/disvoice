//! Son du partage regardé joué par le vrai moteur audio (périphériques de
//! test), contre un vrai serveur : `ScreenShare::watch` relié à
//! `VoiceLink::share`, volume du partage et casque coupé (F123).

use std::sync::Arc;
use std::time::Duration;

use super::super::fake::{OpenH264Decoder, StereoBeep};
use super::{Peer, WAIT, server, small};
use crate::audio::fake_device::{FakeDevices, FakeStream};
use crate::audio::test_signals::rms;
use crate::audio::{Devices, PlaybackSource};
use crate::input::KeyState;
use crate::{AudioEngine, AudioSettings, MuteState, NoiseReduction, UserVolume};
use disvoice_protocol::Bitrate;

/// Moteur audio sur un haut-parleur stéréo de test ; rend le haut-parleur.
async fn engine() -> (AudioEngine, crate::VoiceLink, PlaybackSource) {
    let (devices, streams) = FakeDevices::new(&["a"], 48_000, 2);
    let devices = Arc::new(Devices {
        inputs: Box::new(devices.clone()),
        outputs: Box::new(devices),
    });
    let settings = AudioSettings {
        noise_reduction: NoiseReduction::Off,
        ..AudioSettings::default()
    };
    let (engine, link) =
        AudioEngine::start_on(settings, Bitrate::DEFAULT, devices, KeyState::new())
            .await
            .unwrap();
    let _input = streams.recv_timeout(WAIT).unwrap();
    let Ok(FakeStream::Output { source, .. }) = streams.recv_timeout(WAIT) else {
        panic!("haut-parleur attendu");
    };
    (engine, link, source)
}

/// Ce que joue le haut-parleur pendant `duration`, canal par canal.
async fn listen(speaker: &mut PlaybackSource, duration: Duration) -> (Vec<f32>, Vec<f32>) {
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for _ in 0..duration.as_millis() / 10 {
        let mut out = [0.0f32; 960];
        speaker.fill(&mut out, |sample| sample);
        for pair in out.as_chunks::<2>().0 {
            left.push(pair[0]);
            right.push(pair[1]);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    (left, right)
}

/// Échantillons joués (non nuls) d'un canal : sur une machine chargée, le
/// haut-parleur de test peut manquer d'avance et rendre des zéros, qui ne
/// disent rien du volume.
fn played(samples: &[f32]) -> Vec<f32> {
    samples
        .iter()
        .copied()
        .filter(|sample| *sample != 0.0)
        .collect()
}

/// Écoute jusqu'à une seconde de son joué à gauche (échantillons non
/// nuls, accumulés sur autant de fenêtres qu'il faut) dont le niveau vérifie
/// `wanted` ; rend les échantillons joués des deux canaux. Une fenêtre dont
/// le niveau ne convient pas (réglage pas encore appliqué) fait repartir de
/// zéro. Échoue après [`WAIT`] : une machine lente met plus de temps, sans
/// fausser le niveau.
async fn played_second(
    speaker: &mut PlaybackSource,
    wanted: impl Fn(f32) -> bool,
) -> (Vec<f32>, Vec<f32>) {
    let deadline = tokio::time::Instant::now() + WAIT;
    let (mut left, mut right) = (Vec::new(), Vec::new());
    while left.len() < 48_000 {
        assert!(
            tokio::time::Instant::now() < deadline,
            "son attendu : {} échantillons joués",
            left.len()
        );
        let (window_left, window_right) = listen(speaker, Duration::from_millis(200)).await;
        let (window_left, window_right) = (played(&window_left), played(&window_right));
        if window_left.len() < 960 {
            continue;
        }
        if !wanted(rms(&window_left)) {
            left.clear();
            right.clear();
            continue;
        }
        left.extend(window_left);
        right.extend(window_right);
    }
    (left, right)
}

/// Attend que le haut-parleur se taise, puis vérifie une seconde de
/// silence : une absence s'observe sur une fenêtre fixe.
async fn silence(speaker: &mut PlaybackSource) {
    let deadline = tokio::time::Instant::now() + WAIT;
    while !played(&listen(speaker, Duration::from_millis(200)).await.0).is_empty() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "le partage joue encore"
        );
    }
    let (left, right) = listen(speaker, Duration::from_secs(1)).await;
    assert_eq!((rms(&left), rms(&right)), (0.0, 0.0));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_watched_share_is_played_by_the_engine_at_its_own_volume() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = Peer::join(&server, "alice").await;
    let mut bob = Peer::join(&server, "bob").await;
    alice
        .share_pattern(small(), 1, Box::new(StereoBeep::default()))
        .await;
    let (mut engine, link, mut speaker) = engine().await;
    let request = bob.share.request_watch(alice.id()).await.unwrap();
    bob.request(request).await;
    let decoder = Box::new(OpenH264Decoder::new().unwrap());
    let offer = bob
        .share
        .watch(alice.id(), decoder, link.share.clone())
        .await
        .unwrap();
    bob.negotiate(offer).await;

    // Une seconde jouée au plein volume, le temps qu'elle arrive.
    let (left, right) = played_second(&mut speaker, |level| level > 0.1).await;
    let full = rms(&left);
    assert!(full > 1.5 * rms(&right), "stéréo perdue");

    engine
        .set_share_volume(UserVolume::from_percent(50).unwrap())
        .unwrap();
    // Gardé dans les réglages, enregistrés par l'interface (F123).
    assert_eq!(engine.settings().share_volume.percent(), 50);
    let (left, _) = played_second(&mut speaker, |level| level < 0.75 * full).await;
    let half = rms(&left);
    assert!((half / full - 0.5).abs() < 0.15, "{half} / {full}");

    engine.set_mute(MuteState::Deafened).unwrap();
    silence(&mut speaker).await;
    engine.stop().await;
}
