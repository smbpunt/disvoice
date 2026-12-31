//! Changes of the theme of the server that cross each other, against a real
//! server (T198, F506, F507): two admins at once, an import and a removal, a
//! newcomer, a download under way. Whatever the crossing, the last theme a
//! session heard of is the one it reads, and the disk holds one image at
//! most.

mod common;
mod files_common;
mod raw_common;
mod server_theme_common;
mod support;

use std::net::SocketAddr;

use common::{Client, config_with_admin, start_server};
use disvoice_client_core::Role;
use disvoice_protocol::{ErrorCode, MAX_THEME_BACKGROUND_BYTES, ThemeId};
use files_common::{Session, bearer, stored_files};
use server_theme_common::{
    assert_theme, bare, changes, download, fetch_after, give, heavy_png, pictured, png, remove,
    send, set,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// What a session heard of the theme: the one of its `welcome`, then every
/// one announced.
struct Listener {
    session: Session,
    heard: Vec<Option<ThemeId>>,
}

impl Listener {
    fn new(session: Session) -> Self {
        let heard = vec![session.server.theme];
        Self { session, heard }
    }

    /// Reads the theme once every change is over: the last one heard,
    /// exactly.
    async fn read(&mut self) -> Option<ThemeId> {
        let read = self.fetch().await;
        assert_eq!(Some(&read), self.heard.last(), "the last one heard");
        read
    }

    /// Reads the theme during a change: the last one heard, or one written
    /// and not announced yet, never one already replaced. Identifiers never
    /// come back, so an older one is recognised; no theme may be new again.
    async fn read_during_a_change(&mut self) {
        let read = self.fetch().await;
        let (last, older) = self.heard.split_last().expect("a first one");
        let stale = read.is_some() && read != *last && older.contains(&read);
        assert!(!stale, "{read:?} was replaced by {last:?}");
    }

    async fn fetch(&mut self) -> Option<ThemeId> {
        let (theme, before) = fetch_after(&mut self.session).await;
        self.heard.extend(changes(&before));
        theme.map(|theme| theme.id)
    }
}

/// `root` and `alice`, both admins, and `bob`, a member.
async fn trio(server: SocketAddr, admin: &Client) -> [Listener; 3] {
    let mut root = Session::open(server, admin, "root").await;
    let alice = Session::open(server, &Client::new(), "alice").await;
    let bob = Session::open(server, &Client::new(), "bob").await;
    let (user_id, role) = (alice.user_id, Role::Admin);
    let promote = common::roles::set_role(user_id, role);
    assert_eq!(root.ask(promote).await.0, Ok(()));
    [root, alice, bob].map(Listener::new)
}

/// F506: two imports at once, both accepted, while a member reads: every
/// session ends on the theme stored.
#[tokio::test(flavor = "multi_thread")]
async fn two_imports_at_once_end_on_the_stored_theme() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let [mut root, mut alice, mut bob] = trio(server.local_addr(), &admin).await;
    let (first, second) = (bare("Braise"), bare("Givre"));
    for _ in 0..25 {
        let ((mine, heard), (other, told), _) = tokio::join!(
            set(&mut root.session, &first, None),
            set(&mut alice.session, &second, None),
            bob.read_during_a_change(),
        );
        assert_eq!((mine, other), (Ok(()), Ok(())));
        root.heard.extend(changes(&heard));
        alice.heard.extend(changes(&told));
        let stored = bob.read().await;
        assert!(stored.is_some());
        assert_eq!(root.read().await, stored);
        assert_eq!(alice.read().await, stored);
    }
    server.shutdown().await;
}

/// F506, F512: an import and a removal at once: one theme whole, or none,
/// and never an image left behind.
#[tokio::test(flavor = "multi_thread")]
async fn an_import_and_a_removal_at_once_leave_one_or_nothing() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let [mut root, mut alice, mut bob] = trio(address, &admin).await;
    let values = pictured("Braise");
    for shade in 0..15 {
        let image = png(shade);
        let upload = send(&mut root.session, address, &image).await;
        let ((given, _), (removed, _), _) = tokio::join!(
            set(&mut root.session, &values, Some(upload)),
            remove(&mut alice.session),
            bob.read_during_a_change(),
        );
        assert_eq!(given, Ok(()));
        assert!(matches!(removed, Ok(()) | Err(ErrorCode::NotFound)));
        match bob.read().await {
            Some(id) => {
                let theme = (id, values.as_str());
                assert_theme(&mut bob.session, address, theme, Some(&image)).await;
                assert_eq!(stored_files(data.path()), 1);
            }
            None => assert_eq!(stored_files(data.path()), 0),
        }
    }
    server.shutdown().await;
}

/// F506: a session that opens during a change hears of it, in its `welcome`
/// or after.
#[tokio::test(flavor = "multi_thread")]
async fn a_newcomer_misses_no_change() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let values = bare("Braise");
    for turn in 0..12 {
        let (newcomer, nickname) = (Client::new(), format!("bob{turn}"));
        let ((answer, _), session) = tokio::join!(
            set(&mut root, &values, None),
            Session::open(address, &newcomer, &nickname),
        );
        assert_eq!(answer, Ok(()));
        let stored = fetch_after(&mut root).await.0.unwrap().id;
        assert_eq!(Listener::new(session).read().await, Some(stored));
    }
    server.shutdown().await;
}

/// F512: a theme replaced while its image is being downloaded: the download
/// goes to its end, whole; the file is gone and the old address too.
#[tokio::test]
async fn a_download_under_way_goes_to_its_end() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let most = usize::try_from(MAX_THEME_BACKGROUND_BYTES).unwrap();
    let image = heavy_png(most, 1);
    let old = give(&mut root, address, "Braise", Some(&image)).await;

    let mut downloads = Vec::new();
    // A session has 4 transfers at once.
    for _ in 0..3 {
        let mut stream = raw_common::tls(address).await;
        let token = bearer(Some(&root.token));
        let request =
            format!("GET /themes/{old} HTTP/1.1\r\nHost: x\r\n{token}Connection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).await.unwrap();
        stream.flush().await.unwrap();
        let mut read = vec![0; 1_024];
        stream.read_exact(&mut read).await.unwrap();
        downloads.push((stream, read));
    }
    let new = give(&mut root, address, "Givre", Some(&png(2))).await;
    assert_eq!(stored_files(data.path()), 1);
    for (mut stream, mut read) in downloads {
        // The server may close without a TLS farewell.
        let _ = stream.read_to_end(&mut read).await;
        assert!(read.starts_with(b"HTTP/1.1 200"));
        assert!(read.ends_with(&image), "whole");
    }
    for (id, status) in [(old, 404), (new, 200)] {
        let served = download(address, Some(&root.token), id).await;
        assert_eq!(served.status, status);
    }
    server.shutdown().await;
}
