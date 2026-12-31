//! Launcher, without a network: screens and windows (F448 to F452), listed by
//! the client (Windows) or chosen in the picker of the system (macOS), and
//! what is given up or released on the way.

use std::sync::Arc;

use crate::state::Role;
use disvoice_protocol::{ShareAudio, ShareSource};

use super::share::{A, answered, in_voice, launcher, share_commands, share_request};
use super::{DISCUSSION, Harness, SALON, channel};
use crate::app::command::{Command, ShareCommand};
use crate::app::intent::{Field, Intent, LauncherIntent, LauncherTab};
use crate::app::model::LauncherEvent;
use crate::app::view::{
    LauncherBodyView, LauncherPreviewView, LauncherSettingsView, LauncherView, SourceTileView,
};
use crate::media::{
    PickError, PickRequest, ScreenName, ShareQuality, SourceImage, SourceKey, SourceOption,
    SourcePicture, SourceTitle,
};
use crate::servers::{ServerEventKind, VoiceStatus};

/// Window listed by the client.
pub(super) fn window(key: u64, title: &str) -> SourceOption {
    SourceOption {
        key: SourceKey(key),
        kind: ShareSource::Window,
        title: SourceTitle::Window(title.into()),
        process: Some("notes.exe".into()),
    }
}

/// Main screen, listed by the client.
pub(super) fn screen(key: u64) -> SourceOption {
    SourceOption {
        key: SourceKey(key),
        kind: ShareSource::Screen,
        title: SourceTitle::Screen(ScreenName {
            rank: 1,
            primary: true,
            width: 1920,
            height: 1080,
        }),
        process: None,
    }
}

pub(super) fn shown(harness: &Harness) -> LauncherView {
    harness.view().launcher.expect("launcher open")
}

pub(super) fn tiles(harness: &Harness) -> Vec<SourceTileView> {
    match shown(harness).body {
        LauncherBodyView::Sources { tiles, .. } => tiles,
        other => panic!("sources expected: {other:?}"),
    }
}

pub(super) fn settings(harness: &Harness) -> LauncherSettingsView {
    match shown(harness).body {
        LauncherBodyView::Settings(settings) => settings,
        other => panic!("settings expected: {other:?}"),
    }
}

fn preview_text(harness: &Harness) -> Option<String> {
    match shown(harness).preview {
        LauncherPreviewView::Text(text) => Some(text),
        LauncherPreviewView::Video(_) => None,
    }
}

/// Launcher open on the windows of `listed`.
pub(super) fn listing(role: Role, listed: Vec<SourceOption>) -> Harness {
    let mut harness = in_voice(role);
    launcher(&mut harness, LauncherIntent::Open(LauncherTab::Windows));
    answered(&mut harness, LauncherEvent::Listed(Some(listed)));
    harness
}

pub(super) fn opened(audio: ShareAudio) -> LauncherEvent {
    LauncherEvent::Opened(Ok((ShareSource::Window, audio)))
}

/// The window `key` chosen, and seen in the preview.
pub(super) fn choose(harness: &mut Harness, key: u64) {
    let commands = launcher(harness, LauncherIntent::PickSource(SourceKey(key)));
    let request = PickRequest::Listed(SourceKey(key));
    assert!(matches!(
        share_commands(&commands).as_slice(),
        [ShareCommand::Open { request: asked, .. }] if *asked == request
    ));
    assert!(answered(harness, opened(ShareAudio::WithAudio)).is_empty());
}

fn chosen(harness: &Harness) -> Vec<String> {
    let tiles = tiles(harness).into_iter().filter(|tile| tile.chosen);
    tiles.map(|tile| tile.name).collect()
}

fn failed(error: PickError) -> LauncherEvent {
    LauncherEvent::Opened(Err(error))
}

