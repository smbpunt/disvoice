//! Sounds and banner of the events end to end (F134 to F138), against
//! a real server: kick, ban, move, leaving
//! voice, channel made reserved, roles. The heard sound is recognized on the
//! simulated speaker: that of the audio chain in voice, or the output
//! opened for it alone outside voice. "Headset muted" plays in full.

use std::path::Path;
use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{ChannelAction, ChannelId, UserId};
use disvoice_server::{Config, RunningServer, ServerOptions, start};

use super::admin::{member_id, redeem, set_admin};
use super::raw_admin::{RawAdmin, listing};
use super::voice::{Sound, join_salon, next_cue};
use super::{Client, WAIT, card_voice, channel, open_card};
use crate::app::intent::{AdminIntent, AdminMemberIntent, BanChoice, Intent, Moderation};
use crate::app::view::{AppView, MainView};
use crate::audio::fake_device::FakeStream;
use crate::audio::{CUE_SAMPLES, CueKind, CueVolume, PlaybackSource, waveform};

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../../../../server/tests/open_defaults.toml");

/// Silence after a sound, the time a second one would have followed.
const QUIET: Duration = Duration::from_millis(400);

/// Server with a text channel and two voice channels.
pub(super) async fn server(data: &Path) -> RunningServer {
    let config = Config::from_toml(
        &format!("name = \"Chez nous\"\nmax_users = 10\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
         [[channels]]\nname = \"jeux\"\ntype = \"voice\"\n"),
    )
    .expect("configuration de test valide");
    start(ServerOptions::new(config, data.to_path_buf()))
        .await
        .expect("server start")
}

/// Sound recognized at the start of `heard` (first non-zero sample), played
/// in full at the default volume.
fn which_cue(heard: &[f32]) -> Option<CueKind> {
    let start = heard
        .iter()
        .position(|sample| *sample != 0.0)?
        .saturating_sub(1);
    let played = heard.get(start..start + CUE_SAMPLES)?;
    let factor = CueVolume::default().factor();
    CueKind::ALL.into_iter().find(|kind| {
        let expected = waveform(*kind);
        played
            .iter()
            .zip(expected.iter())
            .all(|(heard, wanted)| (heard - wanted * factor).abs() < 1e-5)
    })
}

/// Next sound heard by the audio chain in voice.
pub(super) async fn heard_in_voice(sound: &mut Sound) -> Option<CueKind> {
    which_cue(&next_cue(sound).await)
}

/// This sound, then nothing more in voice for the same event.
pub(super) async fn heard_once(sound: &mut Sound, kind: CueKind) {
    let heard = next_cue(sound).await;
    assert_eq!(which_cue(&heard), Some(kind));
    let tail = heard.get(CUE_SAMPLES..).unwrap_or_default();
    assert!(
        tail.iter().all(|sample| *sample == 0.0),
        "{kind:?} followed by a sound"
    );
    silent(sound).await;
}

/// Nothing in voice for a while.
pub(super) async fn silent(sound: &mut Sound) {
    let heard = heard_for(&mut sound.speaker, QUIET).await;
    assert!(heard.iter().all(|sample| *sample == 0.0), "a sound");
}

