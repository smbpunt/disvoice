//! Several shares watched together (F461, F463), exchanged, paused and taken
//! back (F465, F466, F468), against a real server.

use std::time::Duration;

use disvoice_protocol::{
    ClientMessage, PriorityAttenuation, ServerMessage, ShareEnd, VideoKind, ViewAudio, ViewVersion,
};
use disvoice_server::RunningServer;
use tokio::sync::mpsc;

use super::super::fake::StereoBeep;
use super::audio::{engine, listen, silence};
use super::watching::{Seen, first_picture_of, full, last, pictures_while};
use super::{Peer, WAIT, frames_while, server, small};
use crate::audio::test_signals::amplitude_at;
use crate::audio::{Duck, HeardShares, PlaybackSource};
use crate::media::FrameSize;
use crate::media::views::WantedVideo;
use crate::voice::IncomingFrame;
use crate::{AudioEngine, MuteState, UserVolume};

/// Tones of the shares, by label of their image (from 1).
const TONES: [f32; 4] = [400.0, 1_000.0, 2_200.0, 3_600.0];

/// Amplitude at which a share comes out, at full volume.
const LOUD: f32 = 0.2;

/// Observation of an absence.
const QUIET: Duration = Duration::from_millis(500);

/// Someone who shares the pattern labelled `tag` and its tone.
async fn sharer(server: &RunningServer, name: &str, tag: u8, size: FrameSize) -> Peer {
    let mut peer = Peer::join(server, name).await;
    let tone = StereoBeep::tone(TONES[usize::from(tag) - 1]);
    peer.share_pattern(size, tag, Box::new(tone)).await;
    peer
}

fn share(peer: &Peer) -> WantedVideo {
    full(peer.id(), VideoKind::Share)
}

/// The speaker comes to play these shares, each around its level, and no
/// other.
async fn plays(speaker: &mut PlaybackSource, expected: [f32; 4]) {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let (left, _) = listen(speaker, QUIET).await;
        let levels = TONES.map(|tone| amplitude_at(&left, tone));
        let mut pairs = levels.iter().zip(expected);
        if pairs.all(|(level, expected)| (level - expected).abs() < 0.03) {
            return;
        }
        let late = tokio::time::Instant::now() > deadline;
        assert!(!late, "{levels:?}, expected {expected:?}");
    }
}

/// Watches the shares of `sharers` and no other, and hears them.
async fn watch_all(
    viewer: &mut Peer,
    sound: (&AudioEngine, &mpsc::Sender<IncomingFrame>),
    sharers: &[&Peer],
) {
    let (engine, audio) = sound;
    let heard = sharers.iter().map(|peer| (peer.id(), UserVolume::NORMAL));
    engine.set_shares(HeardShares::new(heard)).unwrap();
    let videos: Vec<_> = sharers.iter().map(|peer| share(peer)).collect();
    viewer.show(&videos, audio).await;
}

/// Five new images of this share arrive, all of them its own.
async fn sees(viewer: &Peer, sharer: &Peer, tag: u8) {
    let mut pictures = viewer.pictures_of(share(sharer).video);
    last(&mut pictures);
    let seen = pictures_while(pictures, |seen| seen.len() < 5).await;
    assert!(seen.iter().all(|frame| frame.tag == tag), "{seen:?}");
}

