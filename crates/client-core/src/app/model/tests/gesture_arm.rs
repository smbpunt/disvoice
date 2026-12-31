//! Two presses in the model (F569, F570): the first two things they take
//! away, a link of my profile and a folder, on a clock set by the test.

use std::sync::Arc;
use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{LinkSite, ProfileRequest};

use super::Harness;
use super::library::{act, library, saved_library, three_servers};
use super::profile_page::{ALPHA, answer, github, mine, open, profile, sent};
use super::storage::{TestClock, advance};
use crate::app::arming::ArmTarget;
use crate::app::command::Command;
use crate::app::intent::{GestureIntent, Intent, LibraryIntent, ProfileIntent, SettingsTab};
use crate::app::library::FolderId;
use crate::servers::ServerId;

fn link(handle: &str) -> ArmTarget {
    ArmTarget::ProfileLink(ALPHA, github(handle))
}

fn press(harness: &mut Harness, target: &ArmTarget) -> Vec<Command> {
    harness.intent(Intent::Gesture(GestureIntent::Arm(target.clone())))
}

fn wait(harness: &mut Harness, millis: u64) {
    advance(harness, Duration::from_millis(millis));
}

/// My profile with the links of `alice`, `bob` and `carl`, the clock
/// stopped.
fn three_links() -> Harness {
    let mut harness = Harness::new();
    harness.model.storage.clock = Arc::new(TestClock::stopped());
    harness.connect(ALPHA.0, "Alpha", Role::Member);
    let asked = open(&mut harness);
    let links = ["alice", "bob", "carl"].map(|handle| (LinkSite::Github, handle));
    answer(&mut harness, ALPHA, &asked, profile(None, &links));
    harness
}

/// The accounts of the list, and those whose trash waits.
fn links(harness: &Harness) -> (Vec<String>, Vec<String>) {
    let links = mine(harness).links.expect("links").links;
    let armed = links.iter().filter(|link| link.remove.armed);
    let armed = armed.map(|link| link.handle.clone()).collect();
    (links.into_iter().map(|link| link.handle).collect(), armed)
}

/// The accounts left in the list sent to the server.
fn kept(commands: &[Command]) -> Option<Vec<String>> {
    match sent(commands).as_slice() {
        [] => None,
        [(ProfileRequest::SetLinks { links }, _)] => Some(
            links
                .as_slice()
                .iter()
                .map(|link| link.handle.as_str().to_owned())
                .collect(),
        ),
        other => panic!("set_links expected: {other:?}"),
    }
}

/// F569: the first press arms the trash, the second one deletes; the texts
/// say what is asked and what will be lost.
#[test]
fn the_second_press_deletes() {
    let mut harness = three_links();
    assert!(press(&mut harness, &link("bob")).is_empty());
    assert_eq!(links(&harness).1, ["bob"]);
    assert!(harness.view().confirming);
    let trash = mine(&harness).links.unwrap().links[1].remove.clone();
    assert_eq!(trash.question, "Supprimer ?");
    assert_eq!(trash.hint, "Supprimer ce lien de votre profil");
    wait(&mut harness, 500);
    let commands = press(&mut harness, &link("bob"));
    assert_eq!(kept(&commands).expect("sent"), ["alice", "carl"]);
    assert_eq!(links(&harness).1, [""; 0]);
}

/// F569: at 499 ms the second press does not count and the trash waits on;
/// at 500 ms it deletes.
#[test]
fn a_press_before_500_ms_does_not_count() {
    let mut harness = three_links();
    press(&mut harness, &link("bob"));
    wait(&mut harness, 499);
    assert!(press(&mut harness, &link("bob")).is_empty());
    assert_eq!(links(&harness).1, ["bob"]);
    wait(&mut harness, 1);
    assert!(kept(&press(&mut harness, &link("bob"))).is_some());
}

/// F569: back to normal after 4 s, the engine woken for it; a press then
/// arms again.
#[test]
fn it_goes_back_to_normal_after_four_seconds() {
    let mut harness = three_links();
    press(&mut harness, &link("bob"));
    assert_eq!(harness.model.arming_ends_in(), Some(Duration::from_secs(4)));
    wait(&mut harness, 3_999);
    assert_eq!(links(&harness).1, ["bob"]);
    wait(&mut harness, 1);
    assert_eq!(links(&harness).1, [""; 0]);
    assert_eq!(harness.model.arming_ends_in(), None);
    assert!(!harness.view().confirming);
    assert!(press(&mut harness, &link("bob")).is_empty());
    assert_eq!(links(&harness).1, ["bob"]);
}

/// F569: another target takes the place of the first one, which must then
/// be armed again.
#[test]
fn only_one_target_waits() {
    let mut harness = three_links();
    press(&mut harness, &link("alice"));
    wait(&mut harness, 1_000);
    assert!(press(&mut harness, &link("bob")).is_empty());
    assert_eq!(links(&harness).1, ["bob"]);
    wait(&mut harness, 1_000);
    assert!(press(&mut harness, &link("alice")).is_empty());
    assert_eq!(links(&harness), (names(), vec!["alice".into()]));
}

fn names() -> Vec<String> {
    ["alice", "bob", "carl"].map(str::to_owned).into()
}

/// F569: the list changes order between the two presses: the target goes,
/// not what took its rank.
#[test]
fn a_list_in_another_order_loses_the_right_one() {
    let mut harness = three_links();
    press(&mut harness, &link("alice"));
    let reordered = ["carl", "bob", "alice"].map(|handle| (LinkSite::Github, handle));
    reorder(&mut harness, &reordered);
    assert_eq!(links(&harness).0, ["carl", "bob", "alice"]);
    assert_eq!(links(&harness).1, ["alice"]);
    wait(&mut harness, 500);
    let commands = press(&mut harness, &link("alice"));
    assert_eq!(kept(&commands).expect("sent"), ["carl", "bob"]);
}

