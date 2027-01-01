//! Roles created, ordered and set in the "Roles" tab, against a real server
//! (F592, F593, F595): the list says what the server made of each action, and
//! its refusals are read in plain words.

#![cfg(feature = "audio")]

mod common;

use std::path::Path;
use std::sync::Arc;

use common::{app, free_port, listed_and_connected, server_with_admins, shown_server, wait};
use disvoice_client_core::Identity;
use disvoice_client_core::app::{
    AdminIntent, AdminRoleIntent, AdminTab, AdminView, AppHandle, AppView, Arrow, CheckState,
    Field, Intent, ModalView, NamedColor, RightState, RoleId, RoleRightsView, RoleSpot,
    ServerRight,
};
use tokio::sync::watch;

fn page(view: &AppView) -> Option<&AdminView> {
    match &view.modal {
        Some(ModalView::Admin(admin)) => Some(admin),
        _ => None,
    }
}

/// The roles that move, on one line: `b c>b a`, `>` before a parent that is
/// not everybody's.
fn listed(admin: &AdminView) -> String {
    let rows = admin.roles.created.iter().map(|row| {
        let parent = row.under.rsplit(": ").next().unwrap_or_default();
        match parent {
            "Tout le monde" => row.name.text.clone(),
            parent => format!("{}>{parent}", row.name.text),
        }
    });
    rows.collect::<Vec<_>>().join(" ")
}

struct Admin {
    app: AppHandle,
    views: watch::Receiver<Arc<AppView>>,
}

impl Admin {
    /// The tab open; the role a new server has, « Membre », is deleted.
    async fn open(dir: &Path, port: u16) -> Self {
        let app = app(dir).await;
        app.send(Intent::OpenAddServer);
        app.send(Intent::Edit(Field::Host, "127.0.0.1".into()));
        app.send(Intent::Edit(Field::Port, port.to_string()));
        app.send(Intent::Edit(Field::Nickname, "alice".into()));
        app.send(Intent::ConfirmAddServer);
        let mut views = app.views();
        wait(&mut views, "the server", |view| {
            listed_and_connected(view, "Chez nous") && shown_server(view).is_some()
        })
        .await;
        app.send(Intent::Admin(AdminIntent::Open));
        app.send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Roles)));
        wait(&mut views, "the tab", |view| {
            page(view).is_some_and(|page| listed(page) == "Membre")
        })
        .await;
        let mut admin = Self { app, views };
        admin.act(AdminRoleIntent::Delete(admin.role("Membre")));
        admin.reads("").await;
        admin
    }

    fn act(&self, action: AdminRoleIntent) {
        self.app.send(Intent::Admin(AdminIntent::Roles(action)));
    }

    fn create(&self, name: &str) {
        self.app.send(Intent::Edit(Field::NewRole, name.into()));
        self.act(AdminRoleIntent::Create);
    }

    fn role(&self, name: &str) -> RoleId {
        let view = self.views.borrow();
        let roles = &page(&view).expect("the page").roles;
        let mut rows = roles.top.iter().chain(&roles.created).chain(&roles.bottom);
        rows.find(|row| row.name.text == name).expect("a role").id
    }

    async fn reads(&mut self, list: &str) {
        let shown = |view: &AppView| page(view).is_some_and(|page| listed(page) == list);
        wait(&mut self.views, list, shown).await;
    }

    async fn is_told(&mut self, refusal: &str) {
        let said =
            |view: &AppView| page(view).is_some_and(|page| page.error.as_deref() == Some(refusal));
        wait(&mut self.views, refusal, said).await;
    }
}

#[tokio::test]
async fn the_server_makes_of_the_roles_what_the_tab_says() {
    let data = tempfile::tempdir().expect("temporary folder");
    let dir = tempfile::tempdir().expect("temporary folder");
    let (identity, _) = Identity::load_or_create(dir.path()).expect("identity");
    let admins = format!("admins = [\"{}\"]", identity.public_key().to_hex());
    let port = free_port();
    let server = server_with_admins(port, data.path(), &admins).await;
    let mut admin = Admin::open(dir.path(), port).await;

    // A new role takes its place at the bottom of those that move.
    admin.act(AdminRoleIntent::SetNewColor(NamedColor::Pink));
    for (name, list) in [("a", "a"), ("b", "a b"), ("c", "a b c")] {
        admin.create(name);
        admin.reads(list).await;
    }
    let [a, b, c] = ["a", "b", "c"].map(|name| admin.role(name));
    for (moved, spot, list) in [
        (a, RoleSpot::After(b), "b a c"),
        (c, RoleSpot::Before(a), "b c a"),
        (b, RoleSpot::Last, "c a b"),
        (b, RoleSpot::First, "b c a"),
    ] {
        admin.act(AdminRoleIntent::Drop(moved, spot));
        admin.reads(list).await;
    }
    admin.act(AdminRoleIntent::Push(b, Arrow::Down));
    admin.reads("c b a").await;
    admin.act(AdminRoleIntent::Push(b, Arrow::Up));
    admin.reads("b c a").await;

    // A right of the parent comes to the child, greyed.
    admin.act(AdminRoleIntent::SetParent(c, b));
    admin.reads("b c>b a").await;
    admin.act(AdminRoleIntent::OpenSettings(c));
    let right = ServerRight::ManageGifs;
    admin.act(AdminRoleIntent::SetRight(b, right, RightState::Given));
    wait(&mut admin.views, "the right of the parent", |view| {
        let settings = page(view).and_then(|page| page.roles.settings.as_ref());
        settings.is_some_and(|settings| match &settings.rights {
            RoleRightsView::Boxes(rows) => rows
                .iter()
                .any(|row| row.state == CheckState::Held("vient de b".into())),
            RoleRightsView::Fixed(_) => false,
        })
    })
    .await;
    admin.act(AdminRoleIntent::SetColor(c, NamedColor::Green));
    wait(&mut admin.views, "the colour", |view| {
        let settings = page(view).and_then(|page| page.roles.settings.as_ref());
        settings.is_some_and(|settings| settings.color == NamedColor::Green)
    })
    .await;

    // What the server refuses. The loop is not offered: another admin may have
    // just closed it.
    admin.act(AdminRoleIntent::SetParent(b, c));
    let cycle = "Rôle dont il a aussi les droits : le rôle choisi a déjà les droits de celui-ci";
    admin.is_told(cycle).await;
    // This one is refused before it leaves.
    admin.create("a");
    admin
        .is_told("Création du rôle : ce nom est déjà celui d'un autre rôle")
        .await;

    // What descends from a deleted role goes to its parent; its settings close.
    admin.act(AdminRoleIntent::OpenSettings(b));
    admin.act(AdminRoleIntent::Delete(b));
    admin.reads("c a").await;
    wait(&mut admin.views, "no settings", |view| {
        page(view).is_some_and(|page| page.roles.settings.is_none())
    })
    .await;
    admin.app.shutdown().await;
    server.shutdown().await;
}
