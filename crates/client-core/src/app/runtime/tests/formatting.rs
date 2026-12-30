//! Formatting end to end (F190, F193, F199, F200): a formatted
//! message read by another, its spoiler revealed at his place only, then the
//! channel setting changed by an admin and applied live.

use super::admin::{admin_view, redeem};
use super::{Client, channel, server, shown};
use crate::app::intent::{AdminIntent, Field, Intent};
use crate::app::view::{AppView, Look, MessageView};

/// Message displayed from this plain text.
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

/// Formatting setting of "accueil" in Alice's menu.
fn formatting_value(view: &AppView) -> Option<&str> {
    admin_view(view)?
        .channels
        .channels
        .iter()
        .find(|row| row.name == "accueil")
        .map(|row| row.formatting.value.as_str())
}

/// Alice chooses the other value of the formatting dropdown of "accueil".
async fn toggle(alice: &mut Client, expected: &str) {
    let view = alice
        .wait("setting in the menu", |view| {
            formatting_value(view).is_some()
        })
        .await;
    let row = admin_view(&view)
        .and_then(|admin| {
            admin
                .channels
                .channels
                .iter()
                .find(|row| row.name == "accueil")
        })
        .expect("accueil");
    let other = row.formatting.options.iter().find(|option| !option.chosen);
    alice.send(other.expect("the other value").intent.clone().unwrap());
    alice
        .wait(expected, |view| formatting_value(view) == Some(expected))
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn formatting_is_shown_revealed_and_switched_live() {
    const BODY: &str = "**gras** ||un|| ||deux||";
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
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

    // F190, F193: Bob reads the bold and two hidden spoilers.
    let view = bob
        .wait("message mis en forme", |view| {
            message(view, BODY).is_some_and(|shown| bold(shown) && hidden(shown) == 2)
        })
        .await;
    let id = message(&view, BODY).expect("message").id;
    bob.send(Intent::RevealSpoiler(id, 1));
    bob.wait("second spoiler revealed", |view| {
        message(view, BODY).is_some_and(|shown| hidden(shown) == 1)
    })
    .await;
    // At Alice's, nothing is revealed.
    alice
        .wait("spoilers hidden at Alice's", |view| {
            message(view, BODY).is_some_and(|shown| hidden(shown) == 2)
        })
        .await;

    // F199, F200: disabled, the plain text is displayed at Bob's, live.
    alice.send(Intent::Admin(AdminIntent::Open));
    toggle(&mut alice, "Désactivée").await;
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
    // Re-enabled: formatting back, spoilers hidden again.
    toggle(&mut alice, "Activée").await;
    bob.wait("formatting back", |view| {
        message(view, BODY).is_some_and(|shown| bold(shown) && hidden(shown) == 2)
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
