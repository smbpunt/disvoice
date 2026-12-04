//! Plafond de débit d'un partage d'écran, de bout en bout sur un vrai
//! serveur (F125) : le surplus est ignoré, les spectateurs reprennent sur
//! une image clé après chaque image ignorée, et un plafond changé par la
//! configuration s'applique à chaud.

mod common;
mod screen_common;
mod voice_common;

use std::time::{Duration, Instant};

use common::Client;
use disvoice_client_core::Connection;
use disvoice_protocol::{ConfigText, DeletionPolicy};
use screen_common::{MEDIA_WAIT, ScreenClient, assert_resumes_on_keyframes, seated, share, watch};
use voice_common::{Member, start_with_admin, start_with_settings};

/// Octets par seconde au plafond minimal (1 000 kbit/s).
const MIN_CAP_BYTES: f64 = 125_000.0;

/// Octets reçus par le spectateur et envoyés par le partageur pendant
/// `duration`, mesurés à partir de maintenant.
async fn measure(sharer: &ScreenClient, viewer: &ScreenClient, duration: Duration) -> (f64, f64) {
    let from = Instant::now();
    tokio::time::sleep(duration).await;
    let to = Instant::now();
    let received = viewer.snapshot().received_between(from, to);
    let sent = sharer.snapshot().sent_between(from, to);
    (received as f64, sent as f64)
}

/// F125 : ce qu'un partageur envoie au-delà du plafond du serveur est
/// ignoré, et le spectateur reprend toujours sur une image clé après une
/// image ignorée (jamais un flux troué qu'il ne pourrait pas décoder).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bitrate_above_the_cap_is_ignored() {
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
    let seconds = 4.0;
    let (received, sent) = measure(&sharer, &viewer, Duration::from_secs(4)).await;
    let cap = MIN_CAP_BYTES * seconds;
    // Au plus le plafond, plus une seconde de rafale.
    assert!(received <= cap + MIN_CAP_BYTES, "reçu {received} octets");
    assert!(sent > 3.0 * cap, "envoyé {sent} octets");
    assert!(received > 0.0, "le relais continue sous le plafond");

    let frames = viewer.snapshot().frames;
    assert!(frames[0].keyframe, "{:?}", frames[0]);
    let gaps = assert_resumes_on_keyframes(&frames);
    assert!(
        gaps >= 2,
        "des images ont dû être ignorées : {gaps} trou(s)"
    );
    assert!(sharer.snapshot().keyframe_requests >= 2);
    viewer.stop().await;
    sharer.stop().await;
}

/// Porte le plafond de débit d'un partage à `kbps` par `apply_config`.
async fn set_cap(chief: &mut Connection, kbps: u32) {
    let config = chief.get_config().await.unwrap();
    let setting = format!("share_max_bitrate_kbps = {kbps}");
    let text = config.toml.as_str();
    let text = if text.contains("share_max_bitrate_kbps") {
        text.lines()
            .map(|line| {
                if line.starts_with("share_max_bitrate_kbps") {
                    setting.as_str()
                } else {
                    line
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        text.replacen(
            "config_version = 2\n",
            &format!("config_version = 2\n{setting}\n"),
            1,
        )
    };
    chief
        .apply_config(
            ConfigText::new(text).unwrap(),
            config.revision,
            DeletionPolicy::Refuse,
        )
        .await
        .unwrap();
}

/// F125 : un plafond changé par la configuration s'applique à chaud au
/// partage en cours.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cap_changed_by_the_configuration_applies_live() {
    let admin = Client::new();
    let server = start_with_admin(&admin).await;
    let mut chief = Member::connect_as(&server, admin, "chef").await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let sharer = share(&mut alice, 4000, false).await;
    let viewer = watch(&mut bob, alice.user_id).await;
    assert!(
        viewer
            .wait_until(MEDIA_WAIT, |s| s.frames.len() >= 10)
            .await
    );
    // Sous le plafond par défaut (8 000 kbit/s), tout passe.
    let (received, sent) = measure(&sharer, &viewer, Duration::from_secs(2)).await;
    assert!(received >= 0.8 * sent, "reçu {received} sur {sent} octets");

    set_cap(&mut chief.connection, 1000).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let seconds = 4.0;
    let (received, sent) = measure(&sharer, &viewer, Duration::from_secs(4)).await;
    let cap = MIN_CAP_BYTES * seconds;
    assert!(received <= cap + MIN_CAP_BYTES, "reçu {received} octets");
    assert!(sent > 3.0 * cap, "envoyé {sent} octets");
    assert!(received > 0.0, "le relais continue sous le nouveau plafond");
    assert_resumes_on_keyframes(&viewer.snapshot().frames);
    viewer.stop().await;
    sharer.stop().await;
}
