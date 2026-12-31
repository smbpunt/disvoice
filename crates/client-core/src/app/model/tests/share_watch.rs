//! Watched shares, without a network: several together, refusal then
//! new request, session lost then resumed, stop by an admin,
//! fullscreen, saved share volume.

use crate::state::Role;
use disvoice_protocol::{
    ClientMessage, ErrorCode, ServerMessage, ShareAudio, ShareEnd, ShareStopReason, VideoKind,
    VideoRequest, VideoSlot, VideoView, VideoViews, ViewAudio, ViewMark, ViewVersion,
};

use super::call::call;
use super::share::{A, in_voice, share_commands, share_request, started};
use super::{BOB, Harness, SALON, channel, user};
use crate::app::command::{Command, Purpose, ShareCommand, ShareRequest};
use crate::app::intent::{Intent, ShareIntent, Slider, VideoIntent};
use crate::app::model::ShareEvent;
use crate::app::model::share::MAX_RETRIES;
use crate::app::view::{ShareItemView, TileStage, ViewerView};
use crate::media::VideoId;
use crate::servers::{RequestError, ServerEventKind, VoiceStatus};

/// Third participant, who also shares.
pub(super) const CAROLE: u64 = 3;

/// Fourth participant.
const DAVE: u64 = 4;

/// In the room, Bob and Carole share.
pub(super) fn two_shares() -> Harness {
    let mut harness = in_voice(Role::Member);
    harness.message(A, started(BOB, ShareAudio::WithAudio));
    harness.message(A, started(CAROLE, ShareAudio::Silent));
    harness
}

/// Empty list of views, asked for by these effects.
pub(super) fn watches_nothing(commands: &[Command]) -> bool {
    let request = share_request(commands);
    request.is_some_and(|(message, _)| {
        let views = VideoViews::default();
        message == ClientMessage::Video(VideoRequest::SetVideoViews { views })
    })
}

/// The session receives this share and nothing else, in full and with its
/// sound, under this number.
pub(super) fn receive(sharer: u64, mark: u8) -> ShareCommand {
    let view = VideoView {
        slot: VideoSlot::FIRST,
        mark: ViewMark(mark),
        user_id: user(sharer),
        kind: VideoKind::Share,
        version: ViewVersion::Full,
        audio: ViewAudio::On,
    };
    ShareCommand::Receive {
        server: A,
        views: VideoViews::new(vec![view]).expect("one view"),
    }
}

/// Share of this person.
pub(super) fn share(sharer: u64) -> VideoId {
    VideoId::share(user(sharer))
}

/// The only watched video, on screen.
pub(super) fn only_viewer(harness: &Harness) -> ViewerView {
    let mut viewers = harness.view().share.viewers;
    assert_eq!(viewers.len(), 1, "{viewers:?}");
    viewers.remove(0)
}

/// The videos whose picture the call view has on screen, in the order of the
/// tiles.
pub(super) fn drawn(harness: &Harness) -> Vec<VideoId> {
    let view = harness.view();
    let tiles = view.mosaic().map(|mosaic| mosaic.tiles.iter());
    let drawn = tiles.into_iter().flatten();
    let drawn = drawn.filter(|tile| tile.stage == TileStage::Video);
    drawn.map(|tile| tile.viewer.video).collect()
}

/// What the only tile of the call view shows; `None`: the avatars are large.
pub(super) fn stage(harness: &Harness) -> Option<TileStage> {
    let call = call(harness).expect("call view");
    let mosaic = call.mosaic?;
    let [tile] = &mosaic.tiles[..] else {
        panic!("one tile: {:?}", mosaic.tiles);
    };
    Some(tile.stage)
}

/// Answer to the list in flight, which must ask for the shares of `sharers`,
/// in the order of the slots.
pub(super) fn watch_answer(
    harness: &mut Harness,
    sharers: &[u64],
    result: Result<(), RequestError>,
) -> Vec<Command> {
    let (number, views) = harness.model.share.views.in_flight().expect("list sent");
    let asked: Vec<_> = views.as_slice().iter().map(VideoId::of).collect();
    let expected: Vec<_> = sharers.iter().copied().map(share).collect();
    assert_eq!(asked, expected, "answer to another list");
    let purpose = Purpose::Share(ShareRequest::Views(number));
    harness
        .model
        .request_answered(A, purpose, result, &harness.states)
}

/// The server accepts everything asked of it.
pub(super) fn accept_lists(harness: &mut Harness) {
    while let Some((number, _)) = harness.model.share.views.in_flight() {
        let purpose = Purpose::Share(ShareRequest::Views(number));
        let answered = harness
            .model
            .request_answered(A, purpose, Ok(()), &harness.states);
        assert!(share_commands(&answered).is_empty(), "{answered:?}");
    }
}

