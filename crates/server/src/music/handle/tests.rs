//! The place of the program: who takes it, and what the voice task learns.

use super::*;
use crate::clock::ManualTimer;
use disvoice_protocol::RetryDelay;
use disvoice_protocol::companion::CompanionFault;

/// The first public key of RFC 8032.
fn key() -> PublicKey {
    let hex = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
    let mut bytes = [0; 32];
    hex::decode_to_slice(hex, &mut bytes).unwrap();
    PublicKey::from_bytes(bytes)
}

fn program() -> (Program, oneshot::Receiver<Dismissal>) {
    let (dismissal, dismissed) = oneshot::channel();
    let version = CompanionVersion::new("1.0").unwrap();
    let program = Program {
        key: key(),
        version: version.clone(),
        health: CompanionHealth::Ready { yt_dlp: version },
        asks: mpsc::channel(1).0,
        sounds: mpsc::unbounded_channel().0,
        dismissal,
    };
    (program, dismissed)
}

/// F545: a key withdrawn while the program comes in is told as such; a
/// server that stops is not, or the program would wait as if its key were
/// wrong.
#[test]
fn the_place_is_refused_for_what_it_is() {
    let (music, mut heard) = Music::new([0; 32], Arc::new(ManualTimer::default()));
    let mut told = || match heard.try_recv() {
        Ok(SoundEvent::Arrived { .. }) => Some(true),
        Ok(SoundEvent::Left { .. }) => Some(false),
        Ok(SoundEvent::Refused { .. } | SoundEvent::Stream(..)) | Err(_) => None,
    };
    let declared = CompanionKey::new(key()).ok();
    let withdrawn = music.install(None, program().0);
    assert_eq!(withdrawn, Err(NoPlace::UnknownKey));
    let (one, mut dismissed) = program();
    let (first, arrival) = music.install(declared, one).unwrap();
    assert_eq!(arrival, Arrival::First);
    assert_eq!((told(), told()), (Some(true), None), "to the voice task");
    let (_, arrival) = music.install(declared, program().0).unwrap();
    assert_eq!(arrival, Arrival::Replaces);
    assert_eq!(dismissed.try_recv(), Ok(Dismissal::Replaced));
    assert!(!music.left(first), "the place is no longer its own");
    assert_eq!((told(), told()), (Some(true), None), "only the new one");
    assert_eq!(music.presence(), Presence::Connected);
    music.stop();
    let stopping = music.install(declared, program().0);
    assert_eq!(stopping, Err(NoPlace::Stopping));
    assert_eq!(music.presence(), Presence::Absent);
}

/// F623: a program too old is news once, until another one comes in or the
/// next day.
#[test]
fn a_program_too_old_is_news_once() {
    let timer = Arc::new(ManualTimer::default());
    let (music, _heard) = Music::new([0; 32], timer.clone());
    assert!(music.turned_outdated());
    timer.advance(DAY - s(1));
    assert!(!music.turned_outdated());
    timer.advance(s(1));
    assert!(music.turned_outdated());
    assert!(!music.turned_outdated());
    let declared = CompanionKey::new(key()).ok();
    music.install(declared, program().0).unwrap();
    assert!(music.turned_outdated());
    assert!(!music.turned_outdated());
}

fn s(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn delay(seconds: u64) -> RetryDelay {
    RetryDelay::new(seconds * 1000).unwrap()
}

fn refuses(seconds: u64) -> CompanionHealth {
    CompanionHealth::Degraded {
        yt_dlp: None,
        reason: CompanionFault::YoutubeRefuses {
            retry_in_ms: delay(seconds),
        },
    }
}

/// F564: a refusal is known from the health of the program or from anything it
/// could not do, whichever comes first, and counted once; it ends in time, or
/// when the program says so. The voice task learns each change.
#[test]
fn a_refusal_is_known_until_its_end() {
    let timer = Arc::new(ManualTimer::default());
    let (music, mut heard) = Music::new([0; 32], timer.clone());
    let mut told = || match heard.try_recv() {
        Ok(SoundEvent::Refused { until }) => Some(until),
        Ok(SoundEvent::Arrived { refused_until, .. }) => Some(refused_until),
        Ok(SoundEvent::Left { .. } | SoundEvent::Stream(..)) | Err(_) => None,
    };
    let declared = CompanionKey::new(key()).ok();
    let (serial, _) = music.install(declared, program().0).unwrap();
    assert_eq!((told(), music.refusal()), (Some(None), None));
    let refused = |seconds| CompanionFailure::AddressRefused {
        retry_in_ms: delay(seconds),
    };
    music.failed(serial, CompanionFailure::Internal);
    assert_eq!((told(), music.refusal()), (None, None));
    music.failed(serial, refused(600));
    timer.advance(Duration::from_millis(300));
    assert!(music.set_health(serial, refuses(600)));
    assert_eq!((told(), told()), (Some(Some(s(600))), None), "once");
    timer.advance(s(100));
    assert_eq!(music.refusal().unwrap().get(), 499_700);
    timer.advance(s(500));
    assert_eq!(music.refusal(), None, "over, without a word");

    // Refused again, for longer. Without `yt-dlp`, the program no longer says
    // it: the wait goes on. Then it says that it is over.
    music.failed(serial, refused(1800));
    assert_eq!(told(), Some(Some(Duration::from_millis(2_400_300))));
    let reason = CompanionFault::ExtractorMissing;
    let yt_dlp = None;
    assert!(music.set_health(serial, CompanionHealth::Degraded { yt_dlp, reason }));
    assert_eq!((told(), music.refusal()), (None, Some(delay(1800))));
    let version = CompanionVersion::new("1.0").unwrap();
    music.set_health(serial, CompanionHealth::Ready { yt_dlp: version });
    assert_eq!((told(), music.refusal()), (Some(None), None));

    // Another program has its own; one that is gone has none, nor a word.
    let (mut second, _dismissed) = program();
    second.health = refuses(60);
    let (second, _) = music.install(declared, second).unwrap();
    assert_eq!(music.refusal(), Some(delay(60)));
    let _ = told();
    music.failed(serial, refused(600));
    assert_eq!((told(), music.refusal()), (None, Some(delay(60))));
    assert!(music.left(second));
    assert_eq!(music.refusal(), None);
}
