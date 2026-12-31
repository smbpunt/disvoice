//! Theme of the server against a real server (T198, F506, F507): an admin
//! imports, replaces and removes it, everyone hears of it and reads it; a
//! member is refused at every step, an admin demoted meanwhile too; nothing
//! is told before the password, nor to the token of a session that ended.

mod avatar_common;
mod common;
mod files_common;
mod raw_common;
mod server_theme_common;
mod support;

use std::net::SocketAddr;
use std::time::Duration;

use common::{Client, config_with_admin, start_server};
use disvoice_client_core::Role;
use disvoice_protocol::{
    BackgroundFormat, BanDuration, ClientMessage, ErrorCode, FileToken, RequestId, ServerMessage,
    ServerPassword, ThemeId, ThemeRequest, UserId,
};
use files_common::{Session, stored_files};
use raw_common::{Raw, Received};
use server_theme_common::{
    assert_theme, bare, begin, begin_as, changes, download, fetch, fetch_after, fill, give, image,
    next_change, pictured, png, remove, send, set, set_request,
};

/// Theme in the `welcome` of a newcomer.
async fn welcomed(server: SocketAddr, nickname: &str) -> Option<ThemeId> {
    let session = Session::open(server, &Client::new(), nickname).await;
    session.server.theme
}

/// `set_role`, as `admin`.
async fn set_role(admin: &mut Session, user_id: UserId, role: Role) {
    let request = common::roles::set_role(user_id, role);
    assert_eq!(admin.ask(request).await.0, Ok(()));
}

/// F506: the import is heard by everyone, the admin included, and read by
/// everyone; replaced, the previous theme and its image are gone from the
/// server and from its disk; removed, there is none, for newcomers either.
#[tokio::test]
async fn a_theme_is_imported_replaced_and_removed() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    assert_eq!(bob.server.theme, None);
    assert_eq!(fetch(&mut bob).await, None);

    let picture = png(1);
    let first = give(&mut root, address, "Braise", Some(&picture)).await;
    assert_eq!(next_change(&mut bob).await, Some(first));
    let values = pictured("Braise");
    assert_theme(&mut bob, address, (first, &values), Some(&picture)).await;
    assert_eq!(welcomed(address, "carol").await, Some(first));

    let photo = image(BackgroundFormat::Jpeg, (300, 200), 2);
    let jpeg = BackgroundFormat::Jpeg;
    let upload = begin_as(&mut root, photo.len(), jpeg, (300, 200)).await;
    let upload = upload.unwrap();
    assert_eq!(fill(&root, address, upload, &photo).await, 204);
    let values = pictured("Givre");
    assert_eq!(set(&mut root, &values, Some(upload)).await.0, Ok(()));
    let second = next_change(&mut bob).await.unwrap();
    assert_ne!(first, second);
    assert_theme(&mut bob, address, (second, &values), Some(&photo)).await;
    let old = download(address, Some(&bob.token), first).await;
    assert_eq!((old.status, old.body.len()), (404, 0));
    assert_eq!(stored_files(data.path()), 1);

    let third = give(&mut root, address, "Nu", None).await;
    assert_eq!(next_change(&mut bob).await, Some(third));
    assert_theme(&mut bob, address, (third, &bare("Nu")), None).await;
    assert_eq!(stored_files(data.path()), 0);

    assert_eq!(remove(&mut root).await.0, Ok(()));
    assert_eq!(next_change(&mut bob).await, None);
    assert_eq!(fetch(&mut bob).await, None);
    assert_eq!(welcomed(address, "dave").await, None);
    // Nothing to remove any more, nothing told.
    assert_eq!(remove(&mut root).await.0, Err(ErrorCode::NotFound));
    let (_, before) = fetch_after(&mut bob).await;
    assert_eq!(changes(&before), []);
    server.shutdown().await;
}

