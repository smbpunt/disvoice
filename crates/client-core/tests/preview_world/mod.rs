//! Link previews from end to end (T150): a real server whose loads reach the
//! fake world of the server's own tests (names, network, site), never a
//! real site; headless clients, each behind its own local relay that counts
//! the connections it opens to the server; a page and its picture to serve.

#![allow(dead_code)]

#[path = "../../../server/tests/common/fake_net.rs"]
pub mod fake_net;
#[path = "../../../server/tests/common/fake_site.rs"]
pub mod fake_site;
#[path = "../../../server/tests/common/fake_tls.rs"]
pub mod fake_tls;

use std::io::Cursor;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use crate::common::open_server::start;
use disvoice_client_core::app::{
    AppHandle, AppView, Field, Intent, LinkPreviewView, MessageView, PictureId, PreviewCardView,
};
use disvoice_client_core::{Connection, Identity};
use disvoice_protocol::{LinkPreviewEvent, MessageId, ServerMessage};
use disvoice_server::{Config, RunningServer, ServerOptions};
use image::{ImageFormat, Rgb, RgbImage};
use tempfile::TempDir;
use tokio::net::{TcpListener, TcpStream};

use crate::common::{app, shown_server, wait};
use fake_net::FakeWorld;
use fake_site::Route;

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../../server/tests/open_defaults.toml");

/// Public address of the fake site: no test reaches it for real, the fake
/// network answers in its place.
pub const SITE_ADDRESS: &str = "93.184.216.34";

/// The page of the tests, and its title.
pub const PAGE: &str = "http://site.example/page";
pub const PAGE_TITLE: &str = "Une page de test";

/// Another page of the same site, and its title.
pub const OTHER: &str = "http://site.example/autre";
pub const OTHER_TITLE: &str = "Une autre page";

/// A client: its engine, its folder, and the relay it reaches the server
/// through.
pub struct Member {
    pub app: AppHandle,
    pub relay: Relay,
    _dir: TempDir,
}

/// A server of previews, its fake world, and its members.
pub struct World {
    pub fake: FakeWorld,
    pub server: RunningServer,
    _data: TempDir,
}

impl World {
    /// A server whose admins are the identities of `admins`, the fake site
    /// serving [`PAGE`], [`OTHER`] and their picture.
    pub async fn start(admins: &[&Identity]) -> Self {
        let keys: Vec<String> = admins
            .iter()
            .map(|identity| format!("\"{}\"", identity.public_key().to_hex()))
            .collect();
        let text = format!(
            "name = \"Aperçus\"\nmax_users = 10\n\
             admins = [{}]\n\
             [[channels]]\nname = \"accueil\"\ntype = \"text\"\n\
             {OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n",
            keys.join(", ")
        );
        let fake = FakeWorld::new();
        fake.resolver.set("site.example", &[SITE_ADDRESS]);
        let image = "http://site.example/image.png";
        fake.site
            .route("/page", Route::page("text/html", page(PAGE_TITLE, image)))
            .route("/autre", Route::page("text/html", page(OTHER_TITLE, image)))
            .route("/image.png", Route::page("image/png", png()));
        let data = tempfile::tempdir().unwrap();
        let config = Config::from_toml(&text).expect("valid test configuration");
        let options = ServerOptions {
            outbound: fake.outbound.clone(),
            ..ServerOptions::new(config, data.path().to_path_buf())
        };
        let server = start(options).await.expect("server start");
        Self {
            fake,
            server,
            _data: data,
        }
    }

    /// A client whose folder is `dir` (its identity already made), named `nickname`, connected
    /// through its own relay and showing "accueil".
    pub async fn join(&self, dir: TempDir, nickname: &str) -> Member {
        let relay = Relay::start(self.server.local_addr()).await;
        let app = app(dir.path()).await;
        app.send(Intent::OpenAddServer);
        app.send(Intent::Edit(Field::Host, "127.0.0.1".into()));
        app.send(Intent::Edit(Field::Port, relay.port.to_string()));
        app.send(Intent::Edit(Field::Nickname, nickname.into()));
        app.send(Intent::ConfirmAddServer);
        let mut views = app.views();
        wait(&mut views, "connected, chat shown", |view| {
            view.modal.is_none() && shown_server(view).and_then(|s| s.chat()).is_some()
        })
        .await;
        Member {
            app,
            relay,
            _dir: dir,
        }
    }

    /// Requests received by the fake site so far, by path.
    pub fn paths(&self) -> Vec<String> {
        let requests = self.fake.site.requests();
        requests.into_iter().map(|request| request.path).collect()
    }
}

