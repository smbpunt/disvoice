//! GIF library end to end against a real server (F250, F251): an admin
//! imports three files, one of them a false GIF refused without stopping
//! the others, renames and removes; a member pages through the GIF tab,
//! searches it and sends a GIF as a reply.

use image::codecs::gif::GifEncoder;
use image::{Frame, Rgba, RgbaImage};

use super::admin::{admin_view, redeem};
use super::transfers::chat;
use super::{Client, channel, server, shown};
use crate::app::intent::{
    AdminIntent, AdminTab, Field, GestureIntent, GifIntent, Intent, ReactIntent, ReplyIntent,
};
use crate::app::view::{
    AdminGifsView, AppView, GifCellView, GifListBody, GifListFooter, GifListView, ThumbnailView,
};
use disvoice_protocol::MessageId;

/// A small GIF of its own color, so that each one is a different file.
fn gif_file(index: u8) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut out);
        let pixel = Rgba([index.wrapping_mul(9), 255 - index, index, 255]);
        let frame = Frame::new(RgbaImage::from_pixel(40, 30, pixel));
        assert!(encoder.encode_frame(frame).is_ok());
    }
    out
}

fn admin_gifs(view: &AppView) -> Option<&AdminGifsView> {
    admin_view(view)?.gifs.as_ref()
}

fn cells(list: Option<&GifListView>) -> Vec<GifCellView> {
    match list.map(|list| &list.body) {
        Some(GifListBody::Cells(cells)) => cells.clone(),
        Some(GifListBody::Empty(_)) | None => Vec::new(),
    }
}

fn names(list: Option<&GifListView>) -> Vec<String> {
    cells(list).into_iter().map(|cell| cell.name).collect()
}

/// The list of the picker's "GIF" tab.
fn picker_list(view: &AppView) -> Option<&GifListView> {
    let picker = chat(view)?.picker.as_ref()?;
    picker.gifs.as_ref().map(|gifs| &gifs.list)
}

/// Writes `files` in the client's folder and imports them from the "GIF"
/// tab of the admin menu; waits until each one is finished.
async fn import(client: &mut Client, files: &[(&str, Vec<u8>)]) -> Vec<String> {
    let paths = files
        .iter()
        .map(|(name, bytes)| {
            let path = client.dir.path().join(name);
            std::fs::write(&path, bytes).expect("file written");
            path
        })
        .collect();
    client.send(Intent::Gifs(GifIntent::Import(paths)));
    let count = files.len();
    let view = client
        .wait("imports finished", |view| {
            admin_gifs(view).is_some_and(|gifs| {
                gifs.imports.len() == count && gifs.imports.iter().all(|line| !line.ends_with('…'))
            })
        })
        .await;
    admin_gifs(&view)
        .map(|gifs| gifs.imports.clone())
        .unwrap_or_default()
}

async fn open_gif_admin(client: &mut Client) {
    client.send(Intent::Admin(AdminIntent::Open));
    client.send(Intent::Admin(AdminIntent::ShowTab(AdminTab::Gifs)));
    client
        .wait("empty library", |view| {
            admin_gifs(view).is_some_and(|gifs| {
                gifs.list
                    .as_ref()
                    .is_some_and(|list| matches!(list.body, GifListBody::Empty(_)))
            })
        })
        .await;
}

/// F251: three files imported at once, one of them false: the two GIFs
/// enter the library, the false one is refused by `not_a_gif`; then a
/// rename and a removal.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn three_imports_one_false_then_rename_and_remove() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    redeem(&mut alice, &token.to_hex()).await;
    open_gif_admin(&mut alice).await;

    let lines = import(
        &mut alice,
        &[
            ("chat.gif", gif_file(1)),
            ("faux.gif", b"pas une image du tout".to_vec()),
            ("chien.gif", gif_file(2)),
        ],
    )
    .await;
    assert_eq!(lines[0], "chat.gif : importé.");
    assert_eq!(lines[1], "faux.gif : non importé, ce n'est pas un GIF.");
    assert_eq!(lines[2], "chien.gif : importé.");
    let view = alice
        .wait("two GIFs listed", |view| {
            names(admin_gifs(view).and_then(|gifs| gifs.list.as_ref())).len() == 2
        })
        .await;
    let mut listed = names(admin_gifs(&view).and_then(|gifs| gifs.list.as_ref()));
    listed.sort();
    assert_eq!(listed, ["chat", "chien"]);

    let chat_gif = cells(admin_gifs(&view).and_then(|gifs| gifs.list.as_ref()))
        .into_iter()
        .find(|cell| cell.name == "chat")
        .expect("chat listed");
    let changes = chat_gif.changes.expect("an admin changes it");
    let pencil = changes.name.pencil.expect("a pencil").target;
    alice.send(Intent::Gesture(GestureIntent::EditName(pencil)));
    alice.send(Intent::Edit(Field::Rename, "matou".into()));
    alice.send(Intent::Submit(Field::Rename));
    alice
        .wait("renamed", |view| {
            names(admin_gifs(view).and_then(|gifs| gifs.list.as_ref())).contains(&"matou".into())
        })
        .await;
    alice.send(Intent::Gifs(GifIntent::Remove(chat_gif.gif)));
    alice
        .wait("removed", |view| {
            names(admin_gifs(view).and_then(|gifs| gifs.list.as_ref())) == ["chien"]
        })
        .await;
    alice.shutdown().await;
    server.shutdown().await;
}

