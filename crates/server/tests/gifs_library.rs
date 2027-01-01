//! The library itself, against a real server (F250 to F252): its HTTP
//! routes with the session token, its pages and cursors, its state set by
//! an admin or by the configuration file, its management reserved to
//! admins.

mod common;
mod files_common;
mod gifs_common;
mod raw_common;
mod storage_common;

use common::roles::{grant, hide_members, new_role};
use common::settings::{Whom, allow, set};
use common::{Client, config_with_admin};
use disvoice_protocol::{
    ChannelAction, ErrorCode, GIF_PAGE_SIZE, GifCursor, GifId, GifLibraryState, ImageFormat,
    ServerMessage, ServerRight, SettingsScope, UploadTarget,
};
use files_common::{Session, get};
use gifs_common::{
    THUMBNAIL, fetch_page, gif_bytes, gif_named, gif_spec, import, library, names, post_gif,
    remove, rename, send_gif, set_library,
};
use storage_common::start_server;

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n";

/// F250: `/gifs/<id>` and its thumbnail with the session token; `401`
/// without; `404` for an unknown, removed GIF, or a disabled library.
#[tokio::test]
async fn the_gif_routes_serve_the_library() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bytes = gif_bytes("chat");
    assert_eq!(import(&mut admin, address, "chat", &bytes).await, Ok(()));
    let chat = gif_named(&mut alice, "chat").await;
    let path = format!("/gifs/{}", chat.as_str());
    let token = Some(&alice.token);
    let served = get(address, token, &path).await;
    assert_eq!((served.status, served.body), (200, bytes.clone()));
    let thumbnail = get(address, token, &format!("{path}/thumbnail")).await;
    assert_eq!(thumbnail.body, THUMBNAIL);
    assert_eq!(get(address, None, &path).await.status, 401);
    assert_eq!(get(address, token, "/gifs/inconnu").await.status, 404);
    assert_eq!(
        set_library(&mut admin, GifLibraryState::Disabled).await,
        Ok(())
    );
    assert_eq!(get(address, token, &path).await.status, 404);
    assert_eq!(
        set_library(&mut admin, GifLibraryState::Enabled).await,
        Ok(())
    );
    assert_eq!(get(address, token, &path).await.body, bytes);
    assert_eq!(remove(&mut admin, chat).await, Ok(()));
    assert_eq!(get(address, token, &path).await.status, 404);
    server.shutdown().await;
}

/// F250, F604: whoever may send a file nowhere does not browse the library,
/// unless they see the members, whom they may write to, or manage the GIFs; the
/// list and the roles count at once.
#[tokio::test]
async fn whoever_sends_no_file_does_not_browse() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bytes = gif_bytes("chat");
    assert_eq!(import(&mut admin, address, "chat", &bytes).await, Ok(()));
    let chat = gif_named(&mut alice, "chat").await;
    let path = format!("/gifs/{}", chat.as_str());
    let token = alice.token;

    let closed = allow(ChannelAction::SendFiles, Whom::Admins);
    let closed = set(SettingsScope::Server, closed);
    admin.ask(closed).await.0.unwrap();
    assert_eq!(names(&mut alice).await, ["chat"]);
    admin.ask(hide_members()).await.0.unwrap();
    let refused = fetch_page(&mut alice, None, None).await.map(|_| ());
    assert_eq!(refused, Err(ErrorCode::Forbidden));
    assert_eq!(get(address, Some(&token), &path).await.status, 404);
    assert_eq!(names(&mut admin).await, ["chat"]);

    for request in new_role(5, &[ServerRight::ManageGifs]) {
        admin.ask(request).await.0.unwrap();
    }
    admin.ask(grant(alice.user_id, 5)).await.0.unwrap();
    assert_eq!(names(&mut alice).await, ["chat"]);
    assert_eq!(get(address, Some(&token), &path).await.status, 200);
    server.shutdown().await;
}

