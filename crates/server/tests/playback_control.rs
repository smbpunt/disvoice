//! Who controls what a voice channel plays, and what the hostile or late
//! requests get, against a real server (F519, F521 to F524).

mod common;
mod files_common;
mod play_common;
mod raw_common;
mod youtube_common;

use common::roles::{MEMBER, grant};
use common::settings::{Whom, allow, set_in};
use disvoice_protocol::{
    ChannelAction, ClientMessage, ErrorCode, Nickname, PlaybackAction, PlaybackEntryId,
    PlaybackEvent, PlaybackFailure, PlaybackMedia, PlaybackReport, PlaybackRequest, PlaybackSpeed,
    PlaybackState, ProfileRequest,
};
use play_common::{
    Bench, Refused, ask, at, control, join, leave, playback_events, plays, unwatch, watch,
};

const FORBIDDEN: Result<(), ErrorCode> = Err(ErrorCode::Forbidden);
const INVALID: Result<(), ErrorCode> = Err(ErrorCode::InvalidState);

/// F523: the requester and an admin pass at the same time: both succeed, a
/// single entry is passed.
#[tokio::test]
async fn two_skips_at_once_pass_a_single_entry() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    for title in ["un", "deux", "trois"] {
        bench.launch(&mut alice, title).await.unwrap();
    }
    let entry = bench.state(salon).await.id();
    let (first, second) = tokio::join!(
        control(&mut alice, entry, PlaybackAction::Skip),
        control(&mut bench.root, entry, PlaybackAction::Skip),
    );
    assert_eq!((first, second), (Ok(()), Ok(())));
    assert_eq!(bench.state(salon).await.titles(), ["deux", "trois"]);
    bench.server.shutdown().await;
}

/// F522, F523, F524: an admin does everything from outside the channel;
/// a member who is only in it, nothing of what is not theirs.
#[tokio::test]
async fn an_admin_controls_from_outside_the_channel() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", salon).await;
    let entry = bench.play(&mut alice, salon, ("un", 600)).await;
    for title in ["deux", "trois"] {
        bench.launch(&mut alice, title).await.unwrap();
    }
    let position_ms = at(300);
    let (channel_id, media) = (salon, PlaybackMedia::Video);
    let clear = PlaybackRequest::ClearPlaybackQueue { channel_id, media };
    let stop = PlaybackRequest::StopPlayback { channel_id, media };
    let speed = PlaybackSpeed::Double;
    let actions = [
        PlaybackAction::Seek { position_ms },
        PlaybackAction::SetSpeed { speed },
        PlaybackAction::Pause { position_ms },
        PlaybackAction::Resume { position_ms },
        PlaybackAction::Skip,
        PlaybackAction::Remove,
    ];
    for action in actions {
        assert_eq!(control(&mut bob, entry, action).await, FORBIDDEN);
    }
    assert_eq!(ask(&mut bob, stop.clone()).await, FORBIDDEN);
    // His own ones only: there is none.
    assert_eq!(ask(&mut bob, clear.clone()).await, Ok(()));
    assert_eq!(bench.state(salon).await.titles(), ["un", "deux", "trois"]);

    for action in &actions[..2] {
        control(&mut bench.root, entry, *action).await.unwrap();
    }
    bench.advance(10).await;
    let shown = bench.state(salon).await;
    assert_eq!(shown.at(), (PlaybackState::Playing, 320));
    control(&mut bench.root, entry, actions[2]).await.unwrap();
    bench.advance(10).await;
    let shown = bench.state(salon).await;
    assert_eq!(shown.at(), (PlaybackState::Paused, 300));
    ask(&mut bench.root, clear).await.unwrap();
    assert_eq!(bench.state(salon).await.titles(), ["un"]);
    ask(&mut bench.root, stop).await.unwrap();
    assert_eq!(bench.state(salon).await.current, None);
    bench.server.shutdown().await;
}

