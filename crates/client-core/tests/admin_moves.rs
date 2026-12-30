//! Channels and categories moved in the "Channels" tab, against a real server
//! (F581): each drop, and each arrow, puts the row where the list said.

#![cfg(feature = "audio")]

mod common;

use std::path::Path;
use std::sync::Arc;

use common::{app, free_port, listed_and_connected, server_with_admins, shown_server, wait};
use disvoice_client_core::Identity;
use disvoice_client_core::app::{
    AdminChannelIntent, AdminChannelsView, AdminIntent, AdminTab, AdminTarget, AppHandle, AppView,
    Arrow, Field, Intent, ModalView, PlaceSpot,
};
use tokio::sync::watch;

/// The tab, once it is open.
fn tab(view: &AppView) -> Option<&AdminChannelsView> {
    match &view.modal {
        Some(ModalView::Admin(admin)) => Some(&admin.channels),
        _ => None,
    }
}

/// The list on one line: `accueil | Général: discussion salon | Vide:`.
fn listed(view: &AdminChannelsView) -> String {
    let groups = view.groups.iter().map(|group| {
        let category = group.category.as_ref();
        let category = category.map(|category| format!("{}:", category.name.text));
        let channels = group.channels.iter().map(|row| row.name.text.clone());
        let words: Vec<_> = category.into_iter().chain(channels).collect();
        words.join(" ")
    });
    groups.collect::<Vec<_>>().join(" | ")
}

/// The category or the channel of this name.
fn named(view: &AdminChannelsView, name: &str) -> AdminTarget {
    let categories = view
        .groups
        .iter()
        .filter_map(|group| group.category.as_ref());
    let categories = categories.map(|row| (&row.name.text, AdminTarget::Category(row.id)));
    let channels = view.groups.iter().flat_map(|group| &group.channels);
    let channels = channels.map(|row| (&row.name.text, AdminTarget::Channel(row.id)));
    let mut all = categories.chain(channels);
    all.find(|(text, _)| *text == name).expect("a row").1
}

/// The administration page of an admin, and the screens.
struct Admin {
    app: AppHandle,
    views: watch::Receiver<Arc<AppView>>,
}

impl Admin {
    /// The page open on: `accueil | Général: discussion salon c d | Vide:`.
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
        app.send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Channels)));
        let mut admin = Self { app, views };
        admin.reads("accueil | Général: discussion salon").await;
        let AdminTarget::Category(general) = admin.target("Général") else {
            panic!("a category");
        };
        admin.act(AdminChannelIntent::SetNewChannelCategory(Some(general)));
        for (name, list) in [
            ("c", "accueil | Général: discussion salon c"),
            ("d", "accueil | Général: discussion salon c d"),
        ] {
            admin.app.send(Intent::Edit(Field::NewChannel, name.into()));
            admin.act(AdminChannelIntent::CreateChannel);
            admin.reads(list).await;
        }
        admin.act(AdminChannelIntent::NewCategory);
        let name = Intent::Edit(Field::NewCategory, "Vide".into());
        admin.app.send(name);
        admin.act(AdminChannelIntent::CreateCategory);
        let list = "accueil | Général: discussion salon c d | Vide:";
        admin.reads(list).await;
        admin
    }

    fn act(&self, action: AdminChannelIntent) {
        self.app.send(Intent::Admin(AdminIntent::Channels(action)));
    }

    fn target(&self, name: &str) -> AdminTarget {
        named(tab(&self.views.borrow()).expect("the tab"), name)
    }

    /// Waits for this list, given by the server.
    async fn reads(&mut self, list: &str) {
        let shown = |view: &AppView| tab(view).is_some_and(|tab| listed(tab) == list);
        wait(&mut self.views, list, shown).await;
    }

    async fn drop_at(&mut self, moved: &str, spot: PlaceSpot, list: &str) {
        self.act(AdminChannelIntent::Drop(self.target(moved), spot));
        self.reads(list).await;
    }

    async fn push(&mut self, moved: &str, arrow: Arrow, list: &str) {
        self.act(AdminChannelIntent::Push(self.target(moved), arrow));
        self.reads(list).await;
    }
}

#[tokio::test]
async fn the_server_puts_each_row_where_the_list_said() {
    use PlaceSpot::{After, Before, First, Last};
    let data = tempfile::tempdir().expect("temporary folder");
    let dir = tempfile::tempdir().expect("temporary folder");
    let (identity, _) = Identity::load_or_create(dir.path()).expect("identity");
    let admins = format!("admins = [\"{}\"]", identity.public_key().to_hex());
    let port = free_port();
    let server = server_with_admins(port, data.path(), &admins).await;
    let mut admin = Admin::open(dir.path(), port).await;
    let [salon, c, d, general, empty] =
        ["salon", "c", "d", "Général", "Vide"].map(|name| admin.target(name));

    for (moved, spot, list) in [
        // Down in the same category, after then before a row; then up.
        (
            "discussion",
            After(salon),
            "accueil | Général: salon discussion c d | Vide:",
        ),
        (
            "salon",
            Before(d),
            "accueil | Général: discussion c salon d | Vide:",
        ),
        (
            "d",
            Before(c),
            "accueil | Général: discussion d c salon | Vide:",
        ),
        // To an empty category, then to the end of another one.
        (
            "discussion",
            After(empty),
            "accueil | Général: d c salon | Vide: discussion",
        ),
        (
            "discussion",
            Before(empty),
            "accueil | Général: d c salon discussion | Vide:",
        ),
        // Out of any category, after then before what is there.
        (
            "c",
            Before(general),
            "accueil c | Général: d salon discussion | Vide:",
        ),
        (
            "d",
            First,
            "d accueil c | Général: salon discussion | Vide:",
        ),
        // A whole category, down then up.
        (
            "Général",
            Last,
            "d accueil c | Vide: | Général: salon discussion",
        ),
        (
            "Général",
            Before(empty),
            "d accueil c | Général: salon discussion | Vide:",
        ),
    ] {
        admin.drop_at(moved, spot, list).await;
    }
    for (moved, arrow, list) in [
        (
            "salon",
            Arrow::Down,
            "d accueil c | Général: discussion salon | Vide:",
        ),
        (
            "salon",
            Arrow::Down,
            "d accueil c | Général: discussion | Vide: salon",
        ),
        (
            "salon",
            Arrow::Up,
            "d accueil c | Général: discussion salon | Vide:",
        ),
        (
            "c",
            Arrow::Down,
            "d accueil | Général: c discussion salon | Vide:",
        ),
        (
            "Vide",
            Arrow::Up,
            "d accueil | Vide: | Général: c discussion salon",
        ),
    ] {
        admin.push(moved, arrow, list).await;
    }
    admin.app.shutdown().await;
    server.shutdown().await;
}