/// A new identity in a new folder, which the client will use.
pub fn identity() -> (Identity, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).expect("identity");
    (identity, dir)
}

/// Local relay between a client and the server: bytes copied both ways,
/// connections counted (one per transfer of a file or picture, besides the
/// WebSocket).
pub struct Relay {
    pub port: u16,
    accepted: Arc<AtomicUsize>,
}

impl Relay {
    async fn start(server: SocketAddr) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let accepted = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&accepted);
        tokio::spawn(async move {
            while let Ok((mut inbound, _)) = listener.accept().await {
                counter.fetch_add(1, Ordering::SeqCst);
                tokio::spawn(async move {
                    if let Ok(mut outbound) = TcpStream::connect(server).await {
                        let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
                    }
                });
            }
        });
        Self { port, accepted }
    }

    /// Connections opened through the relay so far.
    pub fn connections(&self) -> usize {
        self.accepted.load(Ordering::SeqCst)
    }
}

impl Member {
    /// Types `text` in the composer and sends it.
    pub fn write(&self, text: &str) {
        self.app.send(Intent::Edit(Field::Composer, text.into()));
        self.app.send(Intent::SendDraft);
    }

    /// Waits for a screen satisfying `done`.
    pub async fn sees(&self, what: &str, done: impl Fn(&AppView) -> bool) -> Arc<AppView> {
        let mut views = self.app.views();
        wait(&mut views, what, done).await
    }

    /// Identifier of the message of the shown chat whose text holds `text`,
    /// once it is there.
    pub async fn message(&self, text: &str) -> MessageId {
        let view = self
            .sees("message shown", |view| shown_message(view, text).is_some())
            .await;
        shown_message(&view, text).map(|shown| shown.id).unwrap()
    }
}

/// The message of the shown chat whose text holds `text`.
pub fn shown_message(view: &AppView, text: &str) -> Option<MessageView> {
    let chat = shown_server(view)?.chat()?;
    let found = chat.messages.iter().find(|shown| shown.body.contains(text));
    found.cloned()
}

/// The card shown under message `id`, if any.
pub fn card(view: &AppView, id: MessageId) -> Option<PreviewCardView> {
    let chat = shown_server(view)?.chat()?;
    let shown = chat.messages.iter().find(|shown| shown.id == id)?;
    match shown.link_preview.as_ref()? {
        LinkPreviewView::Card(card) => Some(card.clone()),
        LinkPreviewView::Image(_) => None,
    }
}

/// Title of the card under message `id`, if one shows.
pub fn card_title(view: &AppView, id: MessageId) -> Option<String> {
    card(view, id).map(|card| card.title)
}

/// Does message `id` show without a preview?
pub fn without_preview(view: &AppView, id: MessageId) -> bool {
    let Some(chat) = shown_server(view).and_then(|server| server.chat()) else {
        return false;
    };
    chat.messages
        .iter()
        .any(|shown| shown.id == id && shown.link_preview.is_none())
}

/// An HTML page of `title` whose `og:image` is `image`.
fn page(title: &str, image: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title>\
         <meta property=\"og:image\" content=\"{image}\"></head><body>corps</body></html>"
    )
}

/// A small PNG whose pixels vary.
fn png() -> Vec<u8> {
    let picture = RgbImage::from_fn(64, 48, |x, y| {
        let shade = ((x * 7 + y * 13) % 251) as u8;
        Rgb([shade, shade.wrapping_mul(3), shade.wrapping_add(90)])
    });
    let mut bytes = Cursor::new(Vec::new());
    picture.write_to(&mut bytes, ImageFormat::Png).unwrap();
    bytes.into_inner()
}

/// Gives the engines time to do what they would do wrongly.
pub async fn settle() {
    tokio::time::sleep(Duration::from_millis(800)).await;
}

/// A member connected without the application, who watches what the
/// server sends; keep its folder alive with it.
pub async fn watcher(world: &World) -> (Connection, TempDir) {
    let (identity, dir) = identity();
    let port = world.server.local_addr().port();
    let watcher = crate::common::admin_connection(dir.path(), &identity, port).await;
    (watcher, dir)
}

/// The thumbnail of the first preview `watcher` receives.
pub async fn first_thumbnail(watcher: &mut Connection) -> PictureId {
    let waiting = async {
        loop {
            let message = watcher.next_message().await.expect("connection open");
            if let ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewAdded {
                preview, ..
            }) = message
            {
                let thumbnail = preview.content().thumbnail().cloned();
                return PictureId::Preview(thumbnail.expect("a thumbnail").id);
            }
        }
    };
    tokio::time::timeout(crate::common::WAIT, waiting)
        .await
        .expect("preview within the delay")
}
