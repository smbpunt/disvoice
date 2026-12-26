//! The queue in the right column (F528, F543): who opens it, on which
//! channel, what it shows and when it closes.

use disvoice_protocol::{
    ChannelAudience, PlaybackAction, PlaybackMedia, PlaybackQueue, PlaybackRequest, PlaybackVolume,
    Role, VoiceLeaveReason,
};

use super::super::DISCUSSION;
use super::super::alerts::{JEUX, voice_left, with_voice_channel};
use super::commands::queued;
use super::*;
use crate::app::intent::{LevelTarget, NotifyIntent, PlaybackOrder};
use crate::app::view::{QueueView, SideView};

fn order(rig: &mut Rig, of: u64, order: PlaybackOrder) {
    rig.intent(Intent::PlaybackOrder(A, channel(of), order));
}

fn queue(rig: &Rig) -> Option<QueueView> {
    match rig.harness.server_view().side {
        SideView::Queue(queue) => Some(*queue),
        SideView::Members | SideView::Pins(_) | SideView::Search(_) => None,
    }
}

/// "File d'attente" in the menu of this channel.
fn entry(rig: &mut Rig, of: u64) -> Option<Intent> {
    let target = LevelTarget::Place(channel(of));
    rig.intent(Intent::Notify(NotifyIntent::OpenMenu(target)));
    let menu = rig.harness.server_view().level_menu.expect("a menu");
    menu.queue.map(|(_, intent)| intent)
}

#[test]
fn the_queue_lists_what_waits_and_removes_mine() {
    let mut rig = Rig::new(Role::Member);
    rig.play(7);
    order(&mut rig, SALON, PlaybackOrder::OpenQueue);
    let channel_id = channel(SALON);
    assert_eq!(rig.sent, [PlaybackRequest::FetchPlayback { channel_id }]);
    assert!(queue(&rig).unwrap().note.is_some(), "awaited");
    queued(&mut rig, Vec::new());
    let note = queue(&rig).unwrap().note;
    assert_eq!(note.as_deref(), Some("Rien n'attend dans la file."));
    queued(
        &mut rig,
        vec![
            item(8, PlaybackMedia::Video, BOB),
            item(9, PlaybackMedia::Music, ME),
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
    assert_eq!(entry(&mut rig, JEUX), None);
    assert_eq!(entry(&mut rig, DISCUSSION), None);
    assert!(entry(&mut rig, SALON).is_some());
    order(&mut rig, JEUX, PlaybackOrder::OpenQueue);
    assert_eq!((queue(&rig), rig.sent.len()), (None, 0));

    let mut rig = Rig::new(Role::Admin);
    with_voice_channel(&mut rig.harness, ChannelAudience::Everyone);
    let open = entry(&mut rig, JEUX).unwrap();
    rig.intent(open);
    let channel_id = channel(JEUX);
    assert_eq!(rig.sent, [PlaybackRequest::FetchPlayback { channel_id }]);
    let video = item(7, PlaybackMedia::Video, BOB);
    rig.told(PlaybackEvent::PlaybackChanged {
        channel_id,
        current: Some(current(video, PlaybackState::Playing, 0)),
    });
    rig.told(PlaybackEvent::PlaybackQueueChanged {
        channel_id,
        volume: PlaybackVolume::new(80).unwrap(),
        entries: PlaybackQueue::new(Vec::new()).unwrap(),
    });
    let banner = queue(&rig).unwrap().banner.unwrap();
    assert!(banner.controls.is_some() && banner.common_volume.is_some());
    assert_eq!((banner.my_volume, banner.queue), (None, None));
}

/// Out of the channel, a member no longer sees its queue.
#[test]
fn leaving_the_channel_closes_its_queue() {
    let mut rig = Rig::new(Role::Member);
    order(&mut rig, SALON, PlaybackOrder::OpenQueue);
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
    order(&mut rig, JEUX, PlaybackOrder::OpenQueue);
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
