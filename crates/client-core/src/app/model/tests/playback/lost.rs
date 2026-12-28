//! The music of the channel lost (F549), and its wait.

use disvoice_protocol::{ChannelAudience, PlaybackCount, PlaybackStopReason, VoiceLeaveReason};

use super::super::alerts::{JEUX, voice_left, with_voice_channel};
use super::*;
use crate::app::intent::PlaybackOrder;
use crate::app::view::{CallView, CenterView, SideView};

fn call(rig: &Rig) -> CallView {
    match rig.harness.server_view().center {
        CenterView::Call(call) => *call,
        other => panic!("the call expected, got {other:?}"),
    }
}

fn shown(rig: &Rig) -> Option<String> {
    call(rig).music_lost.map(|notice| notice.text)
}

fn lost(rig: &mut Rig, room: u64, removed: u64) {
    rig.told(PlaybackEvent::PlaybackStopped {
        channel_id: channel(room),
        reason: PlaybackStopReason::MusicLost,
        removed: PlaybackCount::new(removed).unwrap(),
    });
}

fn plays(rig: &mut Rig, media: PlaybackMedia, state: PlaybackState) {
    rig.changed(Some(current(item(7, media, BOB), state, 60)));
}

/// F549: said in the call of my channel, with what is gone, until I close it.
#[test]
fn the_lost_music_is_said_in_the_call() {
    let mut rig = Rig::new(Role::Member);
    lost(&mut rig, JEUX, 3);
    assert_eq!(shown(&rig), None, "another channel");
    lost(&mut rig, SALON, 3);
    let text = shown(&rig).expect("the notice");
    assert!(text.ends_with("3 morceaux retirés de la file"), "{text}");
    lost(&mut rig, JEUX, 9);
    assert_eq!(shown(&rig), Some(text), "another channel after mine");
    let close = call(&rig).music_lost.unwrap().close;
    rig.intent(close);
    assert_eq!(shown(&rig), None);
}

/// It outlives the videos that play next, not a new music, nor the channel.
#[test]
fn it_ends_with_a_new_music_or_the_channel() {
    let mut rig = Rig::new(Role::Member);
    lost(&mut rig, SALON, 1);
    assert!(
        shown(&rig)
            .unwrap()
            .ends_with("1 morceau retiré de la file")
    );
    rig.changed(None);
    plays(&mut rig, PlaybackMedia::Video, PlaybackState::Playing);
    assert!(shown(&rig).is_some());
    plays(&mut rig, PlaybackMedia::Music, PlaybackState::Playing);
    assert_eq!(shown(&rig), None);

    lost(&mut rig, SALON, 1);
    rig.harness.states.voice = None;
    rig.message(voice_left(ME, SALON, VoiceLeaveReason::Left));
    assert!(rig.harness.model.playback.lost.is_none());
}

/// F549: a music the server no longer receives waits to resume; a video that
/// waits only waits.
#[test]
fn an_interrupted_music_says_it_waits() {
    let mut rig = Rig::new(Role::Member);
    for (media, expected) in [
        (PlaybackMedia::Music, "Interrompue, reprise en attente…"),
        (PlaybackMedia::Video, "En attente"),
    ] {
        rig.changed(None);
        plays(&mut rig, media, PlaybackState::Waiting);
        let banners = call(&rig).banners;
        let banner = banners.first().expect("a banner");
        assert_eq!(banner.state.as_deref(), Some(expected));
    }
}

/// F525: in a channel that has just emptied, nothing was interrupted.
#[test]
fn music_of_an_empty_channel_only_waits() {
    let mut rig = Rig::new(Role::Admin);
    with_voice_channel(&mut rig.harness, ChannelAudience::Everyone);
    let music = item(7, PlaybackMedia::Music, BOB);
    rig.told(started(current_in(JEUX, music, PlaybackState::Waiting, 60)));
    let of = channel(JEUX);
    rig.intent(Intent::PlaybackOrder(
        A,
        of,
        PlaybackOrder::OpenQueue(PlaybackMedia::Music),
    ));
    let said = |rig: &Rig| {
        let SideView::Queue(queue) = rig.harness.server_view().side else {
            panic!("its queue expected");
        };
        queue.banner.expect("a banner").state
    };
    assert_eq!(said(&rig).as_deref(), Some("En attente"));
    rig.message(voice_joined(BOB, JEUX, VoiceJoinReason::Joined));
    let interrupted = "Interrompue, reprise en attente…";
    assert_eq!(said(&rig).as_deref(), Some(interrupted));
}