/// F450, F451: one tab per kind of source, nothing chosen beforehand, even a
/// source alone; a click shows it in the preview and shares nothing.
#[test]
fn nothing_is_chosen_beforehand_and_a_click_only_shows() {
    let mut harness = listing(Role::Member, vec![screen(1), window(7, "Notes")]);
    let only = tiles(&harness);
    assert_eq!(only.len(), 1, "windows only");
    let tile = &only[0];
    assert_eq!((tile.name.as_str(), tile.chosen), ("Notes", false));
    assert_eq!(tile.detail.as_deref(), Some("notes.exe"));
    assert!(shown(&harness).forward.intent.is_none(), "nothing to share");
    let nothing = "Votre choix s'affichera ici. Rien ne part avant « Partager ».";
    assert_eq!(preview_text(&harness).as_deref(), Some(nothing));

    launcher(&mut harness, LauncherIntent::ShowTab(LauncherTab::Screens));
    let only = tiles(&harness);
    assert_eq!(only[0].name, "Écran 1 (principal) — 1920 × 1080");
    assert!(!only[0].chosen && only.len() == 1);

    launcher(&mut harness, LauncherIntent::ShowTab(LauncherTab::Windows));
    let commands = harness.intent(tile.intent.clone());
    let quality = ShareQuality::default();
    let request = PickRequest::Listed(SourceKey(7));
    let open = ShareCommand::Open { request, quality };
    assert_eq!(share_commands(&commands), [open]);
    assert_eq!(chosen(&harness), ["Notes"]);
    assert_eq!(
        preview_text(&harness).as_deref(),
        Some("Ouverture de la source…")
    );
    assert!(shown(&harness).forward.intent.is_none(), "not open yet");
    // Clicked again: once is enough.
    assert!(harness.intent(tile.intent.clone()).is_empty());
    assert!(answered(&mut harness, opened(ShareAudio::WithAudio)).is_empty());
    assert!(preview_text(&harness).is_none(), "seen live");
    assert!(harness.intent(tile.intent.clone()).is_empty());

    let view = harness.view();
    assert!(view.share.sending.is_none());
    let next = Intent::Launcher(LauncherIntent::Next);
    assert_eq!(shown(&harness).forward.intent, Some(next));
    // "Share" is not even there yet.
    assert!(launcher(&mut harness, LauncherIntent::Share).is_empty());
}

/// A key that is not in this tab chooses nothing.
#[test]
fn only_a_source_of_the_list_shown_is_opened() {
    let mut harness = listing(Role::Member, vec![screen(1), window(7, "Notes")]);
    for key in [1, 3] {
        let pick = LauncherIntent::PickSource(SourceKey(key));
        assert!(launcher(&mut harness, pick).is_empty(), "{key}");
    }
    assert!(launcher(&mut harness, LauncherIntent::PickInSystem).is_empty());
}

/// F456: another source takes the preview once it is open, and not before; if
/// it fails, said in the launcher, the previous one is still chosen.
#[test]
fn another_choice_takes_the_preview_once_it_is_open() {
    let mut harness = listing(Role::Member, vec![window(7, "Notes"), window(8, "Plan")]);
    choose(&mut harness, 7);
    let next = |harness: &Harness| shown(harness).forward.intent.is_some();
    launcher(&mut harness, LauncherIntent::PickSource(SourceKey(8)));
    assert_eq!(chosen(&harness), ["Plan"]);
    assert!(preview_text(&harness).is_none(), "the previous one goes on");
    assert!(!next(&harness), "neither one nor the other can be shared");
    for (error, text) in [
        (PickError::Gone, "La source choisie n'existe plus"),
        (
            PickError::Minimized,
            "La fenêtre choisie est réduite : restaurez-la pour la partager",
        ),
        (
            PickError::Failed("refusé".into()),
            "Source impossible à partager : refusé",
        ),
    ] {
        launcher(&mut harness, LauncherIntent::PickSource(SourceKey(8)));
        assert!(answered(&mut harness, failed(error)).is_empty());
        assert_eq!(shown(&harness).problem.as_deref(), Some(text));
        assert_eq!(chosen(&harness), ["Notes"]);
        assert!(preview_text(&harness).is_none() && next(&harness));
    }
    choose(&mut harness, 8);
    assert_eq!(chosen(&harness), ["Plan"]);
    assert!(shown(&harness).problem.is_none());
}

