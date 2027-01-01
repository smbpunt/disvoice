//! "Members" tab of the administration end to end, against a real server
//! (F584 to F586): the pages, a ban and its end, a rename and a role of
//! someone offline, an invisible member.

use std::path::Path;
use std::time::Duration;

use disvoice_protocol::Status;
use tempfile::TempDir;

use super::admin::{admin_view, redeem, set_admin};
use super::presence::choose;
use super::{Client, RunningServer, channel, server};
use crate::app::arming::ArmTarget;
use crate::app::intent::{
    AdminIntent, AdminMemberIntent, AdminTab, BanChoice, Field, GestureIntent, Intent,
};
use crate::app::view::{ActionView, AdminMemberView, AdminMembersView, AppView, BannedView};
use crate::servers::ServerId;
use crate::state::Role;

mod roles;
mod see_as;

/// Alice, admin, and Bob, on the same server with `gone` members that nobody
/// has seen since the first of January 2024.
struct World {
    alice: Client,
    bob: Client,
    server: RunningServer,
    _data: TempDir,
}

/// Members « old1 » to « old{count} », each seen a minute after the one
/// before.
fn seed(data: &Path, count: u32) {
    let mut sql = String::from("BEGIN;");
    for n in 1..=count {
        let seen = 1_704_067_200_000_i64 + i64::from(n) * 60_000;
        sql += &format!(
            "INSERT INTO users (public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (X'{n:064x}', 'old{n}', 'old{n}', 0, {seen});"
        );
    }
    let file = rusqlite::Connection::open(data.join("disvoice.sqlite")).expect("database");
    file.execute_batch(&(sql + "COMMIT;"))
        .expect("members added");
}

impl World {
    async fn new(gone: u32) -> Self {
        let data = tempfile::tempdir().expect("temporary folder");
        let server = server(data.path()).await;
        Self::on(server, data, gone).await
    }

    async fn on(server: RunningServer, data: TempDir, gone: u32) -> Self {
        seed(data.path(), gone);
        let mut alice = Client::launch().await;
        alice.add_server(&server, "alice").await;
        let token = server.admin_token().expect("first-start token");
        redeem(&mut alice, &token.to_hex()).await;
        let mut bob = Client::launch().await;
        bob.add_server(&server, "bob").await;
        alice.send(Intent::Admin(AdminIntent::Open));
        alice.send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Members)));
        Self {
            alice,
            bob,
            server,
            _data: data,
        }
    }

    async fn until(&mut self, what: &str, done: impl Fn(&AdminMembersView) -> bool) -> AppView {
        let view = self.alice.wait(what, |view| {
            admin_view(view).is_some_and(|admin| done(&admin.members))
        });
        (*view.await).clone()
    }

    fn act(&self, action: AdminMemberIntent) {
        self.alice.send(Intent::Admin(AdminIntent::Members(action)));
    }

    async fn end(self) {
        self.alice.shutdown().await;
        self.bob.shutdown().await;
        self.server.shutdown().await;
    }
}

fn members(view: &AppView) -> &AdminMembersView {
    &admin_view(view).expect("the administration").members
}

fn names(rows: &[AdminMemberView]) -> Vec<&str> {
    rows.iter().map(|row| row.name.text.as_str()).collect()
}

/// The first offline member, if it is this one.
fn first_offline<'a>(members: &'a AdminMembersView, name: &str) -> Option<&'a AdminMemberView> {
    let first = members.offline.rows.first();
    first.filter(|row| row.name.text == name)
}

fn banned(members: &AdminMembersView) -> &[BannedView] {
    members.banned.as_ref().map_or(&[], |group| &group.rows)
}

fn press(client: &Client, action: Option<&ActionView>) {
    client.send(action.expect("a button").intent.clone());
}

