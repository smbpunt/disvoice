//! The one button of the call bar (F448), its menu (F458), and the tabs that
//! the system or the channel does not allow (F129, F469).

use crate::state::Role;
use disvoice_protocol::{ChannelKind, ServerMessage, ShareAudio, SharePolicy};

use super::launcher::shown;
use super::share::{A, accepted, announce, go_live, in_voice, launcher, share_commands};
use super::webcam::{close, filming, previewed, share};
use super::{Harness, SALON, channel};
use crate::app::command::{Command, ShareCommand, WebcamCommand};
use crate::app::intent::{Intent, LauncherIntent, LauncherTab, ShareIntent, WebcamIntent};
use crate::app::modal::Modal;
use crate::app::view::{LauncherBodyView, ShareButtonView};
use crate::media::{ShareSupport, UnavailableReason};

/// The rights of the voice channel change: who shares, who films.
pub(super) fn rights(harness: &mut Harness, who: SharePolicy, films: SharePolicy) -> Vec<Command> {
    let mut server = super::welcome("Alpha", Role::Member).server;
    let place = channel(SALON);
    let salon = server.channels.iter_mut().find(|info| info.id == place);
    let ChannelKind::Voice { share, webcam, .. } = &mut salon.expect("room").kind else {
        panic!("voice channel expected");
    };
    (*share, *webcam) = (who, films);
    let changed = ServerMessage::LayoutChanged {
        categories: server.categories,
        channels: server.channels,
    };
    harness.message(A, changed)
}

fn button(harness: &Harness) -> ShareButtonView {
    harness.view().share.button.expect("in voice")
}

fn rows(harness: &Harness) -> Vec<(String, Intent)> {
    let menu = button(harness).menu.expect("menu open").into_iter();
    menu.map(|row| (row.label, row.intent)).collect()
}

fn toggle(harness: &mut Harness) {
    let toggle = Intent::Launcher(LauncherIntent::ToggleMenu);
    assert_eq!(button(harness).intent, Some(toggle.clone()));
    assert!(harness.intent(toggle).is_empty());
}

/// Tabs and why each is greyed.
fn blocked(harness: &Harness) -> Vec<Option<String>> {
    let tabs = shown(harness).tabs.into_iter();
    tabs.map(|tab| tab.blocked).collect()
}

fn row(label: &str, intent: Intent) -> (String, Intent) {
    (label.to_owned(), intent)
}

fn open(tab: LauncherTab) -> Intent {
    Intent::Launcher(LauncherIntent::Open(tab))
}

/// F448, F458: nothing shared: the button opens the launcher; one of the two
/// shared: it opens a menu with only the useful rows, that stop or add; both
/// stopped: back to the launcher.
#[test]
fn the_button_opens_a_menu_once_something_is_shared() {
    let change = Intent::Launcher(LauncherIntent::Change);
    let change = row("Changer de source ou de qualité", change);
    let share_more = "Partager un écran ou une application";
    let stop_share = Intent::Share(ShareIntent::Stop);
    let stop_webcam = Intent::Webcam(WebcamIntent::Stop);
    let mut harness = in_voice(Role::Member);
    let first = button(&harness);
    assert_eq!(first.label, "Partager");
    assert_eq!(first.intent, Some(open(LauncherTab::Screens)));
    launcher(&mut harness, LauncherIntent::ToggleMenu);
    assert!(button(&harness).menu.is_none(), "nothing to stop");

    filming(&mut harness);
    assert_eq!(button(&harness).label, "Gérer");
    assert!(button(&harness).menu.is_none());
    let on = harness.view().share.webcam;
    assert_eq!(on.as_deref(), Some("Votre webcam est allumée"));
    toggle(&mut harness);
    let expected = [
        row("Arrêter la webcam", stop_webcam.clone()),
        change.clone(),
        row(share_more, open(LauncherTab::Screens)),
    ];
    assert_eq!(rows(&harness), expected);
    toggle(&mut harness);
    assert!(button(&harness).menu.is_none());

    // The row adds the share next to the webcam.
    toggle(&mut harness);
    harness.intent(open(LauncherTab::Screens));
    assert!(button(&harness).menu.is_none(), "closed by its row");
    close(&mut harness);
    go_live(&mut harness, ShareAudio::WithAudio);
    toggle(&mut harness);
    let expected = [
        row("Arrêter l'écran", stop_share.clone()),
        row("Arrêter la webcam", stop_webcam),
        change.clone(),
    ];
    assert_eq!(rows(&harness), expected);

    // F458: the webcam turned off from the menu.
    let commands = harness.intent(rows(&harness)[1].1.clone());
    let off = ShareCommand::Webcam(WebcamCommand::Stop);
    assert_eq!(share_commands(&commands), [off]);
    assert!(harness.view().share.webcam.is_none());
    assert!(button(&harness).menu.is_none());
    toggle(&mut harness);
    let expected = [
        row("Arrêter l'écran", stop_share.clone()),
        change,
        row("Ajouter la webcam", open(LauncherTab::Cameras)),
    ];
    assert_eq!(rows(&harness), expected);
    let commands = harness.intent(stop_share);
    assert_eq!(share_commands(&commands), [ShareCommand::StopSending]);
    assert_eq!(button(&harness).intent, Some(open(LauncherTab::Screens)));
}

