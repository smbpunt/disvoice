//! Partager, regarder, perdre des paquets, basculer d'un partage à l'autre.

use std::time::Duration;

use disvoice_protocol::{ClientMessage, ServerMessage, ShareAudio, UserId};
use tokio::sync::mpsc;

use super::super::fake::{BEEP_HZ, NoShareAudio, StereoBeep};
use super::proxy::LossyProxy;
use super::{FULL_HD, Peer, Seen, WAIT, first_frame_of, frames_until, frames_while, server, small};
use crate::audio::codec::{STEREO_FRAME_SAMPLES, ShareAudioDecoder};
use crate::audio::test_signals::rising_zero_crossings;
use crate::voice::IncomingFrame;

/// Qualité minimale d'une image reçue, en dB.
const MIN_PSNR: f64 = 30.0;

/// Toutes les images vues sont fidèles à l'image envoyée et viennent de `tag`.
fn assert_faithful(frames: &[Seen], tag: u8) {
    for frame in frames {
        assert_eq!(frame.tag, tag, "image d'un autre partage : {frame:?}");
        assert!(frame.psnr > MIN_PSNR, "image dégradée : {frame:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_viewer_sees_the_shared_screen_and_hears_it_in_stereo() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = Peer::join(&server, "alice").await;
    let mut bob = Peer::join(&server, "bob").await;

    let announced = alice
        .share_pattern(FULL_HD, 1, Box::new(StereoBeep::default()))
        .await;
    assert_eq!(announced, ShareAudio::WithAudio);
    let mut audio = bob.watch(alice.id()).await;

    let first = first_frame_of(&bob, 1).await;
    assert!(first.psnr > MIN_PSNR, "première image dégradée : {first:?}");
    assert_eq!(first.size, FULL_HD, "image reçue d'une autre taille");
    // Cinq images de suite, sans fenêtre de temps : OpenH264 logiciel en
    // 1080p est lent sur une petite machine.
    let frames = frames_until(&bob, 5).await;
    assert_faithful(&frames, 1);
    assert!(frames.iter().all(|frame| frame.size == FULL_HD));
    assert!(
        frames.windows(2).all(|pair| pair[1].index > pair[0].index),
        "images dans le désordre"
    );

    // Deux secondes de son (100 trames de 20 ms), le temps qu'elles
    // arrivent.
    let packets = audio_until(&mut audio, alice.id(), 100).await;
    let (left, right) = decode(&packets);
    let (left_hz, right_hz) = (frequency(&left), frequency(&right));
    assert!(
        (left_hz - BEEP_HZ.0).abs() < BEEP_HZ.0 * 0.1,
        "gauche : {left_hz} Hz"
    );
    assert!(
        (right_hz - BEEP_HZ.1).abs() < BEEP_HZ.1 * 0.1,
        "droite : {right_hz} Hz"
    );
    assert!(
        rms(&left) > 1.5 * rms(&right),
        "gauche plus forte que droite"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_image_recovers_after_five_percent_loss() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = Peer::join(&server, "alice").await;
    let mut bob = Peer::join(&server, "bob").await;
    // Avant la première offre : le relais se glisse dans la réponse.
    bob.proxy = Some(LossyProxy::start().await);

    alice
        .share_pattern(small(), 1, Box::new(StereoBeep::default()))
        .await;
    let _audio = bob.watch(alice.id()).await;
    first_frame_of(&bob, 1).await;

    // Pertes jusqu'à ce que 30 paquets aient été perdus (quelques
    // secondes à la cadence d'une machine rapide), quelle que soit la
    // vitesse de la machine.
    let proxy = bob.proxy.as_ref().unwrap();
    proxy.set_loss_percent(5);
    let lossy = frames_while(&bob, |_| proxy.dropped() < 30).await;
    proxy.set_loss_percent(0);
    let last_lossy = lossy.last().map_or(0, |frame| frame.index);
    // Reprise : cinq images plus récentes que la dernière vue pendant les
    // pertes (une demande d'image clé et sa réponse).
    let after = frames_while(&bob, |seen| {
        seen.iter().filter(|frame| frame.index > last_lossy).count() < 5
    })
    .await;

    // Une image décodée pendant ou après une perte n'est jamais abîmée.
    assert_faithful(&lossy, 1);
    assert_faithful(&after, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_viewer_switches_from_one_share_to_another() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = Peer::join(&server, "alice").await;
    let mut carol = Peer::join(&server, "carol").await;
    let mut bob = Peer::join(&server, "bob").await;

    alice
        .share_pattern(small(), 1, Box::new(StereoBeep::default()))
        .await;
    // Son impossible à capturer (F122) : la chaîne annonce le partage sans
    // son, et le serveur le diffuse ainsi.
    let announced = carol
        .share_pattern(small(), 2, Box::new(NoShareAudio))
        .await;
    assert_eq!(announced, ShareAudio::Silent);
    let carol_id = carol.id();
    let started = bob
        .expect(|message| {
            matches!(message, ServerMessage::ShareStarted { share } if share.user_id == carol_id)
        })
        .await;
    let ServerMessage::ShareStarted { share } = started else {
        unreachable!("filtré par expect");
    };
    assert_eq!(share.audio, ShareAudio::Silent);
    let _alice_audio = bob.watch(alice.id()).await;
    first_frame_of(&bob, 1).await;

    // Les pistes de réception existent : pas de nouvelle offre. Rien
    // d'Alice ne doit plus être montré une fois la bascule demandée.
    let request = bob.share.request_watch(carol.id()).await.unwrap();
    bob.request(request).await;
    let (sender, mut carol_audio) = mpsc::channel(1_000);
    let decoder = Box::new(super::OpenH264Decoder::new().unwrap());
    let offer = bob.share.watch(carol.id(), decoder, sender).await.unwrap();
    assert!(offer.is_none(), "renégociation inutile : {offer:?}");
    first_frame_of(&bob, 2).await;
    let frames = frames_until(&bob, 5).await;
    assert_faithful(&frames, 2);
    // Absence de son : fenêtre fixe d'observation (une machine lente ne
    // peut que la rendre plus facile, pas faire échouer le test).
    let heard = collect_audio(&mut carol_audio, carol.id(), Duration::from_secs(1)).await;
    assert!(heard.is_empty(), "son d'un partage sans son");

    // Carol arrête : bob ne regarde plus rien.
    carol
        .request(ClientMessage::StopShare {
            user_id: carol.id(),
        })
        .await;
    carol.share.stop_sharing().await;
    let stopped = bob
        .expect(|message| matches!(message, ServerMessage::ShareStopped { .. }))
        .await;
    bob.share.handle_server_message(&stopped).await.unwrap();
    assert_eq!(bob.share.watched(), None);
}

/// Attend `count` paquets de son du partage de `sharer` ; les rend dans
/// l'ordre. Échoue après [`WAIT`].
async fn audio_until(
    audio: &mut mpsc::Receiver<IncomingFrame>,
    sharer: UserId,
    count: usize,
) -> Vec<IncomingFrame> {
    let mut packets = Vec::new();
    tokio::time::timeout(WAIT, async {
        while packets.len() < count {
            let frame = audio.recv().await.expect("son du partage coupé");
            assert_eq!(frame.user_id, sharer, "son d'un autre partageur");
            packets.push(frame);
        }
    })
    .await
    .unwrap_or_else(|_| panic!("trop peu de son : {} paquets", packets.len()));
    packets.sort_by_key(|frame| frame.rtp_time);
    packets
}

/// Paquets de son du partage de `sharer` reçus pendant `duration`.
async fn collect_audio(
    audio: &mut mpsc::Receiver<IncomingFrame>,
    sharer: UserId,
    duration: Duration,
) -> Vec<IncomingFrame> {
    let deadline = tokio::time::Instant::now() + duration.min(WAIT);
    let mut packets = Vec::new();
    while let Ok(Some(frame)) = tokio::time::timeout_at(deadline, audio.recv()).await {
        assert_eq!(frame.user_id, sharer, "son d'un autre partageur");
        packets.push(frame);
    }
    packets.sort_by_key(|frame| frame.rtp_time);
    packets
}

/// Canaux gauche et droit des paquets, sans la première demi-seconde
/// (mise en route du codec).
fn decode(packets: &[IncomingFrame]) -> (Vec<f32>, Vec<f32>) {
    let mut decoder = ShareAudioDecoder::new().unwrap();
    let mut frame = [0.0f32; STEREO_FRAME_SAMPLES];
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for packet in packets.iter().skip(25) {
        decoder.decode(&packet.payload, &mut frame).unwrap();
        for pair in frame.as_chunks::<2>().0 {
            left.push(pair[0]);
            right.push(pair[1]);
        }
    }
    (left, right)
}

/// Fréquence d'un son pur, par ses passages à zéro montants.
fn frequency(samples: &[f32]) -> f32 {
    rising_zero_crossings(samples) as f32 * 48_000.0 / samples.len() as f32
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32).sqrt()
}
