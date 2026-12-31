//! The grid of the "GIF" tab (F251, F588): search in the whole library, pencil
//! and trash that keep the place.

mod renewed;

use std::sync::Arc;
use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{ErrorCode, FileRequest, GifItem, GifName, RenameGif};

use super::super::Harness;
use super::super::pins::SERVER;
use super::super::storage::{TestClock, advance};
use super::admin::{gif_admin, requests_sent, tab};
use super::{answer, asked, cursors, gif, gif_id};
use crate::app::arming::ArmTarget;
use crate::app::command::{Command, Purpose};
use crate::app::inline_edit::EditTarget;
use crate::app::intent::{AdminIntent, AdminTab, Field, GestureIntent, GifIntent, Intent};
use crate::app::view::{GifCellView, GifListBody, GifListFooter};
use crate::servers::RequestError;

/// The tab with these GIFs, a next page after them or not.
fn library(ids: &[&str], next: Option<&str>) -> Harness {
    let mut harness = gif_admin();
    harness.model.storage.clock = Arc::new(TestClock::stopped());
    let ticket = first_page(&search(&mut harness, "chat"));
    answer(&mut harness, ticket, page(ids), next);
    harness
}

fn page(ids: &[&str]) -> Vec<GifItem> {
    ids.iter().map(|id| gif(id)).collect()
}

fn search(harness: &mut Harness, text: &str) -> Vec<Command> {
    harness.intent(Intent::Edit(Field::GifQuery, text.into()))
}

/// The ticket of the only page asked, a first one.
fn first_page(commands: &[Command]) -> u64 {
    assert_eq!(cursors(commands), [None], "{commands:?}");
    asked(commands)[0].0
}

fn cells(harness: &Harness) -> Vec<GifCellView> {
    match tab(harness).list.expect("the grid").body {
        GifListBody::Cells(cells) => cells,
        GifListBody::Empty(_) => Vec::new(),
    }
}

fn names(harness: &Harness) -> Vec<String> {
    cells(harness).into_iter().map(|cell| cell.name).collect()
}

fn why_empty(harness: &Harness) -> String {
    match tab(harness).list.expect("the grid").body {
        GifListBody::Empty(why) => why,
        GifListBody::Cells(cells) => panic!("{cells:?}"),
    }
}

/// Number of the list: the grid goes back to its top when it changes.
fn place(harness: &Harness) -> u64 {
    tab(harness).list.expect("the grid").key
}

fn pencil(harness: &mut Harness, id: &str) {
    let target = EditTarget::Gif(SERVER, gif_id(id));
    harness.intent(Intent::Gesture(GestureIntent::EditName(target)));
}

/// `id` renamed by its pencil: what leaves at Enter.
fn rename(harness: &mut Harness, id: &str, name: &str) -> Vec<Command> {
    pencil(harness, id);
    harness.intent(Intent::Edit(Field::Rename, name.into()));
    harness.intent(Intent::Submit(Field::Rename))
}

fn press(harness: &mut Harness, id: &str) -> Vec<Command> {
    let target = ArmTarget::Gif(SERVER, gif_id(id));
    harness.intent(Intent::Gesture(GestureIntent::Arm(target)))
}

/// Both presses on the trash of `id`.
fn remove(harness: &mut Harness, id: &str) -> Vec<Command> {
    assert!(press(harness, id).is_empty());
    advance(harness, Duration::from_millis(500));
    press(harness, id)
}

/// The only request among the effects.
fn request(commands: &[Command]) -> (FileRequest, Purpose) {
    let mut sent = requests_sent(commands);
    assert_eq!(sent.len(), 1, "{commands:?}");
    sent.remove(0)
}

fn answered(
    harness: &mut Harness,
    purpose: Purpose,
    result: Result<(), ErrorCode>,
) -> Vec<Command> {
    let result = result.map_err(RequestError::Rejected);
    harness
        .model
        .request_answered(SERVER, purpose, result, &harness.states)
}