/// F584: fifty at a time, last gone first; an arrival and a departure while
/// the pages are shown leave neither hole nor duplicate, and the search looks
/// in every page.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_pages_follow_the_server() {
    let mut world = World::new(120).await;
    let view = world
        .until("the first page", |members| {
            members.offline.title == "Hors ligne · 120" && members.online.rows.len() == 2
        })
        .await;
    let offline = &members(&view).offline;
    assert_eq!(offline.rows.len(), 50);
    assert_eq!(offline.rows[0].name.text, "old120");
    let seen = offline.rows[0].seen.as_deref().expect("a date");
    assert!(seen.starts_with("il y a "), "{seen}");
    press(&world.alice, offline.more.as_ref());
    let view = world
        .until("the second page", |members| {
            members.offline.rows.len() == 100
        })
        .await;
    // Bob leaves: first of the group, which has one more.
    let mut online = members(&view).online.rows.iter();
    let bob = online.find(|row| row.name.text == "bob").expect("bob").id;
    let kick = ArmTarget::Kick(server_of(&world), bob);
    world
        .alice
        .send(Intent::Gesture(GestureIntent::Arm(kick.clone())));
    // Sooner, it is a double click.
    tokio::time::sleep(Duration::from_millis(600)).await;
    world.alice.send(Intent::Gesture(GestureIntent::Arm(kick)));
    let view = world
        .until("bob offline", |members| {
            first_offline(members, "bob").is_some() && members.offline.title == "Hors ligne · 121"
        })
        .await;
    let shown = names(&members(&view).offline.rows);
    let expected: Vec<String> = std::iter::once("bob".to_owned())
        .chain((22..=120).rev().map(|n| format!("old{n}")))
        .collect();
    assert_eq!(shown, expected);
    // A member of a page that was never loaded.
    let search = Intent::Edit(Field::AdminMemberQuery, "old7".into());
    world.alice.send(search);
    let view = world
        .until("the search", |members| {
            members.offline.title == "Hors ligne · 11"
        })
        .await;
    let found = names(&members(&view).offline.rows);
    assert_eq!(found.first(), Some(&"old79"));
    assert_eq!(found.last(), Some(&"old7"));
    world.end().await;
}

fn server_of(world: &World) -> ServerId {
    super::shown(&world.alice.views.borrow())
        .expect("displayed server")
        .id
}

/// F585: nickname, role and ban of someone offline, then the ban lifted in
/// one click.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_offline_member_is_changed_banned_and_forgiven() {
    let mut world = World::new(2).await;
    let view = world
        .until("the group", |members| {
            first_offline(members, "old2").is_some()
        })
        .await;
    let row = members(&view).offline.rows[0].clone();
    world.act(set_admin(row.id, Role::Admin));
    world
        .until("the new role", |members| {
            first_offline(members, "old2")
                .is_some_and(|row| row.roles.iter().any(|pill| pill.label == "Admin"))
        })
        .await;
    let pencil = row.name.pencil.expect("a pencil").target;
    world
        .alice
        .send(Intent::Gesture(GestureIntent::EditName(pencil)));
    world.alice.send(Intent::Edit(Field::Rename, "Zoé".into()));
    world.alice.send(Intent::Submit(Field::Rename));
    world
        .until("the new nickname", |members| {
            first_offline(members, "Zoé").is_some()
        })
        .await;
    world.act(AdminMemberIntent::StartBan(row.id));
    world.act(AdminMemberIntent::SelectBan(BanChoice::Week));
    world.act(AdminMemberIntent::ConfirmBan);
    let view = world
        .until("banned", |members| !banned(members).is_empty())
        .await;
    let shown = members(&view);
    assert_eq!(names(&shown.offline.rows), ["old1"], "in one group only");
    assert_eq!(shown.banned.as_ref().unwrap().title, "Bannis · 1");
    let ban = &banned(shown)[0];
    assert_eq!(ban.name, "Zoé");
    assert!(ban.until.starts_with("Jusqu'au "), "{}", ban.until);
    press(&world.alice, Some(&ban.lift));
    let view = world
        .until("forgiven", |members| {
            members.banned.is_none() && members.offline.rows.len() == 2
        })
        .await;
    assert_eq!(names(&members(&view).offline.rows), ["Zoé", "old1"]);
    assert_eq!(admin_view(&view).unwrap().error, None);
    world.end().await;
}

/// F586, D53: Bob invisible is among those offline, like anyone who left;
/// in voice he is "Online" and may be kicked.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_invisible_member_moves_with_the_voice() {
    let mut world = World::new(1).await;
    world
        .until("bob online", |members| {
            names(&members.online.rows).contains(&"bob") && members.offline.rows.len() == 1
        })
        .await;
    choose(&world.bob, Status::Invisible);
    let view = world
        .until("bob offline", |members| {
            first_offline(members, "bob").is_some()
        })
        .await;
    let hidden = members(&view).offline.rows[0].clone();
    assert_eq!(hidden.kick, None);
    assert_eq!(hidden.seen.as_deref(), Some("à l'instant"));
    let salon = channel(&world.bob.views.borrow(), "salon")
        .expect("salon")
        .id;
    world.bob.send(Intent::JoinVoice(salon));
    let view = world
        .until("bob in voice", |members| {
            names(&members.online.rows).contains(&"bob") && names(&members.offline.rows) == ["old1"]
        })
        .await;
    let online = &members(&view).online.rows;
    let bob = online.iter().find(|row| row.name.text == "bob").unwrap();
    assert!(bob.kick.is_some());
    world.bob.send(Intent::LeaveVoice);
    world
        .until("bob offline again", |members| {
            first_offline(members, "bob").is_some()
        })
        .await;
    world.end().await;
}
