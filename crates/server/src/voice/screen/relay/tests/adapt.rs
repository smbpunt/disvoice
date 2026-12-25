//! A viewer whose link is too slow, among others (F487).

use disvoice_protocol::ViewVersion;

use super::webcams::{webcam, webcam_view};
use super::*;
use crate::voice::views::{LoweredView, ViewsLowered};

const FULL: VideoVersion = VideoVersion::Full;
const LIGHT: VideoVersion = VideoVersion::Light;

/// The share of user 1 on the first slot, and their webcam on that of the
/// webcams, watched by users 3 and 4.
struct Scene {
    fanout: Fanout,
    now: Instant,
}

impl Scene {
    fn new() -> Self {
        let now = Instant::now();
        let mut fanout = fanout(now);
        fanout.start_webcam(user(1), now);
        let webcams = [TrackRole::WebcamFull, TrackRole::WebcamLight];
        fanout.set_tracks(user(1), [sending(), webcams.to_vec()].concat());
        let slot = TrackRole::View { slot: slot(3) };
        for viewer in [3, 4] {
            fanout.set_tracks(user(viewer), [receiving(), vec![slot]].concat());
            fanout.set_views(user(viewer), &[view(0, 1), webcam_view(1)]);
            fanout.estimated(user(viewer), 20_000, now);
        }
        let mut scene = Self { fanout, now };
        for stream in [stream(1, FULL), webcam(1, FULL)] {
            assert_eq!(scene.send(stream, true), [3, 4]);
        }
        scene.fanout.take_adapted();
        scene
    }

    /// A picture of 1,000 bytes; returns who receives it.
    fn send(&mut self, stream: Stream, keyframe: bool) -> Vec<u64> {
        picture_at(&mut self.fanout, stream, frame(1_000, keyframe), self.now)
    }

    /// Both senders send all their versions for `seconds`: 4,000 kbit/s for the
    /// share, 800 for its light version, 1,600 and 320 for the webcam.
    fn play(&mut self, seconds: u32) {
        for _ in 0..seconds * 20 {
            self.now += Duration::from_millis(50);
            for (stream, bytes) in [
                (stream(1, FULL), 25_000),
                (stream(1, LIGHT), 5_000),
                (webcam(1, FULL), 10_000),
                (webcam(1, LIGHT), 2_000),
            ] {
                picture_at(&mut self.fanout, stream, frame(bytes, false), self.now);
            }
            self.fanout.adapt(self.now);
        }
    }

    /// Estimate of the link of user 3 from now on.
    fn estimated(&mut self, kbps: u32) {
        self.fanout.estimated(user(3), kbps, self.now);
    }

    /// What user 3 is told, at most once per change.
    fn told(&mut self) -> Vec<Vec<LoweredView>> {
        let lowered = self.fanout.take_adapted().lowered.into_iter();
        let mine = lowered.map(|ViewsLowered { viewer, lowered }| {
            assert_eq!(viewer, user(3), "the others are not concerned");
            lowered
        });
        mine.collect()
    }
}

fn lowered(view: VideoView, version: Option<VideoVersion>, sound: bool) -> LoweredView {
    LoweredView {
        slot: view.slot,
        mark: view.mark,
        version,
        sound,
    }
}

/// F487: the slow viewer alone goes light, under the same mark, from a key
/// frame of the light version and without losing the sound; they come back up
/// from a key frame of the full one. The other receives every picture.
#[test]
fn a_slow_viewer_goes_light_alone_and_comes_back() {
    let mut scene = Scene::new();
    scene.play(2);
    assert_eq!(scene.told(), Vec::<Vec<_>>::new());
    scene.estimated(5_600);
    scene.play(3);
    let webcam_light = lowered(webcam_view(1), Some(LIGHT), false);
    assert_eq!(scene.told(), [vec![webcam_light]]);
    // Still the full one until the key frame of the light one.
    assert_eq!(scene.send(webcam(1, FULL), false), [3, 4]);
    assert!(scene.send(webcam(1, LIGHT), false).is_empty());
    let due = due_streams(&mut scene.fanout, scene.now);
    assert!(due.contains(&webcam(1, LIGHT)), "{due:?}");
    let mut targets = Vec::new();
    let keyframe = frame(1_000, true);
    let light = webcam(1, LIGHT);
    scene
        .fanout
        .picture(light, keyframe, scene.now, &mut targets);
    let expected = Target {
        viewer: user(3),
        slot: slot(3),
        mark: webcam_view(1).mark,
    };
    assert_eq!(targets, [expected]);
    assert_eq!(scene.send(webcam(1, FULL), false), [4]);

    scene.estimated(2_000);
    scene.play(3);
    let share_light = lowered(view(0, 1), Some(LIGHT), true);
    assert_eq!(scene.told(), [vec![share_light, webcam_light]]);
    assert_eq!(scene.send(stream(1, LIGHT), true), [3]);
    assert_eq!(scene.send(stream(1, FULL), false), [4]);
    assert_eq!(audio(&mut scene.fanout, 1), [3, 4]);

    scene.estimated(20_000);
    scene.play(5);
    assert_eq!(scene.told(), [vec![]], "everything as asked");
    assert_eq!(scene.send(stream(1, FULL), false), [4], "no key frame yet");
    assert_eq!(scene.send(stream(1, FULL), true), [3, 4]);
    assert_eq!(scene.send(webcam(1, FULL), true), [3, 4]);
    assert!(scene.send(stream(1, LIGHT), true).is_empty());
}

