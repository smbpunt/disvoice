//! Tools for the tests of « since when everyone reads each channel » (F608): a
//! server where only the members see the channels, and what someone absent finds
//! there when they come back.

#![allow(dead_code)]

use disvoice_protocol::{
    CategoryId, ChannelId, ClientMessage, ConfigEvent, ConfigRequest, DeletionPolicy, ErrorCode,
    ServerMessage, Status, UserId,
};
use disvoice_server::Config;

use crate::common::Client;
use crate::common::settings::{STARTING_DEFAULTS, agreeing};
use crate::files_common::Session;
use crate::last_seen_common::World;
use crate::storage_common::history;

/// « salon », read since arrival, and « complet », read in full, in a category
/// that follows the server; « ouvert » in a category open to everyone, and
/// « fermé » in one that only the admins see.
const PLACES: &str = "
[[categories]]
name = \"Salons\"
[[categories.channels]]
name = \"salon\"
type = \"text\"
[[categories.channels]]
name = \"complet\"
type = \"text\"
history = \"full\"
[[categories.channels]]
name = \"vocal\"
type = \"voice\"
[[categories]]
name = \"Ouverts\"
view = [\"Tout le monde\"]
[[categories.channels]]
name = \"ouvert\"
type = \"text\"
[[categories.channels]]
name = \"ouvert et complet\"
type = \"text\"
history = \"full\"
[[categories]]
name = \"Fermés\"
view = []
[[categories.channels]]
name = \"fermé\"
type = \"text\"
";

/// Someone who connects now and then.
pub struct Visitor {
    pub client: Client,
    pub user_id: UserId,
}

/// What they find in a channel: the texts from the oldest, and how many are
/// unread; `None` if they do not see it.
pub type Found = Option<(Vec<String>, u64)>;

/// These texts, and as many unread.
pub fn read(texts: &[&str], unread: u64) -> Found {
    Some((
        texts.iter().map(|text| (*text).to_owned()).collect(),
        unread,
    ))
}

/// A change of who sees what.
pub enum Step {
    /// Asked by the admin, who agrees to what it does.
    Ask(ClientMessage),
    /// The configuration, where the first of these texts becomes the second.
    File(&'static str, &'static str),
}

/// The world with these places, where the admin watches.
pub async fn world() -> World {
    let admin = Client::new();
    let config = config_with_places(&admin);
    World::open_with(config, admin, tempfile::tempdir().unwrap()).await
}

fn config_with_places(admin: &Client) -> Config {
    let text = format!(
        "config_version = 3\nname = \"Accès\"\nmax_users = 50\nadmins = [\"{}\"]\n{STARTING_DEFAULTS}\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n{PLACES}",
        admin.identity.public_key().to_hex()
    );
    Config::from_toml(&text).expect("valid test configuration")
}

impl World {
    /// Someone who came once, and left.
    pub async fn absent(&mut self, nickname: &str) -> Visitor {
        let client = Client::new();
        let session = self.enter(&client, nickname, Status::Online).await;
        let user_id = session.user_id;
        self.close(session).await;
        Visitor { client, user_id }
    }

    /// The admin says this there.
    pub async fn says(&mut self, channel: ChannelId, text: &str) {
        self.admin.send(channel, Some(text), &[]).await.unwrap();
    }

    /// Category of this name.
    pub fn category(&self, name: &str) -> CategoryId {
        let mut categories = self.admin.server.categories.iter();
        let found = categories.find(|category| category.name.as_str() == name);
        found.unwrap().id
    }

    /// Does this, agreed to if need be.
    pub async fn step(&mut self, step: &Step) {
        match step {
            Step::Ask(request) => agreed(&mut self.admin, request.clone()).await,
            Step::File(from, to) => apply(&mut self.admin, from, to).await,
        }
    }

    /// What `visitor` finds in this channel, connected just for that.
    pub async fn found(&mut self, visitor: &Visitor, channel: ChannelId) -> Found {
        let mut session = self.enter(&visitor.client, "absent", Status::Online).await;
        assert_eq!(session.user_id, visitor.user_id);
        let seen = session.server.channels.iter().any(|c| c.id == channel);
        let unread = session
            .server
            .unread
            .iter()
            .find(|u| u.channel_id == channel);
        let unread = unread.map_or(0, |unread| unread.count);
        let found = if seen {
            Some((texts(&mut session, channel).await, unread))
        } else {
            assert_eq!(unread, 0);
            let request = ClientMessage::FetchHistory {
                channel_id: channel,
                anchor: disvoice_protocol::HistoryAnchor::Latest,
            };
            assert_eq!(session.ask(request).await.0, Err(ErrorCode::NotFound));
            None
        };
        self.close(session).await;
        found
    }
}

/// Texts of the channel, from the oldest.
pub async fn texts(session: &mut Session, channel: ChannelId) -> Vec<String> {
    let messages = history(session, channel).await;
    let texts = messages.iter().rev().map(|message| {
        let body = message.content.as_text().and_then(|text| text.body());
        body.map_or_else(String::new, |body| body.as_str().to_owned())
    });
    texts.collect()
}

/// Asks for this, and agrees to what it does if the server asks.
pub async fn agreed(admin: &mut Session, request: ClientMessage) {
    let answer = admin.ask(request.clone()).await.0;
    let Err(ErrorCode::ConfirmationRequired { impact }) = answer else {
        assert_eq!(answer, Ok(()), "{request:?}");
        return;
    };
    let answer = admin.ask(agreeing(request, impact.id)).await.0;
    assert_eq!(answer, Ok(()));
}

/// Applies the configuration of the server, with `to` in place of the first
/// `from`.
pub async fn apply(admin: &mut Session, from: &str, to: &str) {
    let request = ClientMessage::Config(ConfigRequest::GetConfig);
    admin.ask(request).await.0.unwrap();
    let wanted = |m: &ServerMessage| matches!(m, ServerMessage::Config(ConfigEvent::Config { .. }));
    let ServerMessage::Config(ConfigEvent::Config { toml, revision }) =
        admin.wait_for(wanted).await
    else {
        unreachable!()
    };
    assert!(toml.as_str().contains(from), "{}", toml.as_str());
    let toml = toml.as_str().replacen(from, to, 1);
    let request = ClientMessage::Config(ConfigRequest::ApplyConfig {
        toml: disvoice_protocol::ConfigText::new(toml).unwrap(),
        base_revision: revision,
        deletions: DeletionPolicy::Refuse,
    });
    assert_eq!(admin.ask(request).await.0, Ok(()));
}
