//! The question asked over the administration page (F596, F609, F614), and
//! the list of boxes unfolded in its settings (F604).

use disvoice_protocol::{CategoryId, ClientMessage, ErrorCode, Impact};

use super::admin_agreement::opening;
use super::admin_channels::{act, of_channel, open_settings, rows};
use super::admin_page_escape::{page, to_another_tab_and_back};
use super::storage::{A, panel};
use super::{BOB, DISCUSSION, Harness, SALON, channel, open_card};
use crate::app::TabGround;
use crate::app::arming::ArmTarget;
use crate::app::command::Command;
use crate::app::inline_edit::EditTarget;
use crate::app::intent::{
    AdminChannelIntent, AdminIntent, AdminTab, AdminTarget, Field, GestureIntent, Intent, SelectId,
};
use crate::app::model::admin::agreement::Change;
use crate::app::panels::Panel;
use crate::app::panels::admin::{AdminPanel, Question};
use crate::app::view::admin::parts::check_list;
use crate::app::view::{CheckListView, CheckRowView, CheckState};
use crate::i18n::AdminAction;
use crate::servers::{ConnectionStatus, RequestError, RetryCause, ServerEventKind};
use crate::state::Role;

fn place() -> AdminTarget {
    AdminTarget::Channel(channel(DISCUSSION))
}

/// What a change that opens so many channels would do.
fn impact(channels: usize) -> Impact {
    let all: [(u64, &[u64], &[u64]); 2] = [(DISCUSSION, &[], &[3]), (SALON, &[], &[3])];
    opening(channels.try_into().unwrap(), &all[..channels])
}

/// What "yes" sends, asked about so many channels.
fn yes(channels: usize) -> AdminIntent {
    AdminIntent::Agree(impact(channels).id)
}

fn admin(harness: &mut Harness) -> &mut AdminPanel {
    match harness.model.panel.as_mut() {
        Some(Panel::Admin(panel)) => panel,
        other => panic!("not the administration page: {other:?}"),
    }
}

/// The category is deleted, which would open so many channels.
fn asking(channels: usize) -> Question {
    let request = ClientMessage::DeleteCategory {
        category_id: CategoryId::new(1).unwrap(),
        confirmed: None,
    };
    Question {
        change: Change {
            request,
            action: AdminAction::DeleteCategory,
        },
        impact: impact(channels),
        order: None,
        renewed: false,
    }
}

/// The server asks, as its answer does; then what follows any event.
fn ask(harness: &mut Harness, channels: usize) {
    admin(harness).ask(asking(channels));
    harness.event(A, ServerEventKind::Status(ConnectionStatus::Connected));
}

/// Its title and whether "yes" may be pressed.
fn asked(harness: &Harness) -> Option<(String, bool)> {
    let question = panel(harness).question?;
    Some((question.title, question.confirm.is_some()))
}

fn shows(channels: usize, ready: bool) -> Option<(String, bool)> {
    let title = match channels {
        1 => "« discussion » sera visible par plus de monde",
        _ => "2 canaux seront visibles par plus de monde",
    };
    Some((title.to_owned(), ready))
}

/// F578: Escape closes the question, then what was open on the page.
#[test]
fn escape_closes_the_question_first() {
    let mut harness = page(AdminTab::Channels);
    open_settings(&mut harness, DISCUSSION);
    ask(&mut harness, 1);
    let view = panel(&harness).question.expect("a question");
    assert_eq!(view.channels[0].rows[0].name, "discussion");
    assert_eq!(view.agree, "Supprimer");
    assert_eq!(view.confirm, Some(Intent::Admin(yes(1))));
    assert!(harness.intent(Intent::Cancel).is_empty());
    assert_eq!(asked(&harness), None);
    assert!(panel(&harness).channels.settings.is_some());
    harness.intent(Intent::Cancel);
    assert!(panel(&harness).channels.settings.is_none());
    harness.intent(Intent::Cancel);
    assert!(harness.view().modal.is_none());
}

/// F604: the list unfolded closes before the settings that hold it.
#[test]
fn escape_folds_the_list_before_the_settings() {
    let mut harness = page(AdminTab::Channels);
    open_settings(&mut harness, DISCUSSION);
    let list = |harness: &mut Harness, name: &'static str| -> CheckListView {
        let row = || CheckRowView {
            label: "Raid".to_owned(),
            color: None,
            state: CheckState::Held("Already in Member".to_owned()),
        };
        let texts = ("Write".to_owned(), "Member +1".to_owned());
        check_list(admin(harness), SelectId::new(name), texts, || vec![row()])
    };
    let unfolded =
        |harness: &mut Harness| ["write", "react"].map(|name| list(harness, name).rows.is_some());
    assert_eq!(unfolded(&mut harness), [false, false]);
    for (name, now) in [
        ("write", [true, false]),
        // One at a time; a second press folds it.
        ("react", [false, true]),
        ("react", [false, false]),
        ("write", [true, false]),
    ] {
        let fold = list(&mut harness, name).fold();
        assert!(harness.intent(fold).is_empty());
        assert_eq!(unfolded(&mut harness), now, "{name}");
    }
    harness.intent(Intent::Cancel);
    assert_eq!(unfolded(&mut harness), [false, false]);
    assert!(panel(&harness).channels.settings.is_some());

    // The settings of another channel start folded.
    let fold = list(&mut harness, "write").fold();
    harness.intent(fold);
    open_settings(&mut harness, SALON);
    assert_eq!(unfolded(&mut harness), [false, false]);
}

