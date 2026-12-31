//! "Change the source or the quality" (F458): the launcher opens on the list,
//! at the tab of what is shared, already chosen there. Its settings come next.

use crate::state::Role;
use disvoice_protocol::ShareAudio;

use super::launcher::{settings, shown, tiles, window};
use super::share::{answered, go_live, in_voice, launcher, share_commands};
use super::share_change::{chosen_settings, previewed, sharing_notes, smaller, tab_shown};
use super::webcam::filming;
use super::{Harness, ME, user};
use crate::app::intent::{LauncherIntent, LauncherTab};
use crate::app::model::{LauncherEvent, Previewed};
use crate::app::view::{LauncherBodyView, LauncherPreviewView};
use crate::media::{CameraAccess, VideoId};

/// Names of the sources listed, and whether each one is the one chosen.
fn listed(harness: &Harness) -> Vec<(String, bool)> {
    let tiles = tiles(harness).into_iter();
    tiles.map(|tile| (tile.name, tile.chosen)).collect()
}

fn list_windows(harness: &mut Harness) {
    let windows = vec![window(7, "Notes"), window(8, "Plan")];
    answered(harness, LauncherEvent::Listed(Some(windows)));
}

/// F456, F458: the row opens the list, on the shared window: nothing is opened,
/// captured nor sent. "Next" leads to its settings; as it is, "Share" changes
/// nothing; closed, the share goes on.
#[test]
fn change_opens_the_list_on_what_is_shared() {
    let mut harness = sharing_notes();
    assert!(launcher(&mut harness, LauncherIntent::Change).is_empty());
    assert_eq!(tab_shown(&harness), LauncherTab::Windows);
    list_windows(&mut harness);
    let notes = [("Notes".to_owned(), true), ("Plan".to_owned(), false)];
    assert_eq!(listed(&harness), notes);
    let mine = VideoId::share(user(ME));
    assert_eq!(shown(&harness).preview, LauncherPreviewView::Video(mine));
    assert_eq!(previewed(&harness), Some(Previewed::Share));

    assert!(launcher(&mut harness, LauncherIntent::Next).is_empty());
    assert_eq!(settings(&harness).name, "Notes");
    assert_eq!(chosen_settings(&harness), ("1080p".into(), true));
    assert!(launcher(&mut harness, LauncherIntent::Share).is_empty());
    assert!(harness.view().launcher.is_none());

    launcher(&mut harness, LauncherIntent::Change);
    assert!(launcher(&mut harness, LauncherIntent::Close).is_empty());
    launcher(&mut harness, LauncherIntent::Change);
    // Another tab: the capture of the share is not the launcher's to stop.
    let screens = LauncherIntent::ShowTab(LauncherTab::Screens);
    assert!(launcher(&mut harness, screens).is_empty());
    assert_eq!(previewed(&harness), None, "nothing chosen there");
    launcher(&mut harness, LauncherIntent::ShowTab(LauncherTab::Windows));
    assert_eq!(previewed(&harness), Some(Previewed::Share));
    assert!(harness.view().share.sending.expect("shared").live);
}

/// F458: macOS lists nothing itself: the button of its picker is shown, not
/// pressed, and "Next" goes on with what is already shared.
#[test]
fn change_never_opens_the_picker_of_the_system_by_itself() {
    let mut harness = in_voice(Role::Member);
    go_live(&mut harness, ShareAudio::WithAudio);
    assert!(launcher(&mut harness, LauncherIntent::Change).is_empty());
    assert!(answered(&mut harness, LauncherEvent::Listed(None)).is_empty());
    assert_eq!(tab_shown(&harness), LauncherTab::Screens);
    let LauncherBodyView::System(button) = shown(&harness).body else {
        panic!("button expected");
    };
    assert!(button.intent.is_some());
    assert_eq!(previewed(&harness), Some(Previewed::Share));
    assert!(launcher(&mut harness, LauncherIntent::Next).is_empty());
    assert_eq!(chosen_settings(&harness), ("1080p".into(), true));
}

/// F458: the tab already open, clicked at the settings, shows its list again
/// with the same choice: what is shared, or its new quality not shared yet.
#[test]
fn a_click_on_the_open_tab_shows_its_list() {
    let windows = LauncherIntent::ShowTab(LauncherTab::Windows);
    let mut harness = sharing_notes();
    launcher(&mut harness, LauncherIntent::Change);
    launcher(&mut harness, LauncherIntent::Next);
    assert!(launcher(&mut harness, windows.clone()).is_empty());
    list_windows(&mut harness);
    assert!(tiles(&harness)[0].chosen);
    assert_eq!(previewed(&harness), Some(Previewed::Share));
    launcher(&mut harness, LauncherIntent::Close);

    smaller(&mut harness);
    let commands = launcher(&mut harness, windows);
    assert!(share_commands(&commands).is_empty(), "nothing given up");
    list_windows(&mut harness);
    assert!(tiles(&harness)[0].chosen);
    launcher(&mut harness, LauncherIntent::Next);
    assert_eq!(chosen_settings(&harness), ("720p".into(), true));
}

/// F458: a screen and the webcam together: the screen first, and the tab says
/// which one is changed; the webcam alone, its own settings.
#[test]
fn the_tab_says_which_of_the_two_is_changed() {
    let mut harness = in_voice(Role::Member);
    filming(&mut harness);
    launcher(&mut harness, LauncherIntent::Change);
    assert_eq!(tab_shown(&harness), LauncherTab::Cameras);
    assert_eq!(previewed(&harness), Some(Previewed::Webcam));
    super::launcher_cameras::list_cameras(&mut harness, CameraAccess::Granted);
    assert!(tiles(&harness)[0].chosen);
    launcher(&mut harness, LauncherIntent::Next);
    assert!(settings(&harness).sound.is_none(), "those of a camera");
    launcher(&mut harness, LauncherIntent::Close);

    go_live(&mut harness, ShareAudio::WithAudio);
    launcher(&mut harness, LauncherIntent::Change);
    assert_eq!(tab_shown(&harness), LauncherTab::Screens);
    assert_eq!(previewed(&harness), Some(Previewed::Share));
    launcher(&mut harness, LauncherIntent::ShowTab(LauncherTab::Cameras));
    assert_eq!(previewed(&harness), Some(Previewed::Webcam));
}
