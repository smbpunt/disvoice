//! The theme of a server end to end (F507 to F511), against a real server: an
//! admin gives themes, a member sees them, keeps them, and ignores them. What a
//! server that lies gives is in [`hostile`], and the admin menu in [`import`].

mod hostile;
mod import;
mod tools;

use std::path::Path;

use disvoice_server::RunningServer;
use disvoice_theme::{BuiltIn, Theme};
use tempfile::TempDir;

use super::{Client, server, shown};
use crate::address::ServerAddress;
use crate::app::intent::{Intent, SettingsTab};
use crate::app::interface_prefs::{InterfacePrefs, ServerThemes};
use crate::app::themes::samples::{SIDES, plain_png, theme};
use crate::app::themes::server::disk;
use crate::app::view::{AppView, MainView};
use crate::files::transfer::Remote;
use crate::servers::ServerId;
use tools::{Admin, Spy, copied, eventually, kept, launch, requests};

fn png(shade: u8) -> Vec<u8> {
    plain_png(SIDES.0, SIDES.1, [shade, 20, 30])
}

fn dark(view: &AppView) -> bool {
    *view.theme == BuiltIn::Dark.theme().unwrap() && view.backdrop.picture.is_none()
}

/// The theme of this name applies.
fn named(view: &AppView, name: &str) -> bool {
    *view.theme == Theme::parse(theme(name, None).as_bytes()).unwrap() || {
        let pictured = theme(name, Some("fond.png"));
        *view.theme == Theme::parse(pictured.as_bytes()).unwrap()
    }
}

/// So does this image.
fn with_image(view: &AppView, name: &str, bytes: &[u8]) -> bool {
    let picture = view.backdrop.picture.as_ref();
    named(view, name) && picture.is_some_and(|picture| picture.bytes() == bytes)
}

fn on_screen(view: &AppView) -> ServerId {
    shown(view).expect("server displayed").id
}

fn copies(dir: &Path) -> usize {
    std::fs::read_dir(dir.join(disk::FOLDER)).map_or(0, Iterator::count)
}

fn address(server: &RunningServer) -> ServerAddress {
    ServerAddress::new("127.0.0.1", server.local_addr().port()).unwrap()
}

/// F508, F509, F511: the member sees the theme of the server and its image,
/// then a change without restarting; "Home" and the settings keep theirs, and
/// no image is asked for a server that is not on screen.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_member_sees_the_theme_of_a_server_change() {
    let data = tempfile::tempdir().unwrap();
    let server = server(data.path()).await;
    let mut admin = Admin::connect(&server).await;
    let (image, other) = (png(1), png(2));
    let pictured = |name| theme(name, Some("fond.png"));
    let first = admin.give(&pictured("Alpha"), Some(&image)).await;

    let spy = Spy::default();
    let mut bob = launch(tempfile::tempdir().unwrap(), &spy).await;
    bob.add_server(&server, "bob").await;
    let shown = bob
        .wait("the theme and its image", |view| {
            with_image(view, "Alpha", &image)
        })
        .await;
    assert_eq!(spy.downloads(), [Remote::Theme(first)]);

    let (address, folder) = (address(&server), bob.dir.path().to_path_buf());
    let has = |theme| kept(&folder, &address).is_some_and(|copy| copy.id() == theme);
    bob.send(Intent::OpenSettings);
    bob.wait("settings", |view| view.modal.is_some() && dark(view))
        .await;
    let second = admin.give(&theme("Beta", None), None).await;
    eventually("change received", || has(second)).await;
    assert!(dark(&bob.views.borrow()), "through a live change");
    bob.send(Intent::Cancel);
    bob.wait("changed live", |view| named(view, "Beta")).await;

    bob.send(Intent::OpenHome);
    bob.wait("home", |view| {
        matches!(view.main, MainView::Home(_)) && dark(view)
    })
    .await;
    let third = admin.give(&pictured("Gamma"), Some(&other)).await;
    eventually("values received", || has(third)).await;
    assert_eq!(spy.downloads(), [Remote::Theme(first)], "not on screen");
    bob.send(Intent::SelectServer(on_screen(&shown)));
    bob.wait("the new image", |view| with_image(view, "Gamma", &other))
        .await;
    assert_eq!(spy.downloads(), [first, third].map(Remote::Theme));
    bob.shutdown().await;
    admin.leave().await;
    server.shutdown().await;
}

