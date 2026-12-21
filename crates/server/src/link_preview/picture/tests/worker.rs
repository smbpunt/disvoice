//! F411 to F414, on files: the kind is read in the content whatever the
//! name; one decoding at a time, on a blocking thread; a panic is an
//! ordinary failure and the next request is served; the downloaded file is
//! erased after a success, a failure, a panic, or a request abandoned while
//! it waited.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tempfile::TempDir;

use super::super::test_pictures::samples;
use super::super::{Download, Pictures};
use super::*;

/// A downloaded file named `name` holding `bytes`, in `folder`.
fn downloaded(folder: &TempDir, name: &str, bytes: &[u8]) -> (Download, PathBuf) {
    let path = folder.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    (Download::new(path.clone()), path)
}

fn files_in(folder: &TempDir) -> usize {
    std::fs::read_dir(folder.path()).unwrap().count()
}

/// F411: a PNG named `.txt` (served as `text/plain`) is a picture: only
/// its content counts.
#[tokio::test]
async fn a_png_named_as_text_is_a_picture() {
    let folder = tempfile::tempdir().unwrap();
    let (download, _) = downloaded(&folder, "page.txt", &samples()[0].1);
    let output = Pictures::new().reencode(download, Usage::Card).await;
    assert!(output.is_ok_and(|output| within_f388(&output)));
}

/// F411: SVG, HTML, PDF, BMP, ICO, TIFF and AVIF named `.png` (served as
/// `image/png`) are refused, and so is a file of fewer than twelve bytes.
#[tokio::test]
async fn other_formats_named_as_png_are_refused() {
    let folder = tempfile::tempdir().unwrap();
    let pictures = Pictures::new();
    let others: [&[u8]; 9] = [
        b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"/>",
        b"<!doctype html><html><title>x</title></html>",
        b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n1 0 obj",
        b"BM\x36\0\0\0\0\0\0\0\x36\0\0\0\x28\0",
        b"\0\0\x01\0\x01\0\x10\x10\0\0\x01\0 \0",
        b"II*\0\x08\0\0\0\0\0\0\0\0\0",
        b"\0\0\0\x1cftypavif\0\0\0\0avifmif1",
        b"\x89PNG\r\n\x1a\n\0\0\0",
        b"",
    ];
    for (index, bytes) in others.into_iter().enumerate() {
        let (download, _) = downloaded(&folder, &format!("{index}.png"), bytes);
        let refused = pictures.reencode(download, Usage::DirectLink).await;
        assert_eq!(refused, Err(PictureError::NotAPicture), "#{index}");
    }
    assert_eq!(files_in(&folder), 0);
}

/// F413: no downloaded file is left after a success, a failure or a panic.
#[tokio::test]
async fn the_downloaded_file_is_erased_whatever_happens() {
    let folder = tempfile::tempdir().unwrap();
    let pictures = Pictures::new();
    let (download, path) = downloaded(&folder, "1.part", &samples()[2].1);
    assert!(pictures.reencode(download, Usage::DirectLink).await.is_ok());
    assert!(!path.exists());
    let (download, path) = downloaded(&folder, "2.part", b"GIF89a corrupt");
    assert!(pictures.reencode(download, Usage::Card).await.is_err());
    assert!(!path.exists());
    let (download, path) = downloaded(&folder, "3.part", &samples()[0].1);
    let crashed = pictures.run(download, |_| panic!("decoder")).await;
    assert_eq!(crashed, Err(PictureError::Crashed));
    assert!(!path.exists());
    assert_eq!(files_in(&folder), 0);
}

/// F413: a request abandoned while it waited for its turn erases its file.
#[tokio::test]
async fn an_abandoned_request_erases_its_file() {
    let folder = tempfile::tempdir().unwrap();
    let pictures = Pictures::new();
    let (slow, _) = downloaded(&folder, "slow.part", b"x");
    let running = pictures.run(slow, |_| {
        std::thread::sleep(Duration::from_millis(300));
        Err(PictureError::Unreadable)
    });
    let (waiting, path) = downloaded(&folder, "waiting.part", b"y");
    let abandoned = pictures.reencode(waiting, Usage::Card);
    let (first, second) = tokio::join!(
        running,
        tokio::time::timeout(Duration::from_millis(50), abandoned)
    );
    assert_eq!(first, Err(PictureError::Unreadable));
    assert!(second.is_err(), "still waiting for its turn");
    for _ in 0..100 {
        if !path.exists() {
            assert_eq!(files_in(&folder), 0);
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("abandoned file still there");
}

/// F414: a decoder that panics gives a failure, and the next request is
/// served.
#[tokio::test]
async fn a_panicking_decoder_gives_a_failure_and_the_next_one_is_served() {
    let folder = tempfile::tempdir().unwrap();
    let pictures = Pictures::new();
    let (download, _) = downloaded(&folder, "1.part", &samples()[1].1);
    let crashed = pictures
        .run(download, |path: &Path| {
            panic!("decoding {}", path.display())
        })
        .await;
    assert_eq!(crashed, Err(PictureError::Crashed));
    let (download, _) = downloaded(&folder, "2.part", &samples()[1].1);
    let output = pictures.reencode(download, Usage::DirectLink).await;
    assert!(output.is_ok_and(|output| within_f388(&output)));
}

/// F412: decodings asked together run one after the other.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn decodings_asked_together_run_one_at_a_time() {
    let folder = tempfile::tempdir().unwrap();
    let pictures = Pictures::new();
    let running = Arc::new(AtomicUsize::new(0));
    let most = Arc::new(AtomicUsize::new(0));
    let mut tasks = Vec::new();
    for index in 0..4 {
        let (download, _) = downloaded(&folder, &format!("{index}.part"), b"x");
        let (pictures, running, most) = (pictures.clone(), running.clone(), most.clone());
        tasks.push(tokio::spawn(async move {
            pictures
                .run(download, move |_| {
                    let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(50));
                    running.fetch_sub(1, Ordering::SeqCst);
                    Err(PictureError::Unreadable)
                })
                .await
        }));
    }
    for task in tasks {
        assert_eq!(task.await.unwrap(), Err(PictureError::Unreadable));
    }
    assert_eq!(most.load(Ordering::SeqCst), 1);
    assert_eq!(files_in(&folder), 0);
}