/// F506, F507: a member may read the theme, nothing else: every step of an
/// import is refused, their role before anything else, and nobody hears
/// anything.
#[tokio::test]
async fn a_member_is_refused_at_every_step() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let picture = png(1);
    let theme = give(&mut root, address, "Braise", Some(&picture)).await;
    let refused = Err(ErrorCode::Forbidden);

    let begun = begin(&mut alice, 900).await;
    assert_eq!(begun, Err(ErrorCode::Forbidden));
    let too_large = begin(&mut alice, 1_048_577).await;
    assert_eq!(too_large, Err(ErrorCode::Forbidden));
    let other = png(2);
    let upload = begin(&mut root, other.len()).await.unwrap();
    assert_eq!(fill(&alice, address, upload, &other).await, 404);
    assert_eq!(fill(&root, address, upload, &other).await, 204);
    for (values, background) in [
        (bare("Givre"), None),
        (pictured("Givre"), Some(upload)),
        ("a".to_owned(), None),
    ] {
        assert_eq!(set(&mut alice, &values, background).await.0, refused);
    }
    assert_eq!(remove(&mut alice).await.0, refused);
    let kept = (theme, &*pictured("Braise"));
    assert_theme(&mut alice, address, kept, Some(&picture)).await;
    let (_, before) = fetch_after(&mut root).await;
    assert_eq!(changes(&before), []);
    server.shutdown().await;
}

/// F507: an admin demoted between the upload and the import is refused, and
/// the theme stays; an admin again, their upload still serves.
#[tokio::test]
async fn an_admin_demoted_before_the_import_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut chief = Session::open(address, &Client::new(), "chief").await;
    let theme = give(&mut root, address, "Braise", None).await;
    set_role(&mut root, chief.user_id, Role::Admin).await;
    let picture = png(2);
    let upload = send(&mut chief, address, &picture).await;

    set_role(&mut root, chief.user_id, Role::Member).await;
    let values = pictured("Givre");
    let refused = Err(ErrorCode::Forbidden);
    assert_eq!(set(&mut chief, &values, Some(upload)).await.0, refused);
    assert_eq!(remove(&mut chief).await.0, refused);
    assert_eq!(
        begin(&mut chief, 900).await,
        Err(ErrorCode::Forbidden),
        "no upload either"
    );
    assert_theme(&mut chief, address, (theme, &bare("Braise")), None).await;

    set_role(&mut root, chief.user_id, Role::Admin).await;
    assert_eq!(set(&mut chief, &values, Some(upload)).await.0, Ok(()));
    server.shutdown().await;
}

/// The role is that of the registry: requests already sent when the
/// demotion comes, before the session has read it, are refused too.
#[tokio::test]
async fn a_demotion_counts_before_the_session_reads_it() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    for round in 0..8 {
        let name = format!("chief{round}");
        let mut chief = Session::open(address, &Client::new(), &name).await;
        let user_id = chief.user_id;
        set_role(&mut root, user_id, Role::Admin).await;
        let role = Role::Member;
        let demotion = common::roles::set_role(user_id, role);
        let removal = ClientMessage::Theme(ThemeRequest::RemoveServerTheme);
        chief.raw.send(500, demotion).await;
        chief.raw.send(501, set_request(&bare("Givre"), None)).await;
        chief.raw.send(502, removal).await;
        for id in [500, 501, 502] {
            let answer = answer_to(&mut chief, RequestId(id)).await;
            let expected = match id {
                500 => Ok(()),
                _ => Err(ErrorCode::Forbidden),
            };
            assert_eq!(answer, expected, "round {round}, request {id}");
        }
    }
    assert_eq!(fetch(&mut root).await, None);
    server.shutdown().await;
}

/// Answer to request `id`, sent by hand.
async fn answer_to(session: &mut Session, id: RequestId) -> Result<(), ErrorCode> {
    loop {
        match session.next().await {
            ServerMessage::Ack { request_id } if request_id == id => return Ok(()),
            ServerMessage::Error {
                request_id: Some(request_id),
                error,
            } if request_id == id => return Err(error),
            _ => {}
        }
    }
}

