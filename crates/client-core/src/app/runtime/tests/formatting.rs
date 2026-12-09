//! Mise en forme de bout en bout (F190, F193, F199, F200) : un message mis
//! en forme lu par un autre, son spoiler révélé chez lui seul, puis le
//! réglage du canal changé par un admin et appliqué à chaud.

use super::admin::{admin_view, redeem};
use super::{Client, channel, server, shown};
use crate::app::intent::{AdminIntent, Field, Intent};
use crate::app::view::{AppView, Look, MessageView};

/// Message affiché de ce texte brut.
fn message<'a>(view: &'a AppView, body: &str) -> Option<&'a MessageView> {
    shown(view)?
        .chat()?
        .messages
        .iter()
        .find(|message| message.body == body)
}

fn hidden(message: &MessageView) -> usize {
    message
        .text
        .runs()
        .filter(|run| matches!(run.look, Look::Hidden(_)))
        .count()
}

fn bold(message: &MessageView) -> bool {
    message
        .text
        .runs()
        .any(|run| matches!(run.look, Look::Text(style) if style.bold))
}

/// Réglage de mise en forme d'« accueil » dans le menu d'Alice.
fn formatting_label(view: &AppView) -> Option<&str> {
    admin_view(view)?
        .channels
        .iter()
        .find(|row| row.name == "accueil")
        .map(|row| row.formatting.label.as_str())
}

/// Alice clique le réglage de mise en forme d'« accueil ».
async fn toggle(alice: &mut Client, expected: &str) {
    let view = alice
        .wait("réglage dans le menu", |view| {
            formatting_label(view).is_some()
        })
        .await;
    let row = admin_view(&view)
        .and_then(|admin| admin.channels.iter().find(|row| row.name == "accueil"))
        .expect("accueil");
    alice.send(Intent::Admin(row.formatting.action.clone()));
    alice
        .wait(expected, |view| formatting_label(view) == Some(expected))
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn formatting_is_shown_revealed_and_switched_live() {
    const BODY: &str = "**gras** ||un|| ||deux||";
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("jeton du premier démarrage");
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    redeem(&mut alice, &token.to_hex()).await;
    let mut bob = Client::launch().await;
    bob.add_server(&server, "bob").await;
    let view = alice.views.borrow().clone();
    let accueil = channel(&view, "accueil").expect("accueil").id;
    alice.send(Intent::SelectChannel(accueil));
    bob.send(Intent::SelectChannel(accueil));
    alice.send(Intent::Edit(Field::Composer, BODY.into()));
    alice.send(Intent::SendDraft);

    // F190, F193 : Bob lit le gras et deux spoilers masqués.
    let view = bob
        .wait("message mis en forme", |view| {
            message(view, BODY).is_some_and(|shown| bold(shown) && hidden(shown) == 2)
        })
        .await;
    let id = message(&view, BODY).expect("message").id;
    bob.send(Intent::RevealSpoiler(id, 1));
    bob.wait("second spoiler révélé", |view| {
        message(view, BODY).is_some_and(|shown| hidden(shown) == 1)
    })
    .await;
    // Chez Alice, rien n'est révélé.
    alice
        .wait("spoilers masqués chez Alice", |view| {
            message(view, BODY).is_some_and(|shown| hidden(shown) == 2)
        })
        .await;

    // F199, F200 : désactivée, le texte brut s'affiche chez Bob, à chaud.
    alice.send(Intent::Admin(AdminIntent::Open));
    toggle(&mut alice, "Mise en forme : désactivée").await;
    bob.wait("texte brut chez Bob", |view| {
        message(view, BODY).is_some_and(|shown| {
            !bold(shown)
                && hidden(shown) == 0
                && shown
                    .text
                    .runs()
                    .map(|run| run.text.as_str())
                    .collect::<String>()
                    == BODY
        })
    })
    .await;
    // Réactivée : mise en forme retrouvée, spoilers remasqués.
    toggle(&mut alice, "Mise en forme : activée").await;
    bob.wait("mise en forme retrouvée", |view| {
        message(view, BODY).is_some_and(|shown| bold(shown) && hidden(shown) == 2)
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
