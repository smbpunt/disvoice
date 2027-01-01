//! F401: the administration tools of the MCP and the bot against a real
//! server whose messages have link previews, in a channel and in a direct
//! message, loaded from a fake site. The tools read and set
//! `[link_previews]` and read the storage; none of their replies holds a
//! title, a description, a site name, a link or a picture of a preview.

#![cfg(feature = "files")]

#[path = "../../server/tests/common/open.rs"]
mod open_server;

use std::collections::HashMap;
use std::io::{self, Cursor};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use disvoice_client_core::admin_tools::{ManagerLink, call_tool};
use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, ManagerOptions, ServerAddress,
    ServerManager, connect,
};
use disvoice_protocol::{
    ChannelId, ClientMessage, DirectEvent, DirectRequest, LinkPreview, LinkPreviewEvent,
    MessageBody, Nickname, OutgoingContent, RequestId, ServerMessage,
};
use disvoice_server::outbound::{
    Authorities, Connect, ConnectFuture, Outbound, ResolveFuture, ResolveName, Socket,
    VerifiedAddress,
};
use disvoice_server::{Config, RunningServer, ServerOptions};
use image::{ImageFormat, Rgb, RgbImage};
use open_server::start;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../server/tests/open_defaults.toml");

const WAIT: Duration = Duration::from_secs(20);

/// The cited site, and the public address the fake network gives it
/// (never contacted: the connector answers in its place).
const SITE: &str = "site-cite.fr";
const SITE_ADDRESS: &str = "93.184.216.34";

/// What the previews hold; none of it may reach a tool's reply.
const SECRETS: [&str; 7] = [
    SITE,
    "page-secrete",
    "image-secrete",
    "vignette-secrete",
    "titre-d-apercu",
    "description-d-apercu",
    "nom-du-site",
];

/// Resolver of the test: the cited site only.
struct Resolver;

impl ResolveName for Resolver {
    fn resolve<'a>(&'a self, name: &'a str, _port: u16) -> ResolveFuture<'a> {
        Box::pin(async move {
            match name {
                SITE => Ok(vec![SITE_ADDRESS.parse::<IpAddr>().expect("address")]),
                _ => Err(io::Error::new(io::ErrorKind::NotFound, "unknown name")),
            }
        })
    }
}

/// Connector of the test: every connection reaches the fake site, in
/// plain HTTP, through an in-memory pipe.
struct Site {
    paths: Arc<HashMap<&'static str, Vec<u8>>>,
}

impl Connect for Site {
    fn connect(&self, _address: VerifiedAddress) -> ConnectFuture<'_> {
        let (ours, theirs) = tokio::io::duplex(64 * 1024);
        tokio::spawn(serve(theirs, Arc::clone(&self.paths)));
        Box::pin(async move { Ok(Box::new(ours) as Box<dyn Socket>) })
    }
}

/// Answers one request: the body of its path, or 404.
async fn serve(mut stream: DuplexStream, paths: Arc<HashMap<&'static str, Vec<u8>>>) {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte).await.unwrap_or(0) == 0 {
            return;
        }
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head);
    let path = head.split(' ').nth(1).unwrap_or_default();
    let (status, body) = match paths.get(path) {
        Some(body) => ("200 OK", body.clone()),
        None => ("404 Not Found", Vec::new()),
    };
    let mut response = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    response.extend(body);
    let _ = stream.write_all(&response).await;
    let _ = stream.shutdown().await;
}

fn png() -> Vec<u8> {
    let image = RgbImage::from_fn(64, 48, |x, y| {
        let shade = ((x * 7 + y * 13) % 251) as u8;
        Rgb([shade, shade.wrapping_mul(3), shade.wrapping_add(90)])
    });
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, ImageFormat::Png).unwrap();
    bytes.into_inner()
}

/// A page with every text of a card and a thumbnail, and a direct image.
fn site() -> Site {
    let page = "<!doctype html><html><head><meta charset=\"utf-8\">\
        <title>titre-d-apercu</title>\
        <meta property=\"og:site_name\" content=\"nom-du-site\">\
        <meta property=\"og:description\" content=\"description-d-apercu\">\
        <meta property=\"og:image\" content=\"/vignette-secrete.png\">\
        </head><body></body></html>";
    let paths = HashMap::from([
        ("/page-secrete", page.as_bytes().to_vec()),
        ("/vignette-secrete.png", png()),
        ("/image-secrete.png", png()),
    ]);
    Site {
        paths: Arc::new(paths),
    }
}

