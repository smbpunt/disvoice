//! Tools of the link preview tests (T146): a real server whose loads reach
//! a fake world (names, network, sites, certificate authority), never a
//! real site, its clock in hand; pages and pictures to serve; the wait for
//! the preview of a message, or for its absence.

#![allow(dead_code)]

use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::common::{quiet_disk, start};
use disvoice_protocol::{
    ClientMessage, ErrorCode, FeatureState, LinkPreview, LinkPreviewEvent, LinkPreviewRequest,
    LinkPreviewSettings, MessageId, PreviewContent, PreviewDomain, PreviewDomains, ServerMessage,
    Timestamp,
};
use disvoice_server::{ManualClock, RunningServer, ServerOptions};
use image::{ImageFormat, Rgb, RgbImage};
use tempfile::TempDir;

use crate::common::Client;
use crate::common::fake_net::FakeWorld;
use crate::common::settings::OPEN_DEFAULTS;
use crate::files_common::Session;

/// Two public text channels, and one reserved to the admins.
pub const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n\
     [[channels]]\nname = \"autre\"\ntype = \"text\"\n\
     [[channels]]\nname = \"réservé\"\ntype = \"text\"\nview = []";

/// The public address of the fake sites (a documentation range would be
/// refused, F405: this one is a global address that no test reaches for
/// real, the fake network answering in its place).
pub const SITE_ADDRESS: &str = "93.184.216.34";

/// Longest wait for a preview that must come.
const PREVIEW_WAIT: Duration = Duration::from_secs(20);

/// A decode that never ends, however loaded the machine.
pub const STUCK: Duration = Duration::from_secs(120);

/// A server of previews: its fake world, its clock, its data folder and
/// its admin.
pub struct Previews {
    pub world: FakeWorld,
    pub clock: Arc<ManualClock>,
    pub server: RunningServer,
    pub data: TempDir,
    pub admin: Client,
    /// Configuration text of the server, kept for a restart.
    text: String,
}

impl Previews {
    /// A server with `CHANNELS` and `extra` configuration.
    pub async fn start(extra: &str) -> Self {
        Self::start_with(extra, "").await
    }

    /// Same, `network` added to the `[network]` section.
    pub async fn start_with(extra: &str, network: &str) -> Self {
        let admin = Client::new();
        let text = format!(
            "name = \"Serveur de test\"\nmax_users = 50\n\
             admins = [\"{}\"]\n{OPEN_DEFAULTS}{CHANNELS}\n{extra}\n{}\
             [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n{network}\n",
            admin.identity.public_key().to_hex(),
            quiet_disk(extra)
        );
        let world = FakeWorld::new();
        let data = tempfile::tempdir().unwrap();
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000_000)));
        let server = start_on(&world, &clock, &text, data.path()).await;
        Self {
            world,
            clock,
            server,
            data,
            admin,
            text,
        }
    }

    /// Starts the server again on the same data folder and world.
    pub async fn restart(self) -> Self {
        let Self {
            world,
            clock,
            server,
            data,
            admin,
            text,
        } = self;
        server.shutdown().await;
        let server = start_on(&world, &clock, &text, data.path()).await;
        Self {
            world,
            clock,
            server,
            data,
            admin,
            text,
        }
    }

    /// `host` resolves to the address of the fake sites.
    pub fn site(&self, host: &str) -> &Self {
        self.world.resolver.set(host, &[SITE_ADDRESS]);
        self
    }

    /// `host` resolves to `address`.
    pub fn host_at(&self, host: &str, address: &str) -> &Self {
        self.world.resolver.set(host, &[address]);
        self
    }

    /// A session of the admin.
    pub async fn admin_session(&self) -> Session {
        Session::open(self.server.local_addr(), &self.admin, "root").await
    }

    /// A session of a new member.
    pub async fn member(&self, nickname: &str) -> Session {
        Session::open(self.server.local_addr(), &Client::new(), nickname).await
    }

    /// The admin sets the previews (`set_link_preview_settings`).
    pub async fn set(&self, state: FeatureState, allowed: &[&str], blocked: &[&str]) {
        let mut admin = self.admin_session().await;
        let settings = settings(state, allowed, blocked);
        set_settings(&mut admin, settings).await.unwrap();
    }

    /// Requests received by the fake sites so far.
    pub fn requests(&self) -> usize {
        self.world.site.requests().len()
    }

    /// Paths asked to the fake sites so far.
    pub fn paths(&self) -> Vec<String> {
        let requests = self.world.site.requests();
        requests.into_iter().map(|request| request.path).collect()
    }
}