async fn open_decoders(viewer: &Peer, count: usize) {
    let freed = tokio::time::timeout(WAIT, async {
        while viewer.decoders.open_decoders() != count {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    });
    let open = || viewer.decoders.open_decoders();
    freed
        .await
        .unwrap_or_else(|_| panic!("{} open, not {count}", open()));
}

/// F461, F463: three shares are seen and heard together, then cut one by one;
/// a fourth takes the place of one that stopped, and each share taken away
/// frees its decoder. A muted headset and a priority speaker act on all of
/// them.
#[tokio::test(flavor = "multi_thread")]
async fn three_shares_are_seen_and_heard_together_then_cut_one_by_one() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = sharer(&server, "alice", 1, small()).await;
    let mut bob = sharer(&server, "bob", 2, small()).await;
    let mut carol = sharer(&server, "carol", 3, small()).await;
    let mut dave = Peer::join(&server, "dave").await;
    let (mut engine, link, mut speaker) = engine().await;
    let sound = &link.share;

    watch_all(&mut dave, (&engine, sound), &[&alice, &bob, &carol]).await;
    for sharer in [&mut alice, &mut bob, &mut carol] {
        sharer.follow_wanted().await;
    }
    for (sharer, tag) in [(&alice, 1), (&bob, 2), (&carol, 3)] {
        sees(&dave, sharer, tag).await;
    }
    open_decoders(&dave, 3).await;
    plays(&mut speaker, [LOUD, LOUD, LOUD, 0.0]).await;
    let attenuation = PriorityAttenuation::from_percent(50).unwrap();
    let duck = Duck::Others {
        attenuation,
        except: [alice.id()].into(),
    };
    engine.set_duck(duck).unwrap();
    plays(&mut speaker, [LOUD / 2.0, LOUD / 2.0, LOUD / 2.0, 0.0]).await;
    engine.set_duck(Duck::Off).unwrap();
    engine.set_mute(MuteState::Deafened).unwrap();
    silence(&mut speaker).await;
    engine.set_mute(MuteState::Open).unwrap();
    plays(&mut speaker, [LOUD, LOUD, LOUD, 0.0]).await;

    let mut closed = dave.pictures_of(share(&alice).video);
    watch_all(&mut dave, (&engine, sound), &[&bob, &carol]).await;
    open_decoders(&dave, 2).await;
    last(&mut closed);
    assert!(closed.changed().await.is_err(), "no more image of alice");
    plays(&mut speaker, [0.0, LOUD, LOUD, 0.0]).await;

    let stop = ClientMessage::StopShare {
        user_id: alice.id(),
        reason: ShareEnd::Requested,
    };
    alice.request(stop).await;
    let mut eve = sharer(&server, "eve", 4, small()).await;
    watch_all(&mut dave, (&engine, sound), &[&bob, &carol, &eve]).await;
    eve.follow_wanted().await;
    for (sharer, tag) in [(&bob, 2), (&carol, 3), (&eve, 4)] {
        sees(&dave, sharer, tag).await;
    }
    plays(&mut speaker, [0.0, LOUD, LOUD, LOUD]).await;

    watch_all(&mut dave, (&engine, sound), &[&eve]).await;
    plays(&mut speaker, [0.0, 0.0, 0.0, LOUD]).await;
    sees(&dave, &eve, 4).await;
    watch_all(&mut dave, (&engine, sound), &[]).await;
    silence(&mut speaker).await;
    open_decoders(&dave, 0).await;
    engine.stop().await;
}

/// F461: two shares exchanged many times on the same slot, without waiting
/// for anything: no image of one ever shows under the name of the other.
#[tokio::test(flavor = "multi_thread")]
async fn no_image_shows_under_the_wrong_name_after_an_exchange() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = sharer(&server, "alice", 1, small()).await;
    let mut bob = sharer(&server, "bob", 2, small()).await;
    let mut carol = Peer::join(&server, "carol").await;
    let mut dave = Peer::join(&server, "dave").await;
    let (audio, _heard) = mpsc::channel(1);
    // Carol keeps both flowing: what Dave leaves does not stop.
    carol.show(&[share(&alice), share(&bob)], &audio).await;
    alice.follow_wanted().await;
    bob.follow_wanted().await;

    let both = [(&alice, 1), (&bob, 2)];
    for (sharer, tag) in both.iter().cycle().take(12) {
        dave.show(&[share(sharer)], &audio).await;
        assert_eq!(dave.share.videos()[0].0.slot.get(), 0);
        let pictures = dave.pictures_of(share(sharer).video);
        let seen = pictures_while(pictures, |seen| seen.len() < 3).await;
        assert!(seen.iter().all(|frame| frame.tag == *tag), "{seen:?}");
    }
    open_decoders(&dave, 1).await;
}

