//! Card of a member end to end, against a real server (F283, F296, F302,
//! F307, F310, F311): Bob has a tagline, two links and a picture; Alice,
//! admin, opens his card, renames him, clears his tagline, removes a link
//! and his picture; Bob reads each banner in turn and hears each sound,
//! and Alice's card follows.

use std::path::Path;

use disvoice_protocol::{
    AvatarFormat, AvatarPixels, BeginUpload, ClientMessage, FileName, FileRequest, FileSize,
    LinkHandle, LinkSite, Nickname, ProfileLink, ProfileLinks, ProfileRequest, RequestId,
    ServerMessage, Tagline, UploadContent, UploadId, UploadSpec, UploadTarget, UserId,
};

use super::admin::redeem;
use super::alerts::heard_alone;
use super::{Client, open_card, server, shown};
use crate::address::ServerAddress;
use crate::app::MemberCardView;
use crate::app::audio_prefs::AudioPrefs;
use crate::app::intent::{Field, Intent, MemberCardIntent};
use crate::app::view::{AppView, ModalView};
use crate::audio::CueKind;
use crate::connection::{ConnectRequest, Connection, connect};
use crate::files::transfer::{Content, FileTransport as _, HttpTransport, Progress, UploadPart};
use crate::identity::Identity;
use crate::known_servers::KnownServers;
use crate::servers::FileAccess;
use crate::servers::files::SessionHold;

/// Sends `message` and reads until its `ack`; the messages before it.
async fn ask(connection: &mut Connection, message: ClientMessage) -> Vec<ServerMessage> {
    let id: RequestId = connection.send(message).await.expect("sent");
    let mut before = Vec::new();
    loop {
        match connection.next_message().await.expect("answer") {
            ServerMessage::Ack { request_id } if request_id == id => return before,
            ServerMessage::Error {
                request_id: Some(request_id),
                error,
            } if request_id == id => panic!("refused: {error:?}"),
            other => before.push(other),
        }
    }
}

/// A file that starts like a PNG, announced as a square of 256 pixels.
const PICTURE: usize = 2_000;

fn picture() -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.resize(PICTURE, 7);
    bytes
}

/// Bob, connected once from his data folder, gives himself a tagline,
/// two links and a picture, as his profile page will.
async fn fill_profile(server: &disvoice_server::RunningServer, dir: &Path) {
    let (identity, _) = Identity::load_or_create(dir).expect("identity");
    let mut known = KnownServers::load(dir).expect("known servers");
    let address = ServerAddress::new("127.0.0.1", server.local_addr().port()).expect("address");
    let request = ConnectRequest {
        address: address.clone(),
        nickname: Nickname::new("bob").expect("nickname"),
        password: None,
    };
    let mut connection = connect(&request, &identity, &mut known)
        .await
        .expect("connection");
    let tagline = Some(Tagline::new("Toujours en vocal").expect("tagline"));
    ask(
        &mut connection,
        ClientMessage::Profile(ProfileRequest::SetTagline { tagline }),
    )
    .await;
    let link = |site, handle: &str| ProfileLink {
        site,
        handle: LinkHandle::new(handle).expect("handle"),
    };
    let links = ProfileLinks::new(vec![
        link(LinkSite::Github, "bob.dev"),
        link(LinkSite::Steam, "bobby"),
    ])
    .expect("links");
    ask(
        &mut connection,
        ClientMessage::Profile(ProfileRequest::SetLinks { links }),
    )
    .await;
    let upload_id = upload_picture(&mut connection, address).await;
    ask(
        &mut connection,
        ClientMessage::Profile(ProfileRequest::SetAvatar { upload_id }),
    )
    .await;
    connection.close().await.expect("closed");
}

/// `begin_upload` of a picture, then its `PUT`; the upload.
async fn upload_picture(connection: &mut Connection, address: ServerAddress) -> UploadId {
    let spec = UploadSpec {
        name: FileName::new("moi.png").expect("name"),
        size: FileSize::new(PICTURE as u64).expect("size"),
        content: UploadContent::Avatar {
            format: AvatarFormat::Png,
            side: AvatarPixels::new(256).expect("side"),
        },
    };
    let begin = BeginUpload::new(UploadTarget::Avatar, spec).expect("begin");
    let before = ask(
        connection,
        ClientMessage::Files(FileRequest::BeginUpload(begin)),
    )
    .await;
    let ready = |message: &ServerMessage| match message {
        ServerMessage::UploadReady { upload_id, .. } => Some(*upload_id),
        _ => None,
    };
    let upload_id = match before.iter().find_map(ready) {
        Some(found) => found,
        None => loop {
            let message = connection.next_message().await.expect("upload_ready");
            if let Some(found) = ready(&message) {
                break found;
            }
        },
    };
    let hold = SessionHold::new();
    let access = FileAccess {
        address,
        fingerprint: connection.certificate_fingerprint(),
        token: connection.welcome().file_token,
        life: hold.life(),
    };
    let content = Content::Memory(picture().into());
    HttpTransport::default()
        .upload(
            access,
            UploadPart::File(upload_id),
            content,
            Progress::default(),
        )
        .await
        .expect("picture sent");
    upload_id
}

