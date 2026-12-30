//! The pencil in the model (F568, F176, F379): the first two names it
//! changes, a folder, saved on this machine, and a group, saved by the
//! server.

use disvoice_protocol::{
    ClientMessage, ConversationChange, DirectEvent, DirectRequest, ErrorCode, ServerMessage,
};

use super::Harness;
use super::direct::groups::{GROUP, in_group, our_group, trio};
use super::direct::{SERVER, listed, open, place};
use super::library::{act, library, rename, saved_library, three_servers};
use super::{ANNONCES, BOB, ME, channel, user};
use crate::app::command::{Command, Purpose};
use crate::app::focus::FocusArrival;
use crate::app::inline_edit::EditTarget;
use crate::app::intent::{DirectIntent, Field, GestureIntent, Intent, LibraryIntent};
use crate::app::view::NameView;
use crate::servers::{ConnectionStatus, RequestError, ServerEventKind};
use crate::state::conversations::fixtures::{group_of, update_of};

const OTHER: u64 = 51;

fn group(id: u64) -> EditTarget {
    EditTarget::Group(SERVER, place(id))
}

fn pencil(harness: &mut Harness, target: EditTarget) -> Vec<Command> {
    harness.intent(Intent::Gesture(GestureIntent::EditName(target)))
}

fn leave(harness: &mut Harness, target: EditTarget) -> Vec<Command> {
    harness.intent(Intent::Gesture(GestureIntent::LeaveName(target)))
}

fn typed(harness: &mut Harness, name: &str) {
    harness.intent(Intent::Edit(Field::Rename, name.into()));
}

fn enter(harness: &mut Harness) -> Vec<Command> {
    harness.intent(Intent::Submit(Field::Rename))
}

/// The name in the header of the displayed group.
fn title(harness: &Harness) -> NameView {
    let view = harness.server_view();
    view.chat().expect("a chat").title.clone()
}

/// The names asked of the server, with what their answer comes back to.
fn asked(commands: &[Command]) -> Vec<(Option<String>, Purpose)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Request {
                message: ClientMessage::Direct(DirectRequest::RenameConversation { name, .. }),
                purpose,
                ..
            } => Some((name.as_ref().map(ToString::to_string), purpose.clone())),
            _ => None,
        })
        .collect()
}

/// The only name asked, and the purpose of its request.
fn sent(commands: &[Command]) -> (Option<String>, Purpose) {
    let mut asked = asked(commands);
    assert_eq!(asked.len(), 1, "{commands:?}");
    asked.remove(0)
}

fn answered(harness: &mut Harness, purpose: Purpose, result: Result<(), RequestError>) {
    harness
        .model
        .request_answered(SERVER, purpose, result, &harness.states);
}

fn refused() -> Result<(), RequestError> {
    Err(RequestError::Rejected(ErrorCode::Forbidden))
}

const REFUSAL: &str = "Action réservée à la personne qui gère le groupe.";

/// The group renamed by someone else, or by me from elsewhere.
fn renamed(harness: &mut Harness, name: Option<&str>) {
    let update = update_of(
        &our_group(ME),
        trio(),
        (user(ME), name),
        ConversationChange::Renamed,
    );
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ConversationUpdated(update)),
    );
}

/// The displayed group, its field open with `name` typed.
fn typing(name: &str) -> Harness {
    let mut harness = in_group(ME);
    pencil(&mut harness, group(GROUP));
    typed(&mut harness, name);
    harness
}

/// F568, F379: the pencil opens the name in place, without a window, the
/// focus on its field, the whole text selected.
#[test]
fn the_pencil_opens_the_name_in_place() {
    let mut harness = in_group(ME);
    renamed(&mut harness, Some("Raid"));
    assert!(pencil(&mut harness, group(GROUP)).is_empty());
    let view = harness.view();
    assert_eq!(view.modal, None);
    assert_eq!(view.focus, Some(Field::Rename));
    assert_eq!(view.focus_arrival, FocusArrival::Opened);
    let field = view.field(Field::Rename).expect("the field");
    assert_eq!(field.text, "Raid");
    let title = title(&harness);
    assert_eq!(title.editing.expect("editing").target, group(GROUP));
    assert_eq!(title.pencil.expect("pencil").target, group(GROUP));
}

/// F379: an unnamed group opens an empty field, which says that no name is a
/// choice; the pencil of the others does not exist, and does nothing.
#[test]
fn an_unnamed_group_opens_empty_and_only_its_manager_renames() {
    let mut harness = in_group(ME);
    pencil(&mut harness, group(GROUP));
    let renaming = harness.view().renaming.expect("the field");
    assert_eq!(
        (renaming.field.text.as_str(), renaming.placeholder.as_str()),
        ("", "Sans nom")
    );
    assert_eq!(renaming.max_chars, 64);
    let mut harness = in_group(BOB);
    pencil(&mut harness, group(GROUP));
    assert_eq!(harness.view().renaming, None);
}