/// Server whose admin is the tool, its loads reaching the fake site.
async fn server(data: &tempfile::TempDir, admin: &Identity) -> RunningServer {
    let config = Config::from_toml(&format!(
        "name = \"Test\"\nmax_users = 10\nadmins = [\"{}\"]\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
         {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n",
        admin.public_key().to_hex()
    ))
    .unwrap();
    let outbound = Outbound::new(Arc::new(Resolver), Arc::new(site()), &Authorities::webpki());
    let options = ServerOptions {
        outbound,
        ..ServerOptions::new(config, data.path().to_path_buf())
    };
    start(options).await.unwrap()
}

fn request(server: &RunningServer, nickname: &str) -> ConnectRequest {
    let port = server.local_addr().port();
    ConnectRequest {
        address: ServerAddress::new("127.0.0.1", port).unwrap(),
        nickname: Nickname::new(nickname).unwrap(),
        password: None,
    }
}

async fn member(server: &RunningServer, nickname: &str, identity: &Identity) -> Connection {
    let dir = tempfile::tempdir().unwrap();
    let mut known = KnownServers::load(dir.path()).unwrap();
    connect(&request(server, nickname), identity, &mut known)
        .await
        .unwrap()
}

/// Reads until a message `pick` recognises.
async fn until<T>(
    connection: &mut Connection,
    mut pick: impl FnMut(ServerMessage) -> Option<T>,
) -> T {
    loop {
        let message = tokio::time::timeout(WAIT, connection.next_message())
            .await
            .expect("message expected")
            .unwrap();
        if let Some(found) = pick(message) {
            return found;
        }
    }
}

/// Posts `text` in `place`, then waits for the preview of the message.
async fn post_with_preview(
    connection: &mut Connection,
    place: ChannelId,
    text: &str,
) -> LinkPreview {
    let body = MessageBody::new(text).unwrap();
    let send = ClientMessage::SendMessage {
        channel_id: place,
        content: OutgoingContent::text(body),
        reply_to: None,
    };
    let _: RequestId = connection.send(send).await.unwrap();
    let id = until(connection, |message| match message {
        ServerMessage::MessageCreated { message } if message.channel_id == place => {
            Some(message.id)
        }
        _ => None,
    })
    .await;
    until(connection, |message| match message {
        ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewAdded {
            message_id,
            preview,
            ..
        }) if message_id == id => Some(preview),
        _ => None,
    })
    .await
}

/// A direct message from `from` to `to`: its place.
async fn open_direct(from: &mut Connection, to: &Connection) -> ChannelId {
    let open = DirectRequest::OpenDirect {
        user_id: to.welcome().user_id,
    };
    let _: RequestId = from.send(ClientMessage::Direct(open)).await.unwrap();
    until(from, |message| match message {
        ServerMessage::Direct(DirectEvent::Conversation { conversation, .. }) => {
            Some(conversation.parts().channel_id)
        }
        _ => None,
    })
    .await
}

/// Every string value of `preview` but its kind: its link, texts and
/// picture ids.
fn strings_of(preview: &LinkPreview) -> Vec<String> {
    fn walk(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::String(text) => found.push(text.clone()),
            Value::Array(items) => items.iter().for_each(|item| walk(item, found)),
            Value::Object(fields) => fields
                .iter()
                .filter(|(key, _)| *key != "kind")
                .for_each(|(_, field)| walk(field, found)),
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }
    let mut found = Vec::new();
    walk(&serde_json::to_value(preview).unwrap(), &mut found);
    found
}

/// Every reply of the tools, checked by the caller.
struct Replies(Vec<String>);

impl Replies {
    async fn call(&mut self, link: &mut ManagerLink<'_>, name: &str, arguments: Value) -> String {
        let reply = tokio::time::timeout(WAIT, call_tool(link, name, arguments))
            .await
            .unwrap();
        let text = reply.text().to_owned();
        self.0.push(text.clone());
        text
    }
}

/// `[link_previews]` read, then turned off with a blocked domain, as a
/// modification.
async fn configuration(replies: &mut Replies, link: &mut ManagerLink<'_>) {
    let config = replies.call(link, "read_config", json!({})).await;
    let revision = config.lines().next().unwrap();
    let revision = revision.trim_start_matches("Révision : ").to_owned();
    let (_, toml) = config.split_once("\n\n").unwrap();
    for line in [
        "[link_previews]",
        "enabled = true",
        "allowed_domains = []",
        "blocked_domains = []",
    ] {
        assert!(toml.contains(line), "{line} in {toml}");
    }
    let (before, section) = toml.split_once("[link_previews]").unwrap();
    let section = section
        .replacen("enabled = true", "enabled = false", 1)
        .replace(
            "blocked_domains = []",
            "blocked_domains = [\"autre-site.fr\"]",
        );
    let wanted = format!("{before}[link_previews]{section}");
    assert_ne!(wanted, toml, "the section was found");
    let arguments = json!({ "toml": wanted, "base_revision": revision });
    let plan = replies.call(link, "plan_config", arguments.clone()).await;
    assert!(plan.contains("[modification]"), "{plan}");
    assert!(!plan.contains("[suppression]"), "{plan}");
    let applied = replies.call(link, "apply_config", arguments).await;
    assert!(applied.starts_with("Configuration appliquée"), "{applied}");
    let config = replies.call(link, "read_config", json!({})).await;
    let (_, section) = config.split_once("[link_previews]").unwrap();
    for line in ["enabled = false", "blocked_domains = [\"autre-site.fr\"]"] {
        assert!(section.contains(line), "{line} in {section}");
    }
}