/// What the speaker plays during `length`, read as it comes, catching up
/// when this test is late: at least that time, and that much sound.
pub(super) async fn heard_for(speaker: &mut PlaybackSource, length: Duration) -> Vec<f32> {
    let wanted = length.as_millis() as usize * 48;
    let start = tokio::time::Instant::now();
    let mut heard = Vec::new();
    while start.elapsed() < length || heard.len() < wanted {
        assert!(start.elapsed() < WAIT, "{} samples played", heard.len());
        let mut block = [0.0; 240];
        let due = start.elapsed().as_millis() as usize * 48;
        while heard.len() <= due && speaker.fill_written(&mut block) {
            heard.extend_from_slice(&block);
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    heard
}

/// All that an output opened outside voice plays, until it is closed.
pub(super) async fn played_alone(client: &Client) -> Vec<f32> {
    let FakeStream::Output { mut source, .. } = client.stream().await else {
        panic!("output expected for a sound outside voice");
    };
    let deadline = tokio::time::Instant::now() + WAIT;
    while !source.closed() {
        let now = tokio::time::Instant::now();
        assert!(now < deadline, "the output stays open");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let mut played = vec![0.0_f32; CUE_SAMPLES * 2];
    assert!(source.fill_written(&mut played), "output closed");
    played
}

/// Sound played alone, outside voice: an output opens for it; no
/// other follows for the same event.
pub(super) async fn heard_alone(client: &Client) -> Option<CueKind> {
    let played = played_alone(client).await;
    tokio::time::sleep(QUIET).await;
    assert!(
        client.streams.try_recv().is_err(),
        "second sound outside voice"
    );
    let heard = which_cue(&played);
    let start = played.iter().position(|sample| *sample != 0.0).unwrap_or(0);
    let tail = played.get(start + CUE_SAMPLES..).unwrap_or_default();
    assert!(
        tail.iter().all(|sample| *sample == 0.0),
        "{heard:?} followed by a sound"
    );
    heard
}

/// Joins the room and opens its devices; the arrival sound is
/// passed.
pub(super) async fn in_salon(client: &mut Client) -> Sound {
    join_salon(client).await;
    let mut sound = Sound::open(client).await;
    assert_eq!(heard_in_voice(&mut sound).await, Some(CueKind::Joined));
    sound
}

pub(super) async fn notice_is(client: &mut Client, text: &str) -> std::sync::Arc<AppView> {
    client.wait(text, |view| view.said() == Some(text)).await
}

fn offline_status(view: &AppView) -> Option<&str> {
    match &view.main {
        MainView::Offline(offline) => Some(&offline.status),
        MainView::Empty | MainView::Home(_) | MainView::Servers(_) | MainView::Server(_) => None,
    }
}

fn channel_id(view: &AppView, name: &str) -> ChannelId {
    channel(view, name).expect("canal").id
}

/// Alice (admin) acts from a participant's card.
pub(super) async fn moderate(alice: &mut Client, action: Moderation, target: UserId) {
    alice.send(Intent::Cancel);
    alice.send(open_card(alice, target));
    alice.wait("moderation menu", card_voice).await;
    alice.send(Intent::Moderate(action));
}

/// Kicked, banned: the target keeps its "offline" page, reads the banner
/// and hears the sound; the room's witness hears the same sound.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn kick_and_ban_are_heard_and_shown() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut alice = Client::launch().await;
    let (mut bob, mut carol, mut dave) = (
        Client::launch().await,
        Client::launch().await,
        Client::launch().await,
    );
    alice.add_server(&server, "alice").await;
    for (client, name) in [
        (&mut bob, "bob"),
        (&mut carol, "carol"),
        (&mut dave, "dave"),
    ] {
        client.add_server(&server, name).await;
    }
    redeem(&mut alice, &token.to_hex()).await;
    let mut bob_sound = in_salon(&mut bob).await;
    let _carol_sound = in_salon(&mut carol).await;
    assert_eq!(heard_in_voice(&mut bob_sound).await, Some(CueKind::Joined));
    let _dave_sound = in_salon(&mut dave).await;
    assert_eq!(heard_in_voice(&mut bob_sound).await, Some(CueKind::Joined));

    let carol_id = member_id(&mut alice, "carol").await;
    alice.send(Intent::Admin(AdminIntent::Members(
        AdminMemberIntent::Kick(carol_id),
    )));
    heard_once(&mut bob_sound, CueKind::Kicked).await;
    let view = notice_is(
        &mut carol,
        "Un modérateur de « Chez nous » vous a expulsé du serveur",
    )
    .await;
    assert_eq!(offline_status(&view), Some("Expulsé par un modérateur"));
    assert_eq!(heard_alone(&carol).await, Some(CueKind::Kicked));

    let dave_id = member_id(&mut alice, "dave").await;
    alice.send(Intent::Admin(AdminIntent::Members(
        AdminMemberIntent::StartBan(dave_id),
    )));
    alice.send(Intent::Admin(AdminIntent::Members(
        AdminMemberIntent::SelectBan(BanChoice::Permanent),
    )));
    alice.send(Intent::Admin(AdminIntent::Members(
        AdminMemberIntent::ConfirmBan,
    )));
    heard_once(&mut bob_sound, CueKind::Banned).await;
    let view = notice_is(
        &mut dave,
        "Un modérateur de « Chez nous » vous a banni définitivement",
    )
    .await;
    assert_eq!(
        offline_status(&view),
        Some("Banni définitivement de ce serveur")
    );
    assert_eq!(heard_alone(&dave).await, Some(CueKind::Banned));

    for client in [alice, bob, carol, dave] {
        client.shutdown().await;
    }
    server.shutdown().await;
}

/// Moved out of the room then into it, then out of voice: the target reads
/// the banner and hears the sound; the witness hears "Moved (departure)",
/// "Moved (arrival)", then "Left voice".
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn moves_and_removal_are_heard_and_shown() {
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
    let view = carol.views.borrow().clone();
    let (salon, jeux) = (channel_id(&view, "salon"), channel_id(&view, "jeux"));
    let carol_id = member_id(&mut alice, "carol").await;

    moderate(&mut alice, Moderation::Move(carol_id, jeux), carol_id).await;
    heard_once(&mut bob_sound, CueKind::MovedOut).await;
    heard_once(&mut carol_sound, CueKind::MovedIn).await;
    notice_is(
        &mut carol,
        "Un modérateur de « Chez nous » vous a déplacé dans « jeux »",
    )
    .await;

    alice.send(Intent::Moderate(Moderation::Move(carol_id, salon)));
    heard_once(&mut bob_sound, CueKind::MovedIn).await;
    heard_once(&mut carol_sound, CueKind::MovedIn).await;
    notice_is(
        &mut carol,
        "Un modérateur de « Chez nous » vous a déplacé dans « salon »",
    )
    .await;

    alice.send(Intent::Moderate(Moderation::RemoveFromVoice(carol_id)));
    heard_once(&mut bob_sound, CueKind::Removed).await;
    let view = notice_is(
        &mut carol,
        "Un modérateur de « Chez nous » vous a sorti du canal vocal",
    )
    .await;
    assert!(view.voice.is_none());
    assert_eq!(heard_alone(&carol).await, Some(CueKind::Removed));

    for client in [alice, bob, carol] {
        client.shutdown().await;
    }
    server.shutdown().await;
}

/// Channel made reserved: the member who leaves it reads the banner and hears
/// "Left voice"; the admin who stays hears "Departure". Named admin outside
/// voice, then demoted in the reserved channel: the target sees only
/// "removed the admin role".
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reserved_channel_and_roles_are_heard_and_shown() {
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
    assert_eq!(alice.views.borrow().notice, None, "token: no « nommé »");
    let mut alice_sound = in_salon(&mut alice).await;
    let _bob_sound = in_salon(&mut bob).await;
    assert_eq!(
        heard_in_voice(&mut alice_sound).await,
        Some(CueKind::Joined)
    );

    let salon = channel_id(&alice.views.borrow().clone(), "salon");
    let mut dora = RawAdmin::named_by(&mut alice, &server).await;
    dora.asks(listing(salon, ChannelAction::View, false)).await;
    heard_once(&mut alice_sound, CueKind::Left).await;
    notice_is(
        &mut bob,
        "Vous ne voyez plus le canal « salon » de « Chez nous » : vous avez quitté son vocal",
    )
    .await;
    assert_eq!(heard_alone(&bob).await, Some(CueKind::Removed));

    let carol_id = member_id(&mut alice, "carol").await;
    alice.send(Intent::Admin(AdminIntent::Members(set_admin(
        carol_id,
        Role::Admin,
    ))));
    notice_is(&mut carol, "Un admin de « Chez nous » vous a nommé admin").await;
    assert_eq!(heard_alone(&carol).await, Some(CueKind::Promoted));
    let mut carol_sound = in_salon(&mut carol).await;
    assert_eq!(
        heard_in_voice(&mut alice_sound).await,
        Some(CueKind::Joined)
    );

    alice.send(Intent::Admin(AdminIntent::Members(set_admin(
        carol_id,
        Role::Member,
    ))));
    heard_once(&mut carol_sound, CueKind::Demoted).await;
    heard_once(&mut alice_sound, CueKind::Left).await;
    let demoted = "Un admin de « Chez nous » vous a retiré le rôle admin";
    carol
        .wait("demoted, outside voice", |view| {
            view.voice.is_none() && view.said() == Some(demoted)
        })
        .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(carol.views.borrow().said(), Some(demoted));

    for client in [alice, bob, carol] {
        client.shutdown().await;
    }
    server.shutdown().await;
}

/// F137, F138: "Headset muted" plays in full on the audio chain in
/// voice; "Headset restored" is heard, the headset already reopened.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_deafened_cue_is_heard_in_full() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    let mut sound = in_salon(&mut alice).await;
    alice.send(Intent::ToggleDeafen);
    heard_once(&mut sound, CueKind::Deafened).await;
    alice.send(Intent::ToggleDeafen);
    heard_once(&mut sound, CueKind::Undeafened).await;
    alice.send(Intent::ToggleMic);
    heard_once(&mut sound, CueKind::MicMuted).await;
    alice.shutdown().await;
    server.shutdown().await;
}