fn armed(harness: &Harness) -> usize {
    let trashes = cells(harness).into_iter().filter_map(|cell| cell.changes);
    trashes.filter(|changes| changes.remove.armed).count()
}

/// F588: what is typed is searched in the whole library; the cross brings it
/// back.
#[test]
fn the_search_filters_the_whole_library() {
    let mut harness = gif_admin();
    assert_eq!(tab(&harness).search.expect("a search").clear, None);
    let commands = search(&mut harness, " danse ");
    assert_eq!(asked(&commands)[0].1.as_deref(), Some("danse"));
    answer(&mut harness, asked(&commands)[0].0, Vec::new(), None);
    assert_eq!(why_empty(&harness), "Aucun GIF ne correspond.");
    let cross = tab(&harness).search.and_then(|search| search.clear);
    let commands = harness.intent(cross.expect("the cross").intent);
    assert_eq!(tab(&harness).search.expect("a search").field.text, "");
    assert_eq!(asked(&commands)[0].1, None);
    answer(&mut harness, asked(&commands)[0].0, page(&["a", "b"]), None);
    assert_eq!(names(&harness), ["chat a", "chat b"]);
}

/// X169: the server does not search one letter: the whole library stays, and
/// comes back when a search is erased down to it.
#[test]
fn one_letter_shows_the_whole_library() {
    let mut harness = gif_admin();
    let before = place(&harness);
    for text in ["c", "", " ", "c h"] {
        assert!(asked(&search(&mut harness, text)).is_empty(), "{text:?}");
        assert_eq!(names(&harness), ["chat a"]);
        assert_eq!(place(&harness), before);
    }
    let commands = search(&mut harness, "ch");
    assert_eq!(asked(&commands)[0].1.as_deref(), Some("ch"));
    answer(&mut harness, asked(&commands)[0].0, page(&["b"]), None);
    let commands = search(&mut harness, "c");
    assert_eq!(asked(&commands)[0].1, None);
}

/// F588: the answer of an earlier search is ignored, whether it comes before or
/// after that of the last one is asked.
#[test]
fn the_answer_of_an_old_search_is_ignored() {
    let mut harness = gif_admin();
    let old = asked(&search(&mut harness, "ch"))[0].0;
    assert!(asked(&search(&mut harness, "chien")).is_empty());
    let commands = answer(&mut harness, old, page(&["old"]), Some("old"));
    assert!(names(&harness).is_empty());
    let pages = asked(&commands);
    assert_eq!(pages[0].1.as_deref(), Some("chien"));
    answer(&mut harness, old, page(&["old"]), None);
    assert!(names(&harness).is_empty());
    answer(&mut harness, pages[0].0, page(&["b"]), None);
    assert_eq!(names(&harness), ["chat b"]);
}

/// F588: "See more" goes on with the search, after what is shown.
#[test]
fn see_more_goes_on_with_the_search() {
    let mut harness = library(&["a", "b"], Some("p2"));
    let footer = tab(&harness).list.expect("the grid").footer;
    let GifListFooter::More(more) = footer else {
        panic!("{footer:?}");
    };
    let commands = harness.intent(more.intent);
    assert_eq!(cursors(&commands), [Some("p2".to_owned())]);
    assert_eq!(asked(&commands)[0].1.as_deref(), Some("chat"));
    answer(&mut harness, asked(&commands)[0].0, page(&["c"]), None);
    assert_eq!(names(&harness), ["chat a", "chat b", "chat c"]);
}

/// F251, F588: the pencil renames in place: nothing is asked again, the grid
/// keeps its place, its pages and the search, even if the name no longer
/// matches it.
#[test]
fn a_renamed_gif_keeps_its_place() {
    let mut harness = library(&["a", "b", "c"], Some("p2"));
    let before = place(&harness);
    let (message, purpose) = request(&rename(&mut harness, "b", " matou "));
    let expected = RenameGif {
        gif_id: gif_id("b"),
        name: GifName::new("matou").unwrap(),
    };
    assert_eq!(message, FileRequest::RenameGif(expected));
    assert_eq!(names(&harness)[1], "chat b", "until the answer");
    assert!(answered(&mut harness, purpose, Ok(())).is_empty());
    assert_eq!(names(&harness), ["chat a", "matou", "chat c"]);
    assert!(harness.view().renaming.is_none());
    assert_eq!(place(&harness), before);
    let commands = harness.intent(Intent::Gifs(GifIntent::More));
    assert_eq!(cursors(&commands), [Some("p2".to_owned())]);
}

