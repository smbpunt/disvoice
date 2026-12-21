//! Pictures end to end (F239 to F242): a photo sent prepared, its
//! thumbnail fetched near the visible zone, the whole picture in the
//! viewer, then "Save as" without its metadata.

use image::{Rgb, RgbImage};

use super::Client;
use super::server;
use super::transfers::{attach, chat, open_accueil, write};
use crate::app::intent::{FilesIntent, Intent, PictureIntent};
use crate::app::view::{AppView, ImageViewerView, PictureView, ThumbnailView, WholeView};
use crate::files::picture::tests::{jpeg, with_exif};

fn pictures(view: &AppView) -> Vec<PictureView> {
    chat(view)
        .map(|chat| {
            chat.messages
                .iter()
                .flat_map(|message| message.attachments.pictures.clone())
                .collect()
        })
        .unwrap_or_default()
}

fn image_viewer(view: &AppView) -> Option<ImageViewerView> {
    chat(view).and_then(|chat| chat.viewer.clone())
}

/// "Save as" over `vacances.jpg` in `folder`: the dialog asked "Replace?",
/// the file there is replaced.
async fn save_over(alice: &mut Client, shown: &ImageViewerView, folder: &std::path::Path) {
    let path = folder.join("vacances.jpg");
    std::fs::write(&path, b"former").expect("former file");
    let file = shown.file.as_ref().expect("an attached image");
    let save = PictureIntent::SaveAs {
        server: shown.server,
        channel: file.channel,
        file: file.file,
        path,
    };
    alice.send(Intent::Files(FilesIntent::Pictures(save)));
    alice
        .wait("saved", |view| {
            image_viewer(view)
                .and_then(|shown| shown.file.and_then(|file| file.saving))
                .is_some_and(|saving| saving.detail == "Téléchargé : vacances.jpg")
        })
        .await;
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
        .wait("photo received", |view| pictures(view).len() == 1)
        .await;
    let picture = pictures(&view)[0].clone();
    // Its thumbnail, near the visible zone (F240).
    let near = PictureIntent::Near(vec![picture.picture.clone()]);
    alice.send(Intent::Files(FilesIntent::Pictures(near)));
    alice
        .wait("thumbnail fetched", |view| {
            pictures(view)
                .first()
                .is_some_and(|shown| matches!(shown.thumbnail, ThumbnailView::Ready(_)))
        })
        .await;
    // The viewer fetches the whole picture (F242), then "Save as".
    alice.send(picture.open.clone());
    let view = alice
        .wait("picture shown", |view| {
            image_viewer(view).is_some_and(|shown| matches!(shown.picture, WholeView::Ready(_)))
        })
        .await;
    let shown = image_viewer(&view).expect("viewer open");
    let folder = tempfile::tempdir().expect("temporary folder");
    save_over(&mut alice, &shown, folder.path()).await;
    let received = std::fs::read(folder.path().join("vacances.jpg")).expect("downloaded");
    let left = std::fs::read_dir(folder.path()).expect("folder").count();
    assert_eq!(left, 1, "replaced, no other file");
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