/// The menu closes with Escape, which does nothing else, with any other
/// action, and when nothing is shared any more.
#[test]
fn the_menu_of_the_button_closes_by_itself() {
    let mut harness = in_voice(Role::Member);
    filming(&mut harness);
    toggle(&mut harness);
    assert!(harness.intent(Intent::Cancel).is_empty());
    assert!(button(&harness).menu.is_none());
    toggle(&mut harness);
    harness.intent(Intent::SelectChannel(channel(SALON)));
    assert!(button(&harness).menu.is_none());
    toggle(&mut harness);
    assert!(launcher(&mut harness, LauncherIntent::CloseMenu).is_empty());
    assert!(button(&harness).menu.is_none(), "click elsewhere");
    // Painted over everything: it leaves with a window that appears by itself.
    toggle(&mut harness);
    harness.model.modals.push(Modal::ConfirmRemoval(A));
    rights(&mut harness, SharePolicy::Everyone, SharePolicy::Everyone);
    assert!(button(&harness).menu.is_none(), "under a window");
    harness.intent(Intent::Cancel);
    assert!(harness.model.modals.front().is_none());
    toggle(&mut harness);
    rights(&mut harness, SharePolicy::Everyone, SharePolicy::Nobody);
    // The server turns it off itself; the row that adds one is not offered,
    // nor the one that would change it.
    assert_eq!(rows(&harness).len(), 2);
    let off = super::webcam::stopped(disvoice_protocol::ShareStopReason::NotAllowed);
    harness.message(A, off);
    assert!(button(&harness).menu.is_none());
    go_live(&mut harness, ShareAudio::Silent);
    toggle(&mut harness);
    let labels: Vec<_> = rows(&harness).into_iter().map(|row| row.0).collect();
    let expected = ["Arrêter l'écran", "Changer de source ou de qualité"];
    assert_eq!(labels, expected, "no webcam to add");
}

