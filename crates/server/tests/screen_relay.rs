//! Relais des partages d'écran de bout en bout, sur un vrai serveur en
//! boucle locale (F117, F120, F124, F125) : rien n'est reçu sans
//! `watch_share`, image clé demandée à l'arrivée d'un spectateur (et à un
//! partageur qui se met à regarder), bascule d'un partage à l'autre sans
//! renégociation, vidéo refusée dans la session vocale, session `screen`
//! fermée au départ du vocal, candidats ICE validés et limités à 16. Le
//! plafond de débit : `screen_cap.rs`.

mod common;
mod screen_common;
mod voice_common;

use std::time::{Duration, Instant};

use disvoice_protocol::{
    ClientMessage, ErrorCode, IceCandidateLine, MediaSession, ServerMessage, SessionDescription,
    ShareAudio, ShareSource,
};
use screen_common::{
    KBPS, MEDIA_WAIT, Part, ScreenClient, Stats, frames_from, seated, share, watch,
};
use str0m::Rtc;
use str0m::media::{Direction, MediaKind};
use voice_common::{Member, start};

/// F120 : le serveur n'envoie un partage qu'à ceux qui le regardent ; qui
/// ne regarde rien ne peut même pas ouvrir de session `screen`, et ne plus
/// regarder coupe le flux.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_is_received_without_watch_share() {
    let server = start().await;
    let lobby = server.lobby;
    let mut alice = seated(&server, "alice", lobby).await;
    let mut carol = seated(&server, "carole", lobby).await;
    let mut bob = seated(&server, "bob", lobby).await;
    let mut dave = seated(&server, "dave", lobby).await;
    let alice_share = share(&mut alice, KBPS, true).await;
    let carol_share = share(&mut carol, KBPS, true).await;

    let (_, offer) = ScreenClient::start(&dave, Part::Viewer).await;
    assert_eq!(dave.request(offer).await, Err(ErrorCode::InvalidState));

    let viewer = watch(&mut bob, carol.user_id).await;
    let enough = |stats: &Stats| stats.frames.len() >= 30 && stats.audio.len() >= 10;
    assert!(viewer.wait_until(MEDIA_WAIT, enough).await);
    let stats = viewer.snapshot();
    assert!(
        stats.frames[0].keyframe,
        "le flux commence par une image clé"
    );
    assert_eq!(frames_from(&stats, alice.user_id), 0, "{stats:?}");
    assert!(
        stats
            .audio
            .iter()
            .all(|sharer| *sharer == carol.user_id.get())
    );

    bob.request(ClientMessage::UnwatchShare).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let after_unwatch = viewer.snapshot().frames.len();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(
        viewer.snapshot().frames.len(),
        after_unwatch,
        "plus rien après unwatch_share"
    );
    viewer.stop().await;
    alice_share.stop().await;
    carol_share.stop().await;
}

/// F120 : quand la session d'un spectateur est établie, le serveur demande
/// une image clé au partageur, et le spectateur commence par elle.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_keyframe_is_requested_when_a_spectator_arrives() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let sharer = share(&mut alice, KBPS, false).await;
    // Sans spectateur, aucune demande : seule l'image clé de départ.
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(sharer.snapshot().keyframe_requests, 0);

    let viewer = watch(&mut bob, alice.user_id).await;
    assert!(
        sharer
            .wait_until(MEDIA_WAIT, |stats| stats.keyframe_requests >= 1)
            .await,
        "pas de demande d'image clé à l'arrivée du spectateur"
    );
    assert!(
        viewer
            .wait_until(MEDIA_WAIT, |s| s.frames.len() >= 10)
            .await
    );
    let frames = viewer.snapshot().frames;
    assert!(frames[0].keyframe, "{:?}", frames[0]);
    // Numéros contigus à partir de l'image clé : rien de perdu.
    for pair in frames.windows(2) {
        assert_eq!(pair[1].sequence, pair[0].sequence + 1);
    }
    viewer.stop().await;
    sharer.stop().await;
}