/// Posts a message in "accueil" and returns its identifier.
async fn post_question(alice: &mut Client) -> MessageId {
    let view = alice.views.borrow().clone();
    let accueil = channel(&view, "accueil").expect("accueil").id;
    alice.send(Intent::SelectChannel(accueil));
    alice.send(Intent::Edit(Field::Composer, "qui veut un GIF ?".into()));
    alice.send(Intent::SendDraft);
    let view = alice
        .wait("message posted", |view| {
            chat(view)
                .is_some_and(|chat| chat.messages.iter().any(|m| m.body == "qui veut un GIF ?"))
        })
        .await;
    chat(&view)
        .and_then(|chat| chat.messages.iter().find(|m| m.body == "qui veut un GIF ?"))
        .expect("question shown")
        .id
}

/// Imports 25 "chat-NN" and a "chien": more than a page.
async fn import_26(alice: &mut Client) {
    let mut files: Vec<(String, Vec<u8>)> = (0..25)
        .map(|index| (format!("chat-{index:02}.gif"), gif_file(index)))
        .collect();
    files.push(("chien.gif".into(), gif_file(200)));
    let named: Vec<(&str, Vec<u8>)> = files
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.clone()))
        .collect();
    let lines = import(alice, &named).await;
    assert!(
        lines.iter().all(|line| line.ends_with(": importé.")),
        "{lines:?}"
    );
}

/// F250: pages of 24 by cursor, "See more", search by name, and a click
/// that sends the GIF as a reply.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pages_search_and_send_as_a_reply() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    redeem(&mut alice, &token.to_hex()).await;
    open_gif_admin(&mut alice).await;
    import_26(&mut alice).await;
    alice.send(Intent::Cancel);

    let question = post_question(&mut alice).await;

    alice.send(Intent::Reply(ReplyIntent::Start(question)));
    alice.send(Intent::React(ReactIntent::OpenForDraft));
    alice.send(Intent::Gifs(GifIntent::ShowTab));
    page_through(&mut alice).await;
    alice.send(Intent::Edit(Field::EmojiSearch, "chien".into()));
    let view = alice
        .wait("search", |view| names(picker_list(view)) == ["chien"])
        .await;
    let chien = cells(picker_list(&view)).remove(0);
    assert!(shown(&view).is_some());

    alice.send(Intent::Gifs(GifIntent::Send(chien.gif)));
    alice
        .wait("GIF sent as a reply", |view| {
            chat(view).is_some_and(|chat| {
                chat.messages
                    .iter()
                    .any(|m| m.quote.is_some() && !m.attachments.pictures.is_empty())
            })
        })
        .await;
    // Accepted by the server: the picker closes.
    alice
        .wait("picker closed", |view| {
            chat(view).is_some_and(|chat| chat.picker.is_none())
        })
        .await;
    alice.shutdown().await;
    server.shutdown().await;
}

