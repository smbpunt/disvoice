//! Share watched in the call view (F185), without a network: it takes the
//! place of the avatars, which go small above; outside the call view
//! (chat, home), it continues and the call bar says so; its
//! end, the sharer's, voice left or a move give the
//! avatars back; a popup covers the image; two shares in the room.

use disvoice_protocol::{
    ChannelAudience, ServerMessage, ShareStopReason, ViewAudio, ViewVersion, VoiceJoinReason,
    VoiceLeaveReason,
};

use super::alerts::{JEUX, voice_joined, voice_left, with_voice_channel};
use super::call::{call, chat_channel};
use super::share::{A, share_commands};
use super::share_watch::{CAROLE, only_viewer, share, two_shares, watch, watches_nothing};
use super::{BOB, DISCUSSION, Harness, ME, SALON, channel, open_card, user};
use crate::app::command::ShareCommand;
use crate::app::intent::{Intent, VideoIntent};
use crate::app::view::{CallBarView, ShareStage};
use crate::servers::{ServerEventKind, VoiceStatus};

/// What takes the place of the avatars, the call view being displayed.
fn stage(harness: &Harness) -> Option<ShareStage> {
    call(harness)
        .expect("call view")
        .share
        .map(|share| share.stage)
}

fn call_bar(harness: &Harness) -> CallBarView {
    harness.view().call.expect("call bar")
}

/// Bob's share is still watched, with its sound, and asked for in this
/// version.
fn still_watching(harness: &Harness, version: ViewVersion) {
    assert_eq!(only_viewer(harness).video, share(BOB));
    let [view] = harness.model.share.views.wanted().as_slice() else {
        panic!("one view: {:?}", harness.model.share.views.wanted());
    };
    assert_eq!((view.version, view.audio), (version, ViewAudio::On));
}

/// Nothing watched: the avatars come back large.
fn avatars_back(harness: &Harness) {
    assert!(harness.view().share.viewers.is_empty());
    assert!(!harness.view().video_in_call().is_some());
    if let Some(call) = call(harness) {
        assert_eq!(call.share, None);
    }
}

/// F185: "Watch" places the share in the centre, in place of the
/// avatars; the participants stay, small, with the share's
/// controls (F123, F154); the members column stays.
#[test]
fn watching_puts_the_share_in_place_of_the_avatars() {
    let mut harness = two_shares();
    assert_eq!(stage(&harness), None);
    let members = harness.server_view().members;
    watch(&mut harness, BOB);
    assert_eq!(stage(&harness), Some(ShareStage::Video));
    let view = harness.view();
    assert!(view.video_in_call().is_some());
    let names: Vec<_> = call(&harness)
        .expect("call view")
        .participants
        .into_iter()
        .map(|participant| participant.name)
        .collect();
    assert_eq!(names, ["bob"]);
    let viewer = only_viewer(&harness);
    assert!(viewer.window_button);
    assert_eq!(
        viewer.sound.expect("sound").volume.label,
        "Volume du partage"
    );
    assert_eq!(harness.server_view().members, members);
    // On the call view, the call bar says nothing of it.
    assert_eq!(call_bar(&harness).watching, None);
}

/// F185: watching from the voice room's chat brings back the call view,
/// with the share in the centre.
#[test]
fn watching_from_the_voice_chat_shows_the_call_view() {
    let mut harness = two_shares();
    harness.intent(Intent::SelectChannel(channel(SALON)));
    assert_eq!(call(&harness), None);
    watch(&mut harness, BOB);
    assert_eq!(stage(&harness), Some(ShareStage::Video));
}

/// F185: opening a chat does not cut the share; outside the call
/// view, the call bar says it is watched; the call bar
/// brings back the call view, share in the centre.
#[test]
fn opening_a_chat_keeps_the_share() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    still_watching(&harness, ViewVersion::Light);
    assert_eq!(chat_channel(&harness), Some(channel(DISCUSSION)));
    assert!(!harness.view().video_in_call().is_some());
    let bar = call_bar(&harness);
    assert!(bar.place.is_some());
    assert_eq!(
        bar.watching.as_deref(),
        Some("Vous regardez le partage de bob")
    );
    harness.intent(Intent::OpenCall);
    still_watching(&harness, ViewVersion::Full);
    assert_eq!(stage(&harness), Some(ShareStage::Video));
    assert_eq!(call_bar(&harness).watching, None);
}

/// Watched in its separate window, outside the call view: the window's
/// reminder is enough, the call bar says nothing of it.
#[test]
fn the_call_bar_leaves_a_share_in_its_window_to_the_reminder() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(Intent::Video(VideoIntent::OpenWindow(share(BOB))));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(call_bar(&harness).watching, None);
    let viewer = only_viewer(&harness);
    assert!(viewer.reminder.is_some());
}

/// F185: watching, opening the voice room's chat through the
/// call view button, then coming back through the voice room: the share is
/// still in the centre.
#[test]
fn the_voice_chat_then_back_keeps_the_share() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(Intent::SelectChannel(channel(SALON)));
    still_watching(&harness, ViewVersion::Light);
    assert_eq!(chat_channel(&harness), Some(channel(SALON)));
    assert!(call_bar(&harness).watching.is_some());
    harness.intent(Intent::JoinVoice(channel(SALON)));
    still_watching(&harness, ViewVersion::Full);
    assert_eq!(stage(&harness), Some(ShareStage::Video));
}