/// F606, #22: « Contrôler celles des autres » is given to « Membre »: in the
/// channel, they control what someone else launched, and its order; from
/// outside, or without the role, nothing. Stopping everything is not theirs.
#[tokio::test]
async fn the_list_of_the_channel_lets_its_roles_control() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let mut visitor = bench.seated("bob", salon).await;
    let mut member = bench.seated("carole", salon).await;
    let give = grant(member.user_id, MEMBER);
    bench.root.ask(give).await.0.unwrap();
    let entry = bench.play(&mut alice, salon, ("un", 600)).await;
    for title in ["deux", "trois"] {
        bench.launch(&mut alice, title).await.unwrap();
    }
    let seek = PlaybackAction::Seek {
        position_ms: at(30),
    };
    assert_eq!(control(&mut member, entry, seek).await, FORBIDDEN);
    let list = allow(ChannelAction::Control, Whom::Members);
    bench.root.ask(set_in(salon, list)).await.0.unwrap();
    assert_eq!(control(&mut member, entry, seek).await, Ok(()));
    assert_eq!(control(&mut visitor, entry, seek).await, FORBIDDEN);
    assert_eq!(bench.state(salon).await.at().1, 30);

    let waiting = bench.state(salon).await.waiting;
    let first = PlaybackRequest::MovePlaybackEntry {
        entry_id: waiting[1].entry_id,
        before: Some(waiting[0].entry_id),
    };
    assert_eq!(ask(&mut visitor, first.clone()).await, FORBIDDEN);
    assert_eq!(ask(&mut member, first).await, Ok(()));
    assert_eq!(bench.state(salon).await.titles(), ["un", "trois", "deux"]);
    let (channel_id, media) = (salon, PlaybackMedia::Video);
    let stop = PlaybackRequest::StopPlayback { channel_id, media };
    assert_eq!(ask(&mut member, stop).await, FORBIDDEN);

    leave(&mut member).await;
    assert_eq!(control(&mut member, entry, seek).await, FORBIDDEN);
    join(&mut member, salon).await.unwrap();
    assert_eq!(
        control(&mut member, entry, PlaybackAction::Skip).await,
        Ok(())
    );
    assert_eq!(bench.state(salon).await.titles(), ["trois", "deux"]);
    bench.server.shutdown().await;
}

/// F522: the requester leaves: those who are left take over, until they come
/// back.
#[tokio::test]
async fn the_requester_who_comes_back_takes_over_again() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", salon).await;
    let entry = bench.play(&mut alice, salon, ("un", 600)).await;
    let seek = |seconds| PlaybackAction::Seek {
        position_ms: at(seconds),
    };
    assert_eq!(control(&mut bob, entry, seek(10)).await, FORBIDDEN);
    leave(&mut alice).await;
    assert_eq!(control(&mut bob, entry, seek(20)).await, Ok(()));
    assert_eq!(control(&mut alice, entry, seek(30)).await, FORBIDDEN);
    join(&mut alice, salon).await.unwrap();
    assert_eq!(control(&mut bob, entry, seek(40)).await, FORBIDDEN);
    assert_eq!(control(&mut alice, entry, seek(50)).await, Ok(()));
    assert_eq!(bench.state(salon).await.at().1, 50);
    bench.server.shutdown().await;
}

/// F521: two channels play apart: neither the clock nor the end of one touches
/// the other; going from one to the other changes viewers.
#[tokio::test]
async fn two_channels_play_apart() {
    let mut bench = Bench::start().await;
    let (salon, jeu) = (bench.channel("salon"), bench.channel("jeu"));
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", jeu).await;
    bench.play(&mut alice, salon, ("un", 100)).await;
    bench.advance(50).await;
    let entry = bench.play(&mut bob, jeu, ("deux", 100)).await;
    bench.advance(49).await;
    assert_eq!(bench.state(salon).await.at(), (PlaybackState::Playing, 99));
    assert_eq!(bench.state(jeu).await.at(), (PlaybackState::Playing, 49));
    bench.advance(1).await;
    assert_eq!(bench.state(salon).await.current, None);
    assert_eq!(bench.state(jeu).await.at(), (PlaybackState::Playing, 50));
    // Bob goes to the other channel: he no longer watches this one.
    join(&mut bob, salon).await.unwrap();
    assert_eq!(watch(&mut bob, entry).await, INVALID);
    assert_eq!(bench.state(jeu).await.at(), (PlaybackState::Waiting, 50));
    bench.server.shutdown().await;
}

