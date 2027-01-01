//! « Voir comme », the holders of a role and the question before a change, for a
//! member nobody has seen for long (F592, F596, F609, F610).

use super::super::OPEN_DEFAULTS;
use super::*;
use crate::app::intent::{AdminRoleIntent, AdminSeeAsIntent};
use crate::app::view::AdminView;
use disvoice_protocol::{AccessSubject, RoleId};
use disvoice_server::{Config, ServerOptions, start};

fn roles(action: AdminRoleIntent) -> Intent {
    Intent::Admin(AdminIntent::Roles(action))
}

fn role(view: &AppView, name: &str) -> Option<RoleId> {
    let roles = &admin_view(view)?.roles;
    let mut rows = roles.created.iter().chain(&roles.bottom);
    Some(rows.find(|row| row.name.text == name)?.id)
}

/// A server whose text channel is for « Membre », as on a first start.
async fn members_only(data: &Path) -> RunningServer {
    let defaults = OPEN_DEFAULTS.replacen("view = [\"Tout le monde\"]", "view = [\"Membre\"]", 1);
    assert_ne!(defaults, OPEN_DEFAULTS);
    let config = Config::from_toml(&format!(
        "name = \"Chez nous\"\nmax_users = 10\n\
         {defaults}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n\
         [[channels]]\nname = \"accueil\"\ntype = \"text\"\n"
    ))
    .expect("a valid configuration");
    let options = ServerOptions::new(config, data.to_path_buf());
    start(options).await.expect("server start")
}

impl World {
    async fn page(&mut self, what: &str, done: impl Fn(&AdminView) -> bool) -> AppView {
        let view = self
            .alice
            .wait(what, |view| admin_view(view).is_some_and(&done));
        (*view.await).clone()
    }

    /// Waits for what « Voir comme » says of the first action.
    async fn sees(&mut self, reason: &str) {
        let first = |page: &AdminView| {
            let first = page.see_as.as_ref()?.actions.first()?;
            Some(format!("{} : {}", first.name, first.reason))
        };
        let expected = format!("Voir et rejoindre : {reason}");
        self.page(reason, |page| first(page).as_ref() == Some(&expected))
            .await;
    }

    /// Waits for a question with this title, and agrees.
    async fn agrees(&mut self, title: &str) {
        let asked = |page: &AdminView| page.question.as_ref().is_some_and(|q| q.title == title);
        let view = self.page(title, asked).await;
        let question = admin_view(&view).and_then(|page| page.question.clone());
        let confirm = question.and_then(|question| question.confirm);
        self.alice.send(confirm.expect("a yes"));
    }
}

/// The holders of « Guide » are read without the "Members" tab; what its parent
/// gives is explained, then read again once it changes, here by a change that the
/// server asks about first. The role deleted, the page closes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_role_is_followed_by_see_as() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = members_only(data.path()).await;
    let mut world = World::on(server, data, 1).await;
    let view = world
        .until("the member gone", |members| members.offline.rows.len() == 1)
        .await;
    let old = members(&view).offline.rows[0].id;
    world
        .alice
        .send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Roles)));
    world
        .alice
        .send(Intent::Edit(Field::NewRole, "Guide".into()));
    world.alice.send(roles(AdminRoleIntent::Create));
    let view = world
        .alice
        .wait("the role", |view| role(view, "Guide").is_some())
        .await;
    let [guide, member, everyone] =
        ["Guide", "Membre", "Tout le monde"].map(|name| role(&view, name).expect("a role"));
    world
        .alice
        .send(roles(AdminRoleIntent::SetParent(guide, everyone)));
    world
        .alice
        .send(roles(AdminRoleIntent::OpenSettings(guide)));
    let holders = |page: &AdminView| {
        let holders = page.roles.settings.as_ref().map(|open| &open.holders);
        holders.map(|holders| (holders.names.join(" "), holders.note.clone()))
    };
    let nobody = (
        String::new(),
        Some("Personne, hors membres bannis.".to_owned()),
    );
    world
        .page("nobody", |page| holders(page).as_ref() == Some(&nobody))
        .await;
    world.act(AdminMemberIntent::GiveRole(old, guide));
    world
        .page("old1", |page| {
            holders(page) == Some(("old1".to_owned(), None))
        })
        .await;

    let subject = AccessSubject::Member { user_id: old };
    let see = AdminSeeAsIntent::Subject(subject);
    world.alice.send(Intent::Admin(AdminIntent::SeeAs(see)));
    world
        .sees("Il faut Membre, réglé pour tout le serveur.")
        .await;
    world
        .alice
        .send(roles(AdminRoleIntent::SetParent(guide, member)));
    world
        .agrees("« accueil » sera visible par plus de monde")
        .await;
    world
        .sees("Grâce à Guide, réglé pour tout le serveur.")
        .await;

    let see = AdminSeeAsIntent::Subject(AccessSubject::Role { role_id: guide });
    world.alice.send(Intent::Admin(AdminIntent::SeeAs(see)));
    world
        .sees("Grâce à Guide, réglé pour tout le serveur.")
        .await;
    world.alice.send(roles(AdminRoleIntent::Delete(guide)));
    world.agrees("Supprimer le rôle « Guide » ?").await;
    let view = world.page("the list", |page| page.see_as.is_none()).await;
    assert_eq!(role(&view, "Guide"), None);
    world.end().await;
}
