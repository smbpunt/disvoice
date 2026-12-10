//! Microphone/headset state of everyone (F140) against a real server: Bob's
//! appears at Alice's from his arrival (muted before joining), at
//! each toggle during voice, by click as by shortcut, and after
//! a reconnection.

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

/// Icons of `nickname` in the room, if they are there.
fn icons(view: &AppView, nickname: &str) -> Option<Vec<ParticipantIcon>> {
    channel(view, "salon")?
        .participants
        .iter()
        .find(|participant| participant.name == nickname)
        .map(|participant| participant.icons.clone())
}

/// Waits for `client` to see Bob in the room with these icons.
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

    // Microphone muted before joining: visible from the arrival.
    bob.send(Intent::ToggleMic);
    bob.wait("microphone muted", |view| view.controls.mic_muted)
        .await;
    join_salon(&mut bob).await;
    sees_bob(
        &mut alice,
        "Bob arrived with microphone muted",
        &[MIC_CORAL],
    )
    .await;
    sees_bob(
        &mut bob,
        "Bob sees himself with microphone muted",
        &[MIC_CORAL],
    )
    .await;

    // Toggles during voice.
    bob.send(Intent::ToggleDeafen);
    sees_bob(&mut alice, "Bob's headset muted", &[HEADPHONE_CORAL]).await;
    bob.send(Intent::ToggleDeafen);
    sees_bob(
        &mut alice,
        "headset reopened, microphone still muted",
        &[MIC_CORAL],
    )
    .await;
    bob.send(Intent::ToggleMic);
    sees_bob(&mut alice, "micro de Bob rouvert", &[]).await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// F08 and F140: Bob mutes his headset during the cut; back in the
/// room after the reconnection, his state is the one chosen.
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
    sees_bob(&mut alice, "Bob in the room", &[]).await;

    first.shutdown().await;
    bob.wait("liaison vocale perdue", |view| {
        view.voice
            .as_ref()
            .is_some_and(|bar| bar.link != crate::app::view::VoiceLinkView::Connected)
    })
    .await;
    bob.send(Intent::ToggleDeafen);
    bob.wait("headset muted", |view| view.controls.deafened)
        .await;

    let again = server_on(data.path(), port).await;
    sees_bob(&mut alice, "Bob back, headset muted", &[HEADPHONE_CORAL]).await;
    sees_bob(
        &mut bob,
        "Bob sees himself back, headset muted",
        &[HEADPHONE_CORAL],
    )
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    again.shutdown().await;
}

/// The microphone shortcut goes through the same toggle as the button: the state
/// goes to the server the same way.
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
    sees_bob(&mut alice, "Bob in the room", &[]).await;

    let deadline = tokio::time::Instant::now() + super::WAIT;
    while fake.watching().is_none() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "shortcuts listened to"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let mic = ShortcutLine::Toggle(ShortcutAction::ToggleMic);
    fake.send_line(mic, InputEvent::Pressed);
    fake.send_line(mic, InputEvent::Released);
    sees_bob(
        &mut alice,
        "Bob's microphone muted by shortcut",
        &[MIC_CORAL],
    )
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
