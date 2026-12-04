//! Négociation de la session `screen` contre un vrai serveur : offre
//! refusée, pistes ajoutées pendant une offre, image clé d'une piste
//! ajoutée à une session déjà établie, et pair qui regarde et partage.

use std::sync::atomic::Ordering;
use std::time::Duration;

use disvoice_protocol::{ClientMessage, ErrorCode, ServerMessage};

use super::super::fake::{NoShareAudio, OpenH264Encoder, StereoBeep};
use super::{CountingEncoder, Peer, WAIT, first_frame_of, frames_until, server, small};

/// Qualité minimale d'une image reçue, en dB.
const MIN_PSNR: f64 = 30.0;

/// B1 : le partage regardé s'arrête avant que le serveur ne traite l'offre
/// du spectateur ; l'offre refusée ne l'empêche pas de regarder ensuite.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_offer_does_not_block_the_next_watch() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = Peer::join(&server, "alice").await;
    let mut bob = Peer::join(&server, "bob").await;
    alice
        .share_pattern(small(), 1, Box::new(NoShareAudio))
        .await;
    let (offer, _audio) = bob.start_watch(alice.id()).await;
    let offer = offer.expect("première offre de bob");

    alice
        .request(ClientMessage::StopShare {
            user_id: alice.id(),
        })
        .await;
    alice.share.stop_sharing().await;
    let stopped = bob
        .expect(|message| matches!(message, ServerMessage::ShareStopped { .. }))
        .await;
    bob.share.handle_server_message(&stopped).await.unwrap();

    let id = bob.connection.send(offer).await.unwrap();
    bob.share.offer_sent(id);
    let refused = bob
        .expect(|message| {
            matches!(message, ServerMessage::Error { request_id, .. } if *request_id == Some(id))
                || matches!(message, ServerMessage::SdpAnswer { .. })
        })
        .await;
    assert!(
        matches!(
            refused,
            ServerMessage::Error {
                error: ErrorCode::InvalidState,
                ..
            }
        ),
        "{refused:?}"
    );
    let next = bob.share.handle_server_message(&refused).await.unwrap();
    assert!(next.is_none(), "rien n'est redemandé de soi-même");

    // Alice repartage : bob la regarde, avec une nouvelle offre.
    alice
        .share_pattern(small(), 3, Box::new(NoShareAudio))
        .await;
    let (offer, _audio) = bob.start_watch(alice.id()).await;
    assert!(offer.is_some(), "l'offre refusée bloque la suivante");
    bob.negotiate(offer).await;
    let first = first_frame_of(&bob, 3).await;
    assert!(first.psnr > MIN_PSNR, "{first:?}");
}

/// A2 : un spectateur déjà connecté qui se met à partager n'encode rien
/// avant que sa piste d'émission soit négociée, et son partage arrive ; le
/// partageur qui se met à regarder continue de partager.
#[tokio::test(flavor = "multi_thread")]
async fn a_peer_watches_then_shares_and_a_sharer_starts_watching() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = Peer::join(&server, "alice").await;
    let mut bob = Peer::join(&server, "bob").await;
    alice
        .share_pattern(small(), 1, Box::new(NoShareAudio))
        .await;
    let _audio = bob.watch(alice.id()).await;
    first_frame_of(&bob, 1).await;

    let (encoder, encoded) = CountingEncoder::new();
    let (_, offer) = bob
        .start_share(small(), 2, Box::new(NoShareAudio), Box::new(encoder))
        .await;
    // Session établie, mais piste pas encore négociée : rien n'est encodé
    // (l'image clé serait perdue et comptée partie). Fenêtre fixe
    // d'observation d'une absence : une machine lente ne peut pas la faire
    // échouer à tort.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(encoded.load(Ordering::Relaxed), 0, "image encodée trop tôt");
    bob.negotiate(offer).await;

    // Alice, qui partage, se met à regarder bob.
    let _audio = alice.watch(bob.id()).await;
    let first = first_frame_of(&alice, 2).await;
    assert!(first.psnr > MIN_PSNR, "{first:?}");
    assert!(encoded.load(Ordering::Relaxed) > 0);
    // Bob voit toujours Alice.
    let frames = frames_until(&bob, 3).await;
    assert!(frames.iter().all(|frame| frame.tag == 1));
}

/// A4 : pistes demandées pendant qu'une offre attend sa réponse ; elles
/// partent avec l'offre rendue par cette réponse.
#[tokio::test(flavor = "multi_thread")]
async fn tracks_wanted_while_an_offer_waits_leave_with_the_next_offer() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut carol = Peer::join(&server, "carol").await;
    let mut bob = Peer::join(&server, "bob").await;
    carol
        .share_pattern(small(), 1, Box::new(StereoBeep::default()))
        .await;
    let (_, sharing) = bob
        .start_share(
            small(),
            2,
            Box::new(NoShareAudio),
            Box::new(OpenH264Encoder::default()),
        )
        .await;
    let (watching, _audio) = bob.start_watch(carol.id()).await;
    assert!(watching.is_none(), "deux offres à la fois");
    bob.negotiate(sharing).await;

    first_frame_of(&bob, 1).await;
    let _audio = carol.watch(bob.id()).await;
    first_frame_of(&carol, 2).await;
}

/// Piste de réception ajoutée à une session déjà établie : le serveur y
/// relaie dès sa réponse, que str0m jette tant qu'elle n'est pas appliquée.
/// Réponse retardée de 100 ms : la première image montrée part d'une image
/// clé (fidèle) et arrive vite après l'application de la réponse.
#[tokio::test(flavor = "multi_thread")]
async fn a_track_added_to_an_open_session_shows_a_keyframe_quickly() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = Peer::join(&server, "alice").await;
    let mut bob = Peer::join(&server, "bob").await;
    alice
        .share_pattern(small(), 1, Box::new(StereoBeep::default()))
        .await;
    bob.share_pattern(small(), 2, Box::new(NoShareAudio)).await;
    let mut connected = bob.share.connection_state();
    tokio::time::timeout(WAIT, connected.wait_for(|connected| *connected))
        .await
        .expect("session de bob établie")
        .unwrap();

    bob.answer_delay = Duration::from_millis(100);
    let _audio = bob.watch(alice.id()).await;
    let first = first_frame_of(&bob, 1).await;
    // Exigence : l'image arrive vite une fois la réponse appliquée, sans
    // attendre de relances. Mesuré depuis l'application de la réponse
    // (retard de 100 ms et allers-retours exclus) : environ 0,2 s au repos,
    // jusqu'à 1,4 s relevé sur les seuls cœurs basse consommation avec les
    // autres tests en parallèle (encodage et décodage logiciels). Borne à
    // 2 s : la marge d'une machine lente, sous ce que coûteraient plusieurs
    // relances périodiques du serveur (une toutes les 500 ms). La demande
    // faite dès la réponse est prouvée à part, sans horloge
    // (`an_answer_applied_before_the_first_keyframe_asks_for_one`).
    let elapsed = bob.answered_at.expect("réponse appliquée").elapsed();
    assert!(first.psnr > MIN_PSNR, "première image abîmée : {first:?}");
    assert!(
        elapsed < Duration::from_secs(2),
        "première image {elapsed:?} après la réponse"
    );
}
