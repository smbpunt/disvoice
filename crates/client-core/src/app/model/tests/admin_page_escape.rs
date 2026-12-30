//! Escape on the administration page closes one thing at a time (F578):
//! dropdown, field, pending deletion, ban choice, card, shown deletion, then
//! the page.

use disvoice_protocol::Role;

use super::storage::{panel, preview_files, read_tab, show_files, storage};
use super::{BOB, DISCUSSION, Harness, channel, open_card, user};
use crate::app::intent::{
    AdminChannelIntent, AdminIntent, AdminMemberIntent, AdminTab, AdminTarget, Intent,
    MemberCardIntent, StorageIntent,
};
use crate::app::view::AdminView;

fn page(tab: AdminTab) -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Admin);
    harness.intent(Intent::Admin(AdminIntent::Open));
    harness.intent(Intent::Admin(AdminIntent::ShowTab(tab)));
    harness
}

fn channels(action: AdminChannelIntent) -> Intent {
    Intent::Admin(AdminIntent::Channels(action))
}

fn members(action: AdminMemberIntent) -> Intent {
    Intent::Admin(AdminIntent::Members(action))
}

fn card(action: MemberCardIntent) -> Intent {
    Intent::MemberCard(action)
}

const TARGET: fn() -> AdminTarget = || AdminTarget::Channel(channel(DISCUSSION));

/// Escape; the page after it.
fn escape(harness: &mut Harness) -> AdminView {
    harness.intent(Intent::Cancel);
    panel(harness)
}

/// The last Escape closes the page.
fn closes(mut harness: Harness) {
    harness.intent(Intent::Cancel);
    assert!(harness.view().modal.is_none());
}

fn is_open(view: &AdminView) -> bool {
    let mut lists = view.channels.channels.iter().map(|item| &item.history);
    lists.any(|list| list.open.is_some())
}

/// Dropdown, then field, then page.
#[test]
fn a_dropdown_before_a_field() {
    let mut harness = page(AdminTab::Channels);
    harness.intent(channels(AdminChannelIntent::StartRename(TARGET())));
    let list = panel(&harness).channels.channels[0].history.clone();
    harness.intent(list.opening().expect("a choice"));
    let view = panel(&harness);
    assert!(is_open(&view) && view.channels.rename.is_some());
    let view = escape(&mut harness);
    assert!(!is_open(&view) && view.channels.rename.is_some());
    let view = escape(&mut harness);
    assert!(view.channels.rename.is_none());
    closes(harness);
}

/// Field, then pending deletion, then page.
#[test]
fn a_field_before_a_pending_deletion() {
    let mut harness = page(AdminTab::Channels);
    harness.intent(channels(AdminChannelIntent::Delete(TARGET())));
    harness.intent(channels(AdminChannelIntent::StartRename(TARGET())));
    let view = panel(&harness);
    assert!(view.confirm.is_some() && view.channels.rename.is_some());
    let view = escape(&mut harness);
    assert!(view.confirm.is_some() && view.channels.rename.is_none());
    assert!(escape(&mut harness).confirm.is_none());
    closes(harness);
}

/// Pending kick, then ban choice, then card, then page.
#[test]
fn what_waits_then_the_ban_then_the_card() {
    let mut harness = page(AdminTab::Members);
    harness.intent(members(AdminMemberIntent::StartBan(user(BOB))));
    harness.intent(members(AdminMemberIntent::Kick(user(BOB))));
    harness.intent(open_card(BOB));
    let state = |view: &AdminView| {
        let ban = view.members.ban.is_some();
        (view.confirm.is_some(), ban, view.card.is_some())
    };
    assert_eq!(state(&panel(&harness)), (true, true, true));
    assert_eq!(state(&escape(&mut harness)), (false, true, true));
    assert_eq!(state(&escape(&mut harness)), (false, false, true));
    assert_eq!(state(&escape(&mut harness)), (false, false, false));
    closes(harness);
}

/// Each step of the card, then the card, then the page.
#[test]
fn a_step_of_the_card_before_the_card() {
    for step in [
        MemberCardIntent::StartRename,
        MemberCardIntent::Kick,
        MemberCardIntent::StartBan,
    ] {
        let mut harness = page(AdminTab::Members);
        harness.intent(open_card(BOB));
        harness.intent(card(step.clone()));
        let shown = |view: AdminView| view.card.map(|card| card.step.is_some());
        assert_eq!(shown(panel(&harness)), Some(true), "{step:?}");
        assert_eq!(shown(escape(&mut harness)), Some(false), "{step:?}");
        assert_eq!(shown(escape(&mut harness)), None, "{step:?}");
        closes(harness);
    }
}

/// Card, then shown deletion, then page.
#[test]
fn the_card_before_the_shown_deletion() {
    let mut harness = read_tab();
    show_files(&mut harness, 3);
    harness.intent(open_card(BOB));
    let view = panel(&harness);
    assert!(view.card.is_some() && view.removal.is_some());
    let view = escape(&mut harness);
    assert!(view.card.is_none() && view.removal.is_some());
    assert!(escape(&mut harness).removal.is_none());
    closes(harness);
}

/// A deletion being counted, then the choice of the retention, then the page.
#[test]
fn the_deletion_before_the_retention() {
    let mut harness = read_tab();
    harness.intent(storage(StorageIntent::EditRetention(channel(DISCUSSION))));
    preview_files(&mut harness);
    let view = panel(&harness);
    assert!(view.retention.is_some() && view.removal.is_some());
    let view = escape(&mut harness);
    assert!(view.retention.is_some() && view.removal.is_none());
    assert!(escape(&mut harness).retention.is_none());
    closes(harness);
}
