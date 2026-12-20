//! Mentions and voice moderation end to end, from the application,
//! against a real server: a mention typed with autocompletion is
//! seen, highlighted, counted and sounded at the second client (F112, F113,
//! F115); an admin cuts, moves then removes a participant from their
//! card (F108–F111).

use std::path::Path;
use std::time::Duration;

use disvoice_protocol::{ChannelId, ServerMute};
use disvoice_server::{Config, RunningServer, ServerOptions, start};

use super::admin::{member_id, redeem};
use super::{Client, channel, open_card, shown};
use crate::app::intent::{DesktopIntent, Field, Intent, Moderation};
use crate::app::view::{AppView, Look, ModalView, ModerationView};
use crate::audio::fake_device::FakeStream;

/// Server with a text channel and two voice channels.
async fn server(data: &Path) -> RunningServer {
    let config = Config::from_toml(
        "name = \"Chez nous\"\nmax_users = 10\ndefault_bitrate_kbps = 64\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
         [[channels]]\nname = \"jeux\"\ntype = \"voice\"\n",
    )
    .expect("configuration de test valide");
    start(ServerOptions::new(config, data.to_path_buf()))
        .await
        .expect("server start")
}

fn channel_id(view: &AppView, name: &str) -> ChannelId {
    channel(view, name).expect("canal").id
}

fn suggestions(view: &AppView) -> Vec<String> {
    shown(view)
        .and_then(|server| server.chat())
        .map(|chat| {
            chat.composer
                .suggestions
                .iter()
                .map(|item| item.label.clone())
                .collect()
        })
        .unwrap_or_default()
}

fn draft(view: &AppView) -> Option<&str> {
    shown(view)?
        .chat()
        .map(|chat| chat.composer.draft.text.as_str())
}

/// Alice writes `@bo`, Tab completes to `@bob `, Enter sends.
async fn mention_bob(alice: &mut Client) {
    alice.send(Intent::Edit(Field::Composer, "salut @bo".into()));
    alice
        .wait("bob offered", |view| suggestions(view) == ["@bob"])
        .await;
    alice.send(Intent::FocusNext(Field::Composer));
    alice
        .wait("nickname completed", |view| {
            draft(view) == Some("salut @bob ")
        })
        .await;
    alice.send(Intent::Submit(Field::Composer));
    alice
        .wait("message sent", |view| draft(view) == Some(""))
        .await;
}

/// The message displayed at Bob's mentions him, mention highlighted.
fn mention_seen(view: &AppView) -> bool {
    shown(view)
        .and_then(|server| server.chat())
        .is_some_and(|chat| {
            chat.messages.iter().any(|message| {
                message.mentions_me
                    && message.text.runs().any(|run| {
                        matches!(
                            run.look,
                            Look::Member {
                                mentioned: true,
                                ..
                            }
                        ) && run.text == "@bob"
                    })
            })
        })
}

/// F115: outside voice, the mention sound opens the only output and
/// plays something there.
async fn mention_cue_heard(bob: &Client) {
    let FakeStream::Output { mut source, .. } = bob.stream().await else {
        panic!("output expected for the mention sound");
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut played = vec![0.0_f32; 48_000 / 10];
    source.fill(&mut played, |sample| sample);
    assert!(played.iter().any(|sample| sample.abs() > 0.01));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_mention_typed_in_the_app_is_seen_by_the_other_client() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;

    // In the channel displayed by Bob, his window behind: seen,
    // highlighted, sounded (in front, it would stay silent, F344); back
    // in front, it is read.
    bob.send(Intent::Desktop(DesktopIntent::Foreground(false)));
    mention_bob(&mut alice).await;
    bob.wait("mention vue par Bob", mention_seen).await;
    mention_cue_heard(&bob).await;
    bob.send(Intent::Desktop(DesktopIntent::Foreground(true)));

    // In another channel: mention badge apart from the unreads.
    let view = alice.views.borrow().clone();
    alice.send(Intent::SelectChannel(channel_id(&view, "salon")));
    mention_bob(&mut alice).await;
    bob.wait("mention badge on room", |view| {
        channel(view, "salon").is_some_and(|item| {
            item.mentions.as_deref() == Some("1") && item.unread.as_deref() == Some("1")
        }) && view
            .servers
            .first()
            .is_some_and(|item| item.mentions.as_deref() == Some("1"))
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

fn moderation(view: &AppView) -> Option<&ModerationView> {
    match &view.modal {
        Some(ModalView::MemberCard(card)) => card.voice.as_ref(),
        _ => None,
    }
}

/// Voice channel where Bob is, seen by himself.
fn bob_voice(view: &AppView) -> Option<ChannelId> {
    view.voice.as_ref().map(|bar| bar.channel)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn voice_moderation_is_done_from_the_app() {
    let data = tempfile::tempdir().expect("dossier temporaire");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    redeem(&mut alice, &token.to_hex()).await;
    let view = bob.views.borrow().clone();
    let (salon, jeux) = (channel_id(&view, "salon"), channel_id(&view, "jeux"));
    bob.send(Intent::JoinVoice(salon));
    let bob_id = member_id(&mut alice, "bob").await;
    alice.send(Intent::Cancel);
    alice
        .wait("Bob in the room", |view| {
            channel(view, "salon").is_some_and(|item| !item.participants.is_empty())
        })
        .await;

    // F108, F109: cut from his card; Bob is notified, everyone sees it.
    alice.send(open_card(&alice, bob_id));
    alice
        .wait("moderation menu", |view| moderation(view).is_some())
        .await;
    alice.send(Intent::Moderate(Moderation::ServerMute(
        bob_id,
        ServerMute::Muted,
    )));
    bob.wait("Bob cut and notified", |view| {
        view.controls.server_muted
            && view
                .notice
                .as_deref()
                .is_some_and(|notice| notice.contains("de « Chez nous » a coupé votre micro"))
    })
    .await;
    alice
        .wait("coupure visible", |view| {
            channel(view, "salon").is_some_and(|item| {
                item.participants
                    .iter()
                    .any(|participant| participant.user == bob_id && participant.server_muted)
            })
        })
        .await;

    // F110: moved to "jeux".
    alice.send(Intent::Moderate(Moderation::Move(bob_id, jeux)));
    bob.wait("Bob moved", |view| {
        bob_voice(view) == Some(jeux)
            && view.notice.as_deref()
                == Some("Un admin de « Chez nous » vous a déplacé dans « jeux »")
    })
    .await;

    // F111: removed from voice, still connected.
    alice.send(Intent::Moderate(Moderation::RemoveFromVoice(bob_id)));
    bob.wait("Bob removed from voice", |view| {
        bob_voice(view).is_none() && shown(view).is_some_and(|server| server.banner.is_none())
    })
    .await;

    alice.send(Intent::Moderate(Moderation::ServerMute(
        bob_id,
        ServerMute::Unmuted,
    )));
    bob.wait("Bob restored", |view| {
        view.notice.as_deref() == Some("Un admin de « Chez nous » a rétabli votre micro")
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
