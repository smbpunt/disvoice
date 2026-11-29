//! Outils des tests de configuration par le protocole : un serveur dont
//! un client est admin, et une configuration TOML écrite à la main.

#![allow(dead_code)]

use std::path::Path;

use disvoice_client_core::Connection;
use disvoice_protocol::{
    ChannelId, ConfigRevision, ConfigText, DeletionPolicy, MessageBody, PublicKey,
};
use disvoice_server::RunningServer;
use tempfile::TempDir;

use crate::common::{Client, config_with_admin, start_server};

/// Serveur dont `admin` est admin, et sa session connectée.
pub struct Setup {
    pub data: TempDir,
    pub server: RunningServer,
    pub admin: Client,
    pub chief: Connection,
}

pub async fn setup() -> Setup {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    Setup {
        data,
        server,
        admin,
        chief,
    }
}

impl Setup {
    pub async fn member(&self, nickname: &str) -> (Client, Connection) {
        let client = Client::new();
        let connection = client
            .connect(self.server.local_addr(), nickname, None)
            .await
            .unwrap();
        (client, connection)
    }
}

/// Configuration voulue, écrite à la main comme le ferait un LLM.
pub struct Target {
    pub name: &'static str,
    pub max_users: u32,
    pub bitrate: u32,
    pub admins: Vec<PublicKey>,
    /// Blocs `[[bans]]`, `[[channels]]` et `[[categories]]`.
    pub blocks: String,
}

impl Target {
    pub fn new(admin: &Client, blocks: &str) -> Self {
        Self {
            name: "Serveur de test",
            max_users: 50,
            bitrate: 64,
            admins: vec![admin.identity.public_key()],
            blocks: blocks.to_owned(),
        }
    }

    pub fn text(&self) -> ConfigText {
        let admins: Vec<String> = self
            .admins
            .iter()
            .map(|key| format!("\"{}\"", key.to_hex()))
            .collect();
        ConfigText::new(format!(
            "config_version = 2\nname = \"{}\"\nmax_users = {}\ndefault_bitrate_kbps = {}\n\
             admins = [{}]\n[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\n\
             audio_port = 0\n{}",
            self.name,
            self.max_users,
            self.bitrate,
            admins.join(", "),
            self.blocks
        ))
        .unwrap()
    }
}

/// Bloc d'un canal hors catégorie.
pub fn channel(id: Option<u64>, name: &str, kind: &str) -> String {
    let id = id.map_or(String::new(), |id| format!("id = {id}\n"));
    format!("[[channels]]\n{id}name = \"{name}\"\ntype = \"{kind}\"\n")
}

pub async fn revision(connection: &mut Connection) -> ConfigRevision {
    connection.get_config().await.unwrap().revision
}

/// Applique `target` en acceptant les suppressions.
pub async fn apply(connection: &mut Connection, target: &Target) -> ConfigRevision {
    let base = revision(connection).await;
    connection
        .apply_config(target.text(), base, DeletionPolicy::Allow)
        .await
        .unwrap()
        .revision
}

/// Crée #général (1, texte) et #salon (2, vocal), et poste `count`
/// messages dans #général.
pub async fn two_channels(setup: &mut Setup, count: usize) -> Target {
    let blocks = channel(None, "général", "text") + &channel(None, "salon", "voice");
    apply(&mut setup.chief, &Target::new(&setup.admin, &blocks)).await;
    let general = ChannelId::new(1).unwrap();
    for index in 0..count {
        let body = MessageBody::new(format!("message {index}")).unwrap();
        setup.chief.send_message(general, body).await.unwrap();
    }
    let blocks = channel(Some(1), "général", "text") + &channel(Some(2), "salon", "voice");
    Target::new(&setup.admin, &blocks)
}

pub fn backups(data: &Path) -> usize {
    std::fs::read_dir(data.join("backups")).map_or(0, |entries| entries.count())
}