/// The question can change while it is open: only the "yes" of the new one
/// counts.
#[test]
fn a_question_is_replaced_in_place() {
    let mut harness = page(AdminTab::Channels);
    ask(&mut harness, 1);
    admin(&mut harness).ask(asking(2));
    assert_eq!(asked(&harness), shows(2, true));
    assert!(harness.intent(Intent::Admin(yes(1))).is_empty());
    assert_eq!(asked(&harness), shows(2, true));
    assert_eq!(harness.intent(Intent::Admin(yes(2))).len(), 1);
    assert_eq!(asked(&harness), None);
}

/// "Yes" is sent once and closes the question: a refusal is read on the page,
/// and the server may ask again.
#[test]
fn a_yes_closes_the_question() {
    let mut harness = page(AdminTab::Channels);
    ask(&mut harness, 1);
    let sent = harness.intent(Intent::Admin(yes(1)));
    assert!(matches!(sent[..], [Command::Request { .. }]), "{sent:?}");
    assert_eq!(asked(&harness), None);
    let why = RequestError::Rejected(ErrorCode::Forbidden);
    let action = AdminAction::DeleteCategory;
    harness.model.admin_failed(A, action, &why);
    assert!(panel(&harness).error.is_some());
    ask(&mut harness, 2);
    assert_eq!(asked(&harness), shows(2, true));
}

/// Under the question, the page does not answer: neither its actions, nor
/// its fields, nor its tabs. A press outside closes only the question.
#[test]
fn nothing_answers_under_the_question() {
    let mut harness = page(AdminTab::Channels);
    ask(&mut harness, 1);
    let other = AdminTarget::Channel(channel(SALON));
    for refused in [
        act(AdminChannelIntent::Delete(other)),
        act(AdminChannelIntent::OpenSettings(of_channel(DISCUSSION))),
        Intent::Admin(AdminIntent::ShowTab(AdminTab::Members)),
        Intent::Admin(AdminIntent::Close),
        Intent::Edit(Field::NewChannel, "photos".to_owned()),
        Intent::Submit(Field::NewChannel),
        Intent::Gesture(GestureIntent::Arm(ArmTarget::Place(A, place()))),
        Intent::Gesture(GestureIntent::EditName(EditTarget::Place(A, place()))),
        open_card(BOB),
    ] {
        assert!(harness.intent(refused.clone()).is_empty(), "{refused:?}");
        let view = panel(&harness);
        assert_eq!(asked(&harness), shows(1, true), "{refused:?}");
        assert!(view.tab == AdminTab::Channels && view.card.is_none());
        assert!(view.channels.settings.is_none() && view.channels.new_channel.text.is_empty());
        assert!(harness.view().renaming.is_none() && harness.model.arming_ends_in().is_none());
    }
    assert_eq!(harness.model.keyboard_form(), None);
    harness.intent(Intent::DismissOutside);
    assert_eq!(asked(&harness), None);
    assert!(harness.view().modal.is_some());
}

/// The question closes what was in progress on the page.
#[test]
fn the_question_takes_the_place_of_what_was_open() {
    let mut harness = page(AdminTab::Members);
    harness.intent(open_card(BOB));
    ask(&mut harness, 1);
    assert!(panel(&harness).card.is_none());

    let mut harness = page(AdminTab::Channels);
    let edit = GestureIntent::EditName(EditTarget::Place(A, place()));
    harness.intent(Intent::Gesture(edit));
    let list = panel(&harness).channels.new_parent;
    harness.intent(list.opening().expect("a choice"));
    ask(&mut harness, 1);
    assert!(harness.view().renaming.is_none());
    assert!(panel(&harness).channels.new_parent.open.is_none());

    let mut harness = page(AdminTab::Channels);
    let trash = ArmTarget::Place(A, place());
    harness.intent(Intent::Gesture(GestureIntent::Arm(trash)));
    assert!(harness.model.arming_ends_in().is_some());
    ask(&mut harness, 1);
    assert!(harness.model.arming_ends_in().is_none());
}

/// F575: Tab walks the question alone, then the page again.
#[test]
fn tab_stays_in_the_question() {
    let mut harness = page(AdminTab::Channels);
    ask(&mut harness, 1);
    assert_eq!(harness.view().tab_stays_in(), Some(TabGround::Question));
    assert!(harness.view().tab_moves());
    harness.intent(Intent::Cancel);
    assert_eq!(harness.view().tab_stays_in(), Some(TabGround::Admin));
}

/// F579: the server away, "yes" waits; the question and Escape stay. The
/// question goes with the page.
#[test]
fn a_question_waits_for_its_server() {
    let mut harness = page(AdminTab::Channels);
    ask(&mut harness, 1);
    let lost = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    harness.event(A, ServerEventKind::Status(lost));
    assert_eq!(asked(&harness), shows(1, false));
    assert!(harness.intent(Intent::Admin(yes(1))).is_empty());
    harness.intent(Intent::Cancel);
    assert_eq!(asked(&harness), None);
    assert!(rows(&panel(&harness)).len() > 1);

    let mut harness = page(AdminTab::Channels);
    ask(&mut harness, 1);
    harness.message(A, super::alerts::role(super::ME, Role::Member));
    assert!(harness.view().modal.is_none());
}

/// Another tab closes what this one had open.
#[test]
fn a_tab_left_closes_its_question_and_its_list() {
    let mut harness = page(AdminTab::Channels);
    admin(&mut harness).fold(SelectId::new("write"));
    to_another_tab_and_back(&mut harness);
    assert!(admin(&mut harness).unfolded.is_none());
    ask(&mut harness, 1);
    admin(&mut harness).leave_tab();
    assert_eq!(asked(&harness), None);
}
