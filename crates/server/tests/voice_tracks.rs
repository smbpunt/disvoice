//! Tracks that carry the voices, on a real server: a member who leaves frees
//! their track for the next one, without a new offer, and a voice is never
//! given to the previous occupant of its track.

mod common;
mod voice_common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use disvoice_protocol::{
    ChannelId, ClientMessage, MediaSession, ServerMessage, SessionDescription,
};
use voice_common::{ENOUGH, Member, RUN_TIMEOUT, Speaker, VoiceServer, converse, join, start};

/// Tracks opened together by the server.
const TRACK_GROUP: usize = 8;

/// Time left to the listener to negotiate before the next arrival or
/// departure.
const STEP: Duration = Duration::from_millis(15);

/// RTP clock of the voices.
const SAMPLE_RATE: u64 = 48_000;

/// Members seated in `channel` who send nothing: each takes a track of the
/// others.
async fn seat(server: &VoiceServer, channel: ChannelId, count: usize) -> Vec<Member> {
    let mut seated = Vec::new();
    for index in 0..count {
        let mut member = Member::connect(server, &format!("seat{index}")).await;
        member.request(join(channel)).await.unwrap();
        seated.push(member);
    }
    seated
}

/// `visitor` enters and leaves `channel` this many times.
async fn visit(visitor: &mut Member, channel: ChannelId, visits: usize) {
    for _ in 0..visits {
        visitor.request(join(channel)).await.unwrap();
        tokio::time::sleep(STEP).await;
        visitor.request(ClientMessage::LeaveVoice).await.unwrap();
        tokio::time::sleep(STEP).await;
    }
}

/// `listener` follows the signaling until `others` are done.
async fn follow<T>(listener: &mut Speaker, others: impl Future<Output = T>) -> T {
    let done = AtomicBool::new(false);
    let others = async {
        let result = others.await;
        tokio::time::sleep(STEP).await;
        done.store(true, Ordering::SeqCst);
        result
    };
    let (_, result) = tokio::join!(
        listener.run_until(RUN_TIMEOUT, |_| done.load(Ordering::SeqCst)),
        others
    );
    assert!(done.load(Ordering::SeqCst), "the others are not done");
    result
}

/// The session of alice used to grow at each visit, until the server could
/// not send its offer: she no longer heard the newcomers.
#[tokio::test]
async fn a_voice_is_heard_after_a_hundred_comings_and_goings() {
    let server = start().await;
    let mut alice = Speaker::join(&server, "alice", server.lobby).await;
    alice.settle().await;
    let mut visitor = Member::connect(&server, "visitor").await;
    follow(&mut alice, visit(&mut visitor, server.lobby, 100)).await;

    let mut bob = Speaker::join(&server, "bob", server.lobby).await;
    converse(&mut alice, &mut bob).await;
    assert_eq!(alice.offers.len(), 1, "{:?}", alice.offers);
}

/// Every track is taken: whoever replaces a member takes theirs, and is
/// heard. Only one member more needs an offer.
#[tokio::test]
async fn a_replaced_member_needs_no_offer() {
    let server = start().await;
    let mut alice = Speaker::join(&server, "alice", server.lobby).await;
    alice.settle().await;
    let arrivals = seat(&server, server.lobby, TRACK_GROUP);
    let mut seated = follow(&mut alice, arrivals).await;
    assert_eq!(alice.offers.len(), 1, "{:?}", alice.offers);

    for (index, member) in seated.iter_mut().enumerate() {
        member.request(ClientMessage::LeaveVoice).await.unwrap();
        let mut newcomer = Speaker::join(&server, &format!("new{index}"), server.lobby).await;
        converse(&mut alice, &mut newcomer).await;
        newcomer.leave().await;
        follow(&mut alice, member.request(join(server.lobby)))
            .await
            .unwrap();
    }
    assert_eq!(alice.offers.len(), 1, "{:?}", alice.offers);

    let mut last = Speaker::join(&server, "last", server.lobby).await;
    converse(&mut alice, &mut last).await;
    assert_eq!(alice.offers.len(), 2, "{:?}", alice.offers);
}

