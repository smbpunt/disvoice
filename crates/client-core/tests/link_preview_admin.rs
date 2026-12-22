//! Link previews from end to end, removed and set (F394, F395, F398, F399):
//! headless clients and a real server whose loads reach a fake site. The
//! author removes the preview of his message, an admin the preview of
//! another's, who is told; the "Link previews" tab of an admin disables
//! them for everyone, then enables them again, and its lists reach another
//! admin's tab.

#![cfg(feature = "audio")]

mod common;
mod preview_world;

use disvoice_client_core::app::{
    AdminIntent, AdminPreviewsView, AdminTab, AppView, DomainList, Field, Intent,
    LinkPreviewIntent, ModalView,
};
use preview_world::{
    Member, OTHER, PAGE, PAGE_TITLE, World, card_title, identity, without_preview,
};

/// The "Link previews" tab of the admin menu shown to `view`.
fn previews_tab(view: &AppView) -> Option<&AdminPreviewsView> {
    match view.modal.as_ref()? {
        ModalView::Admin(admin) => admin.link_previews.as_ref(),
        _ => None,
    }
}

/// Names of a list of the tab, once the settings are read.
fn listed(view: &AppView, list: DomainList) -> Option<Vec<String>> {
    let settings = previews_tab(view)?.settings.as_ref()?;
    let shown = settings.lists.iter().find(|shown| shown.list == list)?;
    Some(shown.domains.iter().map(|row| row.name.clone()).collect())
}

/// `admin` opens the menu on the "Link previews" tab; the settings come.
async fn open_tab(admin: &Member) {
    admin.app.send(Intent::Admin(AdminIntent::Open));
    let tab = AdminTab::LinkPreviews;
    admin.app.send(Intent::Admin(AdminIntent::ShowTab(tab)));
    admin
        .sees("settings read", |view| {
            previews_tab(view).is_some_and(|tab| tab.settings.is_some())
        })
        .await;
}

/// F394, F395: bob removes the preview of his message, for everyone; alice,
/// an admin, removes the preview of his next one, and bob is told.
#[tokio::test]
async fn the_author_and_an_admin_remove_a_preview() {
    let (alice_id, bob_id) = (identity(), identity());
    let world = World::start(&[&alice_id.0]).await;
    let alice = world.join(alice_id.1, "alice").await;
    let bob = world.join(bob_id.1, "bob").await;

    bob.write(&format!("le mien {PAGE}"));
    let first = bob.message("le mien").await;
    alice
        .sees("bob's card", |view| card_title(view, first).is_some())
        .await;
    bob.sees("his own card", |view| card_title(view, first).is_some())
        .await;
    bob.app
        .send(Intent::LinkPreview(LinkPreviewIntent::Remove(first)));
    alice
        .sees("removed by its author", |view| without_preview(view, first))
        .await;
    bob.sees("gone at bob too", |view| without_preview(view, first))
        .await;
    assert_eq!(bob.app.views().borrow().notice, None, "nothing said");

    bob.write(&format!("encore {OTHER}"));
    let second = alice.message("encore").await;
    alice
        .sees("bob's second card", |view| {
            card_title(view, second).is_some()
        })
        .await;
    alice
        .app
        .send(Intent::LinkPreview(LinkPreviewIntent::Remove(second)));
    let view = bob
        .sees("removed by an admin, and said", |view| {
            without_preview(view, second) && view.notice.is_some()
        })
        .await;
    assert_eq!(
        view.notice.as_deref(),
        Some("Un admin a retiré l'aperçu d'un de vos messages.")
    );
    alice.app.shutdown().await;
    bob.app.shutdown().await;
    world.server.shutdown().await;
}

/// F399: alice disables the previews from her tab: the card goes at bob;
/// she enables them again: it comes back, nothing was erased.
#[tokio::test]
async fn the_admin_tab_disables_then_enables_the_previews() {
    let (alice_id, bob_id) = (identity(), identity());
    let world = World::start(&[&alice_id.0]).await;
    let alice = world.join(alice_id.1, "alice").await;
    let bob = world.join(bob_id.1, "bob").await;
    alice.write(&format!("voici {PAGE}"));
    let id = bob.message("voici").await;
    let shown = |view: &AppView| card_title(view, id).as_deref() == Some(PAGE_TITLE);
    bob.sees("the card", shown).await;

    open_tab(&alice).await;
    let toggle = |view: &AppView| {
        let settings = previews_tab(view)?.settings.as_ref()?;
        Some((settings.state.clone(), settings.toggle.intent.clone()))
    };
    let (state, disable) = toggle(&alice.app.views().borrow()).unwrap();
    assert_eq!(state, "Aperçus de liens activés");
    alice.app.send(disable);
    bob.sees("hidden for everyone", |view| without_preview(view, id))
        .await;
    let view = alice
        .sees("the tab says it", |view| {
            toggle(view).is_some_and(|(state, _)| state == "Aperçus de liens désactivés")
        })
        .await;
    let (_, enable) = toggle(&view).unwrap();
    alice.app.send(enable);
    bob.sees("the card is back", shown).await;
    alice.app.shutdown().await;
    bob.app.shutdown().await;
    world.server.shutdown().await;
}

/// F398, F399: alice adds a blocked domain and an allowed one from her tab;
/// carol, another admin whose tab is open, sees both lists change; an
/// entry that is not a domain is refused before it goes.
#[tokio::test]
async fn the_lists_of_one_admin_reach_another() {
    let (alice_id, carol_id) = (identity(), identity());
    let world = World::start(&[&alice_id.0, &carol_id.0]).await;
    let alice = world.join(alice_id.1, "alice").await;
    let carol = world.join(carol_id.1, "carol").await;
    open_tab(&alice).await;
    open_tab(&carol).await;

    let typed = |field, text: &str| Intent::Edit(field, text.to_owned());
    let add = |list| Intent::LinkPreview(LinkPreviewIntent::AddDomain(list));
    alice
        .app
        .send(typed(Field::PreviewAllowedDomain, "https://site.example/"));
    alice.app.send(add(DomainList::Allowed));
    alice
        .sees("refused before it goes", |view| {
            previews_tab(view).and_then(|tab| tab.error.as_deref()) == Some("Domaine invalide.")
        })
        .await;
    alice
        .app
        .send(typed(Field::PreviewBlockedDomain, "Spam.Example."));
    alice.app.send(add(DomainList::Blocked));
    alice
        .app
        .send(typed(Field::PreviewAllowedDomain, "site.example"));
    alice.app.send(add(DomainList::Allowed));
    let both = |view: &AppView| {
        listed(view, DomainList::Blocked) == Some(vec!["spam.example".to_owned()])
            && listed(view, DomainList::Allowed) == Some(vec!["site.example".to_owned()])
    };
    carol.sees("alice's lists", both).await;
    let view = alice.sees("alice's own lists", both).await;
    assert_eq!(previews_tab(&view).unwrap().error, None);
    alice.app.shutdown().await;
    carol.app.shutdown().await;
    world.server.shutdown().await;
}
