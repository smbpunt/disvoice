//! What is encoded, and when (F468, F486): nothing before "Share", then the
//! versions someone receives, from the last image, repeated while still.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use super::super::clock::STEP;
use super::rig::{FULL, Hand, LIGHT, Notebook, QUIET, Rig, prepare, until, versions};
use crate::media::fake::StereoBeep;

/// F486: while the source is in its preview, nothing is encoded, not even
/// opened. At the click, the images that waited are thrown away: only the last
/// one, still under the user's eyes, goes out, on both versions, although the
/// window gives no other.
#[tokio::test]
async fn nothing_is_encoded_before_share_then_only_the_last_preview_image() {
    let (notebook, window) = (Arc::new(Notebook::default()), Hand::new(1));
    let audio = Some(Box::new(StereoBeep::default()) as _);
    let prepared = prepare(&notebook, &window, audio).await.unwrap();
    let preview = prepared.preview();
    for index in 1..=9 {
        window.push(index);
        assert_eq!(
            preview.borrow().as_ref().unwrap().size(),
            super::rig::size()
        );
    }
    tokio::time::sleep(QUIET).await;
    assert_eq!(notebook.open.load(Ordering::Relaxed), 0);
    assert!(notebook.shots().is_empty(), "encoded before \"Share\"");

    // Witness: the same recorders see what goes out from now on.
    let mut rig = Rig::share(prepared, &[FULL, LIGHT], Duration::ZERO);
    rig.wait_sent(1, 2, &[FULL, LIGHT]);
    until("sound", || {
        rig.collect();
        !rig.sounds.is_empty()
    });
    assert!(notebook.shots().iter().all(|shot| shot.index == 9));
    assert!(rig.sent_on(FULL)[0].keyframe && rig.sent_on(LIGHT)[0].keyframe);
    // F459: my own share shows what was captured here.
    let shown = rig.sender.video.shown().borrow().clone().unwrap();
    assert_eq!(crate::media::fake::read_pattern(&shown), (1, 9));
}

/// Dropped in its preview, the source stops without a trace.
#[tokio::test]
async fn a_preview_given_up_releases_its_source() {
    let (notebook, window) = (Arc::new(Notebook::default()), Hand::new(1));
    let prepared = prepare(&notebook, &window, None).await.unwrap();
    window.push(1);
    drop(prepared);
    assert_eq!(window.push(2), crate::media::Delivery::Closed);
    assert!(notebook.shots().is_empty());
}

/// F468: a still image is given again 100 ms, 300 ms and 1.3 s after its key
/// frame; a key frame asked for goes out at once, without a new image.
#[tokio::test]
async fn a_still_image_is_repeated_and_encoded_again_on_demand() {
    let (notebook, window) = (Arc::new(Notebook::default()), Hand::new(1));
    let prepared = prepare(&notebook, &window, None).await.unwrap();
    window.push(1);
    let mut rig = Rig::share(prepared, &[FULL], Duration::ZERO);
    rig.wait_sent(1, 4, &[FULL]);
    let sent = rig.sent_on(FULL);
    assert!(sent[0].keyframe && sent[1..].iter().all(|shot| !shot.keyframe));
    // The repeats count from the encoding of the first image, which the common
    // clock may have dated two steps later: one for the source that took over,
    // one for its image. Never more, however loaded the machine is.
    let ahead = STEP * 2;
    for (repeat, after) in sent[1..].iter().zip([100, 300, 1_300]) {
        let gap = repeat.at + ahead - sent[0].at;
        assert!(
            gap >= Duration::from_millis(after),
            "{gap:?} for {after} ms"
        );
    }

    rig.session.ask_keyframe(FULL);
    rig.wait_sent(1, 5, &[FULL]);
    let again = rig.sent_on(FULL)[4];
    assert!(again.keyframe && again.index == 1, "{again:?}");
}

/// F468: only what someone receives is encoded, each version at its size, and
/// the encoders are given back to the system afterwards. A version asked for
/// on a still window has its image without waiting for another.
#[tokio::test]
async fn a_version_is_encoded_only_while_it_is_wanted() {
    let (notebook, window) = (Arc::new(Notebook::default()), Hand::new(1));
    let prepared = prepare(&notebook, &window, None).await.unwrap();
    window.push(1);
    let mut rig = Rig::share(prepared, &[], Duration::ZERO);
    std::thread::sleep(QUIET);
    assert!(notebook.shots().is_empty());
    assert_eq!(notebook.open.load(Ordering::Relaxed), 0);

    for (wanted, other) in [(LIGHT, FULL), (FULL, LIGHT)] {
        let before = notebook.shots().len();
        rig.sender.video.want(versions(&[wanted]));
        until("the other version closed", || {
            notebook.open.load(Ordering::Relaxed) == 1
                && notebook.shots()[before..]
                    .iter()
                    .any(|shot| shot.version == wanted)
        });
        // Its thread closed it: nothing of it is being encoded any more.
        let settled = notebook.shots().len();
        std::thread::sleep(QUIET);
        let since = notebook.shots()[settled..].to_vec();
        assert!(since.iter().all(|shot| shot.version != other), "{since:?}");
        assert!(rig.sent_on(wanted)[0].keyframe);
    }
    rig.sender.video.want(versions(&[]));
    until("both closed", || notebook.open.load(Ordering::Relaxed) == 0);
    let settled = notebook.shots().len();
    std::thread::sleep(QUIET);
    assert_eq!(notebook.shots().len(), settled);
}

/// An encoder that does not open at once is asked for again: the still image
/// ends up going out.
#[tokio::test]
async fn an_encoder_that_fails_is_tried_again() {
    let notebook = Arc::new(Notebook {
        refusals: 1.into(),
        ..Notebook::default()
    });
    let window = Hand::new(1);
    let prepared = prepare(&notebook, &window, None).await.unwrap();
    window.push(1);
    let mut rig = Rig::share(prepared, &[FULL], Duration::ZERO);
    rig.wait_sent(1, 1, &[FULL]);
    assert!(rig.sent_on(FULL)[0].keyframe);
}

/// F476: the session is lost under the share: nothing is encoded, the capture
/// goes on, and the next session starts from a key frame of the last image.
#[tokio::test]
async fn a_share_waits_for_the_next_session_without_encoding() {
    let (notebook, window) = (Arc::new(Notebook::default()), Hand::new(1));
    let prepared = prepare(&notebook, &window, None).await.unwrap();
    window.push(1);
    let mut rig = Rig::share(prepared, &[FULL], Duration::ZERO);
    rig.wait_sent(1, 1, &[FULL]);
    rig.sender.video.unplug();
    let settled = notebook.shots().len();
    assert_eq!(window.push(2), crate::media::Delivery::Queued);
    std::thread::sleep(QUIET);
    let since = notebook.shots()[settled..].to_vec();
    // At most the image that was being encoded when the session was lost.
    let last = since.len() <= 1 && since.iter().all(|shot| shot.index == 1);
    assert!(last, "encoded for nobody: {since:?}");

    rig.session = super::rig::FakeSession::new(rig.sender.video.bell(), 100);
    rig.sent.clear();
    rig.sender.video.plug(rig.session.outlet());
    rig.wait_sent(1, 1, &[FULL]);
    let first = rig.sent_on(FULL)[0];
    assert!(first.keyframe && first.index == 2, "{first:?}");
}
