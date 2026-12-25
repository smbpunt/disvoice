//! Viewer whose connection is too slow, among others, end to end on a real
//! server (F487): served less than they ask, alone, then as asked again. The
//! order of the steps and the delays: `voice/screen/fit.rs`.

mod common;
mod screen_common;
mod voice_common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use disvoice_protocol::{
    LIGHT_FRAME_RATE, LIGHT_SHARE_SIZE, LIGHT_WEBCAM_SIZE, ServerMessage, UserId, VideoEvent,
    VideoKind, VideoSlot, VideoVersion, VideoView, ViewMark, ViewVersion,
};
use screen_common::frames::{Received, Sound, Stats, frames_from};
use screen_common::sharing::Track;
use screen_common::{
    Network, Part, Reports, ScreenClient, Sharing, next_versions, seated, share_as,
};
use voice_common::{ENOUGH, Member, Speaker, full_view, set_views, start, webcam_view};

use ViewVersion::{Light, Paused};

/// Time left to the server to find out what a link is worth, on a loaded
/// machine: each wait ends as soon as the state awaited is there.
const PATIENCE: Duration = Duration::from_secs(120);

/// Share with its sound: 2,000 kbit/s, 300 in light version.
const SHARE: Sharing = Sharing {
    light: Some(Track::new(LIGHT_SHARE_SIZE, LIGHT_FRAME_RATE, 300)),
    audio: true,
    ..Sharing::full(30, 2_000)
};

/// Webcam: 700 kbit/s, 450 in light version.
const WEBCAM: Sharing = Sharing {
    light: Some(Track::new(LIGHT_WEBCAM_SIZE, LIGHT_FRAME_RATE, 450)),
    ..Sharing::webcam(30, 700)
};

/// Link that carries twice the light version of [`SHARE`] and its sound (a
/// loaded machine makes it look worse than it is), and far from the full one.
const SLOW: Network = Network::Narrow(1_100);

/// Views served in less, by slot.
type Lowered = Vec<(u64, ViewVersion)>;

/// Watches the share of `sharer`, telling the server when each packet arrives.
async fn watch(member: &mut Member, sharer: UserId) -> ScreenClient {
    let views = set_views(&[full_view(sharer)]);
    member.request(views).await.unwrap();
    ScreenClient::open_with(member, Part::Viewer, Reports::Link).await
}

/// Next list of the views served in less to `member`, with their marks.
async fn next_lowered(member: &mut Member) -> Vec<(VideoSlot, ViewMark, ViewVersion)> {
    loop {
        let message = member.connection.next_message().await.unwrap();
        if let ServerMessage::Video(VideoEvent::VideoViewsServed { views }) = message {
            let views = views.as_slice().iter();
            return views.map(|v| (v.slot, v.mark, v.version)).collect();
        }
    }
}

/// Waits until `member` is told exactly this; returns all they were told until
/// then, included.
async fn told(member: &mut Member, wanted: &[(u64, ViewVersion)]) -> Vec<Lowered> {
    let mut all: Vec<Lowered> = Vec::new();
    let waited = tokio::time::timeout(PATIENCE, async {
        while all.last().is_none_or(|last| last != wanted) {
            let views = next_lowered(member).await.into_iter();
            all.push(
                views
                    .map(|(slot, _, version)| (slot.get(), version))
                    .collect(),
            );
        }
    });
    let timed_out = waited.await.is_err();
    assert!(!timed_out, "{wanted:?} never told, only {all:?}");
    all
}

/// Waits until `viewer` has received this many more pictures of `version` on
/// `slot`, which can all be decoded.
async fn sees(viewer: &ScreenClient, slot: u64, version: VideoVersion) {
    let before = viewer.snapshot().on_slot(slot).len();
    let enough = |stats: &Stats| {
        let frames = stats.on_slot(slot);
        let last = &frames[before.max(frames.len().saturating_sub(15))..];
        last.len() == 15 && last.iter().all(|f| f.version == version && f.decodable)
    };
    let seen = viewer.wait_until(PATIENCE, enough).await;
    assert!(seen, "{version:?} not received on slot {slot}");
}

/// Waits until the link of `viewer` has lost nothing for two seconds: what it
/// is given leaves room on it.
async fn settles(viewer: &ScreenClient) {
    let deadline = tokio::time::Instant::now() + PATIENCE;
    loop {
        let before = viewer.snapshot().overflowed;
        tokio::time::sleep(Duration::from_secs(2)).await;
        if viewer.snapshot().overflowed == before {
            return;
        }
        assert!(tokio::time::Instant::now() < deadline, "always too much");
    }
}

