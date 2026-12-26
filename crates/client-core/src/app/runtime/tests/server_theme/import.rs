//! An admin gives a theme to their server from the admin menu (F506, F507,
//! F512), against a real server: with an image, another in its place, then
//! none, while a member connected all along sees each change.

use std::path::Path;

use disvoice_theme::BuiltIn;

use super::super::admin::{admin_view, redeem};
use super::super::{Client, server};
use super::tools::{Spy, launch};
use super::{dark, on_screen};
use crate::app::intent::{AdminIntent, AdminTab, Intent, ServerThemeIntent};
use crate::app::themes::samples::write;
use crate::app::view::{AdminThemeView, AppView, ThemeNoticeTone};

fn tab(view: &AppView) -> Option<&AdminThemeView> {
    admin_view(view)?.theme.as_ref()
}

/// The question or the report on screen contains this.
fn says(view: &AppView, text: &str) -> bool {
    let notice = tab(view).and_then(|tab| tab.notice.as_ref());
    notice.is_some_and(|notice| notice.text.contains(text))
}

/// This theme applies, with an image or not.
fn applies(view: &AppView, name: &str, image: bool) -> bool {
    view.theme.name.as_str() == name && view.backdrop.picture.is_some() == image
}

/// Chooses the file, reads what is said of it, then "Give to the server".
async fn give(admin: &mut Client, file: &Path, name: &str) {
    let server = on_screen(&admin.views.borrow());
    let choose = ServerThemeIntent::Choose(server, file.to_owned());
    admin.send(Intent::ServerTheme(choose));
    let offered = admin
        .wait("the question", |view| {
            says(view, "Donner «") && says(view, name)
        })
        .await;
    assert_ne!(offered.theme.name.as_str(), name, "nothing is given yet");
    admin.send(Intent::ServerTheme(ServerThemeIntent::Send));
    admin
        .wait("given", |view| says(view, "est maintenant le thème"))
        .await;
}

/// F506, F507, F512: the image is sent, the theme is replaced then removed;
/// the admin and the member see it live, neither having connected again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_admin_gives_replaces_and_removes_a_theme() {
    let data = tempfile::tempdir().unwrap();
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut admin = launch(tempfile::tempdir().unwrap(), &Spy::default()).await;
    admin.add_server(&server, "alice").await;
    redeem(&mut admin, &token.to_hex()).await;
    let mut bob = launch(tempfile::tempdir().unwrap(), &Spy::default()).await;
    bob.add_server(&server, "bob").await;
    assert!(dark(&bob.views.borrow()));

    admin.send(Intent::Admin(AdminIntent::Open));
    admin.send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Theme)));
    admin
        .wait("theme tab", |view| {
            tab(view).is_some_and(|tab| tab.remove.is_none())
        })
        .await;
    let files = tempfile::tempdir().unwrap();
    let first = write(files.path(), "Alpha", Some("fond.png"));
    give(&mut admin, &first, "Alpha").await;
    for client in [&mut admin, &mut bob] {
        client
            .wait("the theme and its image", |view| {
                applies(view, "Alpha", true)
            })
            .await;
    }

    let second = write(files.path(), "Beta", None);
    give(&mut admin, &second, "Beta").await;
    for client in [&mut admin, &mut bob] {
        client
            .wait("the other theme", |view| applies(view, "Beta", false))
            .await;
    }

    admin.send(Intent::ServerTheme(ServerThemeIntent::Remove));
    admin
        .wait("the question", |view| says(view, "Retirer « Beta »"))
        .await;
    admin.send(Intent::ServerTheme(ServerThemeIntent::ConfirmRemove));
    for client in [&mut admin, &mut bob] {
        client.wait("removed", dark).await;
    }
    admin
        .wait("no theme any more", |view| {
            tab(view).is_some_and(|tab| tab.remove.is_none() && tab.notice.is_none())
        })
        .await;
    bob.shutdown().await;
    admin.shutdown().await;
    server.shutdown().await;
}

/// F500, F507: a refused file is said in the tab, and the server keeps its
/// theme.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_file_changes_nothing_at_the_server() {
    let data = tempfile::tempdir().unwrap();
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut admin = launch(tempfile::tempdir().unwrap(), &Spy::default()).await;
    admin.add_server(&server, "alice").await;
    redeem(&mut admin, &token.to_hex()).await;
    admin.send(Intent::Admin(AdminIntent::Open));
    admin.send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Theme)));
    let files = tempfile::tempdir().unwrap();
    let first = write(files.path(), "Alpha", None);
    give(&mut admin, &first, "Alpha").await;
    // Accepted first, then announced and fetched: the refusal of a file, read
    // on the spot, could come in between.
    admin
        .wait("the theme", |view| applies(view, "Alpha", false))
        .await;

    let bad = files.path().join("faux.toml");
    std::fs::write(&bad, BuiltIn::Neon.source().replace("name = ", "nom = ")).unwrap();
    let id = on_screen(&admin.views.borrow());
    let choose = ServerThemeIntent::Choose(id, bad);
    admin.send(Intent::ServerTheme(choose));
    let refused = admin
        .wait("refused", |view| {
            let notice = tab(view).and_then(|tab| tab.notice.as_ref());
            notice.is_some_and(|notice| notice.tone == ThemeNoticeTone::Failure)
        })
        .await;
    let notice = tab(&refused).and_then(|tab| tab.notice.as_ref()).unwrap();
    assert!(notice.accept.is_none() && !notice.lines.is_empty());
    assert!(applies(&refused, "Alpha", false));
    admin.shutdown().await;
    server.shutdown().await;
}
