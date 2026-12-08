//! Vue d'appel contre un vrai serveur (F181, F183, F184) : chez Bob,
//! Alice qui parle porte l'anneau et l'état « Parle », son micro coupé se
//! voit sur son avatar et sous son nom ; les membres disent qui est en
//! vocal ; un salon textuel ouvert ne coupe pas l'appel.

use super::voice::{Sound, connected, hears_alice, join_salon, play_until};
use super::{Client, channel, server, shown};
use crate::app::intent::Intent;
use crate::app::view::{
    AppView, CallStatus, CenterView, IconTone, ParticipantIcon, ParticipantView, VoiceIcon,
};

/// Avatar de `nickname` dans la vue d'appel, si elle est affichée.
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
    alice.wait("Alice connectée au vocal", connected).await;
    bob.wait("Bob voit Alice dans la vue d'appel", |view| {
        avatar(view, "alice").is_some_and(|alice| alice.status == CallStatus::Listening)
            && avatar(view, "bob").is_some_and(|bob| bob.status == CallStatus::You)
    })
    .await;

    // Alice parle : l'anneau (`speaking`) et « Parle » chez Bob.
    let mut heard = Vec::new();
    play_until(
        &mut alice_sound,
        (&mut bob_sound, &mut bob),
        Some(0.3),
        &mut heard,
        |view, heard| {
            avatar(view, "alice")
                .is_some_and(|alice| alice.speaking && alice.status == CallStatus::Speaking)
                && hears_alice(heard)
        },
    )
    .await;

    // Alice coupe son micro : pictogramme et « Micro coupé » chez Bob.
    alice.send(Intent::ToggleMic);
    let muted = ParticipantIcon {
        icon: VoiceIcon::MicOff,
        tone: IconTone::Muted,
    };
    bob.wait("micro d'Alice coupé dans la vue d'appel", |view| {
        avatar(view, "alice")
            .is_some_and(|alice| alice.icons == [muted] && alice.status == CallStatus::Muted)
    })
    .await;

    members_then_text_chat(&mut bob).await;
    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// Chez Bob, en vue d'appel avec Alice : les membres en ligne (F183), puis
/// un salon textuel ouvert sans quitter l'appel et le retour par le salon
/// vocal (F184).
async fn members_then_text_chat(bob: &mut Client) {
    // Membres en ligne (F183) : tous deux « En vocal · salon ».
    let view = bob.views.borrow().clone();
    let members = shown(&view)
        .expect("serveur")
        .members
        .as_ref()
        .expect("membres");
    assert_eq!(members.title, "En ligne · 2");
    assert!(
        members
            .members
            .iter()
            .all(|member| member.activity.as_deref() == Some("En vocal · salon")),
        "{members:?}"
    );

    // F184 : le salon textuel s'ouvre sans quitter l'appel ; un clic sur
    // le salon vocal ramène la vue d'appel.
    let accueil = channel(&view, "accueil").expect("accueil").id;
    let salon = channel(&view, "salon").expect("salon").id;
    bob.send(Intent::SelectChannel(accueil));
    bob.wait("chat d'accueil, toujours en vocal", |view| {
        connected(view)
            && view.call.as_ref().is_some_and(|call| call.place.is_some())
            && shown(view)
                .and_then(|server| server.chat())
                .is_some_and(|chat| chat.id == accueil)
    })
    .await;
    bob.send(Intent::JoinVoice(salon));
    bob.wait("vue d'appel revenue", |view| {
        connected(view) && avatar(view, "alice").is_some()
    })
    .await;
}