/// F448, F469: no right here: the tab is greyed and says why; the button and
/// the other tabs stay.
#[test]
fn a_tab_without_its_right_is_greyed_and_says_why() {
    let no_share = "Vous n'avez pas le droit de partager un écran dans ce canal";
    let no_webcam = "Vous n'avez pas le droit d'allumer votre webcam dans ce canal";
    let mut harness = in_voice(Role::Member);
    rights(&mut harness, SharePolicy::Everyone, SharePolicy::Nobody);
    harness.intent(open(LauncherTab::Screens));
    assert_eq!(blocked(&harness), [None, None, Some(no_webcam.into())]);
    let to_cameras = LauncherIntent::ShowTab(LauncherTab::Cameras);
    assert!(launcher(&mut harness, to_cameras).is_empty());
    assert_eq!(
        harness.model.launcher.as_ref().unwrap().tab,
        LauncherTab::Screens
    );
    close(&mut harness);

    // The first tab that can be used is the one shown.
    rights(&mut harness, SharePolicy::Admins, SharePolicy::Everyone);
    harness.intent(open(LauncherTab::Screens));
    let greyed = Some(no_share.to_owned());
    assert_eq!(blocked(&harness), [greyed.clone(), greyed, None]);
    assert!(shown(&harness).tabs[2].shown);

    // Withdrawn while the launcher is open: it says so where the choice was.
    rights(&mut harness, SharePolicy::Nobody, SharePolicy::Nobody);
    let body = LauncherBodyView::Text(no_webcam.to_owned());
    assert_eq!(shown(&harness).body, body);
    assert!(shown(&harness).forward.intent.is_none());
    assert!(button(&harness).intent.is_some(), "never greyed by a right");
}

/// F456, F458: a share being announced cannot be changed yet, nor another one
/// added: its tabs say so, the camera can be added. Announced, they can be
/// used, and the menu has its row.
#[test]
fn a_share_is_only_changed_once_it_is_announced() {
    let mut harness = in_voice(Role::Member);
    announce(&mut harness, ShareAudio::Silent);
    toggle(&mut harness);
    let labels: Vec<_> = rows(&harness).into_iter().map(|row| row.0).collect();
    assert_eq!(labels, ["Arrêter l'écran", "Ajouter la webcam"]);
    assert!(launcher(&mut harness, LauncherIntent::Change).is_empty());
    assert!(harness.view().launcher.is_none(), "not yet");
    harness.intent(open(LauncherTab::Windows));
    let greyed = Some("Votre partage démarre : un instant".to_owned());
    assert_eq!(blocked(&harness), [greyed.clone(), greyed, None]);
    assert!(shown(&harness).tabs[2].shown);
    accepted(&mut harness, ShareAudio::Silent);
    assert_eq!(blocked(&harness), [None, None, None]);
}

/// F129, F448: a system that cannot share screens still offers its cameras; one
/// that has neither greys the button, and says why in both cases.
#[test]
fn the_system_decides_which_tabs_there_are() {
    let mut harness = in_voice(Role::Member);
    let no_screens = ShareSupport::Unavailable(UnavailableReason::NotSupported);
    harness.model.set_share_support(no_screens, false);
    harness.intent(open(LauncherTab::Screens));
    let why = blocked(&harness);
    assert!(why[0].is_some() && why[0] == why[1] && why[2].is_none());
    close(&mut harness);
    harness.model.set_cameras_here(false);
    let button = button(&harness);
    assert_eq!(button.intent, None);
    assert_eq!(Some(button.hint), why[0]);
    assert!(harness.intent(open(LauncherTab::Screens)).is_empty());
    assert!(harness.view().launcher.is_none());

    harness
        .model
        .set_share_support(ShareSupport::Available, true);
    harness.intent(open(LauncherTab::Cameras));
    let none = "Webcam indisponible sur ce système";
    assert_eq!(blocked(&harness), [None, None, Some(none.into())]);
}

/// Shared from the launcher, the webcam is stopped from the menu before the
/// server even answered.
#[test]
fn a_webcam_being_announced_is_stopped_from_the_menu() {
    let mut harness = in_voice(Role::Member);
    previewed(&mut harness);
    share(&mut harness);
    let starting = harness.view().share.webcam;
    assert_eq!(starting.as_deref(), Some("Allumage de la webcam…"));
    toggle(&mut harness);
    let commands = harness.intent(rows(&harness)[0].1.clone());
    let off = ShareCommand::Webcam(WebcamCommand::Stop);
    assert_eq!(share_commands(&commands), [off]);
}
