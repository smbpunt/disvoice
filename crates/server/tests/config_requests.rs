//! Configuration through the protocol (F83, F84, F87 to F89) against a real
//! server: `get_config`, `plan_config`, `apply_config`, their responses
//! and their refusals.

mod common;
mod config_common;
mod support;

use common::{Client, config_with_admin, start_server};
use config_common::{Target, apply, backups, channel, revision, setup, two_channels};
use disvoice_client_core::ConnectError;
use disvoice_client_core::Role;
use disvoice_protocol::{
    BanExpiry, Bitrate, ChangeAction, ChannelId, ChannelName, ChannelType, ClientMessage,
    ConfigRevision, ConfigText, DeletionPolicy, DisconnectReason, ErrorCode, ServerMessage,
    ServerName,
};
use support::{rejection, wait_for};

/// The three requests are reserved to admins.
#[tokio::test]
async fn member_is_refused() {
    let setup = setup().await;
    let (_client, mut member) = setup.member("membre").await;
    assert_eq!(rejection(member.get_config().await), ErrorCode::Forbidden);
    let target = Target::new(&setup.admin, "");
    let base = ConfigRevision::from_bytes([0; 32]);
    let plan = member.plan_config(target.text(), base).await;
    assert_eq!(rejection(plan), ErrorCode::Forbidden);
    let applied = member
        .apply_config(target.text(), base, DeletionPolicy::Allow)
        .await;
    assert_eq!(rejection(applied), ErrorCode::Forbidden);
}

/// `get_config` returns the commented TOML of the state; `plan_config` says what
/// would change, with the number of messages lost, without modifying anything.
#[tokio::test]
async fn plan_changes_nothing_and_counts_messages() {
    let mut setup = setup().await;
    let mut target = two_channels(&mut setup, 3).await;
    let config = setup.chief.get_config().await.unwrap();
    assert!(config.toml.as_str().contains("name = \"général\""));
    assert!(config.toml.as_str().starts_with('#'));
    target.blocks = channel(Some(2), "salon", "voice");
    let plan = setup
        .chief
        .plan_config(target.text(), config.revision)
        .await
        .unwrap();
    assert_eq!(plan.revision, config.revision);
    assert_eq!(plan.changes.len(), 1);
    assert_eq!(plan.changes[0].action, ChangeAction::Delete);
    assert_eq!(
        plan.changes[0].summary.as_str(),
        "supprime #général et ses 3 messages"
    );
    assert_eq!(revision(&mut setup.chief).await, config.revision);
    assert_eq!(backups(setup.data.path()), 0);
}

/// Without `allow`, a deletion refuses the whole plan: the channel and its
/// history stay (F89).
#[tokio::test]
async fn deletions_are_refused_without_allow() {
    let mut setup = setup().await;
    let mut target = two_channels(&mut setup, 1).await;
    let base = revision(&mut setup.chief).await;
    target.name = "Renommé";
    target.blocks = channel(Some(2), "salon", "voice");
    let refused = setup
        .chief
        .apply_config(target.text(), base, DeletionPolicy::Refuse)
        .await;
    assert_eq!(rejection(refused), ErrorCode::DeletionsNotAllowed);
    assert_eq!(revision(&mut setup.chief).await, base);
    let general = ChannelId::new(1).unwrap();
    let page = setup.chief.fetch_history(general, None).await.unwrap();
    assert_eq!(page.messages.len(), 1);
    assert_eq!(backups(setup.data.path()), 0);
}

/// An application is seen by another client: name, default bitrate,
/// layout, voice emptied of the deleted channel. The deleted history is
/// lost, and the database was backed up before (F83, F84).
#[tokio::test]
async fn application_is_seen_by_another_client() {
    let mut setup = setup().await;
    let mut target = two_channels(&mut setup, 2).await;
    let (_client, mut member) = setup.member("membre").await;
    let salon = ChannelId::new(2).unwrap();
    member
        .send(ClientMessage::JoinVoice {
            channel_id: salon,
            self_voice: disvoice_protocol::SelfVoice::Open,
        })
        .await
        .unwrap();
    wait_for(&mut member, |m| {
        matches!(m, ServerMessage::VoiceJoined { .. })
    })
    .await;
    target.name = "Nouveau nom";
    target.bitrate = 96;
    target.blocks = channel(Some(1), "général", "text") + &channel(None, "jeux", "voice");
    let base = revision(&mut setup.chief).await;
    let applied = setup
        .chief
        .apply_config(target.text(), base, DeletionPolicy::Allow)
        .await
        .unwrap();
    assert_ne!(applied.revision, base);
    assert_eq!(revision(&mut setup.chief).await, applied.revision);
    let bitrate = Bitrate::from_kbps(96).unwrap();
    let layout = wait_for(&mut member, |m| {
        matches!(m, ServerMessage::LayoutChanged { .. })
    })
    .await;
    let ServerMessage::LayoutChanged { channels, .. } = layout else {
        unreachable!("filtered above");
    };
    let names: Vec<&str> = channels.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["général", "jeux"]);
    assert_eq!(
        channels[1].kind,
        disvoice_protocol::ChannelKind::Voice { bitrate }
    );
    // The channels and the roles come first, published by the write itself.
    let renamed = ServerName::new("Nouveau nom").unwrap();
    wait_for(&mut member, |m| {
        *m == ServerMessage::ServerRenamed {
            name: renamed.clone(),
        }
    })
    .await;
    let me = member.welcome().user_id;
    let left = ServerMessage::VoiceLeft {
        user_id: me,
        channel_id: salon,
        reason: disvoice_protocol::VoiceLeaveReason::Deleted,
    };
    wait_for(&mut setup.chief, |m| *m == left).await;
    let lost = member.fetch_history(salon, None).await;
    assert_eq!(rejection(lost), ErrorCode::NotFound);
    assert_eq!(backups(setup.data.path()), 1);
}