/// F572: Tab goes from the composer to the pencil of a group, for the one who
/// may rename it.
#[test]
fn the_pencil_of_a_group_is_reached_by_tab() {
    assert!(in_group(ME).view().reached_by_tab());
    assert!(!in_group(BOB).view().reached_by_tab());
}

/// F568, F318: Enter and a press elsewhere send the name; the field stays
/// until the answer, then closes. Empty, the group has no name.
#[test]
fn enter_and_a_press_elsewhere_save() {
    let ends: [fn(&mut Harness) -> Vec<Command>; 2] =
        [enter, |harness| leave(harness, group(GROUP))];
    for end in ends {
        let mut harness = typing(" Raid ");
        let (name, purpose) = sent(&end(&mut harness));
        assert_eq!(name.as_deref(), Some("Raid"));
        assert!(title(&harness).editing.is_some());
        answered(&mut harness, purpose, Ok(()));
        assert_eq!(title(&harness).editing, None);
        assert_eq!(harness.view().focus, Some(Field::Composer));
    }
    let mut harness = in_group(ME);
    renamed(&mut harness, Some("Raid"));
    pencil(&mut harness, group(GROUP));
    typed(&mut harness, "  ");
    assert_eq!(sent(&enter(&mut harness)).0, None);
}

/// F568: an unchanged name sends nothing, Escape gives it up.
#[test]
fn an_unchanged_or_cancelled_name_sends_nothing() {
    let mut harness = in_group(ME);
    pencil(&mut harness, group(GROUP));
    assert!(enter(&mut harness).is_empty());
    assert_eq!(title(&harness).editing, None);
    let mut harness = typing("Raid");
    assert!(harness.intent(Intent::Cancel).is_empty());
    assert_eq!(title(&harness).editing, None);
    assert!(leave(&mut harness, group(GROUP)).is_empty());
}

/// F568: invalid at Enter, the reason is under the field; a press elsewhere
/// gives it up, as it gives up an invalid name.
#[test]
fn an_invalid_name_stays_at_enter_and_is_given_up_elsewhere() {
    let mut harness = typing("a\u{7}b");
    assert!(enter(&mut harness).is_empty());
    let error = title(&harness).editing.expect("open").error;
    assert_eq!(
        error.as_deref(),
        Some("Le nom tient sur une ligne, sans caractère spécial.")
    );
    assert!(leave(&mut harness, group(GROUP)).is_empty());
    assert_eq!(title(&harness).editing, None);
    let mut harness = typing("a\u{7}b");
    assert!(leave(&mut harness, group(GROUP)).is_empty());
    assert_eq!(title(&harness).editing, None);
}

/// F568: refused by the server, the field stays with the reason under it,
/// nothing in the banner, and the keyboard is not taken from what I clicked;
/// a press elsewhere then gives the name up.
#[test]
fn a_refusal_of_the_server_stays_under_the_field() {
    let mut harness = typing("Raid");
    let (_, purpose) = sent(&leave(&mut harness, group(GROUP)));
    answered(&mut harness, purpose, refused());
    let error = title(&harness).editing.expect("open").error;
    assert_eq!(error.as_deref(), Some(REFUSAL));
    let view = harness.view();
    assert_eq!((view.said(), view.focus), (None, Some(Field::Composer)));
    assert!(leave(&mut harness, group(GROUP)).is_empty());
    assert_eq!(title(&harness).editing, None);
}

/// F568: a press on another tab saves, and shows the tab; the refusal that
/// comes after is said in the banner.
#[test]
fn a_press_on_another_place_saves_and_goes_there() {
    let mut harness = typing("Raid");
    let mut commands = leave(&mut harness, group(GROUP));
    commands.extend(harness.intent(Intent::SelectChannel(channel(ANNONCES))));
    let (name, purpose) = sent(&commands);
    assert_eq!(name.as_deref(), Some("Raid"));
    assert_eq!(harness.view().renaming, None);
    assert_eq!(title(&harness).text, "annonces");
    answered(&mut harness, purpose, refused());
    assert_eq!(harness.view().said(), Some(REFUSAL));
}

/// A place opened without a press (a notification, a shortcut) leaves the
/// field too: what is typed is not lost.
#[test]
fn a_row_that_leaves_the_screen_saves() {
    let mut harness = typing("Raid");
    let commands = harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    assert_eq!(sent(&commands).0.as_deref(), Some("Raid"));
    let mut harness = typing("Raid");
    let commands = harness.intent(Intent::Direct(DirectIntent::Leave(place(GROUP))));
    assert_eq!(sent(&commands).0.as_deref(), Some("Raid"));
    assert!(harness.view().modal.is_some());
}