/// F452: a refresh changes the list, not the choice, even when the source
/// leaves the list (window minimised); only its end, said by its capture,
/// loses it: the preview says so and nothing can be shared.
#[test]
fn a_refresh_keeps_the_choice_until_the_source_is_gone() {
    let mut harness = listing(Role::Member, vec![window(7, "Notes"), window(8, "Plan")]);
    choose(&mut harness, 7);
    let list = |list| LauncherEvent::Listed(Some(list));
    let renamed = vec![window(8, "Plan"), window(7, "Notes *")];
    assert!(answered(&mut harness, list(renamed)).is_empty());
    assert_eq!(chosen(&harness), ["Notes *"]);
    assert!(answered(&mut harness, list(vec![window(8, "Plan")])).is_empty());
    assert_eq!(tiles(&harness).len(), 1, "a source gone leaves the list");
    assert!(chosen(&harness).is_empty() && preview_text(&harness).is_none());
    launcher(&mut harness, LauncherIntent::Next);
    assert!(shown(&harness).forward.intent.is_some());

    assert!(answered(&mut harness, LauncherEvent::SourceEnded).is_empty());
    let gone = "Cette source n'est plus là : choisissez-en une autre";
    assert_eq!(preview_text(&harness).as_deref(), Some(gone));
    assert!(shown(&harness).forward.intent.is_none());
    assert!(launcher(&mut harness, LauncherIntent::Share).is_empty());
    launcher(&mut harness, LauncherIntent::Back);
    choose(&mut harness, 8);
    assert!(preview_text(&harness).is_none());
}

/// F452: a window that no longer answers keeps its last thumbnail; the picture
/// of a source that left the list goes with it.
#[test]
fn a_frozen_window_keeps_its_thumbnail() {
    let image = |shade| SourceImage::new(1, 1, vec![shade; 4]).unwrap();
    let drawn = |picture| LauncherEvent::Pictured(SourceKey(7), picture);
    let picture = |harness: &Harness| tiles(harness)[0].picture.clone();
    let mut harness = listing(Role::Member, vec![window(7, "Notes")]);
    assert!(picture(&harness).is_none());
    answered(&mut harness, drawn(SourcePicture::Thumbnail(image(1))));
    let first = picture(&harness).expect("drawn");
    assert_eq!(*first, SourcePicture::Thumbnail(image(1)));
    answered(&mut harness, drawn(SourcePicture::Icon(image(2))));
    let kept = picture(&harness).expect("drawn");
    assert!(Arc::ptr_eq(&first, &kept), "not loaded again");
    answered(&mut harness, drawn(SourcePicture::Thumbnail(image(3))));
    let last = picture(&harness).expect("drawn");
    assert_eq!(*last, SourcePicture::Thumbnail(image(3)));

    answered(&mut harness, LauncherEvent::Listed(Some(Vec::new())));
    answered(&mut harness, drawn(SourcePicture::Thumbnail(image(4))));
    let none = "Aucune application ouverte à partager.";
    let body = LauncherBodyView::Text(none.to_owned());
    assert_eq!(shown(&harness).body, body);
    let back = LauncherEvent::Listed(Some(vec![window(7, "Notes")]));
    answered(&mut harness, back);
    assert!(picture(&harness).is_none());
}

/// F448: macOS: a button opens the picker of the system, on the kind of the
/// tab; given up there, nothing changes; what is chosen comes to the preview.
#[test]
fn the_system_picker_opens_from_the_launcher() {
    let mut harness = in_voice(Role::Member);
    launcher(&mut harness, LauncherIntent::Open(LauncherTab::Windows));
    answered(&mut harness, LauncherEvent::Listed(None));
    let LauncherBodyView::System(button) = shown(&harness).body else {
        panic!("button expected");
    };
    assert_eq!(button.label, "Choisir une application…");
    let pick = button.intent.expect("active");
    let quality = ShareQuality::default();
    let open = |kind| ShareCommand::Open {
        request: PickRequest::System(Some(kind)),
        quality,
    };
    let commands = harness.intent(pick.clone());
    assert_eq!(share_commands(&commands), [open(ShareSource::Window)]);
    let choosing = "Choisissez l'application dans la fenêtre du système";
    assert_eq!(preview_text(&harness).as_deref(), Some(choosing));
    // Lost behind the window: a click brings it back.
    let commands = harness.intent(pick.clone());
    assert_eq!(share_commands(&commands), [open(ShareSource::Window)]);
    assert!(answered(&mut harness, failed(PickError::Cancelled)).is_empty());
    assert!(shown(&harness).problem.is_none());
    assert!(shown(&harness).forward.intent.is_none());

    harness.intent(pick.clone());
    answered(&mut harness, opened(ShareAudio::WithAudio));
    let ready = |harness: &Harness| {
        assert!(preview_text(harness).is_none());
        assert!(shown(harness).forward.intent.is_some());
    };
    ready(&harness);
    harness.intent(pick);
    answered(&mut harness, failed(PickError::Cancelled));
    ready(&harness);

    launcher(&mut harness, LauncherIntent::ShowTab(LauncherTab::Screens));
    let commands = launcher(&mut harness, LauncherIntent::PickInSystem);
    assert_eq!(share_commands(&commands), [open(ShareSource::Screen)]);
}

