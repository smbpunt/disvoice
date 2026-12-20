//! Profile pictures end to end, against a real server (F300, F302, F303,
//! F311): Bob saves a picture from his "Profile" tab, Alice sees it in
//! her members column without restarting, then a second one; Alice,
//! admin, removes it from his card and it leaves every screen.

use std::path::{Path, PathBuf};

use disvoice_protocol::UserId;
use image::{Rgb, RgbImage};

use super::admin::redeem;
use super::{Client, open_card, server, shown};
use crate::app::PhotoKey;
use crate::app::intent::{Intent, MemberCardIntent, ProfileIntent, SettingsTab};
use crate::app::view::profile::{MyProfileView, PartView, PhotoStageView};
use crate::app::view::{AppView, ModalView, SettingsView};
use crate::files::display::decode_photo;

/// A JPEG photo of 400 × 300 px of one colour, written in `dir`.
pub(super) fn photo_file(dir: &Path, name: &str, red: u8) -> PathBuf {
    let image = RgbImage::from_fn(400, 300, |x, _| Rgb([red, (x % 256) as u8, 160]));
    let path = dir.join(name);
    image.save(&path).expect("photo written");
    path
}

/// The picture of the member called `name` in the members column, and
/// their identifier.
pub(super) fn member_photo(view: &AppView, name: &str) -> Option<(UserId, Option<PhotoKey>)> {
    let server = shown(view)?;
    let member = server.members.members.iter().find(|m| m.name == name)?;
    Some((member.user, member.photo.clone()))
}

/// The bytes offered to the screen under `key` decode into an avatar.
pub(super) fn drawable(view: &AppView, key: &PhotoKey) -> bool {
    view.photos
        .iter()
        .find(|(offered, _)| offered == key)
        .is_some_and(|(_, bytes)| decode_photo(bytes, 72).is_ok())
}

pub(super) fn my_tab(view: &AppView) -> Option<&MyProfileView> {
    let Some(ModalView::Settings(settings)) = &view.modal else {
        return None;
    };
    let SettingsView::Profile(profile) = settings.as_ref() else {
        return None;
    };
    profile.mine.as_ref()
}

/// Bob chooses `file` in his "Profile" tab, already open, and saves it.
pub(super) async fn save_photo(bob: &mut Client, file: PathBuf) {
    bob.send(Intent::Profile(ProfileIntent::PhotoChosen(file)));
    bob.wait("preview", |view| {
        let photo = my_tab(view).and_then(|mine| mine.parts()?.photo.as_ref());
        photo.is_some_and(|photo| matches!(photo.stage, PhotoStageView::Preview { .. }))
    })
    .await;
    bob.send(Intent::Profile(ProfileIntent::SavePhoto));
    bob.wait("picture saved", |view| {
        let photo = my_tab(view).and_then(|mine| mine.parts()?.photo.as_ref());
        photo.is_some_and(|photo| photo.state == PartView::Saved && photo.has_photo)
    })
    .await;
}

/// Alice waits for Bob's picture to be other than `former`, drawable.
pub(super) async fn seen(alice: &mut Client, former: Option<&PhotoKey>) -> PhotoKey {
    let view = alice
        .wait("bob's new picture", |view| {
            member_photo(view, "bob").is_some_and(|(_, photo)| {
                photo.is_some_and(|key| Some(&key) != former && drawable(view, &key))
            })
        })
        .await;
    member_photo(&view, "bob")
        .and_then(|(_, photo)| photo)
        .expect("picture")
}

/// Alice and Bob on the same server, Alice admin; Bob's "Profile" tab
/// open and read.
async fn two_clients() -> (
    disvoice_server::RunningServer,
    Client,
    Client,
    tempfile::TempDir,
) {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    redeem(&mut alice, &token.to_hex()).await;
    let mut bob = Client::launch().await;
    bob.add_server(&server, "bob").await;
    alice
        .wait("bob online", |view| member_photo(view, "bob").is_some())
        .await;
    bob.send(Intent::OpenSettings);
    bob.send(Intent::ShowSettingsTab(SettingsTab::Profile));
    bob.wait("profile read", |view| {
        my_tab(view).and_then(MyProfileView::parts).is_some()
    })
    .await;
    (server, alice, bob, data)
}

/// F300, F303: a picture saved by Bob shows at Alice's without a restart,
/// and so does the next one, the former leaving her memory; Bob sees his
/// own on the "Profile" tab.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_picture_changed_by_one_is_seen_by_the_other() {
    let (server, mut alice, mut bob, _data) = two_clients().await;
    let files = tempfile::tempdir().expect("temporary folder");
    save_photo(&mut bob, photo_file(files.path(), "un.jpg", 200)).await;
    let first = seen(&mut alice, None).await;
    bob.wait("my own picture", |view| {
        my_tab(view)
            .and_then(|mine| mine.photo.as_ref())
            .is_some_and(|key| drawable(view, key))
    })
    .await;

    save_photo(&mut bob, photo_file(files.path(), "deux.jpg", 20)).await;
    let second = seen(&mut alice, Some(&first)).await;
    assert_ne!(first, second);
    let view = alice.views.borrow().clone();
    assert!(view.photos.iter().all(|(key, _)| *key != first));

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// F302, F311: a picture removed by an admin from the card leaves the
/// admin's screens and the member's own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_picture_removed_by_an_admin_leaves_every_screen() {
    let (server, mut alice, mut bob, _data) = two_clients().await;
    let files = tempfile::tempdir().expect("temporary folder");
    save_photo(&mut bob, photo_file(files.path(), "un.jpg", 200)).await;
    let key = seen(&mut alice, None).await;
    let view = alice.views.borrow().clone();
    let (user, _) = member_photo(&view, "bob").expect("bob");
    alice.send(open_card(&alice, user));
    alice
        .wait("bob's card read, with his picture", |view| {
            let Some(ModalView::MemberCard(card)) = &view.modal else {
                return false;
            };
            let admin = card.admin.as_ref().map(|admin| admin.buttons.as_slice());
            let removable = admin
                .unwrap_or_default()
                .iter()
                .any(|button| button.intent == Intent::MemberCard(MemberCardIntent::RemoveAvatar));
            card.photo.is_some() && removable
        })
        .await;
    alice.send(Intent::MemberCard(MemberCardIntent::RemoveAvatar));
    alice.send(Intent::MemberCard(MemberCardIntent::ConfirmRemoveAvatar));
    alice
        .wait("picture gone", |view| {
            let card =
                matches!(&view.modal, Some(ModalView::MemberCard(card)) if card.photo.is_none());
            let listed = member_photo(view, "bob").is_some_and(|(_, photo)| photo.is_none());
            card && listed && view.photos.iter().all(|(offered, _)| *offered != key)
        })
        .await;
    bob.wait("my picture gone", |view| {
        my_tab(view).is_some_and(|mine| mine.photo.is_none())
            && shown(view).is_some_and(|server| server.me_photo.is_none())
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