/// The list of links as another machine of mine left it.
fn reorder(harness: &mut Harness, links: &[(LinkSite, &str)]) {
    let links = profile(None, links).links;
    let page = super::super::profile::profile_page(&mut harness.model.panel).expect("tab");
    let mine = page.mine_on(ALPHA).expect("my profile");
    mine.links = links.as_slice().to_vec();
}

/// F569: Escape puts it back to normal and closes nothing; the next one
/// closes the page.
#[test]
fn escape_gives_it_up_first() {
    let mut harness = three_links();
    press(&mut harness, &link("bob"));
    harness.intent(Intent::Cancel);
    assert_eq!(links(&harness), (names(), Vec::new()));
    harness.intent(Intent::Cancel);
    assert!(harness.view().modal.is_none());
}

/// F569: a press elsewhere puts it back to normal; one that comes late, for
/// another target, does not.
#[test]
fn a_press_elsewhere_gives_it_up() {
    let mut harness = three_links();
    let disarm = |target| Intent::Gesture(GestureIntent::Disarm(target));
    press(&mut harness, &link("alice"));
    press(&mut harness, &link("bob"));
    harness.intent(disarm(link("alice")));
    assert_eq!(links(&harness).1, ["bob"]);
    harness.intent(disarm(link("bob")));
    assert_eq!(links(&harness).1, [""; 0]);
}

/// F569: another action, or the tab left, gives it up: nothing is armed on
/// the return.
#[test]
fn another_action_or_another_tab_gives_it_up() {
    let mut harness = three_links();
    press(&mut harness, &link("bob"));
    harness.intent(Intent::Profile(ProfileIntent::ChooseSite(LinkSite::Twitch)));
    assert_eq!(links(&harness).1, [""; 0]);
    press(&mut harness, &link("bob"));
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Audio));
    assert_eq!(harness.model.arming_ends_in(), None);
}

/// F569: the element gone, nothing waits; deleted already by another, a
/// second press is no error.
#[test]
fn a_gone_element_waits_no_more() {
    let mut harness = three_links();
    press(&mut harness, &link("bob"));
    reorder(&mut harness, &[(LinkSite::Github, "alice")]);
    harness.intent(Intent::HoverNotice(false));
    assert_eq!(harness.model.arming_ends_in(), None);
    wait(&mut harness, 500);
    assert!(press(&mut harness, &link("bob")).is_empty());
    let gone = ProfileIntent::RemoveLink(ALPHA, github("bob"));
    assert!(harness.intent(Intent::Profile(gone)).is_empty());
    let view = harness.view();
    assert_eq!((view.said(), view.confirming), (None, false));
}

/// A folder in "Your servers", its menu open, the clock stopped.
fn folder_menu() -> (Harness, FolderId) {
    let mut harness = three_servers();
    harness.model.storage.clock = Arc::new(TestClock::stopped());
    act(&mut harness, LibraryIntent::NewFolder);
    harness.intent(Intent::Cancel);
    let folder = library(&harness).folders[0].id;
    act(&mut harness, LibraryIntent::ToggleMenu(folder));
    (harness, folder)
}

/// F570, F176: the entry changes its text and the menu stays open after the
/// first press; the second one deletes the folder and closes the menu.
#[test]
fn the_menu_stays_open_after_the_first_press() {
    let (mut harness, folder) = folder_menu();
    let entry = |harness: &Harness| {
        let shown = library(harness).folders[0].clone();
        (shown.menu_open, shown.delete.text().to_owned())
    };
    assert_eq!(entry(&harness), (true, "Supprimer le dossier".into()));
    assert!(press(&mut harness, &ArmTarget::Folder(folder)).is_empty());
    assert_eq!(entry(&harness), (true, "Supprimer ?".into()));
    wait(&mut harness, 500);
    let commands = press(&mut harness, &ArmTarget::Folder(folder));
    assert!(saved_library(&commands).is_some());
    assert!(library(&harness).folders.is_empty());
    assert_eq!(harness.model.shelf.menu, None);
}

/// F569: the menu closed, its entry waits no more; Escape gives the entry up
/// before it closes the menu.
#[test]
fn a_closed_menu_waits_no_more() {
    let (mut harness, folder) = folder_menu();
    press(&mut harness, &ArmTarget::Folder(folder));
    harness.intent(Intent::Cancel);
    let shown = library(&harness).folders[0].clone();
    assert_eq!((shown.menu_open, shown.delete.armed), (true, false));
    press(&mut harness, &ArmTarget::Folder(folder));
    act(&mut harness, LibraryIntent::ToggleMenu(folder));
    act(&mut harness, LibraryIntent::ToggleMenu(folder));
    assert!(!library(&harness).folders[0].delete.armed);
    press(&mut harness, &ArmTarget::Folder(folder));
    harness.intent(Intent::RemoveServer(ServerId(1)));
    assert_eq!(harness.model.arming_ends_in(), None);
}

/// A press where the action is not possible arms nothing.
#[test]
fn nothing_arms_out_of_its_screen() {
    let (mut harness, folder) = folder_menu();
    press(&mut harness, &link("bob"));
    assert_eq!(harness.model.arming_ends_in(), None);
    harness.intent(Intent::OpenHome);
    press(&mut harness, &ArmTarget::Folder(folder));
    assert_eq!(harness.model.arming_ends_in(), None);
}
