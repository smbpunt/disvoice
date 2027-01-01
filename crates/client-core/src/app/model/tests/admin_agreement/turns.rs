//! What happens around the window while it waits for an answer: another change
//! that asks too, and a list that another admin reorders.

use disvoice_protocol::{CategoryId, Position};

use super::super::admin_channels::{act, layout};
use super::super::admin_page_escape::page;
use super::super::{ANNONCES, DISCUSSION, SALON};
use super::*;
use crate::app::intent::{AdminChannelIntent, AdminTab, AdminTarget, Arrow, PlaceSpot};
use Retention::{Days7, Forever};

/// Two changes sent before the answer to the first: each is asked about in its
/// turn, and agreed to or given up by itself.
#[test]
fn two_changes_ask_one_after_the_other() {
    let id = channel(DISCUSSION);
    let both = |harness: &mut Harness| {
        let files = harness.intent(act(AdminChannelIntent::KeepChannelFiles(id, Days7)));
        let messages = harness.intent(act(AdminChannelIntent::KeepChannelMessages(id, Days7)));
        let before = (Forever, Forever);
        let shorter = |id, after| {
            let change = [(DISCUSSION, before, after)];
            shortening(id, &change, CleanupCount::default())
        };
        let (first, second) = (shorter(1, (Days7, Forever)), shorter(2, (Forever, Days7)));
        asks(harness, &files, first.clone());
        asks(harness, &messages, second.clone());
        [(files, first), (messages, second)]
    };
    let confirm = |harness: &Harness| question(harness).and_then(|asked| asked.confirm);
    let yes = |impact: &Impact| Some(Intent::Admin(AdminIntent::Agree(impact.id)));

    let mut harness = page(AdminTab::Channels);
    for (sent, impact) in both(&mut harness) {
        assert_eq!(confirm(&harness), yes(&impact));
        let (again, _) = change(&agree(&mut harness, &impact));
        assert_eq!(agreement(&again), Some(impact.id));
        let same = |message: &ClientMessage| match message {
            ClientMessage::Settings(SettingsRequest::SetSetting { value, .. }) => value.clone(),
            other => panic!("a setting, got {other:?}"),
        };
        assert_eq!(same(&again), same(&change(&sent).0));
    }
    assert_eq!(question(&harness), None);

    let mut harness = page(AdminTab::Channels);
    let [_, (_, second)] = both(&mut harness);
    harness.intent(Intent::Cancel);
    assert_eq!(confirm(&harness), yes(&second));
    harness.intent(Intent::Cancel);
    assert_eq!(question(&harness), None);
    assert!(harness.view().modal.is_some(), "the page stays");
}

/// « annonces » let go after « discussion », in « Jeux »: agreed to once
/// another admin has put « salon » first, it still goes after « discussion ».
/// The arrows then wait for its answer.
#[test]
fn a_move_agreed_to_keeps_its_neighbour() {
    let mut harness = page(AdminTab::Channels);
    let moved = AdminTarget::Channel(channel(ANNONCES));
    let spot = PlaceSpot::After(AdminTarget::Channel(channel(DISCUSSION)));
    let sent = harness.intent(act(AdminChannelIntent::Drop(moved, spot)));
    let position = |message: &ClientMessage| match message {
        ClientMessage::MoveChannel { position, .. } => *position,
        other => panic!("a move, got {other:?}"),
    };
    assert_eq!(position(&change(&sent).0), Position(1));
    let impact = opening(1, &[(ANNONCES, &[], &[3])]);
    asks(&mut harness, &sent, impact.clone());
    layout(&mut harness, |_, channels| {
        channels.sort_by_key(|info| info.id != channel(SALON));
    });
    let again = agree(&mut harness, &impact);
    assert_eq!(position(&change(&again).0), Position(2));
    let push = act(AdminChannelIntent::Push(moved, Arrow::Down));
    assert!(harness.intent(push.clone()).is_empty(), "the move is away");
    layout(&mut harness, |_, channels| {
        for info in channels
            .iter_mut()
            .filter(|info| info.id == channel(ANNONCES))
        {
            info.category_id = CategoryId::new(1).ok();
        }
    });
    assert!(!harness.intent(push).is_empty(), "once it landed");
}