async fn start_on(
    world: &FakeWorld,
    clock: &Arc<ManualClock>,
    text: &str,
    data: &Path,
) -> RunningServer {
    let config = disvoice_server::Config::from_toml(text).expect("valid test configuration");
    let options = ServerOptions {
        clock: Arc::clone(clock) as Arc<dyn disvoice_server::Clock>,
        outbound: world.outbound.clone(),
        retention_interval: Duration::from_millis(100),
        ..ServerOptions::new(config, data.to_path_buf())
    };
    start(options).await.expect("server start")
}

/// Settings of the previews, from domains already in their form.
pub fn settings(state: FeatureState, allowed: &[&str], blocked: &[&str]) -> LinkPreviewSettings {
    LinkPreviewSettings {
        state,
        allowed_domains: domains(allowed),
        blocked_domains: domains(blocked),
    }
}

/// A list of domains already in their form.
pub fn domains(names: &[&str]) -> PreviewDomains {
    let parsed = names.iter().map(|name| PreviewDomain::new(*name).unwrap());
    PreviewDomains::new(parsed.collect()).unwrap()
}

/// `set_link_preview_settings` by `session`.
pub async fn set_settings(
    session: &mut Session,
    settings: LinkPreviewSettings,
) -> Result<(), ErrorCode> {
    let request = LinkPreviewRequest::SetLinkPreviewSettings(settings.into());
    session.ask(ClientMessage::LinkPreview(request)).await.0
}

/// `remove_link_preview` of message `id` by `session`.
pub async fn remove(session: &mut Session, id: MessageId) -> Result<(), ErrorCode> {
    let request = LinkPreviewRequest::RemoveLinkPreview { message_id: id };
    session.ask(ClientMessage::LinkPreview(request)).await.0
}

/// Sends `count` links of `link(n)`, by `members` in turn, the clock moved
/// a minute ahead every 5 messages of each so that F420 does not stop them.
pub async fn flood(
    previews: &Previews,
    members: &mut [Session],
    count: usize,
    link: impl Fn(usize) -> String,
) {
    let general = members[0].channel("général");
    let per_round = members.len() * 5;
    for n in 0..count {
        let member = &mut members[n % members.len()];
        member.send(general, Some(&link(n)), &[]).await.unwrap();
        if (n + 1) % per_round == 0 {
            previews.clock.advance_seconds(61);
        }
    }
}

/// `count` new members.
pub async fn members(previews: &Previews, count: usize) -> Vec<Session> {
    let mut sessions = Vec::new();
    for n in 0..count {
        sessions.push(previews.member(&format!("membre{n}")).await);
    }
    sessions
}

/// An HTML page of `title`, with `head` added in its head.
pub fn page(title: &str, head: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
         <title>{title}</title>{head}</head><body><p>corps</p></body></html>"
    )
}

/// A page whose `og:image` is `image`.
pub fn page_with_image(title: &str, image: &str) -> String {
    page(
        title,
        &format!("<meta property=\"og:image\" content=\"{image}\">"),
    )
}

/// A picture of `width` × `height` pixels in `format` (PNG, JPEG), its
/// pixels varied so that it does not compress to nothing.
pub fn picture(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
    let image = RgbImage::from_fn(width, height, |x, y| {
        let shade = ((x * 7 + y * 13) % 251) as u8;
        Rgb([shade, shade.wrapping_mul(3), shade.wrapping_add(90)])
    });
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

/// A small PNG.
pub fn png() -> Vec<u8> {
    picture(64, 48, ImageFormat::Png)
}

/// Is `message` the preview of message `id`?
pub fn is_preview_of(message: &ServerMessage, id: MessageId) -> bool {
    matches!(
        message,
        ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewAdded { message_id, .. })
            if *message_id == id
    )
}