/// F568: a name that cannot be a GIF's sends nothing and says why; so does the
/// refusal of the server, in the banner once the field is gone.
#[test]
fn a_refused_name_says_why() {
    let mut harness = library(&["a"], None);
    let why = |harness: &Harness| {
        let changes = cells(harness).remove(0).changes.expect("an admin");
        changes.name.editing.and_then(|field| field.error)
    };
    assert!(requests_sent(&rename(&mut harness, "a", "  ")).is_empty());
    let rule = "Un nom de GIF fait 1 à 64 caractères, sur une ligne.";
    assert_eq!(why(&harness).as_deref(), Some(rule));
    for closed in [false, true] {
        let mut harness = library(&["a"], None);
        let (_, purpose) = request(&rename(&mut harness, "a", "matou"));
        if closed {
            harness.intent(Intent::Cancel);
        }
        answered(&mut harness, purpose, Err(ErrorCode::Forbidden));
        assert_eq!(why(&harness).is_some(), !closed);
        let said = harness.view().said().map(str::to_owned);
        assert_eq!(said.is_some(), closed);
        assert!(said.is_none_or(|said| said.starts_with("GIF non renommé")));
        assert_eq!(names(&harness), ["chat a"]);
    }
}

/// F251, F569, F588: one press or a double click sends nothing; the second one
/// removes, and only this cell leaves.
#[test]
fn a_removed_gif_leaves_its_place_alone() {
    let mut harness = library(&["a", "b", "c"], Some("p2"));
    let before = place(&harness);
    assert!(press(&mut harness, "b").is_empty());
    assert!(press(&mut harness, "b").is_empty(), "a double click");
    assert_eq!(armed(&harness), 1);
    advance(&mut harness, Duration::from_millis(500));
    let (message, purpose) = request(&press(&mut harness, "b"));
    let gif_id = gif_id("b");
    assert_eq!(message, FileRequest::RemoveGif { gif_id });
    let commands = answered(&mut harness, purpose, Ok(()));
    assert!(asked(&commands).is_empty(), "not asked again");
    assert_eq!(names(&harness), ["chat a", "chat c"]);
    assert_eq!((place(&harness), armed(&harness)), (before, 0));
}

/// The last GIF shown removed: the page after comes, or the grid says it is
/// empty.
#[test]
fn an_emptied_grid_asks_for_the_rest() {
    for next in [Some("p2"), None] {
        let mut harness = library(&["a"], next);
        let (_, purpose) = request(&remove(&mut harness, "a"));
        let commands = answered(&mut harness, purpose, Ok(()));
        let expected: Vec<_> = next.map(|next| Some(next.to_owned())).into_iter().collect();
        assert_eq!(cursors(&commands), expected);
        if next.is_none() {
            assert_eq!(why_empty(&harness), "Aucun GIF ne correspond.");
        }
    }
}

/// F568, F569: another admin removed it first: no error for a trash; a pencil
/// closes its field and says so. The cell goes. Any other refusal is said.
#[test]
fn a_gif_already_gone_leaves_the_grid() {
    let mut harness = library(&["a", "b"], None);
    let (_, purpose) = request(&remove(&mut harness, "a"));
    answered(&mut harness, purpose, Err(ErrorCode::NotFound));
    assert_eq!(names(&harness), ["chat b"]);
    assert_eq!(tab(&harness).error, None);
    let (_, purpose) = request(&rename(&mut harness, "b", "matou"));
    answered(&mut harness, purpose, Err(ErrorCode::NotFound));
    assert!(names(&harness).is_empty());
    assert!(harness.view().renaming.is_none());
    let gone = "Ce que vous renommiez n'existe plus : rien n'a été enregistré.";
    assert_eq!(harness.view().said(), Some(gone));

    let mut harness = library(&["a"], None);
    let (_, purpose) = request(&remove(&mut harness, "a"));
    answered(&mut harness, purpose, Err(ErrorCode::Forbidden));
    assert_eq!(names(&harness), ["chat a"]);
    let error = tab(&harness).error.unwrap_or_default();
    assert!(error.starts_with("GIF non supprimé"), "{error}");
}

