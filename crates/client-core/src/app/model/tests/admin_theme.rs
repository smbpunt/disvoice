//! The "Theme" tab of the admin menu before anything is sent (F500, F501,
//! F506, F507, F512), without a network: who has it, what it says of a file,
//! and what stays of it when one leaves. Helpers shared with
//! `admin_theme_sending`.

use disvoice_protocol::{Role, ServerMessage, ThemeId};
use disvoice_theme::MAX_PROBLEMS;

use super::Harness;
use super::server_theme::{DEUX, UN, announce, answer, asked, give, lose, on_un, toggle_ignored};
use crate::app::command::Command;
use crate::app::intent::{AdminIntent, AdminTab, Intent, ServerThemeIntent};
use crate::app::themes::import::{ImportRefusal, PreparedTheme, read_theme};
use crate::app::themes::samples::{given, prepared, theme, theme_id};
use crate::app::view::{AdminThemeView, ModalView, ThemeNoticeTone, ThemeNoticeView};
use crate::servers::ServerId;

/// Opens the "Theme" tab of "Un"; nothing is asked.
pub(super) fn open(harness: &mut Harness) {
    harness.intent(Intent::Admin(AdminIntent::Open));
    let shown = harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Theme)));
    assert!(shown.is_empty(), "{shown:?}");
}

/// The tab on screen.
pub(super) fn tab(harness: &Harness) -> Option<AdminThemeView> {
    match harness.view().modal {
        Some(ModalView::Admin(admin)) => admin.theme,
        _ => None,
    }
}

#[track_caller]
pub(super) fn notice(harness: &Harness) -> ThemeNoticeView {
    let tab = tab(harness).expect("theme tab");
    tab.notice.expect("something said")
}

pub(super) fn act(harness: &mut Harness, action: ServerThemeIntent) -> Vec<Command> {
    harness.intent(Intent::ServerTheme(action))
}

/// "Yes" to what is asked.
#[track_caller]
pub(super) fn accept(harness: &mut Harness) -> Vec<Command> {
    let accept = notice(harness).accept.expect("a question");
    harness.intent(accept.intent)
}

/// A file is chosen for `server`; the ticket of its preparation, the only
/// effect.
#[track_caller]
pub(super) fn choose(harness: &mut Harness, server: ServerId) -> u64 {
    let chosen = ServerThemeIntent::Choose(server, "neon.toml".into());
    match act(harness, chosen).as_slice() {
        [Command::PrepareTheme { ticket, .. }] => *ticket,
        other => panic!("a preparation expected: {other:?}"),
    }
}

/// The file is prepared; nothing is ever sent then.
#[track_caller]
pub(super) fn arrive(
    harness: &mut Harness,
    ticket: u64,
    outcome: Result<PreparedTheme, ImportRefusal>,
) {
    let mut commands = harness.model.theme_prepared(ticket, outcome);
    commands.extend(harness.settle_themes());
    assert!(commands.is_empty(), "{commands:?}");
}

/// The theme `name` is on screen of "Un", about to be given.
#[track_caller]
pub(super) fn offer(harness: &mut Harness, name: &str, image: Option<&str>) {
    let ticket = choose(harness, UN);
    let theme = PreparedTheme::clone(&prepared(name, image));
    arrive(harness, ticket, Ok(theme));
    assert!(notice(harness).text.contains(name));
}

pub(super) fn role(harness: &mut Harness, role: Role) -> Vec<Command> {
    let me = harness.states.servers[&UN].user_id();
    harness.message(UN, ServerMessage::RoleChanged { user_id: me, role })
}

fn read(values: &str) -> Result<PreparedTheme, ImportRefusal> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("theme.toml");
    std::fs::write(&file, values).unwrap();
    read_theme(&file)
}

/// F506: a member has neither the screen nor its actions.
#[test]
fn a_member_has_no_screen() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    announce(&mut harness, UN, Some(theme_id(1)));
    harness.intent(Intent::Admin(AdminIntent::Open));
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Theme)));
    assert_eq!(harness.view().modal, None);
    for action in [
        ServerThemeIntent::Choose(UN, "neon.toml".into()),
        ServerThemeIntent::Send,
        ServerThemeIntent::Remove,
        ServerThemeIntent::ConfirmRemove,
    ] {
        assert!(act(&mut harness, action).is_empty());
    }
}

