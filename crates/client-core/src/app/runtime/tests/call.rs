//! Call view against a real server (F181, F183, F184): at Bob's,
//! Alice who speaks carries the ring and the "Speaking" state, her muted microphone
//! shows on her avatar and under her name; the members say who is in
//! voice; an open text room does not cut the call.

use super::voice::{Sound, connected, hears_alice, join_salon, play_until};
use super::{Client, channel, server, shown};
use crate::app::intent::Intent;
use crate::app::view::{
    AppView, CallStatus, CenterView, IconTone, ParticipantIcon, ParticipantView, VoiceIcon,
};

/// Avatar of `nickname` in the call view, if it is displayed.
fn avatar<'a>(view: &'a AppView, nickname: &str) -> Option<&'a ParticipantView> {
    match &shown(view)?.center {
        CenterView::Call(call) => call
            .participants
            .iter()
            .find(|participant| participant.name == nickname),
        CenterView::Chat(_) | CenterView::NoChannel => None,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_call_view_shows_who_speaks_and_who_is_muted() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    join_salon(&mut alice).await;
    let mut alice_sound = Sound::open(&alice).await;
    join_salon(&mut bob).await;
    let mut bob_sound = Sound::open(&bob).await;
    alice.wait("Alice connected to voice", connected).await;
    bob.wait("Bob sees Alice in the call view", |view| {
        avatar(view, "alice").is_some_and(|alice| alice.status == CallStatus::Listening)
            && avatar(view, "bob").is_some_and(|bob| bob.status == CallStatus::You)
    })
    .await;

    // Alice speaks: the ring (`speaking`) and "Speaking" at Bob's.
    let mut heard = Vec::new();
    play_until(
        &mut alice_sound,
        (&mut bob_sound, &mut bob),
        Some(0.3),
        &mut heard,
        |view, heard| {
            avatar(view, "alice").is_some_and(|alice| {
                alice.speaking.is_speaking() && alice.status == CallStatus::Speaking
            }) && hears_alice(heard)
        },
    )
    .await;

    // Alice mutes her microphone: icon and "Microphone muted" at Bob's.
    alice.send(Intent::ToggleMic);
    let muted = ParticipantIcon {
        icon: VoiceIcon::MicOff,
        tone: IconTone::SelfMuted,
    };
    bob.wait("Alice's microphone muted in the call view", |view| {
        avatar(view, "alice")
            .is_some_and(|alice| alice.icons == [muted] && alice.status == CallStatus::Muted)
    })
    .await;

    members_then_text_chat(&mut bob).await;
    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// At Bob's, in call view with Alice: the online members (F183), then
/// a text room opened without leaving the call and the return through the voice
/// room (F184).
async fn members_then_text_chat(bob: &mut Client) {
    // Membres en ligne (F183) : tous deux « En vocal · salon ».
    let view = bob.views.borrow().clone();
    let members = &shown(&view).expect("serveur").members;
    assert_eq!(members.title, "En ligne · 2");
    assert!(
        members
            .members
            .iter()
            .all(|member| member.activity.as_deref() == Some("En vocal · salon")),
        "{members:?}"
    );

    // F184: the text room opens without leaving the call; a click on
    // the voice room brings back the call view.
    let accueil = channel(&view, "accueil").expect("accueil").id;
    let salon = channel(&view, "salon").expect("salon").id;
    bob.send(Intent::SelectChannel(accueil));
    bob.wait("home chat, still in voice", |view| {
        connected(view)
            && view.call.as_ref().is_some_and(|call| call.place.is_some())
            && shown(view)
                .and_then(|server| server.chat())
                .is_some_and(|chat| chat.id == accueil)
    })
    .await;
    bob.send(Intent::JoinVoice(salon));
    bob.wait("call view back", |view| {
        connected(view) && avatar(view, "alice").is_some()
    })
    .await;
}