/// F569: scrolled away, or out of the tab, a trash waits no more and a name is
/// saved, as by a press elsewhere.
#[test]
fn a_gif_scrolled_away_gives_up() {
    let leaves: [fn(&mut Harness) -> Vec<Command>; 2] = [
        |harness| harness.intent(Intent::Gifs(GifIntent::Near(vec![gif_id("b")]))),
        |harness| harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Server))),
    ];
    for leave in leaves {
        let mut harness = library(&["a", "b"], None);
        let drawn = vec![gif_id("a"), gif_id("b")];
        press(&mut harness, "a");
        harness.intent(Intent::Gifs(GifIntent::Near(drawn)));
        assert!(harness.view().confirming, "still drawn");
        leave(&mut harness);
        assert!(!harness.view().confirming);

        let mut harness = library(&["a", "b"], None);
        pencil(&mut harness, "a");
        harness.intent(Intent::Edit(Field::Rename, "matou".into()));
        assert_eq!(requests_sent(&leave(&mut harness)).len(), 1);
        assert!(harness.view().renaming.is_none());
    }
}

/// The tab pressed again keeps the grid; the pencil and the trash take away
/// what the last refusal said.
#[test]
fn the_tab_pressed_again_and_the_last_refusal() {
    let mut harness = library(&["a", "b"], None);
    let before = place(&harness);
    let again = Intent::Admin(AdminIntent::ShowTab(AdminTab::Gifs));
    assert!(asked(&harness.intent(again)).is_empty());
    assert_eq!(place(&harness), before);
    let gestures: [fn(&mut Harness); 2] = [
        |harness| pencil(harness, "a"),
        |harness| {
            press(harness, "b");
        },
    ];
    for gesture in gestures {
        let (_, purpose) = request(&remove(&mut harness, "a"));
        answered(&mut harness, purpose, Err(ErrorCode::Forbidden));
        assert!(tab(&harness).error.is_some());
        gesture(&mut harness);
        assert_eq!(tab(&harness).error, None);
        harness.intent(Intent::Cancel);
    }
}

/// F588: the text searched stays from one tab to the other; the picker of the
/// chat has neither pencil nor trash, and its search asks nothing for one
/// letter (F221).
#[test]
fn the_picker_keeps_its_ways() {
    let mut harness = library(&["a"], None);
    let show = |tab| Intent::Admin(AdminIntent::ShowTab(tab));
    harness.intent(show(AdminTab::Members));
    let commands = harness.intent(show(AdminTab::Gifs));
    assert_eq!(asked(&commands)[0].1.as_deref(), Some("chat"));

    let mut harness = super::super::pins::opened(Role::Admin);
    let ticket = super::gif_tab(&mut harness);
    answer(&mut harness, ticket, page(&["a"]), None);
    let list = super::picker(&harness).gifs.expect("the tab").list;
    let GifListBody::Cells(cells) = list.body else {
        panic!("{list:?}");
    };
    assert_eq!(cells[0].changes, None);
}

/// The page closes with the role: nothing stays open on the library.
#[test]
fn the_field_leaves_with_the_role() {
    let mut harness = library(&["a"], None);
    pencil(&mut harness, "a");
    let role = super::super::alerts::role(super::super::ME, Role::Member);
    harness.message(SERVER, role);
    assert!(harness.view().renaming.is_none());
    assert!(harness.view().modal.is_none());
}