/// Request and acceptance of `sharer`'s share, once what was asked before is
/// accepted.
pub(super) fn watch(harness: &mut Harness, sharer: u64) {
    accept_lists(harness);
    let commands = harness.intent(Intent::Video(VideoIntent::Watch(share(sharer))));
    let views = harness.model.share.views.wanted().clone();
    let asked = views.as_slice().iter().map(VideoId::of);
    assert!(asked.into_iter().any(|video| video == share(sharer)));
    let receive = ShareCommand::Receive { server: A, views };
    assert_eq!(share_commands(&commands), [receive]);
    accept_lists(harness);
}

/// F461: a share watched is added to the one watched already; the same one
/// again changes nothing.
#[test]
fn shares_are_watched_together() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let viewer = only_viewer(&harness);
    assert_eq!(
        (viewer.title.as_str(), viewer.status),
        ("Écran de bob", None)
    );
    let again = harness.intent(Intent::Video(VideoIntent::Watch(share(BOB))));
    assert!(again.is_empty(), "{again:?}");

    watch(&mut harness, CAROLE);
    let viewers = harness.view().share.viewers;
    let shown: Vec<_> = viewers.iter().map(|viewer| viewer.video).collect();
    assert_eq!(shown, [share(BOB), share(CAROLE)]);
    assert_eq!(viewers[1].status.as_deref(), Some("Sans son"));
    let items = shares_of_the_room(&harness);
    assert_eq!(items.len(), 2);
    for item in items {
        assert!(item.watching && item.can_watch && !item.can_stop);
    }
}

/// Shares in progress in my voice room, in the channel list.
fn shares_of_the_room(harness: &Harness) -> Vec<ShareItemView> {
    let groups = harness.server_view().groups.into_iter();
    let mut channels = groups.flat_map(|group| group.channels);
    let room = channels.find(|item| item.id == channel(SALON));
    room.expect("salon").shares
}

/// Refusal to watch: only the share just asked for goes away, then a new
/// request goes through.
#[test]
fn a_refused_watch_leaves_the_other_share_then_a_new_one_works() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(Intent::Video(VideoIntent::Watch(share(CAROLE))));
    let refused = Err(RequestError::Rejected(ErrorCode::NotFound));
    let commands = watch_answer(&mut harness, &[BOB, CAROLE], refused);
    // Under its first number: its picture goes on.
    assert_eq!(share_commands(&commands), [receive(BOB, 1)]);
    assert_eq!(
        harness.view().said(),
        Some("Impossible de regarder ce partage : ce partage s'est arrêté")
    );
    assert_eq!(only_viewer(&harness).video, share(BOB));

    watch(&mut harness, CAROLE);
    assert_eq!(harness.view().share.viewers.len(), 2);
}

/// Refusal without a previous share: nothing watched any more.
#[test]
fn a_refused_first_watch_shows_nothing() {
    let mut harness = two_shares();
    harness.intent(Intent::Video(VideoIntent::Watch(share(BOB))));
    let refused = Err(RequestError::Rejected(ErrorCode::InvalidState));
    let commands = watch_answer(&mut harness, &[BOB], refused);
    assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
    let view = harness.view();
    assert!(view.share.viewers.is_empty());
    assert_eq!(
        view.said(),
        Some("Impossible de regarder ce partage : rejoignez le canal vocal de ce partage")
    );
}

/// `screen` session lost: the watched share is requested again, at most
/// three times in a row; an established session resets the count.
#[test]
fn a_lost_session_is_resumed_a_few_times() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    for _ in 0..2 {
        let commands = harness
            .model
            .share_event(ShareEvent::SessionLost, &harness.states);
        assert_eq!(share_commands(&commands), [receive(BOB, 1)]);
        assert!(share_request(&commands).is_some(), "the list leaves again");
        let viewer = only_viewer(&harness);
        assert_eq!(viewer.status.as_deref(), Some("Demande de l'image…"));
        watch_answer(&mut harness, &[BOB], Ok(()));
    }
    harness
        .model
        .share_event(ShareEvent::SessionUp, &harness.states);
    for _ in 0..MAX_RETRIES {
        let commands = harness
            .model
            .share_event(ShareEvent::SessionLost, &harness.states);
        assert_eq!(share_commands(&commands).len(), 1);
        watch_answer(&mut harness, &[BOB], Ok(()));
    }
    let commands = harness
        .model
        .share_event(ShareEvent::SessionLost, &harness.states);
    assert!(watches_nothing(&commands));
    let view = harness.view();
    assert!(view.share.viewers.is_empty());
    assert_eq!(
        view.said(),
        Some("Partage regardé interrompu : liaison vidéo perdue")
    );
}

/// F124: stopped by an admin, the viewer sees it; fullscreen
/// left with it.
#[test]
fn an_admin_stop_is_seen_by_the_viewer() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(Intent::Video(VideoIntent::ToggleFullscreen(share(BOB))));
    assert!(only_viewer(&harness).place.fullscreen());
    let stopped = ServerMessage::ShareStopped {
        user_id: user(BOB),
        channel_id: channel(SALON),
        reason: ShareStopReason::StoppedByAdmin,
    };
    let commands = harness.message(A, stopped);
    assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
    let view = harness.view();
    assert!(view.share.viewers.is_empty() && harness.model.share.watched.is_empty());
    // Witness: nothing displayed, only the sound (F136).
    assert_eq!(view.notice, None);
    assert!(commands.iter().any(|command| matches!(
        command,
        Command::Cue(crate::audio::CueKind::ShareInterrupted)
    )));
}