/// F506: the theme in place, by its name and its preview, or that there is
/// none; "Remove" only if there is one.
#[test]
fn the_tab_shows_the_theme_in_place() {
    let mut harness = on_un();
    open(&mut harness);
    let empty = tab(&harness).unwrap();
    assert!(empty.current.contains("pas de thème"), "{}", empty.current);
    assert_eq!((empty.preview, empty.remove), (None, None));
    assert_eq!(empty.choose, "Importer un thème");

    let place = given(1, None);
    let announced = announce(&mut harness, UN, Some(place.id));
    let ticket = asked(UN, &announced);
    let awaited = tab(&harness).unwrap();
    assert!(
        awaited.current.contains("pas encore"),
        "{}",
        awaited.current
    );
    assert_eq!(awaited.preview, None);

    answer(&mut harness, UN, ticket, Ok(Some(place)));
    let shown = tab(&harness).unwrap();
    assert!(shown.current.contains("Serveur 1"), "{}", shown.current);
    let preview = shown.preview.expect("preview");
    assert_eq!(preview.theme.name.as_str(), "Serveur 1");
    assert!(harness.view().previews_theme());
    assert_eq!(shown.choose, "Remplacer le thème");
    assert!(shown.choosable && shown.remove.is_some() && shown.notice.is_none());
}

/// F510: an admin who ignores the themes of the servers does not have this
/// one, and is told why.
#[test]
fn ignored_themes_are_explained() {
    let mut harness = on_un();
    toggle_ignored(&mut harness);
    announce(&mut harness, UN, Some(theme_id(1)));
    open(&mut harness);
    let shown = tab(&harness).unwrap();
    assert!(shown.current.contains("Ignorer les thèmes"));
    assert_eq!(shown.preview, None);
    assert!(shown.remove.is_some());
}

/// F500, F506: a refused file is said as in "Appearance", every problem of it,
/// and nothing has left.
#[test]
fn the_problems_are_told_before_any_sending() {
    let mut harness = on_un();
    open(&mut harness);
    let ticket = choose(&mut harness, UN);
    let reading = tab(&harness).unwrap();
    assert!(!reading.choosable);
    assert_eq!(reading.notice.unwrap().dismiss, None);

    let unknown: String = (0..60).map(|n| format!("inconnue_{n} = 1\n")).collect();
    let refusal = read(&format!("{unknown}{}", theme("Alpha", None))).unwrap_err();
    let ImportRefusal::Invalid(rejected) = &refusal else {
        panic!("{refusal:?}");
    };
    let more = rejected.more();
    arrive(&mut harness, ticket, Err(refusal));
    let said = notice(&harness);
    assert_eq!(said.tone, ThemeNoticeTone::Failure);
    assert_eq!(said.lines.len(), MAX_PROBLEMS);
    assert_eq!(said.lines.len() + more, 60);
    assert!(said.more.unwrap().contains(&more.to_string()));
    assert_eq!(said.accept, None);

    assert!(act(&mut harness, ServerThemeIntent::Send).is_empty());
    assert!(harness.intent(said.give_up).is_empty());
    assert_eq!(tab(&harness).unwrap().notice, None);
}

/// F501, F506: the texts that are hard to read come with the question, and do
/// not prevent the answer. The new theme is previewed with its image.
#[test]
fn the_warnings_come_with_the_question() {
    let mut harness = on_un();
    open(&mut harness);
    let hard = theme("Alpha", None).replace("body = \"#", "body = \"#0E0F13\" # \"#");
    let hard = read(&hard).unwrap();
    assert!(!hard.warnings.is_empty());
    let ticket = choose(&mut harness, UN);
    arrive(&mut harness, ticket, Ok(hard));
    let said = notice(&harness);
    assert_eq!(said.tone, ThemeNoticeTone::Plain);
    assert!(said.lines.iter().any(|line| line.place == "colors.body"));
    assert!(said.text.contains("à lire") && said.accept.is_some());

    offer(&mut harness, "Beta", Some("fond.png"));
    let preview = tab(&harness).unwrap().preview.expect("preview");
    assert!(preview.title.contains("nouveau"));
    assert_eq!(preview.theme.name.as_str(), "Beta");
    assert!(preview.picture.is_some());
    assert_eq!(harness.view().theme.name.as_str(), "Dark", "not applied");
}

