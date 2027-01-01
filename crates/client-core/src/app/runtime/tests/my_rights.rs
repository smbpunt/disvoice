//! My rights changed by an admin while I use them, against a real server
//! (F603, F605, F607).

use disvoice_protocol::{ChannelAction, RightState};

use super::admin::{member_id, redeem};
use super::raw_admin::{RawAdmin, listing, members_seen};
use super::voice::join_salon;
use super::{Client, channel, server, shown};
use crate::app::intent::{Field, Intent};
use crate::app::view::{AppView, CenterView, ChatView};
use crate::state::MicLock;

fn chat(view: &AppView) -> Option<&ChatView> {
    shown(view)?.chat()
}

fn closed(view: &AppView) -> Option<&str> {
    chat(view)?
        .closed
        .as_ref()
        .map(|closed| closed.text.as_str())
}

fn draft(view: &AppView) -> Option<&str> {
    chat(view).map(|chat| chat.composer.draft.text.as_str())
}

/// The microphone of bob, as this client sees it in the voice channel.
fn lock_of_bob(view: &AppView) -> Option<Option<MicLock>> {
    let mut people = channel(view, "salon")?.participants.iter();
    let bob = people.find(|person| person.name == "bob")?;
    Some(bob.mic_lock)
}

/// F605, F607: « Écrire », « Parler », then « Voir et rejoindre » taken from
/// bob while he types and while he is in voice; each given back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_rights_of_a_channel_follow_the_admin() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut admin = RawAdmin::by_token(&server).await;
    let mut bob = Client::launch().await;
    let mut carl = Client::launch().await;
    bob.add_server(&server, "bob").await;
    carl.add_server(&server, "carl").await;
    let view = bob
        .wait("the channels", |view| channel(view, "accueil").is_some())
        .await;
    let text = channel(&view, "accueil").expect("accueil").id;
    let voice = channel(&view, "salon").expect("salon").id;

    bob.send(Intent::SelectChannel(text));
    bob.send(Intent::Edit(Field::Composer, "presque fini".into()));
    bob.wait("the draft", |view| draft(view) == Some("presque fini"))
        .await;
    admin.asks(listing(text, ChannelAction::Write, false)).await;
    bob.wait("the reason", |view| {
        closed(view) == Some("Vous ne pouvez pas écrire dans ce canal.")
    })
    .await;
    admin.asks(listing(text, ChannelAction::Write, true)).await;
    bob.wait("the draft again", |view| {
        closed(view).is_none() && draft(view) == Some("presque fini")
    })
    .await;
    bob.send(Intent::SendDraft);
    bob.wait("the message", |view| {
        chat(view).is_some_and(|chat| chat.messages.len() == 1)
    })
    .await;

    join_salon(&mut bob).await;
    for (open, lock) in [(false, Some(MicLock::ListenOnly)), (true, None)] {
        admin.asks(listing(voice, ChannelAction::Speak, open)).await;
        bob.wait("my microphone", |view| view.controls.mic_lock == lock)
            .await;
        carl.wait("the microphone of bob", |view| {
            lock_of_bob(view) == Some(lock)
        })
        .await;
    }

    carl.send(Intent::SelectChannel(text));
    carl.send(Intent::Edit(Field::Composer, "à garder".into()));
    carl.wait("the draft", |view| draft(view) == Some("à garder"))
        .await;
    admin.asks(listing(text, ChannelAction::View, false)).await;
    carl.wait("the other channel", |view| {
        let now = chat(view).is_some_and(|chat| chat.id == voice);
        let said = "Vous ne voyez plus le canal « accueil » de « Chez nous »";
        now && view.said() == Some(said)
    })
    .await;
    admin.asks(listing(voice, ChannelAction::View, false)).await;
    carl.wait("no channel", |view| {
        shown(view).is_some_and(|server| server.center == CenterView::NoChannel)
    })
    .await;
    admin.asks(listing(text, ChannelAction::View, true)).await;
    carl.wait("the channel again", |view| draft(view) == Some("à garder"))
        .await;
    bob.shutdown().await;
    carl.shutdown().await;
    server.shutdown().await;
}

/// F603, F607: bob loses the right to see the members: what an admin writes to
/// him is to be read, and « + » is gone; both come back with the right.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_visitor_reads_what_is_written_to_them() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    redeem(&mut alice, &token.to_hex()).await;
    let mut admin = RawAdmin::named_by(&mut alice, &server).await;
    let bob_id = member_id(&mut alice, "bob").await;

    admin.asks(members_seen(RightState::Given)).await;
    let plus = |view: &AppView| {
        let direct = shown(view).and_then(|server| server.direct.as_ref());
        direct.map(|direct| (direct.new.is_some(), direct.rows.len()))
    };
    bob.wait("a +", |view| plus(view) == Some((true, 0))).await;
    admin.asks(members_seen(RightState::NotGiven)).await;
    bob.wait("no +", |view| plus(view) == Some((false, 0)))
        .await;
    admin.writes_to(bob_id, "bienvenue").await;
    let view = bob
        .wait("the conversation", |view| plus(view) == Some((false, 1)))
        .await;
    let rows = &shown(&view).and_then(|server| server.direct.as_ref());
    bob.send(Intent::SelectChannel(rows.expect("shown").rows[0].channel));
    bob.wait("to read only", |view| {
        let read = chat(view).is_some_and(|chat| chat.messages.len() == 1);
        read && closed(view) == Some("Vous ne pouvez pas écrire en privé sur ce serveur.")
    })
    .await;
    admin.asks(members_seen(RightState::Given)).await;
    bob.wait("a conversation again", |view| {
        let read = chat(view).is_some_and(|chat| chat.messages.len() == 1);
        read && closed(view).is_none() && plus(view) == Some((true, 1))
    })
    .await;
    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
