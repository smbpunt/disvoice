//! Sending and downloading files end to end (F236 to F238, F243): the
//! engine sends the files of a draft to a real server then posts the
//! message, gives the draft back on a cancel, a cut or a refusal, and
//! downloads into the chosen folder without ever overwriting.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use disvoice_server::RunningServer;
use image::{Rgb, RgbImage};

use super::admin::{admin_channel, redeem};
use super::{Client, channel, server, shown};
use crate::app::intent::{AdminIntent, Attachable, Field, FilesIntent, Intent};
use crate::app::view::{AppView, ChatView, ComposerFilesView, MessageFileView};
use crate::files::picture::tests::{jpeg, with_exif};
use crate::files::transfer::HttpTransport;
use crate::i18n::{FilesLabel, Lang};

fn chat(view: &AppView) -> Option<&ChatView> {
    shown(view).and_then(|server| server.chat())
}

fn composer_files(view: &AppView) -> ComposerFilesView {
    chat(view)
        .map(|chat| chat.composer.files.clone())
        .unwrap_or_default()
}

fn message_files(view: &AppView) -> Vec<MessageFileView> {
    chat(view)
        .map(|chat| chat.files.clone())
        .unwrap_or_default()
}

fn draft_text(view: &AppView) -> String {
    chat(view)
        .map(|chat| chat.composer.draft.text.clone())
        .unwrap_or_default()
}

/// Every file of the draft is prepared.
fn draft_ready(view: &AppView, count: usize) -> bool {
    let files = composer_files(view).draft;
    let preparing = FilesLabel::Preparing.text(Lang::Fr);
    files.len() == count && files.iter().all(|file| file.detail != preparing)
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("file written");
    path
}

/// Opens "accueil" and attaches these files, prepared.
async fn attach(client: &mut Client, paths: Vec<PathBuf>) {
    let count = paths.len() + composer_files(&client.views.borrow()).draft.len();
    let files = paths.into_iter().map(Attachable::Path).collect();
    client.send(Intent::Files(FilesIntent::Attach(files)));
    client
        .wait("files prepared", |view| draft_ready(view, count))
        .await;
}

async fn open_accueil(client: &mut Client) {
    let view = client.views.borrow().clone();
    let accueil = channel(&view, "accueil").expect("accueil").id;
    client.send(Intent::SelectChannel(accueil));
    client
        .wait("accueil open", |view| chat(view).is_some())
        .await;
}

/// Downloads `file` into the download folder and waits for its end.
async fn download(client: &mut Client, file: &MessageFileView, expected: &str) {
    client.send(Intent::Files(FilesIntent::Download(file.file)));
    let id = file.file;
    client
        .wait(expected, |view| {
            message_files(view).iter().any(|shown| {
                shown.file == id
                    && shown
                        .download
                        .as_ref()
                        .is_some_and(|download| download.detail == expected)
            })
        })
        .await;
}

/// F237, F243: one file with text, then five without, all received; each
/// downloads without overwriting, never into a missing folder.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_then_five_files_are_sent_then_downloaded() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    open_accueil(&mut alice).await;
    let sources = tempfile::tempdir().expect("temporary folder");

    let notes = write(sources.path(), "notes.txt", b"first file");
    attach(&mut alice, vec![notes]).await;
    alice.send(Intent::Edit(Field::Composer, "voici".into()));
    alice.send(Intent::SendDraft);
    alice
        .wait("one file received", |view| {
            message_files(view).len() == 1 && composer_files(view).sending.is_empty()
        })
        .await;
    let five = (0..5)
        .map(|index| write(sources.path(), &format!("{index}.bin"), &[index; 100]))
        .collect();
    attach(&mut alice, five).await;
    alice.send(Intent::SendDraft);
    let view = alice
        .wait("six files received", |view| {
            message_files(view).len() == 6 && composer_files(view).sending.is_empty()
        })
        .await;
    let files = composer_files(&view);
    assert!(files.draft.is_empty() && files.sending.is_empty());
    let message = chat(&view).and_then(|chat| chat.messages.last().cloned());
    assert_eq!(message.map(|message| message.body), Some(String::new()));

    downloads_never_overwrite(&mut alice, &message_files(&view)[0]).await;
    alice.shutdown().await;
    server.shutdown().await;
}