/// F120 : un partageur dont la session est déjà établie se met à regarder
/// un autre partage ; sa renégociation ajoute les pistes de réception, et
/// le serveur demande aussitôt une image clé pour lui.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sharer_who_starts_watching_gets_a_keyframe() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut carol = seated(&server, "carole", server.lobby).await;
    let alice_share = share(&mut alice, KBPS, false).await;
    let carol_share = share(&mut carol, KBPS, false).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let before = carol_share.snapshot().keyframe_requests;

    let watch = ClientMessage::WatchShare {
        user_id: carol.user_id,
    };
    alice.request(watch).await.unwrap();
    let receive = [
        (MediaKind::Video, Direction::RecvOnly),
        (MediaKind::Audio, Direction::RecvOnly),
    ];
    alice_share.renegotiate(&mut alice, &receive).await;
    assert!(
        carol_share
            .wait_until(MEDIA_WAIT, |stats| stats.keyframe_requests > before)
            .await,
        "pas de demande d'image clé après la renégociation"
    );
    let carol_id = carol.user_id;
    assert!(
        alice_share
            .wait_until(MEDIA_WAIT, |stats| frames_from(stats, carol_id) >= 5)
            .await
    );
    let frames = alice_share.snapshot().frames;
    assert!(frames[0].keyframe, "{:?}", frames[0]);
    alice_share.stop().await;
    carol_share.stop().await;
}

/// Rien de la session `screen` (offre ou réponse) n'arrive en 500 ms.
async fn assert_no_screen_signaling(member: &mut Member) {
    let renegotiation = tokio::time::timeout(
        Duration::from_millis(500),
        member.expect(|message| {
            matches!(
                message,
                ServerMessage::SdpOffer {
                    session: MediaSession::Screen,
                    ..
                } | ServerMessage::SdpAnswer {
                    session: MediaSession::Screen,
                    ..
                }
            )
        }),
    )
    .await;
    assert!(renegotiation.is_err(), "{renegotiation:?}");
}

/// F120 : basculer d'un partage à l'autre ne renégocie rien : le serveur
/// change la source des pistes de réception et repart d'une image clé.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn switching_shares_needs_no_renegotiation() {
    let server = start().await;
    let lobby = server.lobby;
    let mut alice = seated(&server, "alice", lobby).await;
    let mut carol = seated(&server, "carole", lobby).await;
    let mut bob = seated(&server, "bob", lobby).await;
    let alice_share = share(&mut alice, KBPS, true).await;
    let carol_share = share(&mut carol, KBPS, true).await;
    let viewer = watch(&mut bob, alice.user_id).await;
    assert!(
        viewer
            .wait_until(MEDIA_WAIT, |s| s.frames.len() >= 10)
            .await
    );

    let switch = ClientMessage::WatchShare {
        user_id: carol.user_id,
    };
    let switched_at = Instant::now();
    bob.request(switch).await.unwrap();
    let carol_id = carol.user_id;
    assert!(
        viewer
            .wait_until(MEDIA_WAIT, |stats| frames_from(stats, carol_id) >= 10)
            .await
    );
    let stats = viewer.snapshot();
    let first = stats
        .frames
        .iter()
        .find(|frame| frame.sharer == carol_id.get())
        .unwrap();
    assert!(first.keyframe, "bascule par une image clé");
    let late_alice = stats
        .frames
        .iter()
        .filter(|frame| frame.sharer == alice.user_id.get() && frame.at > first.at)
        .count();
    assert_eq!(late_alice, 0, "plus rien de l'ancien partage");
    assert!(first.at - switched_at < Duration::from_secs(2));
    // Aucune signalisation de la session `screen` après la bascule.
    assert_no_screen_signaling(&mut bob).await;
    viewer.stop().await;
    alice_share.stop().await;
    carol_share.stop().await;
}