/// Everything received is the full version, without a hole from the first key
/// frame on, sound included.
fn assert_spared(stats: &Stats) {
    let frames: &[Received] = &stats.frames;
    assert!(frames[0].keyframe, "{:?}", frames[0]);
    assert!(frames.iter().all(|f| f.version == VideoVersion::Full));
    for pair in frames.windows(2) {
        assert_eq!(pair[1].sequence, pair[0].sequence + 1, "{pair:?}");
    }
    for pair in stats.audio.windows(2) {
        assert_eq!(pair[1].sequence, pair[0].sequence + 1, "{pair:?}");
    }
}

/// Every picture and every sound of slot 0 is from the one its mark stands for.
fn assert_named(stats: &Stats, names: &[(u8, UserId)]) {
    let named = |mark: Option<ViewMark>, sharer: u64| {
        let known =
            |(name, user): &(u8, UserId)| mark == Some(ViewMark(*name)) && sharer == user.get();
        names.iter().any(known)
    };
    let picture = |frame: &Received| named(frame.mark, frame.sharer);
    let sound = |sound: &Sound| named(sound.mark, sound.sharer);
    assert!(stats.frames.iter().all(picture), "picture of another");
    assert!(stats.audio.iter().all(sound), "sound of another");
}

/// F487: the slow viewer alone goes light, which its sharer is asked for, then
/// comes back to the full version once the link allows it. The other viewer
/// receives every picture in full version, and every sound, all along. Once
/// lowered, the link has room left, for the voices first.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_slow_viewer_goes_light_alone_then_comes_back() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut slow = seated(&server, "bob", server.lobby).await;
    let mut fast = seated(&server, "carole", server.lobby).await;
    let sharer = share_as(&mut alice, SHARE).await;
    let others = screen_common::watch(&mut fast, alice.user_id).await;
    let viewer = watch(&mut slow, alice.user_id).await;
    assert_eq!(next_versions(&mut alice).await, [VideoVersion::Full]);
    sees(&viewer, 0, VideoVersion::Full).await;

    viewer.suffer(SLOW);
    told(&mut slow, &[(0, Light)]).await;
    let both = [VideoVersion::Full, VideoVersion::Light];
    assert_eq!(next_versions(&mut alice).await, both);
    sees(&viewer, 0, VideoVersion::Light).await;
    settles(&viewer).await;

    viewer.suffer(Network::Sound);
    told(&mut slow, &[]).await;
    sees(&viewer, 0, VideoVersion::Full).await;

    let stats = others.stop().await;
    assert_spared(&stats);
    let last = stats.frames.last().unwrap().sequence;
    let sent = sharer.snapshot().sent.len() as u64;
    assert!(last + 30 >= sent, "stopped at {last} of {sent}");
    assert_named(&viewer.stop().await, &[(1, alice.user_id)]);
    sharer.stop().await;
}

/// F487: while the videos of a viewer go down then up, nobody in the channel
/// misses a voice, them included.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_voices_are_never_touched() {
    let server = start().await;
    let mut sharer = Speaker::join(&server, "alice", server.lobby).await;
    let mut slow = Speaker::join(&server, "bob", server.lobby).await;
    tokio::join!(sharer.settle(), slow.settle());
    let sending = share_as(&mut sharer.member, SHARE).await;
    let viewer = watch(&mut slow.member, sharer.member.user_id).await;
    let view = full_view(sharer.member.user_id);
    let lowered = |speaker: &Speaker| speaker.state.lowered_view(view.slot, view.mark);
    let heard = |speaker: &Speaker| speaker.received.values().sum::<usize>();
    let mut goals = [ENOUGH; 2];
    for (network, expected) in [(SLOW, Some(Light)), (Network::Sound, None)] {
        viewer.suffer(network);
        // Each goes on talking until both have heard the other enough, the
        // slow one once the change is there.
        let done = [AtomicBool::new(false), AtomicBool::new(false)];
        let finished = |index: usize, mine: bool| {
            if mine {
                done[index].store(true, Ordering::SeqCst);
            }
            done.iter().all(|one| one.load(Ordering::SeqCst))
        };
        tokio::join!(
            sharer.run_until(PATIENCE, |s| finished(0, heard(s) >= goals[0])),
            slow.run_until(PATIENCE, |s| {
                finished(1, lowered(s) == expected && heard(s) >= goals[1])
            }),
        );
        assert_eq!(lowered(&slow), expected);
        for (index, speaker) in [&sharer, &slow].into_iter().enumerate() {
            assert!(heard(speaker) >= goals[index], "voice interrupted");
            assert_eq!(speaker.missed, 0, "voices missed");
            goals[index] = heard(speaker) + ENOUGH;
        }
    }
    viewer.stop().await;
    sending.stop().await;
}

