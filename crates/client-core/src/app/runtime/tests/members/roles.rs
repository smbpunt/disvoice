//! Roles given and taken in the "Members" tab, by an admin then by someone who
//! only has « Donner des rôles » (F594, F601, F616).

use super::*;
use crate::app::intent::{AdminRoleIntent, ShownMembers};
use disvoice_protocol::{RightState, RoleId, ServerRight, UserId};

/// The roles of this row, each with a star if it has a cross.
fn pills(members: &AdminMembersView, name: &str) -> Option<String> {
    let row = members.members().find(|row| row.name.text == name)?;
    let pills = row.roles.iter().map(|pill| {
        let star = if pill.remove.is_some() { "*" } else { "" };
        format!("{}{star}", pill.label)
    });
    Some(pills.collect::<Vec<_>>().join(" "))
}

/// What the "+" of this row offers.
fn offered(members: &AdminMembersView, name: &str) -> Vec<String> {
    let row = members.members().find(|row| row.name.text == name);
    let add = row.and_then(|row| row.add.as_ref());
    let options = add.into_iter().flat_map(|add| &add.options);
    options.map(|option| option.label.clone()).collect()
}

fn filters(members: &AdminMembersView) -> Vec<&str> {
    let filters = members.filters.iter();
    filters.map(|filter| filter.label.as_str()).collect()
}

async fn sees(
    client: &mut Client,
    what: &str,
    done: impl Fn(&AdminMembersView) -> bool,
) -> AppView {
    let view = client.wait(what, |view| {
        admin_view(view).is_some_and(|admin| done(&admin.members))
    });
    (*view.await).clone()
}

fn id_of(view: &AppView, name: &str) -> UserId {
    let found = members(view).members().find(|row| row.name.text == name);
    found.expect("a row").id
}

impl World {
    /// The role « Guide », which gives roles and sees the members.
    async fn guide(&mut self) -> RoleId {
        let act = |action| Intent::Admin(AdminIntent::Roles(action));
        self.alice
            .send(Intent::Edit(Field::NewRole, "Guide".into()));
        self.alice.send(act(AdminRoleIntent::Create));
        let role = |view: &AppView, name: &str| {
            let created = &admin_view(view)?.roles.created;
            created
                .iter()
                .find(|row| row.name.text == name)
                .map(|row| row.id)
        };
        let created = self
            .alice
            .wait("the role", |view| role(view, "Guide").is_some());
        let guide = role(&*created.await, "Guide").expect("just seen");
        for right in [ServerRight::GiveRoles, ServerRight::SeeMembers] {
            let set = AdminRoleIntent::SetRight(guide, right, RightState::Given);
            self.alice.send(act(set));
        }
        guide
    }
}

/// F594, F616: an admin gives a first role to a member gone, and the number of
/// the visitors follows at once. Someone whose role gives roles then gives
/// « Membre » to another one gone and to one who is invisible, takes it away,
/// and reads the roles of an admin; their page closes with their role.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn roles_are_given_by_whoever_may() {
    let mut world = World::new(2).await;
    world
        .alice
        .send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Roles)));
    let guide = world.guide().await;
    world
        .alice
        .send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Members)));
    let view = world
        .until("the visitors", |members| {
            filters(members) == ["Tous · 4", "Visiteurs · 3"]
                && offered(members, "bob") == ["Admin", "Membre", "Guide"]
        })
        .await;
    world.act(AdminMemberIntent::GiveRole(id_of(&view, "old1"), guide));
    world.act(AdminMemberIntent::GiveRole(id_of(&view, "bob"), guide));
    world.act(AdminMemberIntent::Filter(ShownMembers::Visitors));
    world
        .until("one visitor left", |members| {
            filters(members) == ["Tous · 4", "Visiteurs · 1"]
                && names(&members.offline.rows) == ["old2"]
        })
        .await;

    world.bob.send(Intent::Admin(AdminIntent::Open));
    let view = sees(&mut world.bob, "the page of bob", |members| {
        members.offline.rows.len() == 2
            && offered(members, "old2") == ["Membre", "Guide"]
            && pills(members, "alice").as_deref() == Some("Admin")
    })
    .await;
    let page = admin_view(&view).expect("the page");
    assert_eq!(page.tabs, [AdminTab::Members]);
    let mut rows = page.members.members();
    assert!(rows.all(|row| row.kick.is_none() && row.start_ban.is_none()));
    assert_eq!(offered(&page.members, "alice"), [""; 0]);
    // « Guide » gives roles too: it is not for bob to take it away.
    assert_eq!(pills(&page.members, "old1").as_deref(), Some("Guide"));
    let give = |members: &AdminMembersView, name: &str| {
        let row = members.members().find(|row| row.name.text == name);
        let add = row.and_then(|row| row.add.as_ref()).expect("a +");
        let member = add.options.iter().find(|option| option.label == "Membre");
        member.expect("offered").intent.clone().expect("a choice")
    };
    world.bob.send(give(&page.members, "old2"));
    let view = sees(&mut world.bob, "a first role", |members| {
        pills(members, "old2").as_deref() == Some("Membre*")
            && filters(members) == ["Tous · 4", "Visiteurs · 0"]
    })
    .await;
    let row = members(&view).members().find(|row| row.name.text == "old2");
    let cross = row.expect("a row").roles[0]
        .remove
        .clone()
        .expect("a cross");
    world.bob.send(cross.1);
    sees(&mut world.bob, "a visitor again", |members| {
        pills(members, "old2").as_deref() == Some("Visiteur")
            && filters(members) == ["Tous · 4", "Visiteurs · 1"]
    })
    .await;

    let bob = id_of(&view, "bob");
    world.act(AdminMemberIntent::TakeRole(bob, guide));
    let closed = world.bob.wait("no page", |view| view.modal.is_none());
    closed.await;
    world.end().await;
}

/// F594, F586: a role given to someone invisible, among those offline, whose
/// row stays there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_invisible_member_is_given_a_role() {
    let mut world = World::new(0).await;
    world
        .until("bob online", |members| members.online.rows.len() == 2)
        .await;
    choose(&world.bob, Status::Invisible);
    let view = world
        .until("bob offline", |members| {
            first_offline(members, "bob").is_some()
        })
        .await;
    let row = &members(&view).offline.rows[0];
    let add = row.add.as_ref().expect("a +");
    let member = add.options.iter().find(|option| option.label == "Membre");
    let give = member.expect("offered").intent.clone().expect("a choice");
    world.alice.send(give);
    let view = world
        .until("bob has it", |members| {
            pills(members, "bob").as_deref() == Some("Membre*")
                && filters(members) == ["Tous · 2", "Visiteurs · 0"]
        })
        .await;
    assert_eq!(names(&members(&view).offline.rows), ["bob"]);
    let bob = id_of(&view, "bob");
    let role = members(&view).offline.rows[0].roles[0].id;
    world.act(AdminMemberIntent::TakeRole(bob, role));
    world
        .until("bob lost it", |members| {
            pills(members, "bob").as_deref() == Some("Visiteur")
                && filters(members) == ["Tous · 2", "Visiteurs · 1"]
        })
        .await;
    world.end().await;
}
