//! Another source or quality during a share (F456, F486): once an image of the
//! new source is out, none of the old one follows, on either version, however
//! the sources and the encoders behave.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use disvoice_protocol::{VideoLimits, VideoVersion};

use super::super::ShareSender;
use super::rig::{FULL, Hand, LIGHT, Notebook, QUIET, Rig, WAIT, prepare, until, versions};
use crate::media::fake::StereoBeep;
use crate::media::{
    Definition, Delivery, MediaError, PreparedShare, ShareQuality, Smoothness, SourceEnd,
};

const BOTH: [VideoVersion; 2] = [FULL, LIGHT];

/// Pushes the images of a source at 30 per second until dropped, like a
/// capture that does not know yet it has been replaced.
struct Moving(Arc<AtomicBool>);

impl Moving {
    fn new(hand: &Hand) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let (stopped, hand) = (Arc::clone(&stop), hand.clone());
        std::thread::spawn(move || {
            let sink = hand.sink();
            for index in 0u32.. {
                if stopped.load(Ordering::Relaxed) {
                    return;
                }
                let at = Duration::from_secs(1) * index / 30;
                let image = crate::media::fake::pattern(super::rig::size(), hand.tag, index % 200);
                sink.push(image.with_timestamp(at));
                std::thread::sleep(Duration::from_millis(25));
            }
        });
        Self(stop)
    }
}