/// F487, F461: a slow viewer gives their slot to the share of someone else:
/// what was still on its way keeps the name of the first one, and the second
/// starts light, from a key frame.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_slow_viewer_who_changes_share_sees_nothing_under_the_wrong_name() {
    let server = start().await;
    let mut alice = seated(&server, "alice", server.lobby).await;
    let mut carol = seated(&server, "carole", server.lobby).await;
    let mut bob = seated(&server, "bob", server.lobby).await;
    let sharers = [
        share_as(&mut alice, SHARE).await,
        share_as(&mut carol, SHARE).await,
    ];
    let viewer = watch(&mut bob, alice.user_id).await;
    sees(&viewer, 0, VideoVersion::Full).await;
    viewer.suffer(SLOW);
    told(&mut bob, &[(0, Light)]).await;
    sees(&viewer, 0, VideoVersion::Light).await;

    let second = VideoView {
        mark: ViewMark(2),
        ..full_view(carol.user_id)
    };
    let request = set_views(&[second]);
    bob.connection.send(request).await.unwrap();
    let expected = [(second.slot, second.mark, Light)];
    let first = tokio::time::timeout(PATIENCE, next_lowered(&mut bob)).await;
    assert_eq!(first.unwrap(), expected, "light from the start");
    let enough = |stats: &Stats| frames_from(stats, carol.user_id) >= 30;
    assert!(viewer.wait_until(PATIENCE, enough).await);
    let stats = viewer.stop().await;
    assert_named(&stats, &[(1, alice.user_id), (2, carol.user_id)]);
    let new = |frame: &&Received| frame.sharer == carol.user_id.get();
    let new: Vec<&Received> = stats.frames.iter().filter(new).collect();
    assert!(new[0].keyframe, "{:?}", new[0]);
    assert!(new.iter().all(|f| f.version == VideoVersion::Light));
    for sharer in sharers {
        sharer.stop().await;
    }
}

/// F487: on a link that carries almost nothing, the videos go down in the order
/// of the ladder: the webcams light, the last one turned on first, then the
/// share, then the webcams cut. The share stays, with its sound.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_webcams_go_before_the_share() {
    let server = start().await;
    let mut members = Vec::new();
    for (name, sharing) in [("alice", SHARE), ("carole", WEBCAM), ("dave", WEBCAM)] {
        let mut member = seated(&server, name, server.lobby).await;
        let client = share_as(&mut member, sharing).await;
        members.push((member, client));
    }
    let webcam = |index: u64, mark, user| VideoView {
        slot: VideoSlot::new(index).unwrap(),
        mark: ViewMark(mark),
        ..webcam_view(user)
    };
    let views = [
        full_view(members[0].0.user_id),
        webcam(3, 2, members[1].0.user_id),
        webcam(4, 3, members[2].0.user_id),
    ];
    assert_eq!(views[1].kind, VideoKind::Webcam);
    let mut bob = seated(&server, "bob", server.lobby).await;
    bob.request(set_views(&views)).await.unwrap();
    let viewer = ScreenClient::open_with(&mut bob, Part::Everything, Reports::Link).await;
    for slot in [0, 3, 4] {
        sees(&viewer, slot, VideoVersion::Full).await;
    }
    // Even light, a webcam does not fit next to the share and its sound.
    viewer.suffer(SLOW);
    let cut = [(0, Light), (3, Paused), (4, Paused)];
    let all = told(&mut bob, &cut).await;
    let ladder: [Lowered; 7] = [
        vec![],
        vec![(4, Light)],
        vec![(3, Light), (4, Light)],
        vec![(0, Light), (3, Light), (4, Light)],
        vec![(0, Light), (3, Light), (4, Paused)],
        cut.to_vec(),
        vec![(0, Paused), (3, Paused), (4, Paused)],
    ];
    for told in &all {
        assert!(ladder.contains(told), "{told:?} is not a step");
    }
    sees(&viewer, 0, VideoVersion::Light).await;
    let sounds = viewer.snapshot().audio.len();
    let hears = |stats: &Stats| stats.audio.len() >= sounds + 50;
    assert!(viewer.wait_until(PATIENCE, hears).await, "sound cut");

    viewer.suffer(Network::Sound);
    told(&mut bob, &[]).await;
    for slot in [0, 3, 4] {
        sees(&viewer, slot, VideoVersion::Full).await;
    }
    viewer.stop().await;
    for (_, client) in members {
        client.stop().await;
    }
}
