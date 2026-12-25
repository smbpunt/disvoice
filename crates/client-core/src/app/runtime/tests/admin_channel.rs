//! History and access of a channel (F57, F73) chosen in their dropdowns,
//! end to end.

use super::admin::{admin_channel, redeem};
use super::{Client, channel, server, shown};
use crate::app::intent::{AdminIntent, Field, Intent};
use crate::app::view::{AdminChannelView, AppView, SelectView};

fn history(row: &AdminChannelView) -> &SelectView {
    &row.history
}

fn audience(row: &AdminChannelView) -> &SelectView {
    &row.audience
}

/// Chooses a value in a channel setting's dropdown (F57, F73) and waits for
/// it in the menu.
async fn choose_setting(
    alice: &mut Client,
    name: &str,
    setting: fn(&AdminChannelView) -> &SelectView,
    value: &str,
) {
    let view = alice
        .wait("channel in the menu", |view| {
            admin_channel(view, name).is_some()
        })
        .await;
    let row = admin_channel(&view, name).expect("canal");
    let options = &setting(row).options;
    let option = options.iter().find(|option| option.label == value);
    alice.send(option.expect("value offered").intent.clone().unwrap());
    alice
        .wait(value, |view| {
            admin_channel(view, name).is_some_and(|row| setting(row).value == value)
        })
        .await;
}

/// The displayed chat shows a message with this text.
fn chat_shows(view: &AppView, body: &str) -> bool {
    shown(view)
        .and_then(|server| server.chat())
        .is_some_and(|chat| chat.messages.iter().any(|message| message.body == body))
}

/// F57, F73: Alice sets the history and access of "accueil" from
/// the application; Bob, who arrived after his message, reads it, then no longer
/// sees the channel as long as it is reserved to admins.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn channel_history_and_audience_set_from_the_app() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    redeem(&mut alice, &token.to_hex()).await;
    let view = alice.views.borrow().clone();
    let accueil = channel(&view, "accueil").expect("accueil").id;
    alice.send(Intent::SelectChannel(accueil));
    alice.send(Intent::Edit(Field::Composer, "bienvenue".into()));
    alice.send(Intent::SendDraft);
    alice
        .wait("message sent", |view| chat_shows(view, "bienvenue"))
        .await;

    alice.send(Intent::Admin(AdminIntent::Open));
    choose_setting(&mut alice, "accueil", history, "Complet").await;
    let mut bob = Client::launch().await;
    bob.add_server(&server, "bob").await;
    bob.send(Intent::SelectChannel(accueil));
    bob.wait("earlier message read by Bob", |view| {
        chat_shows(view, "bienvenue")
    })
    .await;

    choose_setting(&mut alice, "accueil", audience, "Réservé aux admins").await;
    bob.wait("channel hidden from Bob", |view| {
        channel(view, "accueil").is_none()
    })
    .await;
    choose_setting(&mut alice, "accueil", audience, "Pour tous").await;
    bob.wait("channel given back to Bob", |view| {
        channel(view, "accueil").is_some()
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
