//! Reading, plan and application of a configuration: same scenarios in
//! memory and in SQLite.

mod failing;
mod scenarios;
mod seeding;

use std::net::{IpAddr, Ipv4Addr};

use disvoice_protocol::{
    AdminToken, Bitrate, CategoryName, ChannelId, ChannelKind, ChannelName, DeletionPolicy,
    MessageBody, Nickname, PublicKey, ServerName, Timestamp,
};

use super::{ApplyRequest, Atomic, ConfigStateStore, ConfigWriter, Snapshot, Stamp, WireRevision};
use crate::auth::login::UserWriter;
use crate::bootstrap::{BootstrapStore, InitialLayout, InitialSettings, NewCategory, NewChannel};
use crate::chat::{MessageDraft, MessageWriter};
use crate::config::{ConfigRevision, NetworkConfig};
use crate::moderation::AdminKeys;

/// What a storage must be able to do for these scenarios.
trait Store:
    ConfigStateStore + ConfigWriter + Atomic + Snapshot + BootstrapStore + MessageWriter + UserWriter
{
}

impl<S> Store for S where
    S: ConfigStateStore
        + ConfigWriter
        + Atomic
        + Snapshot
        + BootstrapStore
        + MessageWriter
        + UserWriter
{
}

fn admin() -> PublicKey {
    PublicKey::from_bytes([0xaa; 32])
}

fn other() -> PublicKey {
    PublicKey::from_bytes([0xbb; 32])
}

fn banned() -> PublicKey {
    PublicKey::from_bytes([0xcc; 32])
}

fn network() -> NetworkConfig {
    NetworkConfig {
        bind_address: IpAddr::V4(Ipv4Addr::LOCALHOST),
        websocket_port: 0,
        audio_port: 0,
        public_audio_address: None,
    }
}

fn channel(name: &str, kind: ChannelKind) -> NewChannel {
    NewChannel {
        name: ChannelName::new(name).unwrap(),
        kind,
    }
}

/// Starting database: #accueil (1), category "Général" (1) with #salon
/// (2, voice) and #discussion (3); one message in #accueil, two in
/// #discussion; one admin key.
fn seeded<S: Store>(mut store: S) -> S {
    let settings = InitialSettings {
        name: ServerName::new("Avant").unwrap(),
        password: None,
        admin_token: AdminToken::from_bytes([1; 16]),
        now: Timestamp(0),
    };
    let voice = ChannelKind::Voice {
        playback: disvoice_protocol::PlaybackPolicy::default(),
        share: disvoice_protocol::SharePolicy::Everyone,
        bitrate: Bitrate::DEFAULT,
        webcam: disvoice_protocol::SharePolicy::Everyone,
    };
    let layout = InitialLayout {
        channels: vec![channel("accueil", ChannelKind::Text)],
        categories: vec![NewCategory {
            name: CategoryName::new("Général").unwrap(),
            channels: vec![
                channel("salon", voice),
                channel("discussion", ChannelKind::Text),
            ],
        }],
    };
    store.initialize(&settings, &layout).unwrap();
    store.add_admin_key(&admin(), Timestamp(0)).unwrap();
    let nickname = Nickname::new("alice").unwrap();
    let author = store
        .create_user(&admin(), &nickname, Timestamp(0))
        .unwrap();
    for channel_id in [1, 3, 3] {
        let draft = MessageDraft {
            channel_id: ChannelId::new(channel_id).unwrap(),
            author_id: author.id,
            body: Some(MessageBody::new("bonjour").unwrap()),
            created_at: Timestamp(1),
            reply_to: None,
        };
        store.insert_message(&draft).unwrap();
    }
    store
}

/// TOML that describes exactly the starting database, except `[[bans]]` and what
/// `edit` replaces.
fn base_toml() -> String {
    format!(
        "config_version = 2\nname = \"Avant\"\nmax_users = 50\ndefault_bitrate_kbps = 64\n\
         admins = [\"{admin}\"]\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n\
         [[channels]]\nid = 1\nname = \"accueil\"\ntype = \"text\"\n\
         [[categories]]\nid = 1\nname = \"Général\"\n\
         [[categories.channels]]\nid = 2\nname = \"salon\"\ntype = \"voice\"\n\
         [[categories.channels]]\nid = 3\nname = \"discussion\"\ntype = \"text\"\n",
        admin = admin().to_hex()
    )
}

/// Current revision, as sent to the client.
fn revision<S: Store>(store: &S) -> WireRevision {
    current(store).into()
}

fn current<S: Store>(store: &S) -> ConfigRevision {
    ConfigRevision::of(&super::read_state(store, &network()).unwrap())
}

fn request(text: String, base: WireRevision, deletions: DeletionPolicy) -> ApplyRequest {
    ApplyRequest {
        text,
        base,
        deletions,
        total_quota: crate::files::TotalQuota::Settings,
        stamp: Stamp {
            now: Timestamp(1_796_493_600_000),
            author: None,
        },
        backup_dir: std::path::PathBuf::new(),
    }
}
