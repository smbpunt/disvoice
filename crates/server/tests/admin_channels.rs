//! Channel reserved to admins (F73–F75): for a member, it does not exist.
//! They receive nothing from this channel (welcome, chat, layout, voice), their
//! requests there answer `not_found`, and the live changes (promotion,
//! demotion, channel reserved then returned to everyone) are followed.

mod common;
mod policy_common;
mod support;

use common::settings::{Whom, allow};
use common::{Client, config, start_server};
use disvoice_client_core::Connection;
use disvoice_client_core::Role;
use disvoice_protocol::{
    ChannelAction, ChannelId, ChannelName, ClientMessage, ErrorCode, HistoryMode, ServerMessage,
    ServerSnapshot, SettingValue, SpeakingState, UnreadCount, UserId, VoiceState,
};
use disvoice_server::RunningServer;
use policy_common::{
    ask, body, channel_named, collect_until, created_text, mentions, post, snapshot_mentions,
};
use support::rejection;
use tempfile::TempDir;

const CHANNELS: &str = "[[channels]]\nname = \"public\"\ntype = \"text\"\n\
                        [[channels]]\nname = \"secret\"\ntype = \"text\"\n\
                        [[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
                        [[channels]]\nname = \"coulisses\"\ntype = \"voice\"\n";

/// Server with two admins of the file (`chief`, `deputy`); "secret"
/// (full history) and "coulisses" are reserved to admins.
struct Setup {
    server: RunningServer,
    _data: TempDir,
    chief: Connection,
    deputy_client: Client,
    public: ChannelId,
    secret: ChannelId,
    salon: ChannelId,
    coulisses: ChannelId,
}

async fn setup() -> Setup {
    let data = tempfile::tempdir().unwrap();
    let (chief_client, deputy_client) = (Client::new(), Client::new());
    let admins = format!(
        "admins = [\"{}\", \"{}\"]\n{CHANNELS}",
        chief_client.identity.public_key().to_hex(),
        deputy_client.identity.public_key().to_hex()
    );
    let server = start_server(config(&admins), data.path()).await;
    let mut chief = chief_client
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let id = |name| channel_named(&chief, name);
    let (public, secret, salon, coulisses) =
        (id("public"), id("secret"), id("salon"), id("coulisses"));
    chief
        .set_channel_setting(
            secret,
            SettingValue::History {
                history: HistoryMode::Full,
            },
        )
        .await
        .unwrap();
    for reserved in [secret, coulisses] {
        chief
            .set_channel_setting(reserved, allow(ChannelAction::View, Whom::Admins))
            .await
            .unwrap();
    }
    Setup {
        server,
        _data: data,
        chief,
        deputy_client,
        public,
        secret,
        salon,
        coulisses,
    }
}

impl Setup {
    async fn connect(&self, client: &Client, nickname: &str) -> Connection {
        client
            .connect(self.server.local_addr(), nickname, None)
            .await
            .unwrap()
    }

    fn reserved(&self) -> [ChannelId; 2] {
        [self.secret, self.coulisses]
    }

    /// None of the messages betrays a reserved channel.
    fn assert_hidden(&self, received: &[ServerMessage]) {
        for channel in self.reserved() {
            let leaks: Vec<&ServerMessage> = received
                .iter()
                .filter(|message| mentions(message, channel))
                .collect();
            assert!(leaks.is_empty(), "channel {channel} visible: {leaks:?}");
        }
    }

    fn assert_snapshot_hidden(&self, server: &ServerSnapshot) {
        for channel in self.reserved() {
            assert!(!snapshot_mentions(server, channel), "{server:?}");
        }
    }
}

fn is_view_refreshed(message: &ServerMessage) -> bool {
    matches!(message, ServerMessage::ViewRefreshed { .. })
}

fn is_layout(message: &ServerMessage) -> bool {
    matches!(message, ServerMessage::LayoutChanged { .. })
}

fn refreshed(received: &[ServerMessage]) -> &ServerSnapshot {
    match received.last() {
        Some(ServerMessage::ViewRefreshed { server }) => server,
        other => panic!("view_refreshed expected: {other:?}"),
    }
}

fn position(received: &[ServerMessage], wanted: &ServerMessage) -> usize {
    received
        .iter()
        .position(|message| message == wanted)
        .unwrap_or_else(|| panic!("{wanted:?} absent de {received:?}"))
}

fn seat(user_id: UserId, channel_id: ChannelId) -> VoiceState {
    VoiceState {
        server_mute: disvoice_protocol::ServerMute::Unmuted,
        self_voice: disvoice_protocol::SelfVoice::Open,
        speech: disvoice_protocol::SpeechRight::Allowed,
        user_id,
        channel_id,
    }
}