/// F512, F230: before the password, neither the theme nor its identifier is
/// told, and its image needs the token of a session.
#[tokio::test]
async fn nothing_is_told_before_the_password() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let theme = give(&mut root, address, "Braise", Some(&png(1))).await;
    let password = ServerPassword::new("sésame").unwrap();
    let protect = ClientMessage::SetServerPassword {
        password: Some(password),
    };
    assert_eq!(root.ask(protect).await.0, Ok(()));

    let mut raw = Raw::open(address).await;
    raw.send(1, ClientMessage::Theme(ThemeRequest::FetchServerTheme))
        .await;
    let answer = raw.receive_frame().await.expect("a refusal");
    assert!(answer.contains("auth_required"), "{answer}");
    assert!(!answer.contains(&theme.to_hex()), "{answer}");
    let mut raw = Raw::open(address).await;
    let protocol = disvoice_protocol::PROTOCOL_VERSION;
    raw.auth(&Client::new().identity, "bob", protocol).await;
    let answer = raw.receive_frame().await.expect("a refusal");
    assert!(answer.contains("password_required"), "{answer}");
    assert!(!answer.contains(&theme.to_hex()), "{answer}");
    assert!(matches!(raw.receive().await, Received::Closed));

    let unknown = FileToken::from_bytes([7; 32]);
    for token in [None, Some(&unknown)] {
        let served = download(address, token, theme).await;
        assert_eq!((served.status, served.body.len()), (401, 0));
    }
    server.shutdown().await;
}

/// F512, F230: the token of a banned member, or of one who left, no longer
/// reads the image; nor does it say whether the theme exists.
#[tokio::test]
async fn the_token_of_an_ended_session_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let theme = give(&mut root, address, "Braise", Some(&png(1))).await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let ban = ClientMessage::Ban {
        user_id: bob.user_id,
        duration: BanDuration::Permanent,
    };
    let (banned, left) = (bob.token, carol.token);
    for token in [&banned, &left] {
        assert_eq!(download(address, Some(token), theme).await.status, 200);
    }
    assert_eq!(root.ask(ban).await.0, Ok(()));
    drop(carol);
    for token in [&banned, &left] {
        refused_soon(address, token, theme).await;
        let unknown = ThemeId::from_bytes([9; 16]);
        assert_eq!(download(address, Some(token), unknown).await.status, 401);
    }
    server.shutdown().await;
}

/// The token is refused within a second: the session ends on its own task.
async fn refused_soon(server: SocketAddr, token: &FileToken, theme: ThemeId) {
    for _ in 0..50 {
        if download(server, Some(token), theme).await.status == 401 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the token still reads the image");
}

/// F506: an upload for the theme serves its session and its target only; the
/// theme takes no upload of another target.
#[tokio::test]
async fn an_upload_serves_only_its_target_and_its_session() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let extra = "[[channels]]\nname = \"général\"\ntype = \"text\"";
    let server = start_server(config_with_admin(&admin, extra), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut chief = Session::open(address, &Client::new(), "chief").await;
    set_role(&mut root, chief.user_id, Role::Admin).await;
    let values = pictured("Braise");
    let unknown = Err(ErrorCode::UnknownUpload);

    let upload = send(&mut root, address, &png(1)).await;
    assert_eq!(set(&mut chief, &values, Some(upload)).await.0, unknown);
    assert_eq!(avatar_common::set(&mut root, upload).await.0, unknown);
    let general = root.channel("général");
    let posted = root.send(general, None, &[upload]).await;
    assert_eq!(posted.err(), Some(ErrorCode::UnknownUpload));
    let avatar = avatar_common::send(&mut root, address, &png(1)).await;
    assert_eq!(set(&mut root, &values, Some(avatar)).await.0, unknown);
    let attached = root.upload(address, general, "a.png", &png(1)).await;
    assert_eq!(set(&mut root, &values, Some(attached)).await.0, unknown);
    assert_eq!(set(&mut root, &values, Some(upload)).await.0, Ok(()));
    // Used once: gone.
    assert_eq!(set(&mut root, &values, Some(upload)).await.0, unknown);

    let pending = send(&mut root, address, &png(2)).await;
    drop(root);
    let mut again = Session::open(address, &admin, "root").await;
    assert_eq!(set(&mut again, &values, Some(pending)).await.0, unknown);
    server.shutdown().await;
}

/// F506, F75: a refreshed view names the theme too, like the `welcome`.
#[tokio::test]
async fn a_refreshed_view_names_the_theme() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let theme = give(&mut root, address, "Braise", None).await;
    set_role(&mut root, alice.user_id, Role::Admin).await;
    let refreshed = alice
        .wait_for(|m| matches!(m, ServerMessage::ViewRefreshed { .. }))
        .await;
    let ServerMessage::ViewRefreshed { server: view } = refreshed else {
        unreachable!()
    };
    assert_eq!(view.theme, Some(theme));
    server.shutdown().await;
}