/// F250: pages of `GIF_PAGE_SIZE` by cursor, each GIF once; a search folded
/// by start of word; an unreadable cursor, or one of another listing, is a
/// `malformed_message`.
#[tokio::test]
async fn the_library_is_read_by_pages() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let count = GIF_PAGE_SIZE + 2;
    for index in 0..count {
        let name = format!("Éclair {index:02}.gif");
        post_gif(&mut alice, address, general, &name, &gif_bytes(&name)).await;
    }
    post_gif(&mut alice, address, general, "chat.gif", &gif_bytes("chat")).await;
    let first = fetch_page(&mut alice, None, None).await.unwrap();
    assert_eq!(first.items.len(), GIF_PAGE_SIZE);
    let mut all: Vec<String> = library(&mut alice)
        .await
        .into_iter()
        .map(|g| g.id.as_str().to_owned())
        .collect();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), count + 1);
    let found = fetch_page(&mut alice, Some("ECL"), None).await.unwrap();
    assert_eq!(found.items.len(), GIF_PAGE_SIZE);
    let rest = fetch_page(&mut alice, Some("ECL"), found.next.clone())
        .await
        .unwrap();
    assert_eq!((rest.items.len(), rest.next), (2, None));
    let malformed = Err(ErrorCode::MalformedMessage);
    let foreign = fetch_page(&mut alice, None, found.next).await.map(|_| ());
    assert_eq!(foreign, malformed);
    let other = fetch_page(&mut alice, Some("chat"), first.next)
        .await
        .map(|_| ());
    assert_eq!(other, malformed);
    let garbage = Some(GifCursor::new("nimporte").unwrap());
    assert_eq!(
        fetch_page(&mut alice, None, garbage).await.map(|_| ()),
        malformed
    );
    server.shutdown().await;
}

/// F251, F252: renaming, removing, importing and the state are for admins.
#[tokio::test]
async fn a_member_does_not_manage_the_library() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let (server, _clock) =
        start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    assert_eq!(
        import(&mut admin, address, "chat", &gif_bytes("a")).await,
        Ok(())
    );
    let chat = gif_named(&mut alice, "chat").await;
    let forbidden = Err(ErrorCode::Forbidden);
    assert_eq!(rename(&mut alice, chat.clone(), "autre").await, forbidden);
    assert_eq!(remove(&mut alice, chat.clone()).await, forbidden);
    assert_eq!(
        set_library(&mut alice, GifLibraryState::Disabled).await,
        forbidden
    );
    let spec = gif_spec("a.gif", 7, ImageFormat::Gif);
    let upload = gifs_common::begin(&mut alice, UploadTarget::GifLibrary, spec).await;
    assert_eq!(upload.map(|_| ()), forbidden);
    assert_eq!(rename(&mut admin, chat.clone(), "renommé").await, Ok(()));
    assert_eq!(names(&mut alice).await, ["renommé"]);
    let unknown = GifId::new("inconnu").unwrap();
    assert_eq!(
        rename(&mut admin, unknown, "x").await,
        Err(ErrorCode::NotFound)
    );
    server.shutdown().await;
}

/// The admin enables the library; the member hears it.
async fn enable(admin: &mut Session, member: &mut Session) {
    let changed = ServerMessage::GifLibraryChanged {
        state: GifLibraryState::Enabled,
    };
    assert_eq!(set_library(admin, GifLibraryState::Enabled).await, Ok(()));
    assert_eq!(member.wait_for(|m| *m == changed).await, changed);
}

/// F252: disabled by the file, the library takes nothing in and refuses to
/// list, send and import; enabled by an admin, everyone hears it; its
/// content is kept while disabled, and its admins may still rename and
/// remove.
#[tokio::test]
async fn a_disabled_library_keeps_its_content() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let disabled = format!("{CHANNELS}\n[storage]\ngif_library = \"disabled\"\n");
    let config = config_with_admin(&admin_client, &disabled);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let off = Err(ErrorCode::GifLibraryDisabled);
    post_gif(&mut alice, address, general, "ignoré.gif", &gif_bytes("x")).await;
    assert_eq!(fetch_page(&mut alice, None, None).await.map(|_| ()), off);
    let spec = gif_spec("a.gif", 7, ImageFormat::Gif);
    let refused = gifs_common::begin(&mut admin, UploadTarget::GifLibrary, spec).await;
    assert_eq!(refused.map(|_| ()), off);
    enable(&mut admin, &mut alice).await;
    assert!(names(&mut alice).await.is_empty(), "nothing entered");
    assert_eq!(
        import(&mut admin, address, "chat", &gif_bytes("a")).await,
        Ok(())
    );
    assert_eq!(
        import(&mut admin, address, "chien", &gif_bytes("b")).await,
        Ok(())
    );
    let chat = gif_named(&mut alice, "chat").await;
    let chien = gif_named(&mut alice, "chien").await;
    assert_eq!(
        set_library(&mut admin, GifLibraryState::Disabled).await,
        Ok(())
    );
    let sent = send_gif(&mut alice, general, chat.clone(), None).await;
    assert_eq!(sent.map(|_| ()), off);
    assert_eq!(rename(&mut admin, chat, "renommé").await, Ok(()));
    assert_eq!(remove(&mut admin, chien).await, Ok(()));
    // Ignoré's GIF, chat and their shared thumbnail.
    assert_eq!(files_common::stored_files(data.path()), 3);
    enable(&mut admin, &mut alice).await;
    assert_eq!(names(&mut alice).await, ["renommé"]);
    server.shutdown().await;
}
