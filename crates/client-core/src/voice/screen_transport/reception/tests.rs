//! Tests of what each slot receives.

use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};
use std::time::Duration;

use disvoice_protocol::{UserId, VideoKind};
use tokio::sync::mpsc;

use super::*;

/// Longer than the interval between two requests of a key frame.
const LATER: Duration = Duration::from_secs(1);

fn slot(index: u64) -> VideoSlot {
    VideoSlot::new(index).unwrap()
}

fn view(index: u64, mark: u8, user: u64) -> VideoView {
    let slot = slot(index);
    VideoView {
        slot,
        mark: ViewMark(mark),
        user_id: UserId::new(user).unwrap(),
        kind: slot.kind(),
        version: ViewVersion::Full,
        audio: match slot.kind() {
            VideoKind::Share => ViewAudio::On,
            VideoKind::Webcam => ViewAudio::Off,
        },
    }
}

fn list(views: &[VideoView]) -> VideoViews {
    VideoViews::new(views.to_vec()).unwrap()
}

/// What a decoder and the audio engine received.
struct Ends {
    video: Receiver<ReceivedVideo>,
    audio: mpsc::Receiver<IncomingFrame>,
}

impl Ends {
    /// First byte of each picture received.
    fn pictures(&self) -> Vec<u8> {
        self.video.try_iter().map(|video| video.data[0]).collect()
    }

    /// Sharer and first byte of each sound received.
    fn sounds(&mut self) -> Vec<(u64, u8)> {
        let frames = std::iter::from_fn(|| self.audio.try_recv().ok());
        frames
            .map(|frame| (frame.user_id.get(), frame.payload[0]))
            .collect()
    }

    /// Has the session dropped the queue of the decoder?
    fn closed(&self) -> bool {
        matches!(self.video.try_recv(), Err(TryRecvError::Disconnected))
    }
}

fn routes(capacity: usize) -> (ViewerRoutes, Ends) {
    let (video, received) = sync_channel(capacity);
    let (audio, heard) = mpsc::channel(16);
    let ends = Ends {
        video: received,
        audio: heard,
    };
    (ViewerRoutes { video, audio }, ends)
}

struct Rig {
    slots: Receptions,
    now: Instant,
}

impl Rig {
    fn new(views: &[VideoView]) -> Self {
        let mut slots = Receptions::default();
        slots.follow(&list(views));
        let now = Instant::now();
        Self { slots, now }
    }

    fn plug(&mut self, view: &VideoView) -> Ends {
        let (routes, ends) = routes(8);
        let asks = self.slots.plug((view.slot, view.mark), routes, self.now);
        assert!(!asks, "nothing was missed");
        ends
    }

    /// Picture `value` (a key frame or not) then sound `value` in this slot.
    fn arrive(&mut self, index: u64, mark: Option<u8>, value: u8, keyframe: bool) -> bool {
        let data: Arc<[u8]> = Arc::from([value]);
        let picture = Picture {
            video: ReceivedVideo {
                data: Arc::clone(&data),
                timestamp: Duration::ZERO,
            },
            contiguous: true,
            keyframe,
        };
        let mark = mark.map(ViewMark);
        self.now += LATER;
        let asks = self.slots.picture(slot(index), mark, picture, self.now);
        self.slots.sound(slot(index), mark, u64::from(value), data);
        asks
    }
}

/// After an exchange, what still arrives of the previous video of the slot,
/// or without a mark, is neither shown nor heard under the name of the next.
#[test]
fn what_carries_another_mark_is_thrown_away() {
    let (alice, bob) = (view(0, 1, 4), view(0, 2, 5));
    let mut rig = Rig::new(&[alice]);
    let mut of_alice = rig.plug(&alice);
    rig.arrive(0, Some(1), 10, true);
    assert_eq!(of_alice.pictures(), [10]);
    assert_eq!(of_alice.sounds(), [(4, 10)]);

    rig.slots.follow(&list(&[bob]));
    assert!(of_alice.closed(), "the decoder of Alice is freed");
    let mut of_bob = rig.plug(&bob);
    for mark in [Some(1), None, Some(3)] {
        // Not even a key frame asked for: it is not for this view.
        assert!(!rig.arrive(0, mark, 11, true) && !rig.arrive(0, mark, 12, false));
    }
    assert_eq!((of_bob.pictures(), of_bob.sounds()), (vec![], vec![]));
    rig.arrive(0, Some(2), 20, true);
    rig.arrive(0, Some(1), 13, false);
    rig.arrive(0, Some(2), 21, false);
    assert_eq!(of_bob.pictures(), [20, 21]);
    assert_eq!(of_bob.sounds(), [(5, 20), (5, 21)]);
}