/// F568: only one field is open. The refusal of the first one arrives once
/// the second is open: the banner says it, the second one is untouched.
#[test]
fn a_refusal_after_another_field_opened_goes_to_the_banner() {
    let other = group_of(OTHER, trio(), (user(ME), Some("Autre")));
    let mut harness = listed(vec![our_group(ME), other]);
    open(&mut harness, GROUP);
    pencil(&mut harness, group(GROUP));
    typed(&mut harness, "Raid");
    let (_, purpose) = sent(&enter(&mut harness));
    open(&mut harness, OTHER);
    pencil(&mut harness, group(OTHER));
    typed(&mut harness, "Mienne");
    answered(&mut harness, purpose, refused());
    let view = harness.view();
    assert_eq!(view.said(), Some(REFUSAL));
    let editing = title(&harness).editing.expect("second field open");
    assert_eq!((editing.target, editing.error), (group(OTHER), None));
    assert_eq!(view.renaming.expect("field").field.text, "Mienne");
}

/// The same target opened again: the answer to its first name does not close
/// the new field.
#[test]
fn an_old_answer_leaves_the_field_opened_again() {
    let mut harness = typing("Raid");
    let (_, purpose) = sent(&enter(&mut harness));
    harness.intent(Intent::Cancel);
    pencil(&mut harness, group(GROUP));
    typed(&mut harness, "Autre");
    answered(&mut harness, purpose, Ok(()));
    assert_eq!(harness.view().renaming.expect("field").field.text, "Autre");
}

/// F568: someone else changes the name, what I type stays.
#[test]
fn a_name_changed_by_another_keeps_my_typing() {
    let mut harness = typing("Raid");
    renamed(&mut harness, Some("Autre"));
    let view = harness.view();
    assert_eq!(view.renaming.expect("field").field.text, "Raid");
    assert_eq!(title(&harness).text, "Autre");
    assert_eq!(sent(&enter(&mut harness)).0.as_deref(), Some("Raid"));
}

/// F568: the row disappears, the field closes and the banner says so.
#[test]
fn a_gone_row_closes_the_field_and_says_so() {
    let mut harness = typing("Raid");
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ConversationClosed {
            channel_id: place(GROUP),
        }),
    );
    let view = harness.view();
    assert_eq!(view.renaming, None);
    assert_eq!(
        view.said(),
        Some("Ce que vous renommiez n'existe plus : rien n'a été enregistré.")
    );
}

/// The connection cut: the field stays, with what is typed.
#[test]
fn a_cut_connection_keeps_the_field() {
    let mut harness = typing("Raid");
    harness.event(
        SERVER,
        ServerEventKind::Status(ConnectionStatus::Connecting),
    );
    assert_eq!(harness.view().renaming.expect("field").field.text, "Raid");
}

/// F176: a folder has its pencil; its name is saved at once, and the field
/// closes.
#[test]
fn a_folder_is_renamed_by_its_pencil() {
    let mut harness = three_servers();
    act(&mut harness, LibraryIntent::NewFolder);
    enter(&mut harness);
    let folder = library(&harness).folders[0].clone();
    let shown = folder.name.pencil.expect("a pencil");
    assert_eq!(
        (shown.target.clone(), shown.hint.as_str()),
        (EditTarget::Folder(folder.id), "Renommer")
    );
    rename(&mut harness, folder.id);
    // No longer name can be typed than a folder takes.
    assert_eq!(harness.view().renaming.expect("field").max_chars, 32);
    typed(&mut harness, "Jeux");
    let commands = leave(&mut harness, shown.target);
    assert!(saved_library(&commands).is_some());
    let name = library(&harness).folders[0].name.clone();
    assert_eq!((name.text.as_str(), name.editing), ("Jeux", None));
}

/// F568: a press on the pencil of another row saves the first name, then
/// opens the second one; the late press out of the first does nothing.
#[test]
fn another_pencil_saves_the_first_name() {
    let mut harness = three_servers();
    act(&mut harness, LibraryIntent::NewFolder);
    enter(&mut harness);
    act(&mut harness, LibraryIntent::NewFolder);
    enter(&mut harness);
    let folders = library(&harness).folders;
    rename(&mut harness, folders[0].id);
    typed(&mut harness, "Un");
    assert!(saved_library(&rename(&mut harness, folders[1].id)).is_some());
    leave(&mut harness, EditTarget::Folder(folders[0].id));
    let view = library(&harness);
    assert_eq!(view.folders[0].name.text, "Un");
    assert!(view.folders[1].name.editing.is_some());
}

/// A press out of the field closes no menu and gives up nothing else: the
/// click that follows does it.
#[test]
fn a_press_out_of_the_field_keeps_the_menus() {
    let mut harness = three_servers();
    act(&mut harness, LibraryIntent::NewFolder);
    let folder = library(&harness).folders[0].id;
    act(&mut harness, LibraryIntent::ToggleMenu(folder));
    leave(&mut harness, EditTarget::Folder(folder));
    assert!(library(&harness).folders[0].menu_open);
}
