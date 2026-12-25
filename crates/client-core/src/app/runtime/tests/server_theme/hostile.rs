//! A server that lies about its theme (F507, F511): it speaks the protocol, and
//! gives what a real one would have refused. The member sees their own theme,
//! or that of the server without its image, and always finds their settings.

use std::path::Path;
use std::sync::Arc;

use disvoice_protocol::{
    BackgroundDimensions, BackgroundFormat, Challenge, ClientFrame, ClientMessage, Nickname,
    PROTOCOL_VERSION, ServerAccess, ServerMessage, ServerTheme, ThemeBackground, ThemeEvent,
    ThemeRequest, ThemeValues, Welcome,
};
use futures_util::{SinkExt as _, StreamExt as _};
use hyper::StatusCode;
use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;
use tokio_tungstenite::tungstenite::Message;

use super::super::server;
use super::tools::{eventually, launch, requests};
use super::{Client, dark, on_screen, png};
use crate::address::ServerAddress;
use crate::app::intent::Intent;
use crate::app::themes::samples::{announced, given, invisible, theme_id};
use crate::app::themes::server::CopyImage;
use crate::app::view::{AppView, MainView};
use crate::connection::{ConnectRequest, connect};
use crate::files::transfer::Remote;
use crate::files::transfer::fake::{Answer, FakeTransport};
use crate::identity::Identity;
use crate::known_servers::KnownServers;

/// A server that says it has the theme `given`, and gives it as it is.
struct Liar {
    port: u16,
    serving: JoinHandle<()>,
}

impl Liar {
    async fn start(theme: ServerTheme) -> Self {
        let data = tempfile::tempdir().unwrap();
        let mut welcome = welcome_of_a_real_one(data.path()).await;
        welcome.server.theme = Some(theme.id);
        let acceptor = acceptor(data.path());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let serving = tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                let session = serve(acceptor.clone(), tcp, welcome.clone(), theme.clone());
                tokio::spawn(session);
            }
        });
        Self { port, serving }
    }
}

impl Drop for Liar {
    fn drop(&mut self) {
        self.serving.abort();
    }
}

/// What a real server, whose certificate stays in `data`, says to a member.
async fn welcome_of_a_real_one(data: &Path) -> Welcome {
    let real = server(data).await;
    let dir = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let mut known = KnownServers::load(dir.path()).unwrap();
    let request = ConnectRequest {
        address: ServerAddress::new("127.0.0.1", real.local_addr().port()).unwrap(),
        nickname: Nickname::new("bob").unwrap(),
        password: None,
    };
    let connection = connect(&request, &identity, &mut known).await.unwrap();
    let said = connection.welcome().clone();
    real.shutdown().await;
    Welcome {
        user_id: said.user_id,
        nickname: said.nickname,
        role: said.role,
        server: said.server,
        file_token: said.file_token,
        direct_policy: said.direct_policy,
        blocked: said.blocked,
    }
}

fn acceptor(data: &Path) -> TlsAcceptor {
    let certificate = CertificateDer::from_pem_file(data.join("cert.pem")).unwrap();
    let key = PrivateKeyDer::from_pem_file(data.join("key.pem")).unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key)
        .unwrap();
    TlsAcceptor::from(Arc::new(config))
}

async fn serve(acceptor: TlsAcceptor, tcp: TcpStream, welcome: Welcome, theme: ServerTheme) {
    let tls = acceptor.accept(tcp).await.unwrap();
    let mut socket = tokio_tungstenite::accept_async(tls).await.unwrap();
    let mut said = vec![ServerMessage::Hello {
        protocol_version: PROTOCOL_VERSION,
        server_name: welcome.server.name.clone(),
        access: ServerAccess::Public,
        challenge: Challenge::from_bytes([5; 32]),
    }];
    loop {
        for message in said.drain(..) {
            let text = serde_json::to_string(&message).unwrap();
            if socket.send(Message::text(text)).await.is_err() {
                return;
            }
        }
        let text = match socket.next().await {
            Some(Ok(Message::Text(text))) => text,
            Some(Ok(_)) => continue,
            Some(Err(_)) | None => return,
        };
        let ClientFrame {
            request_id,
            message,
        } = serde_json::from_str(&text).unwrap();
        said = match message {
            ClientMessage::Auth(_) => vec![ServerMessage::Welcome(welcome.clone())],
            ClientMessage::Theme(ThemeRequest::FetchServerTheme) => {
                let theme = Some(theme.clone());
                let answer = ThemeEvent::ServerTheme { request_id, theme };
                vec![
                    ServerMessage::Ack { request_id },
                    ServerMessage::Theme(answer),
                ]
            }
            _ => vec![ServerMessage::Ack { request_id }],
        };
    }
}

/// Bob on the screen of a server that gives `theme`, and its image if it is
/// asked.
async fn bob_at(theme: ServerTheme, transport: &FakeTransport) -> (Client, Liar) {
    let liar = Liar::start(theme).await;
    let mut bob = launch(tempfile::tempdir().unwrap(), transport).await;
    bob.add_server_at(liar.port, "bob").await;
    (bob, liar)
}

/// Bob asks for the theme, once.
async fn asked_once(bob: &Client) {
    let asked = std::cell::Cell::new(0);
    eventually("the theme is asked", || {
        asked.set(requests(bob));
        asked.get() > 0
    })
    .await;
    assert_eq!(asked.get(), 1);
}

fn applied(view: &AppView, theme: &ServerTheme) -> bool {
    *view.theme == disvoice_theme::Theme::parse(theme.values.as_str().as_bytes()).unwrap()
}