/// The preview of message `id`, as `session` receives it.
pub async fn preview_of(session: &mut Session, id: MessageId) -> LinkPreview {
    let waited = tokio::time::timeout(PREVIEW_WAIT, session.wait_for(|m| is_preview_of(m, id)));
    let message = waited.await.expect("preview within the delay");
    let ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewAdded { preview, .. }) = message
    else {
        unreachable!()
    };
    preview
}

/// The preview of message `id`, a picture that takes long to decode on a
/// loaded machine: the delay only runs once the server has no picture left to
/// decode (its downloaded file is erased at the end, F413).
pub async fn picture_preview_of(
    previews: &Previews,
    session: &mut Session,
    id: MessageId,
) -> LinkPreview {
    let started = tokio::time::Instant::now();
    let mut working = started;
    loop {
        let wait = tokio::time::timeout(Duration::from_millis(500), session.next());
        if let Ok(ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewAdded {
            message_id,
            preview,
            ..
        })) = wait.await
            && message_id == id
        {
            return preview;
        }
        if temporary_files(previews.data.path()) > 0 {
            working = tokio::time::Instant::now();
        }
        assert!(working.elapsed() < PREVIEW_WAIT, "preview expected");
        assert!(started.elapsed() < STUCK, "decode without end");
    }
}

/// What `session` receives in `during`.
pub async fn received(session: &mut Session, during: Duration) -> Vec<ServerMessage> {
    let mut messages = Vec::new();
    let end = tokio::time::Instant::now() + during;
    while let Ok(message) = tokio::time::timeout_at(end, session.next()).await {
        messages.push(message);
    }
    messages
}

/// Waits `during`, and checks that `session` received no preview.
pub async fn no_preview(session: &mut Session, during: Duration) {
    let messages = received(session, during).await;
    let previews = messages
        .iter()
        .filter(|message| matches!(message, ServerMessage::LinkPreview(_)))
        .count();
    assert_eq!(previews, 0, "no preview expected: {messages:?}");
}

/// Identifiers of the pictures of a preview.
pub fn picture_ids(preview: &LinkPreview) -> Vec<String> {
    match preview.content() {
        PreviewContent::Page { thumbnail, .. } | PreviewContent::Video { thumbnail, .. } => {
            thumbnail.iter().map(|p| p.id.as_str().to_owned()).collect()
        }
        PreviewContent::Image { thumbnail, picture } => vec![
            thumbnail.id.as_str().to_owned(),
            picture.id.as_str().to_owned(),
        ],
    }
}

/// Files left in the temporary folder of the contents.
pub fn temporary_files(data: &Path) -> usize {
    std::fs::read_dir(data.join("files").join("tmp")).map_or(0, |entries| entries.count())
}

/// Waits until `check` holds, within `within`.
pub async fn eventually(within: Duration, check: impl Fn() -> bool) {
    let end = tokio::time::Instant::now() + within;
    while !check() {
        assert!(tokio::time::Instant::now() < end, "condition not reached");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The log of this test binary, captured whole from its first call.
pub fn log_buffer() -> Arc<std::sync::Mutex<Vec<u8>>> {
    static BUFFER: std::sync::OnceLock<Arc<std::sync::Mutex<Vec<u8>>>> = std::sync::OnceLock::new();
    BUFFER
        .get_or_init(|| {
            let buffer = Arc::new(std::sync::Mutex::new(Vec::new()));
            let writer = Arc::clone(&buffer);
            let _ = tracing_subscriber::fmt()
                .with_ansi(false)
                .with_max_level(tracing::Level::TRACE)
                .with_writer(move || Capture(Arc::clone(&writer)))
                .try_init();
            buffer
        })
        .clone()
}

/// Lines of the captured log about link previews.
pub fn preview_lines() -> Vec<String> {
    let buffer = log_buffer();
    let bytes = buffer.lock().unwrap_or_else(|e| e.into_inner()).clone();
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter(|line| line.contains("link preview"))
        .map(str::to_owned)
        .collect()
}

/// Lines of the captured log about message `id`.
pub fn lines_of(id: MessageId) -> Vec<String> {
    let tag = format!("message {},", id.get());
    preview_lines()
        .into_iter()
        .filter(|line| line.contains(&tag))
        .collect()
}

struct Capture(Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Capture {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
