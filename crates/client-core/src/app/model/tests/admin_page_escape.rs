//! Escape on the administration page closes one thing at a time (F578):
//! dropdown, field, pending action, ban choice, card, shown deletion, settings
//! of a channel, then the page. The field and what waits with these settings
//! open: `admin_names`.

use crate::state::Role;
use disvoice_protocol::{CleanupCount, LinkSite, Retention};

use super::admin_agreement::{asks, shortening};
use super::admin_channels::{act, open_settings};
use super::member_card::{link, open_with, profile};
use super::storage::{A, panel, read_tab, show_files};
use super::{BOB, DISCUSSION, Harness, channel, open_card, user};
use crate::app::arming::ArmTarget;
use crate::app::inline_edit::EditTarget;
use crate::app::intent::{
    AdminChannelIntent, AdminIntent, AdminMemberIntent, AdminTab, AdminTarget, GestureIntent,
    Intent, MemberCardIntent,
};
use crate::app::view::AdminView;

pub(super) fn page(tab: AdminTab) -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Admin);
    harness.intent(Intent::Admin(AdminIntent::Open));
    harness.intent(Intent::Admin(AdminIntent::ShowTab(tab)));
    harness
}

/// Another tab, then the "Channels" one again.
pub(super) fn to_another_tab_and_back(harness: &mut Harness) {
    for tab in [AdminTab::Members, AdminTab::Channels] {
        harness.intent(Intent::Admin(AdminIntent::ShowTab(tab)));
    }
}

fn members(action: AdminMemberIntent) -> Intent {
    Intent::Admin(AdminIntent::Members(action))
}

fn card(action: MemberCardIntent) -> Intent {
    Intent::MemberCard(action)
}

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

/// Dropdown, then field, then page.
#[test]
fn a_dropdown_before_a_field() {
    let mut harness = page(AdminTab::Channels);
    let target = AdminTarget::Channel(channel(DISCUSSION));
    let edit = GestureIntent::EditName(EditTarget::Place(A, target));
    harness.intent(Intent::Gesture(edit));
    let list = panel(&harness).channels.new_parent;
    harness.intent(list.opening().expect("a choice"));
    let state = |harness: &Harness| {
        let list = panel(harness).channels.new_parent.open;
        (list.is_some(), harness.view().renaming.is_some())
    };
    assert_eq!(state(&harness), (true, true));
    escape(&mut harness);
    assert_eq!(state(&harness), (false, true));
    escape(&mut harness);
    assert_eq!(state(&harness), (false, false));
    closes(harness);
}

/// Pending kick, then ban choice, then page.
#[test]
fn what_waits_then_the_ban() {
    let mut harness = page(AdminTab::Members);
    harness.intent(members(AdminMemberIntent::StartBan(user(BOB))));
    let kick = GestureIntent::Arm(ArmTarget::Kick(A, user(BOB)));
    harness.intent(Intent::Gesture(kick));
    let state = |view: &AdminView| {
        let rows = view.members.members();
        let mut kicks = rows.filter_map(|row| row.kick.as_ref());
        let armed = kicks.any(|kick| kick.armed);
        (armed, view.members.ban().is_some())
    };
    assert_eq!(state(&panel(&harness)), (true, true));
    assert_eq!(state(&escape(&mut harness)), (false, true));
    assert_eq!(state(&escape(&mut harness)), (false, false));
    closes(harness);
}

/// Ban choice, then card, then page.
#[test]
fn the_ban_then_the_card() {
    let mut harness = page(AdminTab::Members);
    harness.intent(members(AdminMemberIntent::StartBan(user(BOB))));
    harness.intent(open_card(BOB));
    let state = |view: &AdminView| (view.members.ban().is_some(), view.card.is_some());
    assert_eq!(state(&panel(&harness)), (true, true));
    assert_eq!(state(&escape(&mut harness)), (false, true));
    assert_eq!(state(&escape(&mut harness)), (false, false));
    closes(harness);
}

/// Each step of the card, then the card, then the page.
#[test]
fn a_step_of_the_card_before_the_card() {
    for step in [
        MemberCardIntent::AskLink(link(LinkSite::Github, "bob.dev")),
        MemberCardIntent::StartBan,
    ] {
        let mut harness = page(AdminTab::Members);
        open_with(&mut harness, BOB, profile(BOB, "bob"));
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

/// What a shorter duration would do, then the settings of the channel, then the
/// page.
#[test]
fn the_shown_deletion_before_the_settings() {
    let mut harness = page(AdminTab::Channels);
    open_settings(&mut harness, DISCUSSION);
    let shorter = AdminChannelIntent::KeepChannelFiles(channel(DISCUSSION), Retention::Days7);
    let sent = harness.intent(act(shorter));
    let forever = (Retention::Forever, Retention::Forever);
    let change = (DISCUSSION, forever, (Retention::Days7, Retention::Forever));
    let impact = shortening(1, &[change], CleanupCount::default());
    asks(&mut harness, &sent, impact);
    let shown = |view: AdminView| {
        let asked = view.question.is_some();
        view.channels.settings.map(|_| asked)
    };
    assert_eq!(shown(panel(&harness)), Some(true));
    assert_eq!(shown(escape(&mut harness)), Some(false));
    assert_eq!(shown(escape(&mut harness)), None);
    closes(harness);
}