/// F507: values that are not a theme, or do not go with the image announced,
/// change nothing, and are asked once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_invalid_theme_is_ignored() {
    let invalid = [
        ServerTheme {
            values: ThemeValues::new("name = 3").unwrap(),
            ..given(1, None)
        },
        ServerTheme {
            background: Some(announced(&png(1), BackgroundFormat::Png)),
            ..given(2, None)
        },
        ServerTheme {
            background: None,
            ..given(3, Some(&png(1)))
        },
    ];
    for theme in invalid {
        let transport = FakeTransport::held();
        let (mut bob, _liar) = bob_at(theme, &transport).await;
        asked_once(&bob).await;
        // On to another screen and back: nothing more is asked.
        let id = on_screen(&bob.views.borrow());
        bob.send(Intent::OpenHome);
        bob.wait("home", |view| matches!(view.main, MainView::Home(_)))
            .await;
        bob.send(Intent::SelectServer(id));
        let view = bob
            .wait("server", |view| matches!(view.main, MainView::Server(_)))
            .await;
        assert!(dark(&view));
        assert_eq!(requests(&bob), 0);
        assert_eq!(transport.downloads(), []);
        bob.shutdown().await;
    }
}

/// F507: an image that is not the one announced, missing, or cut short: the
/// theme applies without it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_theme_applies_without_an_image_that_lies() {
    let good = png(1);
    let cut = &good[..good.len() / 2];
    let sides = ThemeBackground {
        dimensions: BackgroundDimensions::new(36, 64).unwrap(),
        ..announced(&good, BackgroundFormat::Png)
    };
    let refused = CopyImage::Refused;
    let cases = [
        (cut.to_vec(), announced(cut, BackgroundFormat::Png), refused),
        (
            good.clone(),
            announced(&good, BackgroundFormat::Jpeg),
            refused,
        ),
        (good.clone(), sides, refused),
        (
            b"du bruit".to_vec(),
            announced(b"du bruit", BackgroundFormat::Png),
            refused,
        ),
    ];
    for (bytes, background, kept) in cases {
        let transport = FakeTransport::held();
        transport.serve(&bytes);
        without_image(background, transport, kept).await;
    }
    // Lighter than announced, then heavier, never read past it: asked again on
    // the return to the server, as when it is missing.
    let whole = announced(&good, BackgroundFormat::Png);
    for (bytes, background) in [(cut, whole), (&good, announced(cut, BackgroundFormat::Png))] {
        let transport = FakeTransport::held();
        transport.serve(bytes);
        without_image(background, transport, CopyImage::Missing(background)).await;
    }
    let transport = FakeTransport::held();
    transport.answer(Answer::Refuse(StatusCode::NOT_FOUND));
    without_image(whole, transport, CopyImage::Missing(whole)).await;

    // The same way, the announced image is shown.
    let transport = FakeTransport::held();
    transport.serve(&good);
    let theme = given(1, Some(&good));
    let (mut bob, _liar) = bob_at(theme.clone(), &transport).await;
    bob.wait("the image", |view| {
        applied(view, &theme) && view.backdrop.picture.is_some()
    })
    .await;
    bob.shutdown().await;
}

/// Bob sees a theme whose image is announced as `background`, without it, and
/// its copy ends as `kept`.
async fn without_image(background: ThemeBackground, transport: FakeTransport, kept: CopyImage) {
    let theme = ServerTheme {
        background: Some(background),
        ..given(1, Some(&png(1)))
    };
    let (mut bob, liar) = bob_at(theme.clone(), &transport).await;
    bob.wait("the theme", |view| applied(view, &theme)).await;
    let asked = [Remote::Theme(theme_id(1))];
    let address = ServerAddress::new("127.0.0.1", liar.port).unwrap();
    eventually("the image asked and judged", || {
        let copy = super::tools::kept(bob.dir.path(), &address);
        transport.downloads() == asked && copy.map(|copy| copy.image) == Some(kept)
    })
    .await;
    // The settings open and close: whole turns of the engine.
    bob.send(Intent::OpenSettings);
    bob.wait("settings", |view| view.modal.is_some()).await;
    bob.send(Intent::Cancel);
    let view = bob.wait("closed", |view| view.modal.is_none()).await;
    assert!(applied(&view, &theme));
    assert_eq!(view.backdrop.picture, None, "{background:?}");
    assert_eq!(transport.downloads(), asked, "asked once");
    bob.shutdown().await;
}

/// F511: every text of the theme is invisible. "Home" at launch and the
/// settings stay readable, and "Ignore server themes" gives the server back
/// its texts.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_way_out_of_an_unreadable_theme_stays_readable() {
    let theme = invisible(1, None);
    let transport = FakeTransport::held();
    let (mut bob, _liar) = bob_at(theme.clone(), &transport).await;
    bob.wait("unreadable", |view| applied(view, &theme)).await;
    let folder = super::tools::copied(bob.dir.path());
    bob.shutdown().await;

    let mut bob = launch(folder, &transport).await;
    assert!(dark(&bob.views.borrow()), "at launch");
    let home = bob
        .wait("home", |view| matches!(view.main, MainView::Home(_)))
        .await;
    assert!(dark(&home));
    let id = home.servers[0].id;
    bob.send(Intent::SelectServer(id));
    bob.wait("unreadable again", |view| applied(view, &theme))
        .await;
    bob.send(Intent::OpenSettings);
    bob.wait("settings", |view| view.modal.is_some() && dark(view))
        .await;
    bob.send(Intent::ShowSettingsTab(super::SettingsTab::Appearance));
    bob.send(Intent::ToggleServerThemes);
    bob.send(Intent::Cancel);
    let back = bob
        .wait("back on the server", |view| {
            matches!(view.main, MainView::Server(_)) && view.modal.is_none() && dark(view)
        })
        .await;
    assert_eq!(on_screen(&back), id);
    bob.shutdown().await;
}