/// Another file supersedes the one being read, or shown; the late one is
/// dropped.
#[test]
fn the_last_file_chosen_wins() {
    let mut harness = on_un();
    open(&mut harness);
    let first = choose(&mut harness, UN);
    offer(&mut harness, "Beta", None);
    let late = PreparedTheme::clone(&prepared("Alpha", None));
    arrive(&mut harness, first, Ok(late));
    assert!(notice(&harness).text.contains("Beta"));
}

/// F68: Escape gives up the question, then closes the menu; a click beside
/// loses nothing.
#[test]
fn escape_gives_up_the_question_first() {
    let mut harness = on_un();
    open(&mut harness);
    offer(&mut harness, "Alpha", None);
    harness.intent(Intent::DismissOutside);
    assert!(tab(&harness).unwrap().notice.is_some());
    harness.intent(Intent::Cancel);
    assert_eq!(tab(&harness).unwrap().notice, None);
    harness.intent(Intent::Cancel);
    assert_eq!(tab(&harness), None);
}

/// The menu closed takes the question along; closed during the reading, what
/// is read waits for it. The file picker may answer once another server is on
/// screen: nothing is said there.
#[test]
fn what_is_said_waits_at_its_server() {
    let mut harness = on_un();
    harness.connect(2, "Deux", Role::Admin);
    open(&mut harness);
    offer(&mut harness, "Alpha", None);
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Server)));
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Theme)));
    assert!(
        notice(&harness).accept.is_some(),
        "another tab loses nothing"
    );
    harness.model.close_panel();
    harness.settle_themes();
    open(&mut harness);
    assert_eq!(tab(&harness).unwrap().notice, None);

    harness.model.close_panel();
    harness.intent(Intent::SelectServer(DEUX));
    let ticket = choose(&mut harness, UN);
    open(&mut harness);
    assert_eq!(tab(&harness).unwrap().server, DEUX);
    let theme = PreparedTheme::clone(&prepared("Alpha", None));
    arrive(&mut harness, ticket, Ok(theme));
    assert_eq!(tab(&harness).unwrap().notice, None);
    assert_eq!(harness.view().notice, None);

    harness.model.close_panel();
    harness.intent(Intent::SelectServer(UN));
    open(&mut harness);
    assert!(notice(&harness).text.contains("Alpha"));
}

/// F506: the right lost, the screen goes with what it held; it does not come
/// back with the right.
#[test]
fn a_demoted_admin_loses_the_screen() {
    let mut harness = on_un();
    open(&mut harness);
    offer(&mut harness, "Alpha", None);
    role(&mut harness, Role::Member);
    assert_eq!(tab(&harness), None);
    assert!(act(&mut harness, ServerThemeIntent::Send).is_empty());
    role(&mut harness, Role::Admin);
    open(&mut harness);
    assert_eq!(tab(&harness).unwrap().notice, None);

    let ticket = choose(&mut harness, UN);
    role(&mut harness, Role::Member);
    let late = PreparedTheme::clone(&prepared("Alpha", None));
    arrive(&mut harness, ticket, Ok(late));
    role(&mut harness, Role::Admin);
    open(&mut harness);
    assert_eq!(tab(&harness).unwrap().notice, None);
}

/// The connection lost, the theme shown stays, to be given later.
#[test]
fn a_theme_shown_outlives_the_connection() {
    let mut harness = on_un();
    open(&mut harness);
    offer(&mut harness, "Alpha", None);
    lose(&mut harness, UN);
    let work = harness.model.admin_themes.get(UN).expect("still there");
    assert!(work.step.offer().is_some());
}

/// F506: the question is about one theme; it goes if that one does.
#[test]
fn a_theme_changed_by_another_admin_ends_the_question() {
    let mut harness = on_un();
    open(&mut harness);
    give(&mut harness, UN, &given(1, None));
    act(&mut harness, ServerThemeIntent::Remove);
    let asked = notice(&harness);
    assert!(asked.text.contains("Serveur 1") && asked.accept.unwrap().removes);
    announce(&mut harness, UN, Some(theme_id(2)));
    assert_eq!(tab(&harness).unwrap().notice, None, "asked about another");
    assert!(act(&mut harness, ServerThemeIntent::ConfirmRemove).is_empty());

    act(&mut harness, ServerThemeIntent::Remove);
    announce(&mut harness, UN, None::<ThemeId>);
    let gone = tab(&harness).unwrap();
    assert_eq!((gone.notice, gone.remove), (None, None));
}
