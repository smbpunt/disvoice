//! État micro/casque de chacun (F140) contre un vrai serveur : celui de
//! Bob apparaît chez Alice dès son arrivée (coupé avant de rejoindre), à
//! chaque bascule pendant le vocal, au clic comme au raccourci, et après
//! une reconnexion.

use std::time::Duration;

use super::voice::join_salon;
use super::{Client, channel, server, server_on};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::intent::Intent;
use crate::app::view::{AppView, IconTone, ParticipantIcon, VoiceIcon};
use crate::audio::{FakeInput, InputEvent};
use crate::input::{ShortcutAction, ShortcutLine};

const MIC_CORAL: ParticipantIcon = ParticipantIcon {
    icon: VoiceIcon::MicOff,
    tone: IconTone::SelfMuted,
};
const HEADPHONE_CORAL: ParticipantIcon = ParticipantIcon {
    icon: VoiceIcon::HeadphoneOff,
    tone: IconTone::SelfMuted,
};

/// Icônes de `nickname` dans le salon, s'il y est.
fn icons(view: &AppView, nickname: &str) -> Option<Vec<ParticipantIcon>> {
    channel(view, "salon")?
        .participants
        .iter()
        .find(|participant| participant.name == nickname)
        .map(|participant| participant.icons.clone())
}

/// Attend que `client` voie Bob dans le salon avec ces icônes.
async fn sees_bob(client: &mut Client, what: &str, expected: &[ParticipantIcon]) {
    client
        .wait(what, |view| {
            icons(view, "bob").is_some_and(|icons| icons == expected)
        })
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn self_voice_is_seen_on_arrival_and_live() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;

    // Micro coupé avant de rejoindre : visible dès l'arrivée.
    bob.send(Intent::ToggleMic);
    bob.wait("micro coupé", |view| view.controls.mic_muted)
        .await;
    join_salon(&mut bob).await;
    sees_bob(&mut alice, "Bob arrivé micro coupé", &[MIC_CORAL]).await;
    sees_bob(&mut bob, "Bob se voit micro coupé", &[MIC_CORAL]).await;

    // Bascules pendant le vocal.
    bob.send(Intent::ToggleDeafen);
    sees_bob(&mut alice, "casque de Bob coupé", &[HEADPHONE_CORAL]).await;
    bob.send(Intent::ToggleDeafen);
    sees_bob(
        &mut alice,
        "casque rouvert, micro toujours coupé",
        &[MIC_CORAL],
    )
    .await;
    bob.send(Intent::ToggleMic);
    sees_bob(&mut alice, "micro de Bob rouvert", &[]).await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// F08 et F140 : Bob coupe son casque pendant la coupure ; revenu dans le
/// salon après la reconnexion, son état est celui choisi.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn self_voice_is_sent_again_after_a_reconnection() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let first = server(data.path()).await;
    let port = first.local_addr().port();
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&first, "alice").await;
    bob.add_server(&first, "bob").await;
    join_salon(&mut bob).await;
    sees_bob(&mut alice, "Bob dans le salon", &[]).await;

    first.shutdown().await;
    bob.wait("liaison vocale perdue", |view| {
        view.voice
            .as_ref()
            .is_some_and(|bar| bar.link != crate::app::view::VoiceLinkView::Connected)
    })
    .await;
    bob.send(Intent::ToggleDeafen);
    bob.wait("casque coupé", |view| view.controls.deafened)
        .await;

    let again = server_on(data.path(), port).await;
    sees_bob(&mut alice, "Bob revenu, casque coupé", &[HEADPHONE_CORAL]).await;
    sees_bob(
        &mut bob,
        "Bob se voit revenu, casque coupé",
        &[HEADPHONE_CORAL],
    )
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    again.shutdown().await;
}

/// Le raccourci du micro passe par la même bascule que le bouton : l'état
/// part au serveur de la même façon.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_shortcut_toggle_is_seen_by_the_others() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let fake = FakeInput::default();
    let mut alice = Client::launch().await;
    let mut bob = Client::launch_with(AudioPrefs::default(), Some(Box::new(fake.clone()))).await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    join_salon(&mut bob).await;
    sees_bob(&mut alice, "Bob dans le salon", &[]).await;

    let deadline = tokio::time::Instant::now() + super::WAIT;
    while fake.watching().is_none() {
        assert!(tokio::time::Instant::now() < deadline, "raccourcis écoutés");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let mic = ShortcutLine::Toggle(ShortcutAction::ToggleMic);
    fake.send_line(mic, InputEvent::Pressed);
    fake.send_line(mic, InputEvent::Released);
    sees_bob(&mut alice, "micro de Bob coupé au raccourci", &[MIC_CORAL]).await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