/// F465, F466, F468: the last image stays while the share is paused and while
/// it changes version, and what follows goes on under the same view.
#[tokio::test(flavor = "multi_thread")]
async fn the_last_image_stays_during_a_pause_and_a_change_of_version() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let size = FrameSize::new(1280, 720).unwrap();
    let mut alice = sharer(&server, "alice", 1, size).await;
    let mut bob = Peer::join(&server, "bob").await;
    let mut heard = bob.watch(&mut alice).await;
    let mut pictures = bob.pictures();
    first_picture_of(pictures.clone(), 1).await;
    let (audio, _) = mpsc::channel(1);
    let version = |version, audio| WantedVideo {
        version,
        audio,
        ..share(&alice)
    };
    let paused = version(ViewVersion::Paused, ViewAudio::Off);
    let (whole, light) = (
        version(ViewVersion::Full, ViewAudio::On),
        version(ViewVersion::Light, ViewAudio::On),
    );

    bob.show(&[paused], &audio).await;
    alice.follow_wanted().await;
    // What was being decoded.
    tokio::time::sleep(QUIET).await;
    let kept = last(&mut pictures).expect("image kept");
    let kept: Seen = super::watching::seen(&kept);
    while heard.try_recv().is_ok() {}
    tokio::time::sleep(QUIET).await;
    assert!(
        !pictures.has_changed().unwrap(),
        "an image during the pause"
    );
    assert!(heard.try_recv().is_err(), "a sound during the pause");
    assert_eq!(bob.decoders.open_decoders(), 1);

    bob.show(&[whole], &audio).await;
    alice.follow_wanted().await;
    let resumed = pictures_while(pictures.clone(), |seen| seen.is_empty()).await[0];
    assert!(
        resumed.index > kept.index && resumed.psnr > 30.0,
        "{resumed:?}"
    );
    let sound = tokio::time::timeout(WAIT, heard.recv()).await;
    assert!(sound.expect("sound after the pause").is_some());

    bob.show(&[light], &audio).await;
    alice.follow_wanted().await;
    let small = FrameSize::new(960, 540).unwrap();
    let mut sizes = Vec::new();
    while sizes.last() != Some(&small) {
        let next = tokio::time::timeout(WAIT, pictures.changed()).await;
        next.expect("the light version").expect("same view");
        sizes.push(last(&mut pictures).expect("never without an image").size());
    }
    let whole = sizes.iter().filter(|seen| **seen == size).count();
    assert_eq!(whole, sizes.len() - 1, "{sizes:?}");
    assert_eq!(bob.decoders.open_decoders(), 1);
    // The same view all along: same number, never another image.
    let marks: Vec<_> = bob
        .share
        .videos()
        .iter()
        .map(|(view, _)| view.mark.0)
        .collect();
    assert_eq!(marks, [1]);
    frames_while(&bob, |seen| seen.len() < 3).await;
}

/// The share of someone who leaves is freed at once, without waiting for the
/// next list; the others go on.
#[tokio::test(flavor = "multi_thread")]
async fn a_share_that_stops_frees_its_view_alone() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = sharer(&server, "alice", 1, small()).await;
    let mut bob = sharer(&server, "bob", 2, small()).await;
    let mut carol = Peer::join(&server, "carol").await;
    let (audio, _heard) = mpsc::channel(1);
    carol.show(&[share(&alice), share(&bob)], &audio).await;
    alice.follow_wanted().await;
    bob.follow_wanted().await;
    sees(&carol, &alice, 1).await;
    sees(&carol, &bob, 2).await;

    alice.request(ClientMessage::LeaveVoice).await;
    let stopped = carol
        .expect(|message| matches!(message, ServerMessage::ShareStopped { .. }))
        .await;
    carol.share.handle_server_message(&stopped).await.unwrap();
    assert_eq!(carol.share.videos().len(), 1);
    open_decoders(&carol, 1).await;
    sees(&carol, &bob, 2).await;
}
