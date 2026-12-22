//! "Profile" tab end to end, against a real server (F278, F293, F294,
//! F297, F298, F302): Alice saves her nickname, tagline, links and
//! picture from the tab; someone else connected reads them back with
//! `fetch_profile`; then she removes her picture.

use std::time::Duration;

use disvoice_protocol::{
    ClientMessage, LinkSite, Nickname, Profile, ProfileEvent, ProfileRequest, ServerMessage,
};
use disvoice_server::RunningServer;
use image::{Rgb, RgbImage};

use super::{Client, server};
use crate::address::ServerAddress;
use crate::app::intent::{Field, Intent, ProfileIntent, SettingsTab};
use crate::app::view::profile::{MyPartsView, MyProfileView, PartView, PhotoStageView};
use crate::app::view::{AppView, ModalView, SettingsView};
use crate::connection::{ConnectRequest, Connection, connect};
use crate::identity::Identity;
use crate::known_servers::KnownServers;

const WAIT: Duration = Duration::from_secs(30);

/// My profile shown by the "Profile" tab, once read.
fn mine(view: &AppView) -> Option<&MyPartsView> {
    let Some(ModalView::Settings(settings)) = &view.modal else {
        return None;
    };
    let SettingsView::Profile(profile) = settings.as_ref() else {
        return None;
    };
    profile.mine.as_ref().and_then(MyProfileView::parts)
}

/// Someone else, connected directly to the server.
pub(super) async fn reader(server: &RunningServer) -> (Connection, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("temporary folder");
    let (identity, _) = Identity::load_or_create(dir.path()).expect("identity");
    let mut known = KnownServers::load(dir.path()).expect("known servers");
    let request = ConnectRequest {
        address: ServerAddress::new("127.0.0.1", server.local_addr().port()).expect("address"),
        nickname: Nickname::new("lecteur").expect("nickname"),
        password: None,
    };
    let connection = connect(&request, &identity, &mut known)
        .await
        .expect("connection");
    (connection, dir)
}

/// The profile of the online member called `name`, read with
/// `fetch_profile`.
async fn read_profile(connection: &mut Connection, name: &str) -> Profile {
    let users = &connection.welcome().server.users;
    let user_id = users
        .iter()
        .find(|user| user.nickname.as_str() == name)
        .map(|user| user.user_id)
        .expect("member online at connection");
    let request = ProfileRequest::FetchProfile { user_id };
    connection
        .send(ClientMessage::Profile(request))
        .await
        .expect("fetch_profile sent");
    let reading = async {
        loop {
            let message = connection.next_message().await.expect("message");
            if let ServerMessage::Profile(ProfileEvent::Profile { profile, .. }) = message {
                return profile;
            }
        }
    };
    tokio::time::timeout(WAIT, reading)
        .await
        .expect("profile answered")
}

/// A JPEG photo of 400 × 300 px written in `dir`.
fn photo_file(dir: &std::path::Path) -> std::path::PathBuf {
    let image = RgbImage::from_fn(400, 300, |x, _| Rgb([(x % 256) as u8, 80, 160]));
    let path = dir.join("moi.jpg");
    image.save(&path).expect("photo written");
    path
}

/// F278, F293, F294, F298, F302: what the tab saves, another client reads
/// back; the removed picture is gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_the_tab_saves_another_client_reads() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    alice.send(Intent::OpenSettings);
    alice.send(Intent::ShowSettingsTab(SettingsTab::Profile));
    alice
        .wait("profile read", |view| mine(view).is_some())
        .await;

    let profile = |intent| Intent::Profile(intent);
    alice.send(Intent::Edit(Field::ProfileNickname, "Alicia".into()));
    alice.send(profile(ProfileIntent::SaveNickname));
    alice.send(Intent::Edit(
        Field::ProfileTagline,
        "  Toujours en vocal ".into(),
    ));
    alice.send(profile(ProfileIntent::SaveTagline));
    alice.send(Intent::Edit(
        Field::ProfileLink,
        "https://github.com/alice/".into(),
    ));
    alice.send(profile(ProfileIntent::AddLink));
    alice.send(profile(ProfileIntent::ChooseSite(LinkSite::Twitch)));
    alice.send(Intent::Edit(Field::ProfileLink, "@alice_live".into()));
    alice.send(profile(ProfileIntent::AddLink));
    alice
        .wait("nickname, tagline and links saved", |view| {
            mine(view).is_some_and(|mine| {
                let links = mine.links.as_ref().map(|links| &links.state);
                let tagline = mine.tagline.as_ref().map(|tagline| &tagline.state);
                mine.nickname_state == PartView::Saved
                    && tagline == Some(&PartView::Saved)
                    && links == Some(&PartView::Saved)
            })
        })
        .await;

    let files = tempfile::tempdir().expect("temporary folder");
    alice.send(profile(ProfileIntent::PhotoChosen(photo_file(
        files.path(),
    ))));
    alice
        .wait("preview", |view| {
            let photo = mine(view).and_then(|mine| mine.photo.as_ref());
            photo.is_some_and(|photo| matches!(photo.stage, PhotoStageView::Preview { .. }))
        })
        .await;
    alice.send(profile(ProfileIntent::SavePhoto));
    alice
        .wait("picture saved", |view| {
            let photo = mine(view).and_then(|mine| mine.photo.as_ref());
            photo.is_some_and(|photo| photo.state == PartView::Saved && photo.has_photo)
        })
        .await;

    let (mut bob, _bob_dir) = reader(&server).await;
    let read = read_profile(&mut bob, "Alicia").await;
    assert_eq!(read.nickname.as_str(), "Alicia");
    assert_eq!(
        read.tagline.as_ref().map(|tagline| tagline.as_str()),
        Some("Toujours en vocal")
    );
    let links: Vec<_> = read
        .links
        .as_slice()
        .iter()
        .map(|link| (link.site, link.handle.as_str().to_owned()))
        .collect();
    assert_eq!(
        links,
        [
            (LinkSite::Github, "alice".to_owned()),
            (LinkSite::Twitch, "alice_live".to_owned())
        ]
    );
    assert!(read.avatar.is_some());

    alice.send(profile(ProfileIntent::RemovePhoto));
    alice.send(profile(ProfileIntent::ConfirmRemovePhoto));
    alice
        .wait("picture removed", |view| {
            let photo = mine(view).and_then(|mine| mine.photo.as_ref());
            photo.is_some_and(|photo| photo.state == PartView::Saved && !photo.has_photo)
        })
        .await;
    let read = read_profile(&mut bob, "Alicia").await;
    assert_eq!(read.avatar, None);

    alice.shutdown().await;
    server.shutdown().await;
}