/// F509: the copy needs neither request nor download at the next launch, and
/// is there with the server down, with its image from the first screen;
/// forgotten, the server takes it along.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_kept_theme_needs_nothing_from_the_server() {
    let data = tempfile::tempdir().unwrap();
    let server = server(data.path()).await;
    let mut admin = Admin::connect(&server).await;
    let image = png(1);
    let whole = |view: &AppView| with_image(view, "Alpha", &image);
    let pictured = theme("Alpha", Some("fond.png"));
    admin.give(&pictured, Some(&image)).await;
    let mut bob = launch(tempfile::tempdir().unwrap(), &Spy::default()).await;
    bob.add_server(&server, "bob").await;
    bob.wait("the theme and its image", whole).await;
    let folder = copied(bob.dir.path());
    bob.shutdown().await;

    let spy = Spy::default();
    let mut bob = launch(folder, &spy).await;
    let home = bob.wait("listed", |view| view.servers.len() == 1).await;
    assert!(dark(&home));
    bob.send(Intent::SelectServer(home.servers[0].id));
    let opened = bob.wait("on screen", |view| shown(view).is_some()).await;
    assert!(whole(&opened), "at once");
    assert_eq!((requests(&bob), spy.downloads()), (0, vec![]));
    let folder = copied(bob.dir.path());
    bob.shutdown().await;

    admin.leave().await;
    server.shutdown().await;
    let mut bob = launch(folder, &spy).await;
    let home = bob.wait("listed", |view| view.servers.len() == 1).await;
    let id = home.servers[0].id;
    bob.send(Intent::SelectServer(id));
    bob.wait("out of line", whole).await;
    assert_eq!(copies(bob.dir.path()), 1);
    bob.send(Intent::RemoveServer(id));
    bob.send(Intent::ConfirmRemoveServer);
    bob.wait("forgotten", |view| view.servers.is_empty() && dark(view))
        .await;
    assert_eq!(copies(bob.dir.path()), 0);
    bob.shutdown().await;
}

/// F506, F509: a theme removed leaves the screen and the folder of the member
/// at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_removed_theme_leaves_the_member() {
    let data = tempfile::tempdir().unwrap();
    let server = server(data.path()).await;
    let mut admin = Admin::connect(&server).await;
    let mut bob = launch(tempfile::tempdir().unwrap(), &Spy::default()).await;
    bob.add_server(&server, "bob").await;
    assert!(dark(&bob.views.borrow()), "none yet");
    admin.give(&theme("Alpha", None), None).await;
    bob.wait("first theme", |view| named(view, "Alpha")).await;
    assert_eq!(copies(bob.dir.path()), 1);
    admin.remove().await;
    bob.wait("removed", dark).await;
    assert_eq!(copies(bob.dir.path()), 0);
    bob.shutdown().await;
    admin.leave().await;
    server.shutdown().await;
}

/// F510: "Ignore server themes" ticked, nothing is asked nor downloaded, at the
/// connection as after a change; unticked, the theme and its image come
/// without another launch.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ignored_themes_are_not_downloaded() {
    let data = tempfile::tempdir().unwrap();
    let server = server(data.path()).await;
    let mut admin = Admin::connect(&server).await;
    let image = png(1);
    let pictured = theme("Alpha", Some("fond.png"));
    admin.give(&pictured, Some(&image)).await;

    let dir = tempfile::tempdir().unwrap();
    ignoring(&dir);
    let spy = Spy::default();
    let mut bob = launch(dir, &spy).await;
    bob.add_server(&server, "bob").await;
    let last = admin.give(&pictured, Some(&image)).await;
    // The change went through: the message sent after it is there.
    admin.say("voilà").await;
    bob.wait("message after the change", |view| said(view, "voilà"))
        .await;
    assert!(dark(&bob.views.borrow()));
    assert_eq!(requests(&bob), 0);
    assert_eq!((spy.downloads(), copies(bob.dir.path())), (vec![], 0));

    bob.send(Intent::OpenSettings);
    bob.send(Intent::ShowSettingsTab(SettingsTab::Appearance));
    bob.send(Intent::ToggleServerThemes);
    bob.send(Intent::Cancel);
    bob.wait("the theme is back", |view| {
        with_image(view, "Alpha", &image)
    })
    .await;
    assert_eq!(requests(&bob), 1);
    assert_eq!(spy.downloads(), [Remote::Theme(last)]);
    bob.shutdown().await;
    admin.leave().await;
    server.shutdown().await;
}

/// A client folder where the themes of the servers are ignored.
fn ignoring(dir: &TempDir) {
    let prefs = InterfacePrefs {
        server_themes: ServerThemes::Ignored,
        ..InterfacePrefs::default()
    };
    prefs.save(dir.path()).unwrap();
}

/// This message is in the chat on screen.
fn said(view: &AppView, text: &str) -> bool {
    let chat = shown(view).and_then(|server| server.chat());
    chat.is_some_and(|chat| format!("{:?}", chat.messages).contains(text))
}