/// Hostile requests: unknown entry or channel, someone who is not in the
/// channel or does not watch, a position out of the entry, a report that
/// would move it. Nothing changes, nobody is told anything.
#[tokio::test]
async fn hostile_requests_change_nothing() {
    let mut bench = Bench::start().await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", salon).await;
    let mut eve = bench.member("eve").await;
    let entry = bench.play(&mut alice, salon, ("un", 600)).await;
    let before = bench.state(salon).await;
    bench.told(&mut alice).await;

    let unknown = PlaybackEntryId::new(9_999).unwrap();
    for session in [&mut alice, &mut eve] {
        assert_eq!(
            control(session, unknown, PlaybackAction::Skip).await,
            Ok(())
        );
        assert_eq!(watch(session, unknown).await, Ok(()));
        assert_eq!(unwatch(session, unknown).await, Ok(()));
        assert_eq!(plays(session, unknown, 10, 0).await, Ok(()));
    }
    // Out of the channel, then in it without watching.
    assert_eq!(watch(&mut eve, entry).await, INVALID);
    assert_eq!(unwatch(&mut eve, entry).await, Ok(()));
    assert_eq!(plays(&mut eve, entry, 1, 0).await, INVALID);
    assert_eq!(plays(&mut bob, entry, 1, 0).await, INVALID);
    assert_eq!(
        control(&mut eve, entry, PlaybackAction::Skip).await,
        FORBIDDEN
    );
    let media = PlaybackMedia::Video;
    for channel_id in [salon, text, disvoice_protocol::ChannelId::new(99).unwrap()] {
        for request in [
            PlaybackRequest::FetchPlayback { channel_id },
            PlaybackRequest::ClearPlaybackQueue { channel_id, media },
            PlaybackRequest::StopPlayback { channel_id, media },
        ] {
            // The same answer, whether the channel exists or not.
            assert_eq!(ask(&mut eve, request).await, FORBIDDEN);
        }
    }
    let on_text = PlaybackRequest::StopPlayback {
        channel_id: text,
        media,
    };
    assert_eq!(ask(&mut bench.root, on_text).await, INVALID);
    // The order is for the admins, and what plays does not move (F562).
    for entry_id in [entry, unknown] {
        for before in [None, Some(entry), Some(unknown)] {
            let to = PlaybackRequest::MovePlaybackEntry { entry_id, before };
            for member in [&mut alice, &mut bob, &mut eve] {
                assert_eq!(ask(member, to.clone()).await, FORBIDDEN);
            }
            assert_eq!(ask(&mut bench.root, to).await, Ok(()));
        }
    }
    // He watches: his word on the position does not move the entry, nor does
    // his refusal pass it while alice watches it (F536).
    watch(&mut bob, entry).await.unwrap();
    assert_eq!(plays(&mut bob, entry, 600, 599).await, Ok(()));
    for report in [PlaybackReport::Blocked, PlaybackReport::Live] {
        let entry_id = entry;
        let request = PlaybackRequest::ReportPlayback { entry_id, report };
        assert_eq!(ask(&mut bob, request.clone()).await, Ok(()), "his word");
        assert_eq!(ask(&mut eve, request).await, INVALID, "from outside");
    }
    assert_eq!(bench.state(salon).await, before);
    let told = bench.told(&mut alice).await;
    assert_eq!(playback_events(&told), Vec::<&PlaybackEvent>::new());

    // Past the end, a position passes to the next one: here, there is none.
    let position_ms = at(43_200);
    let far = PlaybackAction::Seek { position_ms };
    assert_eq!(control(&mut bob, entry, far).await, FORBIDDEN);
    assert_eq!(control(&mut alice, entry, far).await, Ok(()));
    assert_eq!(bench.state(salon).await.current, None);
    bench.server.shutdown().await;
}

/// F519: 100 entries for a person, 200 for a channel; the others are refused
/// and nothing else changes. The full queue reaches those inside, in as many
/// messages as it takes.
#[tokio::test]
async fn the_bounds_of_the_queue_hold() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    for place in 0..100 {
        assert_eq!(bench.launch(&mut alice, "à alice").await, Ok(place));
    }
    let refused = Err(Refused::Failed(PlaybackFailure::QueueFull));
    assert_eq!(bench.launch(&mut alice, "à alice").await, refused);
    for person in [2_u8, 3] {
        let mut other = bench.seated(&format!("membre{person}"), salon).await;
        for place in 0..50 {
            let launched = bench.launch(&mut other, "à un autre").await;
            assert_eq!(launched, Ok(u64::from(person) * 50 + place));
        }
        // The admin reads what it is told: it stays connected.
        assert_eq!(
            bench.state(salon).await.titles().len(),
            usize::from(person) * 50 + 50
        );
    }
    let mut last = bench.seated("carol", salon).await;
    assert_eq!(bench.launch(&mut last, "à carol").await, refused);
    assert_eq!(bench.state(salon).await.titles().len(), 200);
    bench.server.shutdown().await;
}

/// A requester who changes their nickname: their entries show it to whoever
/// reads them next, launched before or after.
#[tokio::test]
async fn the_entries_carry_the_nickname_of_the_moment() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    bench.launch(&mut alice, "un").await.unwrap();
    let request = ClientMessage::Profile(ProfileRequest::SetNickname {
        user_id: alice.user_id,
        nickname: Nickname::new("alicia").unwrap(),
    });
    alice.ask(request).await.0.unwrap();
    bench.launch(&mut alice, "deux").await.unwrap();
    let shown = bench.state(salon).await;
    let current = &shown.current.as_ref().unwrap().entry;
    for entry in [current, &shown.waiting[0]] {
        assert_eq!(entry.requester.nickname.as_str(), "alicia");
        assert_eq!(entry.requester.user_id, alice.user_id);
    }
    bench.server.shutdown().await;
}
