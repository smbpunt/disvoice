//! F591: who stays hears everyone who comes, each under their own name,
//! whatever the number of arrivals and the state of the negotiation.

use std::time::Instant;

use disvoice_protocol::{
    ErrorCode, MAX_FRAME_BYTES, MAX_SDP_CHARS, MediaSession, ServerMessage, SessionDescription,
    TrackSource,
};

use super::listener::{Listener, member};
use crate::voice::peer::Renegotiation;
use crate::voice::tracks::{LINE_REST, MAX_LINES};

/// The offers stay small however many came: lines are used again.
#[test]
fn a_hundred_arrivals_are_all_heard() {
    let mut now = Instant::now();
    let mut listener = Listener::open(now);
    for arrival in 1..=100 {
        let id = arrival + 1;
        listener.arrives(id);
        listener.settle(now);
        assert!(listener.hears(member(id)), "arrival {arrival} is not heard");
        // Four arrivals a second, faster than a line rests.
        now += LINE_REST / 4;
        listener.leaves(id, now);
        listener.settle(now);
    }
    assert!(listener.lines() <= 8, "{} lines", listener.lines());
}

/// A channel of 50 with music, where the 49 others leave and 49 come before
/// the client answers anything.
#[test]
fn a_full_channel_changes_entirely_while_the_answers_are_late() {
    let now = Instant::now();
    let mut listener = Listener::open(now);
    listener.peer.tracks_mut().open(TrackSource::Music);
    (100..149).for_each(|id| listener.arrives(id));
    listener.settle(now);
    for round in 1..=3 {
        let (gone, come) = (round * 100, (round + 1) * 100);
        listener.leaves(gone, now);
        let late = listener.peer.renegotiate(now).unwrap();
        for index in 0..49 {
            listener.leaves(gone + index, now);
            listener.arrives(come + index);
            assert!(listener.peer.renegotiate(now).is_none(), "one at a time");
        }
        let answer = listener.answers(late);
        listener.peer.accept_answer(answer.as_str()).unwrap();
        listener.settle(now);
        for index in 0..49 {
            assert!(listener.hears(member(come + index)), "round {round}");
            assert!(!listener.hears(member(gone + index)), "round {round}");
        }
        assert!(listener.hears(TrackSource::Music));
        assert_eq!(listener.lines(), MAX_LINES + 1);
    }
}

/// How an offer of the server is abandoned.
type Abandon = fn(&mut Listener, Renegotiation);

/// The answer of the client is refused.
fn refused_answer(listener: &mut Listener, offer: Renegotiation) {
    let answer = listener.answers(offer);
    let refused = answer.as_str().replace("a=ice-ufrag:", "a=x-ufrag:");
    let refused = listener.peer.accept_answer(&refused);
    assert_eq!(refused, Err(ErrorCode::InvalidState));
}

/// An offer of the client crosses that of the server.
fn crossed_offer(listener: &mut Listener, _: Renegotiation) {
    listener.offers_again();
}

/// The offer is too long to leave. `MAX_LINES` prevents it: what `renegotiate`
/// then does is done here by hand.
fn unsent_offer(listener: &mut Listener, _: Renegotiation) {
    listener.peer.pending = None;
    listener.peer.abandon_offer();
}

const ABANDONS: [Abandon; 3] = [refused_answer, crossed_offer, unsent_offer];

/// str0m reopens a line before the answer: alone in an abandoned offer, it
/// must be in the next one all the same, or the client would never learn it.
#[test]
fn a_line_reopened_by_an_abandoned_offer_is_reopened_again() {
    for abandon in ABANDONS {
        let now = Instant::now();
        let mut listener = Listener::open(now);
        listener.arrives(2);
        listener.settle(now);
        listener.leaves(2, now);
        listener.settle(now);
        listener.arrives(3);
        let later = now + LINE_REST;
        let offer = listener.peer.renegotiate(later).unwrap();
        abandon(&mut listener, offer);
        assert!(!listener.hears(member(3)));
        assert_eq!(listener.settle(later), 1);
        assert!(listener.hears(member(3)));
        assert_eq!(listener.lines(), 2);
    }
}

/// The same for a line put to rest: the client learns it, and the line then
/// serves someone else.
#[test]
fn a_line_put_to_rest_by_an_abandoned_offer_is_put_to_rest_again() {
    for abandon in ABANDONS {
        let now = Instant::now();
        let mut listener = Listener::open(now);
        listener.arrives(2);
        listener.settle(now);
        listener.leaves(2, now);
        let offer = listener.peer.renegotiate(now).unwrap();
        abandon(&mut listener, offer);
        assert_eq!(listener.settle(now), 1);
        assert_eq!(listener.offer.matches("a=inactive").count(), 1);
        listener.arrives(3);
        listener.settle(now + LINE_REST);
        assert!(listener.hears(member(3)));
        assert_eq!(listener.lines(), 2);
    }
}

/// 49 others with the largest identifiers, and the music: the offer fits, alone
/// and in its frame, whether its lines are new or used again.
#[test]
fn a_full_channel_of_large_identifiers_fits_in_an_offer() {
    let now = Instant::now();
    let mut listener = Listener::open(now);
    listener.peer.tracks_mut().open(TrackSource::Music);
    let ids = |from: u64| (0..49).map(move |index| u64::MAX - from - index);
    ids(0).for_each(|id| listener.arrives(id));
    listener.settle(now);
    ids(0).for_each(|id| listener.leaves(id, now));
    listener.settle(now);
    ids(100).for_each(|id| listener.arrives(id));
    listener.settle(now + LINE_REST);
    assert!(ids(100).all(|id| listener.hears(member(id))));
    assert!(listener.hears(TrackSource::Music));
    assert_eq!(listener.lines(), MAX_LINES + 1);
    let (offer, answer) = listener.longest;
    println!("longest offer: {offer} characters, longest answer: {answer}");
    assert!(offer.max(answer) <= MAX_SDP_CHARS);
    let sdp = SessionDescription::new(listener.offer.clone()).unwrap();
    let session = MediaSession::Voice;
    let frame = serde_json::to_string(&ServerMessage::SdpOffer { session, sdp }).unwrap();
    assert!(frame.len() <= MAX_FRAME_BYTES);
}