/// F243: the file downloads twice without overwriting, never into a
/// missing folder, which is not created.
async fn downloads_never_overwrite(alice: &mut Client, file: &MessageFileView) {
    let folder = tempfile::tempdir().expect("temporary folder");
    let chosen = folder.path().to_path_buf();
    alice.send(Intent::Files(FilesIntent::SetDownloadFolder(Some(chosen))));
    assert_eq!(file.name, "notes.txt");
    download(alice, file, "Téléchargé : notes.txt").await;
    download(alice, file, "Téléchargé : notes (1).txt").await;
    for name in ["notes.txt", "notes (1).txt"] {
        let read = std::fs::read(folder.path().join(name)).expect("downloaded");
        assert_eq!(read, b"first file");
    }

    let missing = folder.path().join("gone");
    alice.send(Intent::Files(FilesIntent::SetDownloadFolder(Some(
        missing.clone(),
    ))));
    alice.send(Intent::Files(FilesIntent::Download(file.file)));
    let said = "« notes.txt » n'est pas téléchargé : le dossier de téléchargement n'existe pas.";
    alice
        .wait("missing folder said", |view| {
            view.notice.as_deref() == Some(said)
        })
        .await;
    assert!(!missing.exists(), "the folder is never created");
}

/// F239, F237: a photo leaves prepared; downloaded, it has no metadata.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_prepared_image_arrives_without_its_metadata() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    open_accueil(&mut alice).await;
    let photo = with_exif(
        &jpeg(&RgbImage::from_pixel(900, 600, Rgb([20, 90, 160]))),
        6,
    );
    assert!(photo.windows(4).any(|window| window == b"Exif"));
    let path = write(alice.dir.path(), "vacances.jpg", &photo);
    attach(&mut alice, vec![path]).await;
    alice.send(Intent::SendDraft);
    let view = alice
        .wait("photo received", |view| message_files(view).len() == 1)
        .await;

    let folder = tempfile::tempdir().expect("temporary folder");
    let chosen = folder.path().to_path_buf();
    alice.send(Intent::Files(FilesIntent::SetDownloadFolder(Some(chosen))));
    let file = message_files(&view)[0].clone();
    download(&mut alice, &file, "Téléchargé : vacances.jpg").await;
    let received = std::fs::read(folder.path().join("vacances.jpg")).expect("downloaded");
    assert!(!received.windows(4).any(|window| window == b"Exif"));
    let image = image::load_from_memory(&received).expect("an image");
    assert_eq!(
        (image.width(), image.height()),
        (600, 900),
        "turned upright"
    );
    alice.shutdown().await;
    server.shutdown().await;
}

/// Real transport, pausing before each piece of 256 KiB: an upload of
/// 4 MiB lasts about 1.6 s, long enough to catch it in the middle.
fn paced() -> Arc<HttpTransport> {
    Arc::new(HttpTransport::for_tests(
        Duration::from_secs(60),
        Duration::from_millis(100),
    ))
}

/// Temporary files of the server's uploads under way.
fn server_partials(data: &Path) -> usize {
    std::fs::read_dir(data.join("files").join("tmp")).map_or(0, |entries| entries.count())
}

/// A send of 4 MiB with the real transport, caught once its first bytes
/// reached the server; the composer is free meanwhile.
async fn send_in_the_middle(server: &RunningServer, data: &Path) -> Client {
    let mut alice = Client::launch_transport(paced()).await;
    alice.add_server(server, "alice").await;
    open_accueil(&mut alice).await;
    let path = write(alice.dir.path(), "big.bin", &vec![7; 4 * 1024 * 1024]);
    attach(&mut alice, vec![path]).await;
    alice.send(Intent::Edit(Field::Composer, "hello".into()));
    alice.send(Intent::SendDraft);
    alice
        .wait("first bytes sent", |view| {
            composer_files(view).sending.first().is_some_and(|send| {
                send.files
                    .iter()
                    .any(|file| (1..500).contains(&file.permille))
            })
        })
        .await;
    assert_eq!(server_partials(data), 1, "the server is receiving");
    assert_eq!(draft_text(&alice.views.borrow()), "", "composer free");
    alice
}