/// A TOML read before a change does not overwrite it: `config_conflict` with
/// the current revision (F89).
#[tokio::test]
async fn stale_revision_is_a_conflict() {
    let mut setup = setup().await;
    let target = Target::new(&setup.admin, &channel(None, "nouveau", "text"));
    let stale = revision(&mut setup.chief).await;
    let name = ServerName::new("Changé entre-temps").unwrap();
    setup.chief.set_server_name(name).await.unwrap();
    let current = revision(&mut setup.chief).await;
    let plan = setup.chief.plan_config(target.text(), stale).await;
    assert_eq!(
        rejection(plan),
        ErrorCode::ConfigConflict { revision: current }
    );
    let applied = setup
        .chief
        .apply_config(target.text(), stale, DeletionPolicy::Allow)
        .await;
    assert_eq!(
        rejection(applied),
        ErrorCode::ConfigConflict { revision: current }
    );
    assert_eq!(revision(&mut setup.chief).await, current);
}

/// Invalid TOML, modified network, unknown identifier: `invalid_config`,
/// with the line when it is known.
#[tokio::test]
async fn invalid_configs_are_explained() {
    let mut setup = setup().await;
    let base = revision(&mut setup.chief).await;
    let broken = ConfigText::new("config_version = 3\nname = ").unwrap();
    match rejection(setup.chief.plan_config(broken, base).await) {
        ErrorCode::InvalidConfig { line, .. } => assert_eq!(line, Some(2)),
        other => panic!("invalid_config expected: {other:?}"),
    }
    let target = Target::new(&setup.admin, "");
    let port = target
        .text()
        .as_str()
        .replace("audio_port = 0", "audio_port = 9000");
    let port = ConfigText::new(port).unwrap();
    match rejection(setup.chief.plan_config(port, base).await) {
        ErrorCode::InvalidConfig { message, .. } => assert!(message.contains("[network]")),
        other => panic!("invalid_config expected: {other:?}"),
    }
    let unknown = Target::new(&setup.admin, &channel(Some(42), "fantôme", "text"));
    let applied = setup
        .chief
        .apply_config(unknown.text(), base, DeletionPolicy::Allow)
        .await;
    match rejection(applied) {
        ErrorCode::InvalidConfig { line, message } => {
            let text = unknown.text();
            let mut lines = text.as_str().lines();
            let faulty = lines.position(|line| line == "id = 42").unwrap();
            assert_eq!(line, u32::try_from(faulty + 1).ok(), "{message}");
        }
        other => panic!("invalid_config expected: {other:?}"),
    }
}

/// F78: a `password` field is refused by pointing to
/// `DISVOICE_INITIAL_PASSWORD`; F77: a duplicate identifier makes the
/// TOML invalid; removing the last admin is refused. Nothing is applied.
#[tokio::test]
async fn password_duplicate_id_and_last_admin_are_refused() {
    let mut setup = setup().await;
    let base = revision(&mut setup.chief).await;
    let with_password = Target::new(&setup.admin, "")
        .text()
        .as_str()
        .replace("max_users", "password = \"secret\"\nmax_users");
    let with_password = ConfigText::new(with_password).unwrap();
    match rejection(setup.chief.plan_config(with_password, base).await) {
        ErrorCode::InvalidConfig { message, .. } => {
            assert!(message.contains("DISVOICE_INITIAL_PASSWORD"), "{message}");
        }
        other => panic!("invalid_config expected: {other:?}"),
    }
    let twice = channel(Some(1), "un", "text") + &channel(Some(1), "deux", "text");
    let twice = Target::new(&setup.admin, &twice);
    let applied = setup
        .chief
        .apply_config(twice.text(), base, DeletionPolicy::Allow)
        .await;
    assert!(matches!(
        rejection(applied),
        ErrorCode::InvalidConfig { .. }
    ));
    let mut orphan = Target::new(&setup.admin, "");
    orphan.admins.clear();
    let applied = setup
        .chief
        .apply_config(orphan.text(), base, DeletionPolicy::Allow)
        .await;
    assert!(matches!(
        rejection(applied),
        ErrorCode::InvalidConfig { .. }
    ));
    assert_eq!(revision(&mut setup.chief).await, base, "nothing applied");
}