/// At 50 members, a whole group of tracks no longer fits in an offer: the
/// missing track goes out alone.
#[tokio::test]
async fn the_last_member_of_a_full_server_is_heard() {
    let server = start().await;
    let mut alice = Speaker::join(&server, "alice", server.lobby).await;
    alice.settle().await;
    let seated = seat(&server, server.lobby, 6 * TRACK_GROUP);
    let _seated = follow(&mut alice, seated).await;
    let mut last = Speaker::join(&server, "last", server.lobby).await;
    converse(&mut alice, &mut last).await;
}

/// The WebSocket of alice stalls while carol takes the track of bob: the
/// voice of carol waits until alice knows whose it is. `on_frame` checks the
/// speaker of every frame.
#[tokio::test]
async fn a_voice_is_never_given_to_the_previous_occupant() {
    let server = start().await;
    let mut alice = Speaker::join(&server, "alice", server.lobby).await;
    alice.settle().await;
    // One track left: bob and carol take it in turn.
    let _seated = follow(&mut alice, seat(&server, server.lobby, TRACK_GROUP - 1)).await;
    let mut bob = Speaker::join(&server, "bob", server.lobby).await;
    converse(&mut alice, &mut bob).await;
    let mut carol = Speaker::join(&server, "carol", server.other).await;
    carol.settle().await;

    for _ in 0..3 {
        bob.leave().await;
        carol.rejoin(server.lobby).await;
        alice.received.clear();
        let carol_talks = carol.run_until(Duration::from_secs(1), |_| false);
        tokio::join!(
            alice.hear_without_reading(Duration::from_secs(1)),
            carol_talks
        );
        let carol_id = carol.member.user_id;
        assert_eq!(alice.received.get(&carol_id), None);

        converse(&mut alice, &mut carol).await;
        assert!(alice.received[&carol_id] >= ENOUGH);
        assert_eq!(alice.offers.len(), 1, "{:?}", alice.offers);
        std::mem::swap(&mut bob, &mut carol);
    }
}

/// The clock of a track goes on when its occupant changes: a step back after
/// a silence would be taken for a wrap, and the first frame of the newcomer
/// thrown far ahead of the others.
#[tokio::test]
async fn the_clock_of_a_track_goes_on_with_its_next_occupant() {
    let server = start().await;
    let mut alice = Speaker::join(&server, "alice", server.lobby).await;
    alice.settle().await;
    // One track left: bob then carol take it.
    let _seated = follow(&mut alice, seat(&server, server.lobby, TRACK_GROUP - 1)).await;
    let mut bob = Speaker::join(&server, "bob", server.lobby).await;
    converse(&mut alice, &mut bob).await;
    bob.leave().await;
    // Long enough for the track to be judged paused by the client.
    alice.run_until(Duration::from_secs(2), |_| false).await;
    let last_of_bob = alice.clock.take().unwrap();

    let mut carol = Speaker::join(&server, "carol", server.lobby).await;
    let first = AtomicBool::new(false);
    tokio::join!(
        alice.run_until(RUN_TIMEOUT, |alice| {
            first.store(alice.clock.is_some(), Ordering::SeqCst);
            alice.clock.is_some()
        }),
        carol.run_until(RUN_TIMEOUT, |_| first.load(Ordering::SeqCst)),
    );
    let ahead = alice.clock.unwrap().checked_sub(last_of_bob);
    let bounds = 2 * SAMPLE_RATE..RUN_TIMEOUT.as_secs() * SAMPLE_RATE;
    assert!(
        ahead.is_some_and(|ahead| bounds.contains(&ahead)),
        "{ahead:?}"
    );
}

/// An offer answered by nonsense is made again: its tracks are not blocked.
#[tokio::test]
async fn an_unreadable_answer_does_not_block_the_tracks() {
    let server = start().await;
    let mut alice = Speaker::join(&server, "alice", server.lobby).await;
    alice.settle().await;
    let mut bob = Speaker::join(&server, "bob", server.lobby).await;
    let is_offer = |message: &ServerMessage| matches!(message, ServerMessage::SdpOffer { .. });
    alice.member.expect(is_offer).await;
    let nonsense = ClientMessage::SdpAnswer {
        session: MediaSession::Voice,
        sdp: SessionDescription::new("nonsense").unwrap(),
    };
    alice.member.connection.send(nonsense).await.unwrap();
    converse(&mut alice, &mut bob).await;
}