/// Identifier of an online member, read from the members column.
fn member(view: &AppView, name: &str) -> Option<UserId> {
    shown(view)?
        .members
        .members
        .iter()
        .find(|member| member.name == name)
        .map(|member| member.user)
}

fn card(view: &AppView) -> Option<&MemberCardView> {
    match &view.modal {
        Some(ModalView::MemberCard(card)) => Some(card),
        _ => None,
    }
}

fn offers(card: &MemberCardView, label: &str) -> bool {
    card.admin
        .as_ref()
        .is_some_and(|admin| admin.buttons.iter().any(|button| button.label == label))
}

/// Bob reads `banner` and hears "Profile changed by an admin"; Alice's
/// card satisfies `followed`. Bob then closes the banner: an important text
/// stays before the next one (F559).
async fn told(
    (alice, bob): (&mut Client, &mut Client),
    banner: &str,
    followed: impl Fn(&MemberCardView) -> bool,
) {
    let view = bob.wait(banner, |view| view.said() == Some(banner)).await;
    bob.send(view.notice.clone().expect("said").dismiss);
    assert_eq!(
        heard_alone(bob).await,
        Some(CueKind::ProfileModerated),
        "{banner}"
    );
    alice
        .wait("card followed", |view| card(view).is_some_and(&followed))
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_admin_moderates_a_profile_from_the_card() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let bob_dir = tempfile::tempdir().expect("temporary folder");
    fill_profile(&server, bob_dir.path()).await;
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    redeem(&mut alice, &token.to_hex()).await;
    let mut bob = Client::launch_in(bob_dir, AudioPrefs::default(), None, None).await;
    bob.add_server(&server, "bob").await;
    let view = alice
        .wait("bob online", |view| member(view, "bob").is_some())
        .await;
    let target = member(&view, "bob").expect("bob");
    alice.send(open_card(&alice, target));
    let view = alice
        .wait("Bob's profile", |view| {
            card(view).is_some_and(|card| card.tagline.is_some() && card.links.len() == 2)
        })
        .await;
    let shown = card(&view).expect("card");
    assert!(offers(shown, "Retirer la photo") && offers(shown, "Expulser"));
    assert_eq!(shown.facts.get(2).map(String::as_str), Some("0 message"));
    // Only the sounds played from now on count.
    while bob.streams.try_recv().is_ok() {}

    alice.send(Intent::MemberCard(MemberCardIntent::StartRename));
    alice.send(Intent::Edit(Field::MemberNickname, "Robert".into()));
    alice.send(Intent::Submit(Field::MemberNickname));
    let renamed = "Un admin a changé votre pseudo en Robert.";
    told((&mut alice, &mut bob), renamed, |card| {
        card.nickname == "Robert"
    })
    .await;
    alice.send(Intent::MemberCard(MemberCardIntent::ClearTagline));
    let cleared = "Un admin a supprimé votre accroche.";
    told((&mut alice, &mut bob), cleared, |card| {
        card.tagline.is_none()
    })
    .await;
    let github = ProfileLink {
        site: LinkSite::Github,
        handle: LinkHandle::new("bob.dev").expect("handle"),
    };
    alice.send(Intent::MemberCard(MemberCardIntent::RemoveLink(github)));
    let unlinked = "Un admin a retiré un lien de votre profil.";
    told((&mut alice, &mut bob), unlinked, |card| {
        card.links.len() == 1 && card.links[0].site == LinkSite::Steam
    })
    .await;
    alice.send(Intent::MemberCard(MemberCardIntent::RemoveAvatar));
    alice.send(Intent::MemberCard(MemberCardIntent::ConfirmRemoveAvatar));
    let unpictured = "Un admin a retiré votre photo de profil.";
    told((&mut alice, &mut bob), unpictured, |card| {
        !offers(card, "Retirer la photo")
    })
    .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