/// F448, F455: Escape or "Close" at any step stops what the launcher started,
/// the picker of the system still open included; its late answer starts
/// nothing and says nothing.
#[test]
fn closing_stops_every_capture_of_the_launcher() {
    let mut harness = listing(Role::Member, vec![window(7, "Notes")]);
    assert!(harness.intent(Intent::Cancel).is_empty(), "nothing open");
    assert!(harness.view().launcher.is_none());
    let close = Intent::Launcher(LauncherIntent::Close);
    for (steps, by) in [(0, &close), (1, &Intent::Cancel), (2, &close)] {
        let mut harness = listing(Role::Member, vec![window(7, "Notes")]);
        launcher(&mut harness, LauncherIntent::PickSource(SourceKey(7)));
        if steps > 0 {
            answered(&mut harness, opened(ShareAudio::WithAudio));
        }
        if steps > 1 {
            launcher(&mut harness, LauncherIntent::Next);
        }
        let commands = harness.intent(by.clone());
        assert_eq!(share_commands(&commands), [ShareCommand::Discard]);
        assert_eq!(share_request(&commands), None);
        assert!(harness.view().launcher.is_none());

        let commands = answered(&mut harness, opened(ShareAudio::Silent));
        assert_eq!(share_commands(&commands), [ShareCommand::Discard]);
        let view = harness.view();
        assert!(view.share.sending.is_none() && view.notice.is_none());
        // F451: nothing is remembered.
        launcher(&mut harness, LauncherIntent::Open(LauncherTab::Windows));
        let searching = LauncherBodyView::Text("Recherche des sources…".into());
        assert_eq!(shown(&harness).body, searching);
        assert!(preview_text(&harness).is_some());
    }
}

/// Voice lost while the picker of the system is open: everything closes; back,
/// the launcher starts afresh.
#[test]
fn losing_voice_closes_the_launcher() {
    let mut harness = in_voice(Role::Member);
    launcher(&mut harness, LauncherIntent::Open(LauncherTab::Screens));
    answered(&mut harness, LauncherEvent::Listed(None));
    launcher(&mut harness, LauncherIntent::PickInSystem);
    let dropped = VoiceStatus::Interrupted(channel(SALON));
    let commands = harness.event(A, ServerEventKind::Voice(dropped));
    assert_eq!(share_commands(&commands), [ShareCommand::Close]);
    assert!(harness.view().launcher.is_none());

    let back = VoiceStatus::Connected(channel(SALON));
    harness.event(A, ServerEventKind::Voice(back));
    launcher(&mut harness, LauncherIntent::Open(LauncherTab::Screens));
    let searching = LauncherBodyView::Text("Recherche des sources…".into());
    assert_eq!(shown(&harness).body, searching);
}

/// What is typed while the launcher is open does not go to the chat under it.
#[test]
fn the_launcher_takes_the_keyboard_from_the_chat() {
    let mut harness = in_voice(Role::Member);
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let before = harness.view();
    assert_eq!(before.focus, Some(Field::Composer));
    launcher(&mut harness, LauncherIntent::Open(LauncherTab::Screens));
    assert_eq!(harness.view().focus, None);
    launcher(&mut harness, LauncherIntent::Close);
    assert_eq!(harness.view().focus, before.focus);
}

/// F448: opening the launcher asks the server nothing and captures nothing:
/// what I receive does not change.
#[test]
fn opening_the_launcher_changes_nothing_to_what_i_receive() {
    let mut harness = super::share_watch::two_shares();
    super::share_watch::watch(&mut harness, super::BOB);
    let commands = launcher(&mut harness, LauncherIntent::Open(LauncherTab::Screens));
    assert!(commands.is_empty(), "{commands:?}");
    let commands: Vec<Command> = launcher(&mut harness, LauncherIntent::Close);
    assert!(commands.is_empty(), "{commands:?}");
}