/// On the home, the share continues, without an image, and the call bar
/// says so.
#[test]
fn the_home_screen_keeps_the_share() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(Intent::OpenHome);
    still_watching(&harness, ViewVersion::Light);
    assert!(!harness.view().video_in_call().is_some());
    assert!(call_bar(&harness).watching.is_some());
}

/// F185: the end of the share gives the avatars back large.
#[test]
fn the_share_ending_gives_the_avatars_back() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let stopped = ServerMessage::ShareStopped {
        user_id: user(BOB),
        channel_id: channel(SALON),
        reason: ShareStopReason::Stopped,
    };
    let commands = harness.message(A, stopped);
    assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
    avatars_back(&harness);
    assert!(call(&harness).is_some());
}

/// The sharer leaves voice: the server stops their share, the
/// avatars come back.
#[test]
fn the_sharer_leaving_gives_the_avatars_back() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let stopped = ServerMessage::ShareStopped {
        user_id: user(BOB),
        channel_id: channel(SALON),
        reason: ShareStopReason::LeftVoice,
    };
    harness.message(A, stopped);
    harness.message(A, voice_left(BOB, SALON, VoiceLeaveReason::Left));
    avatars_back(&harness);
    let names: Vec<_> = call(&harness)
        .expect("call view")
        .participants
        .into_iter()
        .map(|participant| participant.name)
        .collect();
    assert!(!names.contains(&"bob".to_owned()), "{names:?}");
}

/// Leaving voice while watching: nothing watched any more, the
/// server goes back to the room's chat.
#[test]
fn leaving_voice_while_watching_ends_it() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(Intent::LeaveVoice);
    let commands = harness.event(A, ServerEventKind::Voice(VoiceStatus::Left));
    assert!(share_commands(&commands).contains(&ShareCommand::Close));
    avatars_back(&harness);
    assert_eq!(call(&harness), None);
    assert!(harness.view().call.is_none());
}

/// Moved by an admin while watching: the old room's share
/// stops, the call view shows the new room, avatars
/// large.
#[test]
fn a_move_by_an_admin_ends_the_share() {
    let mut harness = two_shares();
    with_voice_channel(&mut harness, ChannelAudience::default());
    watch(&mut harness, BOB);
    harness.states.voice = Some((A, channel(JEUX)));
    let moved = ServerMessage::VoiceMoved {
        channel_id: channel(JEUX),
    };
    let mut commands = harness.message(A, moved);
    let joining = VoiceStatus::Joining(channel(JEUX));
    commands.extend(harness.event(A, ServerEventKind::Voice(joining)));
    commands.extend(harness.message(A, voice_left(ME, SALON, VoiceLeaveReason::Moved)));
    commands.extend(harness.message(A, voice_joined(ME, JEUX, VoiceJoinReason::Moved)));
    let linked = VoiceStatus::Connected(channel(JEUX));
    commands.extend(harness.event(A, ServerEventKind::Voice(linked)));
    assert!(share_commands(&commands).contains(&ShareCommand::Close));
    avatars_back(&harness);
    let shown = call(&harness).expect("call view");
    assert_eq!((shown.channel, shown.share), (channel(JEUX), None));
    assert_eq!(call_bar(&harness).watching, None);
}

/// Two shares watched (F461), of which the call view draws one: the last
/// added, or the large one.
#[test]
fn the_call_view_draws_one_of_the_two_shares() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    watch(&mut harness, CAROLE);
    assert_eq!(stage(&harness), Some(ShareStage::Video));
    assert_eq!(harness.view().video_in_call(), Some(share(CAROLE)));
    harness.intent(Intent::Video(VideoIntent::ToggleLarge(share(BOB))));
    assert_eq!(harness.view().video_in_call(), Some(share(BOB)));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(
        call_bar(&harness).watching.as_deref(),
        Some("Vous regardez 2 partages")
    );
}

/// A popup (a participant's card) covers the image: the place stays
/// empty, the share continues; closed, the image comes back.
#[test]
fn a_popup_covers_the_picture() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let commands = harness.intent(open_card(BOB));
    assert!(share_commands(&commands).is_empty(), "{commands:?}");
    still_watching(&harness, ViewVersion::Full);
    assert!(harness.view().modal.is_some());
    assert_eq!(stage(&harness), Some(ShareStage::Covered));
    assert!(!harness.view().video_in_call().is_some());
    harness.intent(Intent::Cancel);
    assert!(harness.view().modal.is_none());
    assert_eq!(stage(&harness), Some(ShareStage::Video));
    assert!(harness.view().video_in_call().is_some());
}

/// "Stop watching" from the call view: the avatars come back,
/// the server is notified.
#[test]
fn stopping_watching_from_the_call_view() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let commands = harness.intent(Intent::Video(VideoIntent::StopWatching(share(BOB))));
    assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
    assert!(watches_nothing(&commands));
    avatars_back(&harness);
    assert!(call(&harness).is_some());
}