/// What the admins do in the reserved channels while the member
/// listens: messages, edit, deletion, voice, "who speaks",
/// layout change.
async fn reserved_activity(setup: &mut Setup, deputy: &mut Connection) {
    let (secret, coulisses) = (setup.secret, setup.coulisses);
    let chief = &mut setup.chief;
    let kept = post(chief, secret, "reste").await;
    let gone = post(chief, secret, "effacé").await;
    chief.edit_message(kept.id, body("modifié")).await.unwrap();
    chief.delete_message(gone.id).await.unwrap();
    let join = ClientMessage::JoinVoice {
        channel_id: coulisses,
        self_voice: disvoice_protocol::SelfVoice::Open,
    };
    // Who speaks is told to those present only (F171).
    assert_eq!(ask(deputy, join.clone()).await.0, Ok(()));
    assert_eq!(ask(chief, join).await.0, Ok(()));
    let speaking = ClientMessage::SetSpeaking {
        state: SpeakingState::Speaking,
    };
    assert_eq!(ask(chief, speaking).await.0, Ok(()));
    let renamed = ChannelName::new("secret-bis").unwrap();
    chief.rename_channel(secret, renamed).await.unwrap();
    post(chief, setup.public, "témoin").await;
    // Positive witness: an admin does receive all of this.
    let seen = collect_until(deputy, created_text("témoin")).await;
    for channel in setup.reserved() {
        assert!(seen.iter().any(|message| mentions(message, channel)));
    }
    assert!(seen.iter().any(|message| matches!(message,
        ServerMessage::SpeakingChanged { channel_id, .. } if *channel_id == coulisses)));
}

/// F74: welcome, chat, layout, voice and unread counts of a reserved channel
/// never reach a member; their requests there answer `not_found`.
#[tokio::test]
async fn a_member_receives_nothing_from_a_reserved_channel() {
    let mut setup = setup().await;
    let member_client = Client::new();
    let mut member = setup.connect(&member_client, "membre").await;
    setup.assert_snapshot_hidden(&member.welcome().server);
    let mut deputy = setup.connect(&setup.deputy_client, "adjoint").await;
    assert!(snapshot_mentions(&deputy.welcome().server, setup.secret));

    reserved_activity(&mut setup, &mut deputy).await;
    let received = collect_until(&mut member, created_text("témoin")).await;
    setup.assert_hidden(&received);
    // Not even told that something changed.
    assert!(!received.iter().any(is_layout), "{received:?}");

    // Each request targeting the reserved channel: `not_found`.
    let secret = setup.secret;
    let page = setup.chief.fetch_history(secret, None).await.unwrap();
    let kept = page.messages[0].id;
    let not_found = ErrorCode::NotFound;
    let send = member.send_message(secret, body("coucou")).await;
    assert_eq!(rejection(send), not_found);
    assert_eq!(
        rejection(member.fetch_history(secret, None).await),
        not_found
    );
    assert_eq!(rejection(member.mark_read(secret, kept).await), not_found);
    let edit = member.edit_message(kept, body("non")).await;
    assert_eq!(rejection(edit), not_found);
    assert_eq!(rejection(member.delete_message(kept).await), not_found);
    let join = ClientMessage::JoinVoice {
        channel_id: setup.coulisses,
        self_voice: disvoice_protocol::SelfVoice::Open,
    };
    let (answer, during) = ask(&mut member, join).await;
    assert_eq!(answer, Err(not_found));
    setup.assert_hidden(&during);

    // Welcome after reconnection: no channel, no presence, no unread count.
    member.close().await.unwrap();
    let again = setup.connect(&member_client, "membre").await;
    setup.assert_snapshot_hidden(&again.welcome().server);
    deputy.close().await.unwrap();
    let deputy = setup.connect(&setup.deputy_client, "adjoint").await;
    let server = &deputy.welcome().server;
    let chief_id = setup.chief.welcome().user_id;
    assert!(
        server
            .voice_states
            .contains(&seat(chief_id, setup.coulisses))
    );
    let unread = UnreadCount {
        mentions: 0,
        channel_id: secret,
        count: 1,
        everyone_mentions: 0,
        replies: 0,
    };
    assert!(server.unread.contains(&unread), "{:?}", server.unread);
    setup.server.shutdown().await;
}