/// F461: each slot has its own state; one taken away leaves the others alone.
#[test]
fn each_slot_waits_for_its_own_key_frame() {
    let views = [view(0, 1, 4), view(1, 2, 5), view(3, 3, 4)];
    let mut rig = Rig::new(&views);
    let mut ends: Vec<_> = views.iter().map(|view| rig.plug(view)).collect();
    rig.arrive(0, Some(1), 1, true);
    rig.arrive(3, Some(3), 3, true);
    assert!(rig.arrive(1, Some(2), 2, false), "no key frame yet");
    let seen: Vec<_> = ends.iter().map(Ends::pictures).collect();
    assert_eq!(seen, [vec![1], vec![], vec![3]]);
    // A webcam has no sound, the share of slot 1 has not started.
    let heard: Vec<_> = ends.iter_mut().map(Ends::sounds).collect();
    assert_eq!(heard, [vec![(4, 1)], vec![], vec![]]);
    // Only the share still waits after an SDP answer.
    rig.now += LATER;
    assert_eq!(rig.slots.answered(rig.now), [slot(1)]);

    rig.slots.follow(&list(&views[1..]));
    assert!(ends[0].closed() && !ends[1].closed());
    rig.arrive(3, Some(3), 4, false);
    assert_eq!(ends[2].pictures(), [4]);
    assert!(!rig.arrive(0, Some(1), 5, true), "no view there any more");
}

/// F468: another version, or the sound alone, interrupts nothing.
#[test]
fn a_change_of_version_or_sound_interrupts_nothing() {
    let mut share = view(0, 1, 4);
    let mut rig = Rig::new(&[share]);
    let mut ends = rig.plug(&share);
    rig.arrive(0, Some(1), 1, true);
    share.version = ViewVersion::Light;
    rig.slots.follow(&list(&[share]));
    // Still the full version, then the first picture of the light one.
    rig.arrive(0, Some(1), 2, false);
    rig.arrive(0, Some(1), 3, true);
    assert_eq!(ends.pictures(), [1, 2, 3]);
    assert_eq!(ends.sounds().len(), 3);
    share.audio = ViewAudio::Off;
    rig.slots.follow(&list(&[share]));
    rig.arrive(0, Some(1), 4, false);
    assert_eq!((ends.pictures(), ends.sounds()), (vec![4], vec![]));
    share.audio = ViewAudio::On;
    rig.slots.follow(&list(&[share]));
    rig.arrive(0, Some(1), 5, false);
    assert_eq!((ends.pictures(), ends.sounds()), (vec![5], vec![(4, 5)]));
}

/// F465, F466: paused, nothing more is decoded nor heard, whatever is still
/// on its way, and the decoder stays; resumed, it starts again from a key
/// frame.
#[test]
fn a_paused_view_receives_nothing_and_resumes_from_a_key_frame() {
    let share = view(0, 1, 4);
    let paused = VideoView {
        version: ViewVersion::Paused,
        audio: ViewAudio::Off,
        ..share
    };
    let mut rig = Rig::new(&[share]);
    let mut ends = rig.plug(&share);
    rig.arrive(0, Some(1), 1, true);
    rig.slots.follow(&list(&[paused]));
    assert!(!rig.arrive(0, Some(1), 2, false) && !rig.arrive(0, Some(1), 3, true));
    assert_eq!(ends.pictures(), [1]);
    assert_eq!(ends.sounds(), [(4, 1)]);
    let failed = rig.slots.decode_failed((slot(0), ViewMark(1)), rig.now);
    assert!(!failed && rig.slots.answered(rig.now).is_empty());

    rig.slots.follow(&list(&[share]));
    assert!(rig.arrive(0, Some(1), 4, false), "a key frame is asked for");
    assert_eq!((ends.pictures(), ends.sounds()), (vec![], vec![]));
    rig.arrive(0, Some(1), 5, true);
    assert_eq!((ends.pictures(), ends.sounds()), (vec![5], vec![(4, 5)]));
}

/// A key frame that arrives before the decoder is open is asked for again
/// when it opens; a decoder open too late, or that fails for a view gone, is
/// without effect.
#[test]
fn a_decoder_open_late_asks_for_the_key_frame_it_missed() {
    let share = view(0, 1, 4);
    let mut rig = Rig::new(&[share]);
    assert!(!rig.arrive(0, Some(1), 1, true));
    let (plugged, ends) = routes(1);
    let key = (slot(0), ViewMark(1));
    assert!(rig.slots.plug(key, plugged, rig.now));
    rig.arrive(0, Some(1), 2, true);
    // The queue is full: what follows needs another key frame.
    assert!(rig.arrive(0, Some(1), 3, false));
    assert_eq!(ends.pictures(), [2]);
    assert!(rig.arrive(0, Some(1), 4, false));
    assert!(ends.pictures().is_empty());

    let old = (slot(0), ViewMark(9));
    let (late, late_ends) = routes(1);
    assert!(!rig.slots.plug(old, late, rig.now) && late_ends.closed());
    rig.now += LATER;
    assert!(!rig.slots.decode_failed(old, rig.now));
    assert!(rig.slots.decode_failed(key, rig.now));
}

/// An SDP answer applied before the decoder is open asks for nothing: the key
/// frame would be lost, and the server does not give another at once. The
/// decoder asks when it opens, unless the view is paused meanwhile.
#[test]
fn nothing_is_asked_for_before_the_decoder_is_open() {
    let share = view(0, 1, 4);
    let key = (slot(0), ViewMark(1));
    for (version, asks) in [(ViewVersion::Full, true), (ViewVersion::Paused, false)] {
        let mut rig = Rig::new(&[share]);
        assert!(rig.slots.answered(rig.now).is_empty());
        let audio = ViewAudio::Off;
        rig.slots.follow(&list(&[VideoView {
            version,
            audio,
            ..share
        }]));
        assert_eq!(rig.slots.plug(key, routes(8).0, rig.now), asks);
    }
}
