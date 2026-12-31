//! The queue in the right column (F528, F543): who opens it, on which
//! channel, what it shows and when it closes.

use crate::state::Role;
use disvoice_protocol::{
    ChannelAudience, PlaybackAction, PlaybackMedia, PlaybackRequest, VoiceLeaveReason,
};

use super::super::DISCUSSION;
use super::super::alerts::{JEUX, voice_left, with_voice_channel};
use super::commands::queued;
use super::*;
use crate::app::intent::{LevelTarget, NotifyIntent, PlaybackOrder};
use crate::app::view::{QueueView, SideView};

const VIDEO: PlaybackMedia = PlaybackMedia::Video;

fn order(rig: &mut Rig, of: u64, order: PlaybackOrder) {
    rig.intent(Intent::PlaybackOrder(A, channel(of), order));
}

fn queue(rig: &Rig) -> Option<QueueView> {
    match rig.harness.server_view().side {
        SideView::Queue(queue) => Some(*queue),
        SideView::Members | SideView::Pins(_) | SideView::Search(_) | SideView::Music(_) => None,
    }
}

/// The queues offered in the menu of this channel.
fn entries(rig: &mut Rig, of: u64) -> Vec<(String, Intent)> {
    let target = LevelTarget::Place(channel(of));
    rig.intent(Intent::Notify(NotifyIntent::OpenMenu(target)));
    let menu = rig.harness.server_view().level_menu.expect("a menu");
    menu.queues
}

/// F528: the menu offers each queue that has an item, even its only one that
/// plays, and nothing for the other.
#[test]
fn the_menu_offers_the_queues_that_have_an_item() {
    let mut rig = Rig::new(Role::Member);
    assert_eq!(entries(&mut rig, SALON), []);
    let labels = |rig: &mut Rig| -> Vec<_> {
        let entries = entries(rig, SALON).into_iter();
        entries.map(|(label, _)| label).collect()
    };
    rig.music(7, PlaybackState::Playing);
    assert_eq!(labels(&mut rig), ["File de la musique"]);
    rig.play(8);
    assert_eq!(labels(&mut rig), ["File de la musique", "File des vidéos"]);
    rig.told(ended(SALON, PlaybackMedia::Music));
    assert_eq!(labels(&mut rig), ["File des vidéos"]);
    let open = entries(&mut rig, SALON).remove(0).1;
    rig.intent(open);
    let shown = rig.harness.model.side.shown.queue();
    assert_eq!(shown, Some(((A, channel(SALON)), VIDEO)));
}

#[test]
fn the_queue_lists_what_waits_and_removes_mine() {
    let mut rig = Rig::new(Role::Member);
    rig.play(7);
    order(&mut rig, SALON, PlaybackOrder::OpenQueue(VIDEO));
    let channel_id = channel(SALON);
    assert_eq!(rig.sent, [PlaybackRequest::FetchPlayback { channel_id }]);
    assert!(queue(&rig).unwrap().note.is_some(), "awaited");
    queued(&mut rig, &[]);
    let note = queue(&rig).unwrap().note;
    assert_eq!(note.as_deref(), Some("Rien n'attend dans la file."));
    queued(
        &mut rig,
        &[
            item(8, PlaybackMedia::Video, BOB),
            item(9, PlaybackMedia::Video, ME),
        ],
    );
    let shown = queue(&rig).unwrap();
    assert_eq!((shown.channel.as_str(), shown.note), ("salon", None));
    assert_eq!(shown.banner, None, "the call view has it");
    let rows = shown
        .items
        .iter()
        .map(|row| (row.number, row.remove.is_some()));
    assert_eq!(rows.collect::<Vec<_>>(), [(1, false), (2, true)]);
    rig.sent.clear();
    let remove = shown.items[1].remove.clone().unwrap().1;
    rig.intent(remove.clone());
    rig.intent(remove);
    let removed = PlaybackRequest::ControlPlayback {
        entry_id: entry_id(9),
        action: PlaybackAction::Remove,
    };
    assert_eq!(rig.sent, [removed], "once");
    // Beside the chat, it has a banner of its own.
    rig.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert!(queue(&rig).unwrap().banner.is_some());
    rig.intent(queue(&rig).unwrap().close);
    assert_eq!(queue(&rig), None);
}

/// F528, F543: an admin opens that of a channel where they are not, a member
/// only their own.
#[test]
fn an_admin_opens_the_queue_of_another_channel() {
    let mut rig = Rig::new(Role::Member);
    with_voice_channel(&mut rig.harness, ChannelAudience::Everyone);
    let plays = |rig: &mut Rig, room| {
        let video = item(7, VIDEO, BOB);
        rig.told(started(current_in(room, video, PlaybackState::Playing, 0)));
    };
    plays(&mut rig, JEUX);
    plays(&mut rig, SALON);
    assert_eq!(entries(&mut rig, JEUX), []);
    assert_eq!(entries(&mut rig, DISCUSSION), []);
    assert_eq!(entries(&mut rig, SALON).len(), 1);
    order(&mut rig, JEUX, PlaybackOrder::OpenQueue(VIDEO));
    assert_eq!((queue(&rig), rig.sent.len()), (None, 0));

    let mut rig = Rig::new(Role::Admin);
    with_voice_channel(&mut rig.harness, ChannelAudience::Everyone);
    plays(&mut rig, JEUX);
    let open = entries(&mut rig, JEUX).remove(0).1;
    rig.intent(open);
    let channel_id = channel(JEUX);
    assert_eq!(rig.sent, [PlaybackRequest::FetchPlayback { channel_id }]);
    for event in queues(JEUX, &[]) {
        rig.told(event);
    }
    let banner = queue(&rig).unwrap().banner.unwrap();
    assert!(banner.controls.is_some());
    assert_eq!(banner.queue, None);
}

/// Out of the channel, a member no longer sees its queue.
#[test]
fn leaving_the_channel_closes_its_queue() {
    let mut rig = Rig::new(Role::Member);
    order(&mut rig, SALON, PlaybackOrder::OpenQueue(VIDEO));
    assert!(queue(&rig).is_some());
    rig.intent(Intent::LeaveVoice);
    rig.message(voice_left(ME, SALON, VoiceLeaveReason::Left));
    assert_eq!(queue(&rig), None);
}

/// Connected again: the queue is asked for again if it is on screen, and
/// closes otherwise.
#[test]
fn a_cut_asks_the_queue_again_or_closes_it() {
    let mut rig = Rig::new(Role::Admin);
    with_voice_channel(&mut rig.harness, ChannelAudience::Everyone);
    order(&mut rig, JEUX, PlaybackOrder::OpenQueue(VIDEO));
    rig.sent.clear();
    rig.event(ServerEventKind::Synchronized);
    let channel_id = channel(JEUX);
    let fetch = PlaybackRequest::FetchPlayback { channel_id };
    assert!(rig.sent.contains(&fetch));
    rig.intent(Intent::OpenHome);
    rig.sent.clear();
    rig.event(ServerEventKind::Synchronized);
    assert!(!rig.sent.contains(&fetch));
    rig.intent(Intent::SelectServer(A));
    assert_eq!(queue(&rig), None);
}