/// The storage and cleanup tools: totals, the weight of the previews on
/// their own line (F401), plans, a purge refused without
/// `allow_deletions`.
async fn storage(replies: &mut Replies, link: &mut ManagerLink<'_>) {
    let report = replies.call(link, "read_storage", json!({})).await;
    let line = "- aperçus de liens (hors quota des membres) : ";
    let weight = report
        .lines()
        .find_map(|text| text.strip_prefix(line))
        .unwrap_or_else(|| panic!("line of the previews in {report}"));
    assert_ne!(weight, "0 o", "the pictures of the previews weigh");
    let files = json!({ "kind": "files_older_than", "days": 1 });
    replies.call(link, "plan_cleanup", files.clone()).await;
    let refused = replies.call(link, "apply_cleanup", files).await;
    assert!(refused.contains("Rien n'a été supprimé"), "{refused}");
    let direct = json!({ "kind": "direct_messages_older_than", "days": 1 });
    replies.call(link, "plan_cleanup", direct).await;
}

/// The moderation tools, on a witness who wrote nothing.
async fn moderation(replies: &mut Replies, link: &mut ManagerLink<'_>, witness: &Identity) {
    let users = replies.call(link, "list_users", json!({})).await;
    let line = users.lines().find(|line| line.contains("« témoin »"));
    // « - user_id 5 : « témoin » (membre) »
    let id: u64 = line.unwrap().split(' ').nth(2).unwrap().parse().unwrap();
    replies.call(link, "kick", json!({ "user_id": id })).await;
    replies.call(link, "ban", json!({ "user_id": id })).await;
    let key = witness.public_key().to_hex();
    let unbanned = replies
        .call(link, "unban", json!({ "public_key": key }))
        .await;
    assert!(!unbanned.contains("refusé"), "{unbanned}");
}

/// F401: on a server whose messages have previews, each of the ten tools
/// answers,
/// and none of its replies holds anything of a preview.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_tool_reply_shows_anything_of_a_preview() {
    let data = tempfile::tempdir().unwrap();
    let tool = Arc::new(Identity::generate().unwrap());
    let server = server(&data, &tool).await;
    let mut plume = member(&server, "plume", &Identity::generate().unwrap()).await;
    let zephyr = member(&server, "zephyr", &Identity::generate().unwrap()).await;
    let witness = Identity::generate().unwrap();
    let _witness = member(&server, "témoin", &witness).await;
    let channel = plume.welcome().server.channels[0].id;
    let card =
        post_with_preview(&mut plume, channel, "voir http://site-cite.fr/page-secrete").await;
    let place = open_direct(&mut plume, &zephyr).await;
    let image = post_with_preview(&mut plume, place, "http://site-cite.fr/image-secrete.png").await;
    let mut secrets: Vec<String> = SECRETS.iter().map(|secret| (*secret).to_owned()).collect();
    secrets.extend(strings_of(&card));
    secrets.extend(strings_of(&image));

    let known_dir = tempfile::tempdir().unwrap();
    let known = KnownServers::load(known_dir.path()).unwrap();
    let (mut manager, _voice) = ServerManager::new(tool.clone(), known, ManagerOptions::default());
    let id = manager.add_server(request(&server, "outil")).unwrap();
    let mut replies = Replies(Vec::new());
    let mut link = ManagerLink::new(&mut manager, id, tool.public_key());
    configuration(&mut replies, &mut link).await;
    storage(&mut replies, &mut link).await;
    moderation(&mut replies, &mut link, &witness).await;
    drop(link);
    assert_eq!(replies.0.len(), 12, "every tool was called");
    for reply in &replies.0 {
        for secret in &secrets {
            assert!(!reply.contains(secret.as_str()), "{secret} in {reply}");
        }
    }
    manager.shutdown().await;
    server.shutdown().await;
}