impl Drop for Moving {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// How the new source behaves.
#[derive(Debug, Clone, Copy, PartialEq)]
enum New {
    /// It moves, like the old one.
    Moving,
    /// One image in its preview, and no other.
    Still,
    /// No image yet at the click.
    Slow,
}

/// Shares a moving source, replaces it, and checks everything that came out.
async fn replaced_by(new: New, late: usize) {
    let notebook = Arc::new(Notebook {
        late,
        ..Notebook::default()
    });
    let (old, next) = (Hand::new(1), Hand::new(2));
    let prepared = prepare(&notebook, &old, None).await.unwrap();
    let _old_goes_on = Moving::new(&old);
    let mut rig = Rig::share(prepared, &BOTH, Duration::ZERO);
    rig.wait_sent(1, 3, &BOTH);

    // Its preview, while the old one is shared: nothing of it anywhere.
    let prepared = prepare(&notebook, &next, None).await.unwrap();
    let _next = match new {
        New::Moving => Some(Moving::new(&next)),
        New::Still => {
            next.push(5);
            None
        }
        New::Slow => None,
    };
    std::thread::sleep(QUIET);
    rig.collect();
    assert!(notebook.shots().iter().all(|shot| shot.tag == 1));
    assert!(rig.sent.iter().all(|shot| shot.tag == 1));

    rig.sender.replace(prepared).unwrap();
    if new == New::Slow {
        std::thread::sleep(QUIET);
        next.push(5);
    }
    rig.wait_sent(2, 2, &BOTH);
    std::thread::sleep(QUIET);
    assert_eq!(old.push(9), Delivery::Closed, "the old capture may stop");
    rig.collect();
    let label = format!("{new:?}, encoder late by {late}");
    let after = rig.sent.iter().skip_while(|shot| shot.tag != 2);
    assert!(after.clone().all(|shot| shot.tag == 2), "{label}");
    for version in BOTH {
        let sent = rig.sent_on(version);
        let first = sent.iter().find(|shot| shot.tag == 2).unwrap();
        assert!(first.keyframe, "{label}: {first:?}");
        assert!(sent.is_sorted_by(|a, b| a.at < b.at), "{label}: {sent:?}");
        if new != New::Moving {
            assert_eq!(first.index, 5, "{label}");
        }
    }
}

#[tokio::test]
async fn a_moving_source_replaces_another() {
    replaced_by(New::Moving, 0).await;
}

#[tokio::test]
async fn a_still_source_replaces_a_moving_one() {
    replaced_by(New::Still, 0).await;
}

#[tokio::test]
async fn a_slow_source_leaves_no_image_of_the_old_one_behind_it() {
    replaced_by(New::Slow, 0).await;
}

/// The encoders give back images of the old source after the click: thrown
/// away, whatever the new one does.
#[tokio::test]
async fn a_late_encoder_gives_no_old_image_after_the_new_source() {
    for new in [New::Moving, New::Still, New::Slow] {
        replaced_by(new, 2).await;
    }
}

/// F456: a new source that does not open, or that stops before the click,
/// changes nothing: the old one goes on.
#[tokio::test]
async fn the_old_source_goes_on_when_the_new_one_fails() {
    let (notebook, old) = (Arc::new(Notebook::default()), Hand::new(1));
    let prepared = prepare(&notebook, &old, None).await.unwrap();
    let mut rig = Rig::share(prepared, &BOTH, Duration::ZERO);
    let _moving = Moving::new(&old);
    let failed = prepare(&notebook, &Hand::broken(2), None).await;
    assert!(matches!(failed, Err(MediaError::Unavailable(_))));
    let closed = Hand::new(3);
    let prepared = prepare(&notebook, &closed, None).await.unwrap();
    closed.push(1);
    closed.sink().end(SourceEnd::Closed);
    assert!(rig.sender.replace(prepared).is_err());

    let seen = rig.sent_on(FULL).len();
    rig.wait_sent(1, seen + 3, &BOTH);
    assert!(rig.sent.iter().all(|shot| shot.tag == 1));
    assert!(rig.sender.video.ended().borrow().is_none());
}

/// F456: a change of quality only makes sense for the share in progress: once
/// it is over, its sound is too, and the preparation cannot start another
/// share that would announce a sound it does not have.
#[tokio::test]
async fn a_change_of_quality_does_not_start_a_share_of_its_own() {
    let (notebook, window) = (Arc::new(Notebook::default()), Hand::new(1));
    let beep = Some(Box::new(StereoBeep::default()) as _);
    let prepared = prepare(&notebook, &window, beep).await.unwrap();
    let rig = Rig::share(prepared, &[FULL], Duration::ZERO);
    let same = rig.sender.same_source().unwrap();
    let quality = ShareQuality::default();
    let prepared = PreparedShare::start_again(same, quality).await.unwrap();
    rig.sender.stop().await;
    let started = ShareSender::start(prepared, VideoLimits::default(), versions(&[FULL]));
    assert!(matches!(started, Err(MediaError::Stopped)));
    assert_eq!(window.push(2), Delivery::Closed, "capture released");
}

/// F456: replaced after ten minutes by a source whose clock starts from zero:
/// picture and sound go on from ten minutes, and never go back.
#[tokio::test]
async fn a_source_replaced_after_ten_minutes_keeps_the_clock_going() {
    const AGE: Duration = Duration::from_secs(600);
    let notebook = Arc::new(Notebook::default());
    let beep = || Some(Box::new(StereoBeep::default()) as _);
    let (old, next) = (Hand::new(1), Hand::new(2));
    let prepared = prepare(&notebook, &old, beep()).await.unwrap();
    let mut rig = Rig::share(prepared, &BOTH, AGE);
    let _old = Moving::new(&old);
    rig.wait_sent(1, 3, &BOTH);
    until("sound of the old source", || {
        rig.collect();
        rig.sounds.len() > 5
    });

    let prepared = prepare(&notebook, &next, beep()).await.unwrap();
    let _next = Moving::new(&next);
    rig.sender.replace(prepared).unwrap();
    rig.collect();
    let before = rig.sounds.len();
    rig.wait_sent(2, 5, &BOTH);
    until("sound of the new source", || {
        rig.collect();
        rig.sounds.len() > before + 5
    });
    for version in BOTH {
        let sent = rig.sent_on(version);
        assert!(sent.is_sorted_by(|a, b| a.at < b.at), "{sent:?}");
        assert!(sent[0].at >= AGE && sent[sent.len() - 1].at < AGE + WAIT);
    }
    let twenty_ms = |at: Duration| (at.as_millis() / 20) as u64;
    assert!(rig.sounds.is_sorted_by(|a, b| a < b), "{:?}", rig.sounds);
    let (first, last) = (rig.sounds[0], rig.sounds[rig.sounds.len() - 1]);
    assert!(first >= twenty_ms(AGE) && last < twenty_ms(AGE + WAIT));
}

/// F456: another quality of the same source, seen in the preview next to the
/// capture that goes on, then applied to the encoder; the sound is the same
/// capture all along.
#[tokio::test]
async fn the_quality_changes_without_choosing_the_source_again() {
    let (notebook, window) = (Arc::new(Notebook::default()), Hand::new(1));
    let beep = Some(Box::new(StereoBeep::default()) as _);
    let prepared = prepare(&notebook, &window, beep).await.unwrap();
    window.push(1);
    let mut rig = Rig::share(prepared, &[FULL], Duration::ZERO);
    rig.wait_sent(1, 1, &[FULL]);
    let before = window.sink();

    let quality = ShareQuality {
        definition: Definition::Source,
        smoothness: Smoothness::Fluid,
    };
    let same = rig.sender.same_source().unwrap();
    let prepared = PreparedShare::start_again(same, quality).await.unwrap();
    let request = window.requests()[1];
    assert_eq!(request.max_size, Definition::Source.max_size());
    assert_eq!(request.frame_rate, 60);
    window.push(2);
    let image = crate::media::fake::pattern(super::rig::size(), 1, 3);
    assert_eq!(before.push(image.clone()), Delivery::Queued, "still shared");
    assert!(notebook.shots().iter().all(|shot| shot.index != 2));

    rig.sender.replace(prepared).unwrap();
    until("the new capture", || {
        rig.sent_on(FULL)
            .iter()
            .any(|shot| shot.index == 2 && shot.keyframe)
    });
    assert_eq!(before.push(image), Delivery::Closed);
    assert_eq!(
        notebook.targets.lock().unwrap().last().unwrap().frame_rate,
        60
    );
    rig.collect();
    let heard = rig.sounds.len();
    until("the same sound", || {
        rig.collect();
        rig.sounds.len() > heard + 5
    });
    assert!(rig.sounds.is_sorted_by(|a, b| a < b));
}