/// F124: an admin sees "Stop" on another's share.
#[test]
fn an_admin_can_stop_another_share() {
    let mut harness = in_voice(Role::Admin);
    harness.message(A, started(BOB, ShareAudio::WithAudio));
    let commands = harness.intent(Intent::Share(ShareIntent::StopOther(user(BOB))));
    let stop = ClientMessage::StopShare {
        user_id: user(BOB),
        reason: ShareEnd::Requested,
    };
    assert_eq!(
        share_request(&commands),
        Some((stop, ShareRequest::StopOther))
    );
    let refused = RequestError::Rejected(ErrorCode::Forbidden);
    let said = stop_refused(&mut harness, ShareRequest::StopOther, refused);
    assert!(said.is_some_and(|notice| notice.starts_with("Arrêt du partage impossible")));
}

/// The notice once the server answered `error` to a stop.
fn stop_refused(harness: &mut Harness, why: ShareRequest, error: RequestError) -> Option<String> {
    let purpose = Purpose::Share(why);
    let model = &mut harness.model;
    model.request_answered(A, purpose, Err(error), &harness.states);
    harness.view().said().map(str::to_owned)
}

/// F124: a share that is already over, stopped by the server with the voice of
/// its sharer or by an admin at the same moment, is what was asked for: nothing
/// is said, nor for my own when it is my session that is over. Any other failure
/// is, since the share may still be announced.
#[test]
fn only_a_real_failure_to_stop_is_said() {
    for why in [ShareRequest::Stop, ShareRequest::StopOther] {
        let mut harness = in_voice(Role::Admin);
        let over = RequestError::Rejected(ErrorCode::NotFound);
        assert_eq!(stop_refused(&mut harness, why, over), None);
        for error in [
            RequestError::Rejected(ErrorCode::Internal),
            RequestError::Rejected(ErrorCode::Forbidden),
        ] {
            let said = stop_refused(&mut harness, why, error).expect("said");
            assert!(said.starts_with("Arrêt du partage impossible"), "{said}");
        }
    }
    for error in [RequestError::NotConnected, RequestError::Interrupted] {
        let mut harness = in_voice(Role::Admin);
        let mine = stop_refused(&mut harness, ShareRequest::Stop, error.clone());
        assert_eq!(mine, None);
        assert!(stop_refused(&mut harness, ShareRequest::StopOther, error).is_some());
    }
}

/// F123: the share's volume is set from the watched share and
/// saved with the audio settings.
#[test]
fn the_share_volume_is_saved() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let commands = harness.click(Slider::ShareVolume(user(BOB)), 250);
    let [Command::SaveAudio(prefs)] = commands.as_slice() else {
        panic!("enregistrement attendu : {commands:?}");
    };
    assert_eq!(prefs.audio.share_volume.percent(), 50);
    let volume = only_viewer(&harness).sound.expect("sound").volume;
    assert_eq!((volume.value.as_str(), volume.permille), ("50 %", 250));
}

/// Quick clicks: Carole is watched, then another share is asked for and a
/// third one at once. The server accepts the first list, refuses the second:
/// the first two stay, only the third one goes away.
#[test]
fn a_refusal_after_quick_clicks_takes_only_the_last_one_away() {
    let mut harness = two_shares();
    harness.message(A, started(DAVE, ShareAudio::WithAudio));
    watch(&mut harness, CAROLE);
    harness.intent(Intent::Video(VideoIntent::Watch(share(BOB))));
    harness.intent(Intent::Video(VideoIntent::Watch(share(DAVE))));
    let commands = watch_answer(&mut harness, &[CAROLE, BOB], Ok(()));
    assert!(share_commands(&commands).is_empty(), "{commands:?}");
    let refused = Err(RequestError::Rejected(ErrorCode::Forbidden));
    watch_answer(&mut harness, &[CAROLE, BOB, DAVE], refused);
    let viewers = harness.view().share.viewers.into_iter();
    let shown: Vec<_> = viewers
        .map(|viewer| (viewer.video, viewer.waiting))
        .collect();
    assert_eq!(shown, [(share(CAROLE), false), (share(BOB), false)]);
}

/// "Watch" is only offered once the voice link is established.
#[test]
fn watching_needs_an_established_voice_link() {
    let mut harness = two_shares();
    let can_watch = |harness: &Harness| {
        harness
            .server_view()
            .groups
            .into_iter()
            .flat_map(|group| group.channels)
            .flat_map(|item| item.shares)
            .any(|share| share.can_watch)
    };
    assert!(can_watch(&harness));
    let dropped = VoiceStatus::Interrupted(channel(SALON));
    harness.event(A, ServerEventKind::Voice(dropped));
    assert!(!can_watch(&harness));
}
