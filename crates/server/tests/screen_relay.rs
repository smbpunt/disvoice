//! Relais des partages d'écran de bout en bout, sur un vrai serveur en
//! boucle locale (F117, F120, F124, F125) : rien n'est reçu sans
//! `watch_share`, image clé demandée à l'arrivée d'un spectateur, bascule
//! d'un partage à l'autre sans renégociation, débit au-delà du plafond
//! ignoré, vidéo refusée dans la session vocale, session `screen` fermée au
//! départ du vocal.

mod common;
mod screen_common;
mod voice_common;

use std::time::{Duration, Instant};

use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, MediaSession, ServerMessage, SessionDescription,
    ShareAudio, ShareSource, UserId,
};
use screen_common::{Part, ScreenClient, Stats};
use str0m::Rtc;
use str0m::media::{Direction, MediaKind};
use voice_common::{Member, VoiceServer, start, start_with_settings};

/// Délai maximal des attentes de média.
const MEDIA_WAIT: Duration = Duration::from_secs(10);

/// Débit des partageurs de test, sous le plafond par défaut.
const KBPS: u32 = 2000;

/// Membre connecté et assis dans `channel`, sans session vocale WebRTC.
async fn seated(server: &VoiceServer, nickname: &str, channel: ChannelId) -> Member {
    let mut member = Member::connect(server, nickname).await;
    let join = ClientMessage::JoinVoice {
        channel_id: channel,
    };
    member.request(join).await.unwrap();
    member
}

/// Annonce un partage et ouvre sa session `screen`.
async fn share(member: &mut Member, kbps: u32, audio: bool) -> ScreenClient {
    let start = ClientMessage::StartShare {
        source: ShareSource::Screen,
        audio: if audio {
            ShareAudio::WithAudio
        } else {
            ShareAudio::Silent
        },
    };
    member.request(start).await.unwrap();
    let part = Part::Sharer {
        user: member.user_id.get(),
        kbps,
        audio,
    };
    let client = ScreenClient::open(member, part).await;
    assert!(
        client.wait_until(MEDIA_WAIT, |stats| stats.connected).await,
        "session du partageur non établie"
    );
    client
}

/// Regarde le partage de `sharer` et ouvre sa session `screen`.
async fn watch(member: &mut Member, sharer: UserId) -> ScreenClient {
    let watch = ClientMessage::WatchShare { user_id: sharer };
    member.request(watch).await.unwrap();
    ScreenClient::open(member, Part::Viewer).await
}

fn frames_from(stats: &Stats, sharer: UserId) -> usize {
    stats
        .frames
        .iter()
        .filter(|frame| frame.sharer == sharer.get())
        .count()
}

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
    let renegotiation = tokio::time::timeout(
        Duration::from_millis(500),
        bob.expect(|message| {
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
    viewer.stop().await;
    alice_share.stop().await;
    carol_share.stop().await;
}

/// F125 : ce qu'un partageur envoie au-delà du plafond du serveur est
/// ignoré.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bitrate_above_the_cap_is_ignored() {
    // Plafond au minimum : 1 000 kbit/s, soit 125 000 octets par seconde.
    let server = start_with_settings("share_max_bitrate_kbps = 1000").await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let sharer = share(&mut alice, 4000, false).await;
    let viewer = watch(&mut bob, alice.user_id).await;
    assert!(
        viewer
            .wait_until(MEDIA_WAIT, |s| !s.frames.is_empty())
            .await
    );
    let from = Instant::now();
    tokio::time::sleep(Duration::from_secs(4)).await;
    let to = Instant::now();
    let received = viewer.snapshot().received_between(from, to);
    let sent = sharer.snapshot().sent_between(from, to);
    let seconds = (to - from).as_secs_f64();
    let cap = 125_000.0 * seconds;
    // Au plus le plafond, plus une seconde de rafale et une image clé.
    assert!(
        (received as f64) <= cap + 125_000.0 + 50_000.0,
        "reçu {received} octets en {seconds:.1} s"
    );
    assert!((sent as f64) > 3.0 * cap, "envoyé {sent} octets");
    assert!(received > 0, "le relais continue sous le plafond");
    viewer.stop().await;
    sharer.stop().await;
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
        screen_common::H264_PT.into(),
        Some(screen_common::H264_RTX_PT.into()),
        true,
        screen_common::H264_PROFILE,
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
    };
    bob.request(join).await.unwrap();
    let (_, offer) = ScreenClient::start(&bob, Part::Viewer).await;
    assert_eq!(bob.request(offer).await, Err(ErrorCode::InvalidState));
}