/// La session vocale n'accepte que de l'audio ; la session `screen` refuse
/// ce qui sort de son contenu (deux vidéos en envoi).
#[tokio::test]
async fn a_video_offer_in_the_voice_session_is_refused() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut rtc = Rtc::builder().build(Instant::now());
    let mut changes = rtc.sdp_api();
    changes.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
    changes.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
    let offer = changes.apply().unwrap().0.to_sdp_string();
    let voice = ClientMessage::SdpOffer {
        session: MediaSession::Voice,
        sdp: SessionDescription::new(offer).unwrap(),
    };
    assert_eq!(alice.request(voice).await, Err(ErrorCode::InvalidState));

    let start = ClientMessage::StartShare {
        source: ShareSource::Window,
        audio: ShareAudio::Silent,
    };
    alice.request(start).await.unwrap();
    let mut config = Rtc::builder().clear_codecs();
    config.codec_config().add_h264(
        screen_common::H264_PAYLOAD_TYPE.into(),
        Some(screen_common::H264_RTX_PAYLOAD_TYPE.into()),
        true,
        screen_common::H264_PROFILE_LEVEL_ID,
    );
    let mut rtc = config.build(Instant::now());
    let mut changes = rtc.sdp_api();
    changes.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
    changes.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
    let offer = changes.apply().unwrap().0.to_sdp_string();
    let screen = ClientMessage::SdpOffer {
        session: MediaSession::Screen,
        sdp: SessionDescription::new(offer).unwrap(),
    };
    assert_eq!(alice.request(screen).await, Err(ErrorCode::InvalidState));
}

/// F124 : quitter le vocal ferme la session `screen` (spectateur comme
/// partageur) et arrête le partage.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_screen_session_closes_when_leaving_voice() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let sharer = share(&mut alice, KBPS, true).await;
    let viewer = watch(&mut bob, alice.user_id).await;
    assert!(viewer.wait_until(MEDIA_WAIT, |s| s.frames.len() >= 5).await);

    bob.request(ClientMessage::LeaveVoice).await.unwrap();
    assert!(
        viewer.wait_until(MEDIA_WAIT, |stats| stats.closed).await,
        "session du spectateur toujours ouverte"
    );
    alice.request(ClientMessage::LeaveVoice).await.unwrap();
    assert!(
        sharer.wait_until(MEDIA_WAIT, |stats| stats.closed).await,
        "session du partageur toujours ouverte"
    );
    // Revenu dans le vocal sans partager, bob ne peut pas rouvrir de session.
    let join = ClientMessage::JoinVoice {
        channel_id: server.lobby,
        self_voice: disvoice_protocol::SelfVoice::Open,
    };
    bob.request(join).await.unwrap();
    let (_, offer) = ScreenClient::start(&bob, Part::Viewer).await;
    assert_eq!(bob.request(offer).await, Err(ErrorCode::InvalidState));
}

/// Signalisation de la session `screen` : sur une session ouverte, un
/// candidat ICE est accepté, un candidat illisible donne
/// `malformed_message`, et au plus 16 sont acceptés, comme pour la voix.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn screen_ice_candidates_are_validated_and_bounded() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let sharer = share(&mut alice, KBPS, false).await;
    let candidate = |port: u16| ClientMessage::IceCandidate {
        session: MediaSession::Screen,
        candidate: IceCandidateLine::new(format!(
            "a=candidate:{port} 1 udp 2130706431 127.0.0.1 {port} typ host"
        ))
        .unwrap(),
    };
    let garbage = ClientMessage::IceCandidate {
        session: MediaSession::Screen,
        candidate: IceCandidateLine::new("n'importe quoi").unwrap(),
    };
    assert_eq!(
        alice.request(garbage).await,
        Err(ErrorCode::MalformedMessage)
    );
    // Limite du serveur par session, la même que pour la voix.
    const MAX_CANDIDATES: u16 = 16;
    const FIRST_PORT: u16 = 41_000;
    for port in FIRST_PORT..FIRST_PORT + MAX_CANDIDATES {
        alice.request(candidate(port)).await.unwrap();
    }
    assert_eq!(
        alice.request(candidate(FIRST_PORT + MAX_CANDIDATES)).await,
        Err(ErrorCode::InvalidState)
    );
    sharer.stop().await;
}
