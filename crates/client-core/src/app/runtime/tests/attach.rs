//! Files attached to the draft end to end (F235, F239): the engine reads
//! and prepares a photo outside its task and the composer shows it with
//! its thumbnail; nothing is sent to the server.

use image::{Rgb, RgbImage};

use super::{Client, channel, server, shown};
use crate::app::intent::{Attachable, FilesIntent, Intent};
use crate::app::view::{AppView, DraftFileView};
use crate::files::picture::tests::{jpeg, with_exif};

fn attached(view: &AppView) -> Vec<DraftFileView> {
    shown(view)
        .and_then(|server| server.chat())
        .map(|chat| chat.composer.files.draft.clone())
        .unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_photo_is_prepared_and_shown_in_the_composer() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    let view = alice.views.borrow().clone();
    let accueil = channel(&view, "accueil").expect("accueil").id;
    alice.send(Intent::SelectChannel(accueil));

    let photo = with_exif(
        &jpeg(&RgbImage::from_pixel(900, 600, Rgb([20, 90, 160]))),
        6,
    );
    let path = alice.dir.path().join("vacances.jpg");
    std::fs::write(&path, photo).expect("photo written");
    let paths = vec![Attachable::Path(path.clone()), Attachable::Path(path)];
    alice.send(Intent::Files(FilesIntent::Attach(paths)));

    let view = alice
        .wait("photo prepared", |view| {
            attached(view)
                .first()
                .is_some_and(|file| file.thumbnail.is_some())
        })
        .await;
    let files = attached(&view);
    assert_eq!(files.len(), 1, "the same file once");
    assert_eq!(files[0].name, "vacances.jpg");
    assert_eq!(view.notice.as_deref(), Some("Ce fichier est déjà joint."));
    let thumbnail = files[0].thumbnail.as_deref().unwrap_or_default();
    let sides = image::load_from_memory(thumbnail).map(|image| (image.width(), image.height()));
    assert_eq!(
        sides.ok(),
        Some((267, 400)),
        "upright, 400 px on its longest side"
    );
    alice.shutdown().await;
}
