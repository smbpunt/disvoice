//! GIFs that play by themselves in the thread (F273), the setting that
//! limits them to the pointer, and the size guard of F241 kept.

use std::sync::Arc;

use disvoice_protocol::{ImageFormat, ServerMessage};

use super::Harness;
use super::pictures::{
    arrived, cancels, fetches, file_id, image, picture, pictures, thread, with_files,
};
use super::pins::SERVER;
use crate::app::command::Command;
use crate::app::intent::{FilesIntent, Intent, PictureIntent, SettingsTab};
use crate::app::interface_prefs::GifAutoplay;
use crate::app::model::transfers::pictures::FetchPart;
use crate::app::view::{ModalView, SettingsView};
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind};

fn near(files: &[u64]) -> Intent {
    picture(PictureIntent::Near(
        files.iter().map(|file| file_id(*file).into()).collect(),
    ))
}

fn autoplay_off(harness: &mut Harness) {
    harness.model.interface.gif_autoplay = GifAutoplay::Off;
}

/// F273: by default, a GIF near the visible zone is fetched whole and
/// plays, with no pointer; it stops once the thread no longer draws it.
#[test]
fn a_gif_near_the_visible_zone_plays_by_itself() {
    let mut harness = thread();
    let shown = harness.intent(near(&[1, 2]));
    assert!(
        fetches(&shown).contains(&(2, FetchPart::Whole)),
        "{shown:?}"
    );
    assert!(!fetches(&shown).contains(&(1, FetchPart::Whole)), "a photo");
    // Scrolled away before it arrived: its fetch is cancelled.
    let away = harness.intent(near(&[1]));
    assert_eq!(
        cancels(&away),
        [(2, FetchPart::Whole)],
        "its thumbnail stays"
    );
    assert_eq!(
        fetches(&harness.intent(near(&[1, 2]))),
        [(2, FetchPart::Whole)]
    );
    arrived(&mut harness, 2, FetchPart::Whole, b"GIF89a");
    assert_eq!(
        pictures(&harness)[1].animation,
        Some(Arc::from(&b"GIF89a"[..]))
    );
    // Still drawn: nothing fetched again.
    assert!(!fetches(&harness.intent(near(&[2]))).contains(&(2, FetchPart::Whole)));
    let away = harness.intent(near(&[1]));
    assert!(cancels(&away).is_empty(), "already received");
    assert_eq!(pictures(&harness)[1].animation, None);
}

/// F273: with the setting off, a GIF near the visible zone stays still;
/// it plays only under the pointer, as before.
#[test]
fn without_the_setting_a_gif_plays_only_under_the_pointer() {
    let mut harness = thread();
    autoplay_off(&mut harness);
    let shown = harness.intent(near(&[1, 2]));
    assert!(
        !fetches(&shown).contains(&(2, FetchPart::Whole)),
        "{shown:?}"
    );
    let hovered = harness.intent(picture(PictureIntent::Hover(file_id(2))));
    assert_eq!(fetches(&hovered), [(2, FetchPart::Whole)]);
    let left = harness.intent(picture(PictureIntent::Unhover(file_id(2))));
    assert_eq!(cancels(&left), [(2, FetchPart::Whole)]);
}

/// F241 kept: the size guard holds for GIFs that play by themselves. A
/// GIF of 512 × 512 plays in the thread, one of 512 × 513 stays still.
#[test]
fn the_size_guard_holds_just_above_the_limit() {
    let mut harness = thread();
    let files = vec![
        image(5, (512, 512), ImageFormat::Gif),
        image(6, (512, 513), ImageFormat::Gif),
    ];
    let posted = with_files(202, None, files);
    harness.message(SERVER, ServerMessage::MessageCreated { message: posted });
    let shown = harness.intent(near(&[5, 6]));
    let whole: Vec<u64> = fetches(&shown)
        .into_iter()
        .filter(|(_, part)| *part == FetchPart::Whole)
        .map(|(file, _)| file)
        .collect();
    assert_eq!(whole, [5]);
}

/// The viewer opened: the GIFs of the thread stop before the viewer asks
/// for its file (same transfer); closed, they play again.
#[test]
fn the_viewer_stops_the_gifs_of_the_thread_until_it_closes() {
    let mut harness = thread();
    harness.intent(near(&[1, 2]));
    let opened = harness.intent(pictures(&harness)[1].open.clone());
    let order: Vec<&str> = opened
        .iter()
        .filter_map(|command| match command {
            Command::CancelFetch { .. } => Some("cancel"),
            Command::Fetch(_) => Some("fetch"),
            _ => None,
        })
        .collect();
    assert_eq!(order, ["cancel", "fetch"], "{opened:?}");
    assert!(harness.model.files.pictures.playing.is_empty());
    let closed = harness.intent(picture(PictureIntent::Close));
    assert_eq!(cancels(&closed), [(2, FetchPart::Whole)]);
    assert_eq!(fetches(&closed), [(2, FetchPart::Whole)]);
}

/// Offline, nothing is fetched; online again, the GIFs near the visible
/// zone play.
#[test]
fn nothing_plays_offline() {
    let mut harness = thread();
    let cut = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    harness.event(SERVER, ServerEventKind::Status(cut));
    assert!(!fetches(&harness.intent(near(&[2]))).contains(&(2, FetchPart::Whole)));
    let online = harness.event(SERVER, ServerEventKind::Status(ConnectionStatus::Connected));
    assert!(
        fetches(&online).contains(&(2, FetchPart::Whole)),
        "{online:?}"
    );
}

/// F273: the setting is ticked by default in the "Appearance" tab, a
/// click unticks it and saves it, and the GIFs of the thread stop.
#[test]
fn the_setting_is_in_the_appearance_tab() {
    let mut harness = thread();
    harness.intent(near(&[2]));
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
    let shown = setting(&harness);
    assert!(shown.on);
    assert_eq!(shown.label, "Animer les GIF automatiquement");
    let commands = harness.intent(shown.intent.clone());
    let saved = commands.iter().find_map(|command| match command {
        Command::SaveInterface(prefs) => Some(prefs.gif_autoplay),
        _ => None,
    });
    assert_eq!(saved, Some(GifAutoplay::Off));
    assert_eq!(cancels(&commands), [(2, FetchPart::Whole)]);
    assert!(!setting(&harness).on);
}

fn setting(harness: &Harness) -> crate::app::view::CheckboxView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Appearance(view) => view.gif_autoplay,
            other => panic!("appearance tab expected, got {other:?}"),
        },
        other => panic!("settings page expected, got {other:?}"),
    }
}

/// The download folder chosen in the "Appearance" tab is taken while the
/// settings page is open (it was dropped there).
#[test]
fn the_download_folder_is_taken_from_the_settings_page() {
    let mut harness = thread();
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
    let folder = std::path::PathBuf::from("/tmp/chosen");
    let commands = harness.intent(Intent::Files(FilesIntent::SetDownloadFolder(Some(
        folder.clone(),
    ))));
    assert!(
        matches!(commands.as_slice(), [Command::SaveInterface(prefs)] if prefs.download_dir == Some(folder.clone())),
        "{commands:?}"
    );
}