/// A channel renamed by its identifier keeps its history (F77).
#[tokio::test]
async fn renamed_channel_keeps_its_history() {
    let mut setup = setup().await;
    let mut target = two_channels(&mut setup, 2).await;
    target.blocks = channel(Some(1), "accueil", "text") + &channel(Some(2), "salon", "voice");
    let base = revision(&mut setup.chief).await;
    let plan = setup.chief.plan_config(target.text(), base).await.unwrap();
    assert_eq!(plan.changes.len(), 1);
    assert_eq!(plan.changes[0].action, ChangeAction::Modify);
    assert_eq!(
        plan.changes[0].summary.as_str(),
        "renomme #général en #accueil, historique conservé"
    );
    setup
        .chief
        .apply_config(target.text(), base, DeletionPolicy::Refuse)
        .await
        .unwrap();
    let general = ChannelId::new(1).unwrap();
    let page = setup.chief.fetch_history(general, None).await.unwrap();
    assert_eq!(page.messages.len(), 2);
    let layout = setup.chief.get_config().await.unwrap().toml;
    assert!(layout.as_str().contains("name = \"accueil\""));
    assert_eq!(backups(setup.data.path()), 0);
}

/// A key banned by the TOML is disconnected if online, then
/// refused; a key added to the admins becomes one live.
#[tokio::test]
async fn banned_key_is_disconnected_and_admins_follow_the_toml() {
    let mut setup = setup().await;
    let (banned_client, mut banned) = setup.member("banni").await;
    let (promoted_client, mut promoted) = setup.member("promu").await;
    let key = banned_client.identity.public_key().to_hex();
    let mut target = Target::new(&setup.admin, &format!("[[bans]]\npublic_key = \"{key}\"\n"));
    target.admins.push(promoted_client.identity.public_key());
    apply(&mut setup.chief, &target).await;
    let reason = DisconnectReason::Banned {
        expiry: BanExpiry::Permanent,
    };
    wait_for(&mut banned, |m| {
        *m == ServerMessage::Disconnected { reason }
    })
    .await;
    let again = banned_client
        .connect(setup.server.local_addr(), "banni", None)
        .await;
    match again {
        Err(ConnectError::Rejected(code)) => {
            assert_eq!(
                code,
                ErrorCode::Banned {
                    expiry: BanExpiry::Permanent
                }
            );
        }
        other => panic!("ban expected: {:?}", other.map(|_| ())),
    }
    let me = promoted.welcome().user_id;
    let role = common::roles::role_changed(me, Role::Admin);
    wait_for(&mut promoted, |m| *m == role).await;
    wait_for(&mut promoted, |m| {
        matches!(m, ServerMessage::ViewRefreshed { .. })
    })
    .await;

    // Removed from the TOML, the key becomes a member again, live.
    target.admins.pop();
    apply(&mut setup.chief, &target).await;
    let role = common::roles::role_changed(me, Role::Member);
    wait_for(&mut promoted, |m| *m == role).await;
    wait_for(&mut promoted, |m| {
        matches!(m, ServerMessage::ViewRefreshed { .. })
    })
    .await;
    assert_eq!(rejection(promoted.get_config().await), ErrorCode::Forbidden);
}

/// The maximum number of users applies live, without disconnecting
/// anyone: the next connection is refused.
#[tokio::test]
async fn max_users_is_applied_hot() {
    let mut setup = setup().await;
    let (_client, mut member) = setup.member("membre").await;
    let mut target = Target::new(&setup.admin, "");
    target.max_users = 2;
    apply(&mut setup.chief, &target).await;
    let third = Client::new()
        .connect(setup.server.local_addr(), "troisième", None)
        .await;
    match third {
        Err(ConnectError::Rejected(code)) => assert_eq!(code, ErrorCode::ServerFull),
        other => panic!("server full expected: {:?}", other.map(|_| ())),
    }
    let name = ChannelName::new("encore là").unwrap();
    setup
        .chief
        .create_channel(None, name, ChannelType::Text)
        .await
        .unwrap();
    wait_for(&mut member, |m| {
        matches!(m, ServerMessage::LayoutChanged { .. })
    })
    .await;
}

/// A configuration that does not fit in 32 KiB, even without
/// comments, is refused with `config_too_large`.
#[tokio::test]
async fn too_large_config_is_refused() {
    let setup = setup().await;
    let database = rusqlite::Connection::open(setup.data.path().join("disvoice.sqlite")).unwrap();
    database
        .busy_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    database
        .execute_batch(&format!(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 400)
             INSERT INTO channels (name, kind, position)
             SELECT '{}' || i, 'text', i FROM n;",
            "x".repeat(60)
        ))
        .unwrap();
    drop((database, setup.chief));
    setup.server.shutdown().await;
    let config = config_with_admin(&setup.admin, "");
    let server = start_server(config, setup.data.path()).await;
    let address = server.local_addr();
    let mut chief = setup.admin.connect(address, "chef", None).await.unwrap();
    assert_eq!(
        rejection(chief.get_config().await),
        ErrorCode::ConfigTooLarge
    );
}
