//! Tests of the hub: what comes from a past source never goes through.

use std::sync::atomic::{AtomicBool, Ordering};

use disvoice_protocol::{VideoLimits, WantedVersions};

use super::*;
use crate::media::fake::pattern;
use crate::media::traits::audio_queue;
use crate::media::{FrameKind, FrameSize, ShareQuality, SourceEnd};
use crate::voice::screen_transport::fake::{FakeSession, Handed};

const FULL: VideoVersion = VideoVersion::Full;

fn image(tag: u8, at: Duration) -> VideoFrame {
    pattern(FrameSize::new(64, 36).unwrap(), tag, 0).with_timestamp(at)
}

fn encoded(at: Duration) -> EncodedFrame {
    EncodedFrame::new(vec![1], FrameKind::Key, at).unwrap()
}

fn terms() -> Terms {
    Terms::share(ShareQuality::default(), &VideoLimits::default())
}

fn hub() -> Hub {
    Hub::new(terms(), Duration::ZERO)
}

fn takeover(sound: NewSound) -> Takeover {
    Takeover {
        sound,
        terms: terms(),
    }
}

/// F486: from the click on, the previous source is refused at the entry, and
/// what an encoder still held of it is refused at the exit.
#[test]
fn nothing_of_a_past_source_goes_through() {
    let hub = hub();
    let mut session = FakeSession::new(hub.bell(), 8);
    hub.plug(Some(session.outlet()));
    let old = hub.take_over(None, takeover(NewSound::Replaced(None)));
    assert_eq!(hub.push(old, image(1, Duration::ZERO)), Delivery::Queued);
    let before = hub.glance().unwrap();
    let (held, link) = (before.image.unwrap().frame, before.link.unwrap());

    let first = image(2, Duration::from_secs(7));
    let new = hub.take_over(Some(first), takeover(NewSound::Replaced(None)));
    // Entry, second look at the old image, exit of a late encoder.
    assert_eq!(hub.push(old, image(1, Duration::ZERO)), Delivery::Closed);
    assert!(hub.date_again(old, held.clone(), hub.now()).is_none());
    let late = encoded(held.timestamp());
    assert_eq!(hub.send(FULL, late, &link), Fate::Stale);
    assert!(session.next().is_none());
    // The end of the old source is not that of the share.
    hub.end(old, SourceEnd::Closed);
    assert!(hub.ended().borrow().is_none());

    let shown = hub.glance().unwrap().image.unwrap();
    assert!(shown.number > 1, "the numbers go on");
    assert!(shown.frame.timestamp() > held.timestamp());
    let sent = encoded(shown.frame.timestamp());
    assert_eq!(hub.send(FULL, sent, &link), Fate::Sent);
    assert!(matches!(session.next(), Some(Handed::Picture(FULL, _))));
    hub.end(new, SourceEnd::Closed);
    assert!(hub.ended().borrow().is_some());
}

/// F456, F468: the sound changes with its source, unless only the quality
/// does; that of the old source no longer goes out, that heard before the
/// click never does, and nothing does while nobody watches.
#[test]
fn the_sound_follows_its_source() {
    let hub = hub();
    let session = FakeSession::new(hub.bell(), 8);
    hub.plug(Some(session.outlet()));
    let (mut sink, queue) = audio_queue();
    sink.write(&[0.5; 960]);
    hub.take_over(None, takeover(NewSound::Replaced(Some(queue))));
    let (first, queue, _) = hub.take_sound().expect("a new sound");
    assert_eq!(queue.unwrap().samples.slots(), 0, "heard before the click");
    assert!(sink.is_closed(), "dropped with its queue");
    assert!(hub.take_sound().is_none(), "said once");
    assert!(!hub.hears(first), "nobody watches");
    let full = WantedVersions::new(vec![FULL]).unwrap();
    session.outlet().signals().want(&full);
    assert!(hub.hears(first));

    hub.take_over(None, takeover(NewSound::Kept));
    assert!(hub.take_sound().is_none() && hub.hears(first));
    hub.take_over(None, takeover(NewSound::Replaced(None)));
    let (second, queue, _) = hub.take_sound().expect("no more sound");
    assert!(queue.is_none());
    assert!(!hub.hears(first) && hub.hears(second));
}

/// A sound its thread never took does not wait in a video that is over, which
/// the entry of its source may keep alive: closed, it lets the source stop.
/// Same for one that comes afterwards.
#[test]
fn a_sound_not_taken_is_closed_with_the_video() {
    let hub = hub();
    let (waiting, queue) = audio_queue();
    hub.take_over(None, takeover(NewSound::Replaced(Some(queue))));
    assert!(!waiting.is_closed());
    hub.close();
    assert!(waiting.is_closed(), "given before the end");

    let (late, queue) = audio_queue();
    hub.take_over(None, takeover(NewSound::Replaced(Some(queue))));
    assert!(late.is_closed(), "given after the end");
    assert!(hub.take_sound().is_none());
}

/// A session replaced (F476) or a full queue loses the image, and says so.
#[test]
fn an_image_that_finds_no_session_is_lost() {
    let hub = hub();
    let session = FakeSession::new(hub.bell(), 1);
    hub.take_over(None, takeover(NewSound::Replaced(None)));
    hub.plug(Some(session.outlet()));
    let link = hub.glance().unwrap().link.unwrap();
    let send = || hub.send(FULL, encoded(Duration::from_secs(1)), &link);
    assert_eq!((send(), send()), (Fate::Sent, Fate::Lost));
    hub.plug(Some(FakeSession::new(hub.bell(), 1).outlet()));
    assert_eq!(send(), Fate::Lost, "for the session that was lost");
    hub.plug(None);
    assert_eq!(send(), Fate::Lost);
    hub.close();
    assert!(hub.is_closed() && hub.glance().is_none());
}

/// Two threads, one per version, and a source replaced under them: once an
/// image of the new source is in the queue, none of the old one follows.
#[test]
fn no_old_image_follows_a_new_one_whatever_the_thread() {
    let hub = Arc::new(hub());
    for round in 0..50 {
        let mut session = FakeSession::new(hub.bell(), 100_000);
        hub.plug(Some(session.outlet()));
        let old = hub.take_over(Some(image(1, Duration::ZERO)), takeover(NewSound::Kept));
        let stop = Arc::new(AtomicBool::new(false));
        let threads = [FULL, VideoVersion::Light].map(|version| {
            let (hub, stop) = (Arc::clone(&hub), Arc::clone(&stop));
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let glance = hub.glance().unwrap();
                    let (Some(image), Some(link)) = (glance.image, glance.link) else {
                        continue;
                    };
                    let Some(frame) = hub.date_again(glance.source, image.frame, glance.now) else {
                        continue;
                    };
                    let tag = u8::from(glance.source != old) + 1;
                    let at = frame.timestamp();
                    let picture = EncodedFrame::new(vec![tag], FrameKind::Key, at).unwrap();
                    hub.send(version, picture, &link);
                }
            })
        });
        std::thread::sleep(Duration::from_micros(200 + round * 10));
        hub.take_over(Some(image(2, Duration::ZERO)), takeover(NewSound::Kept));
        std::thread::sleep(Duration::from_micros(500));
        stop.store(true, Ordering::Relaxed);
        for thread in threads {
            thread.join().unwrap();
        }
        let mut tags = Vec::new();
        while let Some(Handed::Picture(_, frame)) = session.next() {
            tags.push(frame.data()[0]);
        }
        assert!(tags.is_sorted(), "an old image after a new one");
    }
}
