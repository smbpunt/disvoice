//! History of a channel (F57) chosen in its dropdown, and who sees it
//! (F604), end to end.

use disvoice_protocol::ChannelAction;

use super::admin::{admin_settings, open_settings, redeem};
use super::raw_admin::{RawAdmin, listing};
use super::{Client, channel, server, shown};
use crate::app::intent::{AdminIntent, Field, Intent};
use crate::app::view::{AppView, ChannelSettingsView, SelectView};

fn history(row: &ChannelSettingsView) -> &SelectView {
    &row.history
}

/// Chooses a value in a channel setting's dropdown (F57) and waits for
/// it in the menu.
async fn choose_setting(
    alice: &mut Client,
    name: &str,
    setting: fn(&ChannelSettingsView) -> &SelectView,
    value: &str,
) {
    let shown = open_settings(alice, name).await;
    let options = &setting(&shown).options;
    let option = options.iter().find(|option| option.label == value);
    alice.send(option.expect("value offered").intent.clone().unwrap());
    alice
        .wait(value, |view| {
            admin_settings(view, name).is_some_and(|open| setting(open).value == value)
        })
        .await;
}

/// The displayed chat shows a message with this text.
fn chat_shows(view: &AppView, body: &str) -> bool {
    shown(view)
        .and_then(|server| server.chat())
        .is_some_and(|chat| chat.messages.iter().any(|message| message.body == body))
}

/// F57, F604: Alice sets the history of "accueil" from the application; Bob,
/// who arrived after her message, reads it, then no longer sees the channel as
/// long as it is reserved to the admins.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn channel_history_set_from_the_app_and_access_by_an_admin() {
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

    let mut dora = RawAdmin::named_by(&mut alice, &server).await;
    dora.asks(listing(accueil, ChannelAction::View, false))
        .await;
    bob.wait("channel hidden from Bob", |view| {
        channel(view, "accueil").is_none()
    })
    .await;
    dora.asks(listing(accueil, ChannelAction::View, true)).await;
    bob.wait("channel given back to Bob", |view| {
        channel(view, "accueil").is_some()
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