/// F250: the thumbnails and the whole GIF really come from the server
/// (`GET /gifs/<id>/thumbnail`, `GET /gifs/<id>`); a GIF removed meanwhile
/// answers `404`, and its thumbnail says it is unavailable.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn thumbnails_and_whole_gifs_come_from_the_server() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    redeem(&mut alice, &token.to_hex()).await;
    open_gif_admin(&mut alice).await;
    let chat_gif = gif_file(3);
    import(
        &mut alice,
        &[("chat.gif", chat_gif.clone()), ("chien.gif", gif_file(4))],
    )
    .await;

    let mut bob = Client::launch().await;
    bob.add_server(&server, "bob").await;
    open_gif_tab(&mut bob);
    let view = bob
        .wait("thumbnails", |view| {
            let cells = cells(picker_list(view));
            cells.len() == 2
                && cells
                    .iter()
                    .all(|cell| matches!(cell.thumbnail, ThumbnailView::Ready(_)))
        })
        .await;
    let listed = cells(picker_list(&view));
    for cell in &listed {
        let ThumbnailView::Ready(bytes) = &cell.thumbnail else {
            panic!("thumbnail expected");
        };
        assert!(image::load_from_memory(bytes).is_ok(), "a real picture");
    }
    let chat_cell = listed
        .iter()
        .find(|cell| cell.name == "chat")
        .expect("chat");
    let chien_cell = listed
        .iter()
        .find(|cell| cell.name == "chien")
        .expect("chien");
    plays_whole(&mut bob, chat_cell, &chat_gif).await;
    unavailable_once_removed(&mut alice, &mut bob, (chat_cell, chien_cell)).await;
    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// The "GIF" tab of the picker of "accueil".
fn open_gif_tab(client: &mut Client) {
    let view = client.views.borrow().clone();
    let accueil = channel(&view, "accueil").expect("accueil").id;
    client.send(Intent::SelectChannel(accueil));
    client.send(Intent::React(ReactIntent::OpenForDraft));
    client.send(Intent::Gifs(GifIntent::ShowTab));
}

/// Bob scrolls "chat" away (its thumbnail leaves), alice removes it, bob
/// draws it again: `404`, "unavailable".
async fn unavailable_once_removed(
    alice: &mut Client,
    bob: &mut Client,
    (chat_cell, chien_cell): (&GifCellView, &GifCellView),
) {
    // Scrolled away, its thumbnail leaves; removed meanwhile, it is
    // refused when drawn again.
    bob.send(Intent::Gifs(GifIntent::Near(vec![chien_cell.gif.clone()])));
    bob.wait("thumbnail let go", |view| {
        cells(picker_list(view))
            .iter()
            .any(|cell| cell.name == "chat" && cell.thumbnail == ThumbnailView::Waiting)
    })
    .await;
    let view = alice.views.borrow().clone();
    let removed = cells(admin_gifs(&view).and_then(|gifs| gifs.list.as_ref()))
        .into_iter()
        .find(|cell| cell.name == "chat")
        .expect("chat in the admin list");
    alice.send(Intent::Gifs(GifIntent::Remove(removed.gif)));
    alice
        .wait("removed", |view| {
            names(admin_gifs(view).and_then(|gifs| gifs.list.as_ref())) == ["chien"]
        })
        .await;
    let drawn = vec![chat_cell.gif.clone(), chien_cell.gif.clone()];
    bob.send(Intent::Gifs(GifIntent::Near(drawn)));
    bob.wait("404 said", |view| {
        cells(picker_list(view))
            .iter()
            .any(|cell| cell.name == "chat" && matches!(cell.thumbnail, ThumbnailView::Missing(_)))
    })
    .await;
}

/// The first page of 24, then "See more" for the two left.
async fn page_through(alice: &mut Client) {
    let view = alice
        .wait("first page", |view| cells(picker_list(view)).len() == 24)
        .await;
    let footer = picker_list(&view).map(|list| list.footer.clone());
    let Some(GifListFooter::More(more)) = footer else {
        panic!("See more expected: {footer:?}");
    };
    alice.send(more.intent);
    alice
        .wait("second page", |view| cells(picker_list(view)).len() == 26)
        .await;
}

/// Under the pointer, `cell` plays: its bytes are the GIF imported.
async fn plays_whole(bob: &mut Client, chat_cell: &GifCellView, chat_gif: &[u8]) {
    bob.send(Intent::Gifs(GifIntent::Hover(chat_cell.gif.clone())));
    let view = bob
        .wait("whole GIF", |view| {
            cells(picker_list(view))
                .iter()
                .any(|cell| cell.animation.is_some())
        })
        .await;
    let playing = cells(picker_list(&view))
        .into_iter()
        .find_map(|cell| cell.animation)
        .expect("animation");
    assert_eq!(&playing[..], chat_gif, "the GIF byte for byte");
    bob.send(Intent::Gifs(GifIntent::Unhover(chat_cell.gif.clone())));
}
