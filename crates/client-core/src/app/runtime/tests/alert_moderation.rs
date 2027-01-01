//! Sounds and banner of the moderation in voice, against a real server
//! (F134 to F136): microphone cut and restored by an admin, share stopped by
//! an admin; the target and the witness hear the sound once.

use disvoice_protocol::ServerMute;

use super::Client;
use super::admin::{member_id, redeem};
use super::alerts::{heard_in_voice, heard_once, in_salon, moderate, notice_is, server};
use super::share::{participant, share, sharing_client};
use crate::app::intent::{Intent, Moderation, ShareIntent};
use crate::audio::CueKind;

/// Microphone cut then restored by an admin: the target reads the banner, the
/// target and the witness hear the sound, once only.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn admin_mute_is_heard_and_shown() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let (mut alice, mut bob, mut carol) = (
        Client::launch().await,
        Client::launch().await,
        Client::launch().await,
    );
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    carol.add_server(&server, "carol").await;
    redeem(&mut alice, &token.to_hex()).await;
    let mut bob_sound = in_salon(&mut bob).await;
    let mut carol_sound = in_salon(&mut carol).await;
    assert_eq!(heard_in_voice(&mut bob_sound).await, Some(CueKind::Joined));
    let carol_id = member_id(&mut alice, "carol").await;

    let mute = Moderation::ServerMute(carol_id, ServerMute::Muted);
    moderate(&mut alice, mute, carol_id).await;
    heard_once(&mut carol_sound, CueKind::AdminMuted).await;
    heard_once(&mut bob_sound, CueKind::AdminMuted).await;
    notice_is(
        &mut carol,
        "Un modérateur de « Chez nous » a coupé votre micro : seul un modérateur peut le rétablir",
    )
    .await;

    let unmute = Moderation::ServerMute(carol_id, ServerMute::Unmuted);
    alice.send(Intent::Moderate(unmute));
    heard_once(&mut carol_sound, CueKind::AdminUnmuted).await;
    heard_once(&mut bob_sound, CueKind::AdminUnmuted).await;
    notice_is(
        &mut carol,
        "Un modérateur de « Chez nous » a rétabli votre micro",
    )
    .await;

    for client in [alice, bob, carol] {
        client.shutdown().await;
    }
    server.shutdown().await;
}

/// Share started then stopped by an admin: the witness hears
/// "Share started"; the target reads the banner; both hear
/// "Share stopped by an admin", once only.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn share_stopped_by_an_admin_is_heard_and_shown() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let (mut alice, _alice_system) = sharing_client(1).await;
    let mut bob = Client::launch().await;
    let mut carole = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    carole.add_server(&server, "carole").await;
    redeem(&mut carole, &token.to_hex()).await;
    let mut alice_sound = in_salon(&mut alice).await;
    let mut bob_sound = in_salon(&mut bob).await;
    assert_eq!(
        heard_in_voice(&mut alice_sound).await,
        Some(CueKind::Joined)
    );
    let alice_id = participant(&mut carole, "alice").await;

    share(&mut alice).await;
    heard_once(&mut bob_sound, CueKind::ShareStarted).await;

    carole.send(Intent::Share(ShareIntent::StopOther(alice_id)));
    heard_once(&mut alice_sound, CueKind::ShareInterrupted).await;
    heard_once(&mut bob_sound, CueKind::ShareInterrupted).await;
    notice_is(
        &mut alice,
        "Un modérateur de « Chez nous » a arrêté votre partage d'écran",
    )
    .await;

    for client in [alice, bob, carole] {
        client.shutdown().await;
    }
    server.shutdown().await;
}