/// Waits until the server holds no partial upload.
async fn server_cleaned(data: &Path) {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    while server_partials(data) > 0 {
        assert!(
            tokio::time::Instant::now() < deadline,
            "partial left on the server"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// F237: "Cancel" in the middle of a real `PUT` gives back the text and
/// the file; the server erases what it received and keeps no upload.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancel_during_the_upload_gives_the_draft_back() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = send_in_the_middle(&server, data.path()).await;
    let send = composer_files(&alice.views.borrow()).sending[0].id;
    alice.send(Intent::Files(FilesIntent::CancelSend(send)));
    let view = alice
        .wait("draft given back", |view| {
            draft_ready(view, 1) && composer_files(view).sending.is_empty()
        })
        .await;
    assert_eq!(draft_text(&view), "hello");
    server_cleaned(data.path()).await;
    // No upload left pending: the same file goes through at once.
    alice.send(Intent::SendDraft);
    alice
        .wait("sent again", |view| message_files(view).len() == 1)
        .await;
    alice.shutdown().await;
    server.shutdown().await;
}

/// F237: the server stops in the middle of a real `PUT`: the draft comes
/// back with the reason.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_cut_during_the_upload_gives_the_draft_back() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = send_in_the_middle(&server, data.path()).await;
    server.shutdown().await;
    let view = alice
        .wait("draft given back", |view| {
            view.notice
                .as_deref()
                .is_some_and(|said| said.starts_with("« big.bin » n'est pas parti : "))
                && composer_files(view).sending.is_empty()
        })
        .await;
    assert_eq!(draft_text(&view), "hello");
    assert_eq!(composer_files(&view).draft.len(), 1);
    alice.shutdown().await;
}

/// F236: a file attached, then the admin closes the channel to files:
/// "Attach" goes, and the server's refusal is said with its reason, the
/// draft back. (A size or quota refusal of the server is covered on the
/// test transport: the server's limit is the one the client already
/// applies, and its storage settings come with T80.)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refusal_of_the_server_is_said_with_its_reason() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    redeem(&mut alice, &token.to_hex()).await;
    open_accueil(&mut alice).await;

    let small = write(alice.dir.path(), "small.txt", b"small");
    attach(&mut alice, vec![small]).await;
    alice.send(Intent::Admin(AdminIntent::Open));
    for expected in ["Fichiers : admins", "Fichiers : personne"] {
        let view = alice
            .wait("accueil in the menu", |view| {
                admin_channel(view, "accueil").is_some()
            })
            .await;
        let row = admin_channel(&view, "accueil").expect("accueil");
        alice.send(Intent::Admin(row.files.action.clone()));
        alice
            .wait(expected, |view| {
                admin_channel(view, "accueil").is_some_and(|row| row.files.label == expected)
            })
            .await;
    }
    alice.send(Intent::Cancel);
    let view = alice
        .wait("attach gone", |view| composer_files(view).attach.is_none())
        .await;
    assert_eq!(composer_files(&view).draft.len(), 1);
    alice.send(Intent::SendDraft);
    let said = "« small.txt » n'est pas parti : Ce canal n'accepte pas les fichiers. \
                Le message est revenu dans la saisie.";
    alice
        .wait("right said", |view| {
            view.notice.as_deref() == Some(said) && draft_ready(view, 1)
        })
        .await;
    alice.shutdown().await;
    server.shutdown().await;
}

/// F235: a folder dropped on the chat is not a file: refused, nothing
/// attached.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_dropped_folder_is_refused() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    open_accueil(&mut alice).await;
    let folder = alice.dir.path().join("photos");
    std::fs::create_dir(&folder).expect("folder created");
    let dropped = vec![Attachable::Path(folder)];
    alice.send(Intent::Files(FilesIntent::Attach(dropped)));
    let view = alice
        .wait("folder refused", |view| view.notice.is_some())
        .await;
    assert_eq!(
        view.notice.as_deref(),
        Some("Impossible de lire « photos ».")
    );
    assert!(composer_files(&view).draft.is_empty());
    alice.shutdown().await;
    server.shutdown().await;
}