/// F75: a promoted member immediately sees the reserved channels, where nothing
/// said before is unread (F608); demoted, they lose them and leave their voice
/// (the admins see them leave). The other
/// members see nothing of it.
#[tokio::test]
async fn promotion_and_demotion_are_followed_at_runtime() {
    let mut setup = setup().await;
    let mut member = setup.connect(&Client::new(), "membre").await;
    let mut watcher = setup.connect(&Client::new(), "temoin").await;
    let member_id = member.welcome().user_id;
    let chief_id = setup.chief.welcome().user_id;
    post(&mut setup.chief, setup.secret, "avant la promotion").await;
    let join = |channel_id| ClientMessage::JoinVoice {
        channel_id,
        self_voice: disvoice_protocol::SelfVoice::Open,
    };
    assert_eq!(ask(&mut setup.chief, join(setup.coulisses)).await.0, Ok(()));

    setup.chief.set_role(member_id, Role::Admin).await.unwrap();
    let received = collect_until(&mut member, is_view_refreshed).await;
    let promoted = common::roles::role_changed(member_id, Role::Admin);
    position(&received, &promoted);
    let server = refreshed(&received);
    assert!(
        server
            .voice_states
            .contains(&seat(chief_id, setup.coulisses))
    );
    let unread = |channel| server.unread.iter().any(|u| u.channel_id == channel);
    assert!(!unread(setup.secret), "{:?}", server.unread);
    // Read in full, the channel shows the message all the same.
    let page = member.fetch_history(setup.secret, None).await.unwrap();
    assert_eq!(page.messages.len(), 1);
    assert_eq!(ask(&mut member, join(setup.coulisses)).await.0, Ok(()));

    setup.chief.set_role(member_id, Role::Member).await.unwrap();
    let received = collect_until(&mut member, is_view_refreshed).await;
    let demoted = common::roles::role_changed(member_id, Role::Member);
    // After their demotion, nothing more of the reserved channel, except their own
    // departure (`restricted`, F136): the following full state no longer shows it.
    let left = ServerMessage::VoiceLeft {
        user_id: member_id,
        channel_id: setup.coulisses,
        reason: disvoice_protocol::VoiceLeaveReason::Restricted,
    };
    let after = position(&received, &demoted) + 1;
    let others: Vec<ServerMessage> = received[after..received.len() - 1]
        .iter()
        .filter(|message| **message != left)
        .cloned()
        .collect();
    assert!(received.contains(&left), "{received:?}");
    setup.assert_hidden(&others);
    setup.assert_snapshot_hidden(refreshed(&received));
    collect_until(&mut setup.chief, |message| *message == left).await;
    let (answer, _) = ask(&mut member, join(setup.coulisses)).await;
    assert_eq!(answer, Err(ErrorCode::NotFound));
    let send = member.send_message(setup.secret, body("encore ?")).await;
    assert_eq!(rejection(send), ErrorCode::NotFound);

    post(&mut setup.chief, setup.public, "témoin").await;
    let seen = collect_until(&mut watcher, created_text("témoin")).await;
    setup.assert_hidden(&seen);
    assert!(!seen.iter().any(is_view_refreshed), "{seen:?}");
    setup.server.shutdown().await;
}

/// F75: a channel that becomes reserved disappears for members and
/// makes them leave its voice (the admins see them leave); returned to everyone,
/// it comes back with `view_refreshed`, read from there.
#[tokio::test]
async fn a_channel_made_reserved_then_public_at_runtime() {
    let mut setup = setup().await;
    let mut alice = setup.connect(&Client::new(), "alice").await;
    let mut bob = setup.connect(&Client::new(), "bob").await;
    let alice_id = alice.welcome().user_id;
    let (salon, public) = (setup.salon, setup.public);
    let join = ClientMessage::JoinVoice {
        channel_id: salon,
        self_voice: disvoice_protocol::SelfVoice::Open,
    };
    assert_eq!(ask(&mut alice, join.clone()).await.0, Ok(()));

    let chief = &mut setup.chief;
    chief
        .set_channel_setting(salon, allow(ChannelAction::View, Whom::Admins))
        .await
        .unwrap();
    let left = ServerMessage::VoiceLeft {
        user_id: alice_id,
        channel_id: salon,
        reason: disvoice_protocol::VoiceLeaveReason::Restricted,
    };
    collect_until(chief, |message| *message == left).await;
    for member in [&mut alice, &mut bob] {
        let received = collect_until(member, is_layout).await;
        assert!(!mentions(&received[received.len() - 1], salon));
    }
    assert_eq!(ask(&mut alice, join).await.0, Err(ErrorCode::NotFound));

    let first = post(chief, public, "avant").await;
    chief
        .set_channel_setting(public, allow(ChannelAction::View, Whom::Admins))
        .await
        .unwrap();
    let second = post(chief, public, "pendant").await;
    chief
        .set_channel_setting(public, allow(ChannelAction::View, Whom::Everyone))
        .await
        .unwrap();
    let received = collect_until(&mut alice, is_view_refreshed).await;
    let created_while_reserved = received.iter().any(|message| {
        matches!(message,
        ServerMessage::MessageCreated { message } if message.id == second.id)
    });
    assert!(!created_while_reserved, "{received:?}");
    let server = refreshed(&received);
    // The access starts again: what precedes it is no longer unread (F608).
    let unread = |channel| server.unread.iter().any(|u| u.channel_id == channel);
    assert!(!unread(public), "{:?}", server.unread);
    let page = alice.fetch_history(public, None).await.unwrap();
    assert!(page.messages.is_empty(), "{:?}", page.messages);
    let page = chief.fetch_history(public, None).await.unwrap();
    let ids: Vec<_> = page.messages.iter().map(|message| message.id).collect();
    assert_eq!(ids, [second.id, first.id], "an admin kept their access");

    // An admin gains nothing: no full state for them.
    chief.send_message(public, body("témoin")).await.unwrap();
    let seen = collect_until(chief, created_text("témoin")).await;
    assert!(!seen.iter().any(is_view_refreshed), "{seen:?}");
    setup.server.shutdown().await;
}