/// F487: cut, a picture stops at once; the sound of the share is the last to
/// go, and comes back without waiting for a picture.
#[test]
fn the_sound_of_a_share_is_the_last_to_go() {
    let mut scene = Scene::new();
    scene.play(2);
    let cut = |sound| {
        let share = lowered(view(0, 1), None, sound);
        vec![share, lowered(webcam_view(1), None, false)]
    };
    for (kbps, sound) in [(200, true), (100, false), (200, true)] {
        scene.estimated(kbps);
        scene.play(5);
        assert_eq!(scene.told().pop(), Some(cut(sound)));
        for stream in [stream(1, FULL), stream(1, LIGHT), webcam(1, LIGHT)] {
            assert!(!scene.send(stream, true).contains(&3), "{stream:?}");
        }
        assert_eq!(audio(&mut scene.fanout, 1).contains(&3), sound);
    }
    let due = due_streams(&mut scene.fanout, scene.now + Duration::from_secs(1));
    assert!(
        due.is_empty(),
        "no key frame asked for a cut picture: {due:?}"
    );
}

/// A probe that finds too much for a moment gives nothing back: a slow link
/// would be flooded at each mistake.
#[test]
fn an_estimate_that_does_not_last_raises_nobody() {
    let mut scene = Scene::new();
    scene.play(2);
    scene.estimated(2_000);
    scene.play(3);
    assert_eq!(scene.told().len(), 1);
    for _ in 0..3 {
        scene.estimated(20_000);
        scene.play(1);
        scene.estimated(2_000);
        scene.play(5);
        assert_eq!(scene.told(), Vec::<Vec<_>>::new());
    }
}

/// F468: a silent share whose picture is cut has nothing left to send, one
/// with a sound goes on with its light version.
#[test]
fn a_silent_share_that_is_cut_has_nothing_left_to_send() {
    for (audio, sound) in [(ShareAudio::Silent, false), (ShareAudio::WithAudio, true)] {
        let mut scene = Scene::new();
        scene.fanout.update_share(user(1), audio);
        scene.play(2);
        scene.estimated(200);
        scene.play(3);
        let told = scene.told().pop().unwrap();
        assert_eq!(told[0], lowered(view(0, 1), None, sound), "{audio:?}");
    }
}

/// F487: the peak of a full version that nobody receives any more does not keep
/// it out of reach for ever: once its usual bitrate fits, it is tried again.
#[test]
fn a_past_peak_does_not_keep_a_viewer_down() {
    let mut scene = Scene::new();
    scene.fanout.set_views(user(3), &[view(0, 1)]);
    // The most that the limits let through, 8,000 kbit/s, on a link of 6,000.
    scene.estimated(6_000);
    for _ in 0..100 {
        scene.now += Duration::from_millis(50);
        let picture = frame(60_000, false);
        picture_at(&mut scene.fanout, stream(1, FULL), picture, scene.now);
        scene.fanout.adapt(scene.now);
    }
    let share_light = lowered(view(0, 1), Some(LIGHT), true);
    assert_eq!(scene.told().last(), Some(&vec![share_light]));
    let fell = scene.now;
    while scene.fanout.take_adapted().lowered.is_empty() {
        scene.now += Duration::from_millis(250);
        let waited = scene.now.saturating_duration_since(fell);
        assert!(waited < Duration::from_secs(300), "never tried again");
        scene.fanout.adapt(scene.now);
    }
}

/// What was told follows the views: a view given to another video, a video
/// that stops and a departure leave nothing lowered behind them.
#[test]
fn what_is_told_follows_the_views() {
    let mut scene = Scene::new();
    scene.play(2);
    scene.estimated(2_000);
    scene.play(3);
    assert_eq!(scene.told()[0].len(), 2);
    scene.fanout.stop(VideoId::webcam(user(1)));
    let share_light = lowered(view(0, 1), Some(LIGHT), true);
    assert_eq!(scene.told(), [vec![share_light]]);
    // Asked light, it is no longer lowered.
    let light = VideoView {
        version: ViewVersion::Light,
        ..view(0, 1)
    };
    scene.fanout.set_views(user(3), &[light]);
    assert_eq!(scene.told(), [vec![]]);
    scene.fanout.set_views(user(3), &[view(0, 1)]);
    scene.play(1);
    assert_eq!(scene.told(), [vec![share_light]]);
    // The next share of the slot, a silent one, starts light, the link being
    // known.
    scene.fanout.set_views(user(3), &[view(0, 2)]);
    let next = lowered(view(0, 2), Some(LIGHT), false);
    assert_eq!(scene.told(), [vec![next]]);
    scene.fanout.left(user(3));
    assert_eq!(scene.told(), [vec![]]);
}

/// The session of a viewer is told what to look for, and again when it is a new
/// one, whose link is unknown: no more looks at it before its first estimate.
#[test]
fn a_session_is_told_the_bitrate_to_look_for() {
    let mut scene = Scene::new();
    scene.play(1);
    scene.fanout.left(user(4));
    scene.fanout.take_adapted();
    scene.fanout.set_views(user(3), &[view(0, 1)]);
    let desires = |scene: &mut Scene| scene.fanout.take_adapted().desires;
    let one = desires(&mut scene);
    assert!(matches!(one[..], [(viewer, desired)] if viewer == user(3) && desired.full > 4_200));
    scene.fanout.set_views(user(3), &[view(0, 1)]);
    scene.play(1);
    assert!(desires(&mut scene).is_empty(), "nothing new");
    assert!(scene.fanout.next_deadline(scene.now).is_some());
    scene.fanout.set_tracks(user(3), Vec::new());
    assert_eq!(desires(&mut scene), one);
    due_streams(&mut scene.fanout, scene.now);
    assert_eq!(scene.fanout.next_deadline(scene.now), None);
    scene.fanout.set_tracks(user(3), receiving());
    assert_eq!(desires(&mut scene), one);
}
