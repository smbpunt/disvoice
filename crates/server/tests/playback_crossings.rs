//! What happens while YouTube has not answered yet, against a real server and
//! a fake YouTube whose answers are held (F516, F519, F525, F541): nothing
//! waits for it, the order of the requests is kept, and what was lost
//! meanwhile launches nothing.

mod common;
mod files_common;
mod play_common;
mod playback_common;
mod raw_common;
mod youtube_common;

use common::Client;
use disvoice_client_core::Role;
use disvoice_protocol::{
    ChannelAudience, ChannelId, ClientMessage, PlaybackFailure, PlaybackPolicy, PlaybackTarget,
    ServerMessage, UserId,
};
use files_common::Session;
use play_common::{
    Bench, CHANNELS, acked, answers, join, leave, outcome, plays, send, video, watch,
};
use playback_common::{OFF, ON, set_right, switch};

const TOO_LATE: Result<u64, PlaybackFailure> = Err(PlaybackFailure::NoLongerAllowed);

/// Text channels of these tests, besides those of the bench.
const ASIDE: &str = "[[channels]]\nname = \"aparté\"\ntype = \"text\"\n";

/// Asks for a video of this title from this text channel, acknowledged; its
/// request.
async fn ask(bench: &Bench, session: &mut Session, text: ChannelId, title: &str) -> u32 {
    let video_id = bench.youtube.video(title);
    let target = PlaybackTarget::Video { video_id };
    let id = send(session, video(text, target)).await;
    assert_eq!(acked(session, id).await.0, Ok(()));
    id
}

fn set_role(user_id: UserId, role: Role) -> ClientMessage {
    common::roles::set_role(user_id, role)
}

/// Everything goes on while YouTube is slow: what plays, the requests of the
/// same person, the changes of right.
#[tokio::test]
async fn nothing_waits_for_a_slow_youtube() {
    let mut bench = Bench::start().await;
    let (salon, jeu) = (bench.channel("salon"), bench.channel("jeu"));
    let text = bench.channel("général");
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", salon).await;
    let entry = bench.play(&mut bob, salon, ("en cours", 600)).await;
    bench.youtube.gate.hold();
    let id = ask(&bench, &mut alice, text, "lente").await;
    bench.youtube.gate.wait_for(2).await;

    watch(&mut alice, entry).await.unwrap();
    plays(&mut alice, entry, 600, 0).await.unwrap();
    bench.advance(10).await;
    assert_eq!(bench.state(salon).await.at().1, 10);
    set_right(&mut bench.root, jeu, PlaybackPolicy::Nobody)
        .await
        .unwrap();
    switch(&mut bench.root, ON).await.unwrap();
    alice.send(text, Some("je patiente"), &[]).await.unwrap();
    assert_eq!(answers(&bench.told(&mut alice).await), 0);

    bench.youtube.gate.open();
    assert_eq!(outcome(&mut alice, id).await.0, Ok(1));
    let shown = bench.state(salon).await;
    assert_eq!(shown.titles(), ["en cours", "lente"]);
    bench.server.shutdown().await;
}

/// F519: in the order of the requests, whatever the order of the answers; a
/// failure is told without waiting, and holds nobody. The channels do not
/// wait for each other.
#[tokio::test]
async fn the_order_of_the_requests_is_kept() {
    let mut bench = Bench::start().await;
    let (salon, jeu) = (bench.channel("salon"), bench.channel("jeu"));
    let text = bench.channel("général");
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", salon).await;
    let mut carol = bench.seated("carol", jeu).await;
    let gate = &bench.youtube.gate;
    gate.hold();
    let first = ask(&bench, &mut alice, text, "un").await;
    gate.wait_for(1).await;
    let missing = common::fake_site::Route::status(404);
    let video_id = bench.youtube.answering(missing);
    let target = PlaybackTarget::Video { video_id };
    let failed = send(&mut bob, video(text, target)).await;
    gate.wait_for(2).await;
    let elsewhere = ask(&bench, &mut carol, text, "ailleurs").await;
    gate.wait_for(3).await;
    let last = ask(&bench, &mut bob, text, "deux").await;
    gate.wait_for(4).await;
    for call in [3, 2, 1] {
        gate.release(call);
    }
    assert_eq!(outcome(&mut carol, elsewhere).await.0, Ok(0));
    assert_eq!(
        outcome(&mut bob, failed).await.0,
        Err(PlaybackFailure::NotFound)
    );
    assert_eq!(
        bench.state(salon).await.current,
        None,
        "the first is awaited"
    );
    bench.youtube.gate.release(0);
    assert_eq!(outcome(&mut alice, first).await.0, Ok(0));
    assert_eq!(outcome(&mut bob, last).await.0, Ok(1));
    assert_eq!(bench.state(salon).await.titles(), ["un", "deux"]);
    bench.server.shutdown().await;
}

/// A few calls at once, whatever is asked: the others wait for their turn.
#[tokio::test]
async fn the_calls_at_the_same_time_are_bounded() {
    let mut bench = Bench::start().await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let mut alice = bench.seated("alice", salon).await;
    bench.youtube.gate.hold();
    let mut asked = Vec::new();
    for n in 0..8 {
        asked.push(ask(&bench, &mut alice, text, &format!("vidéo {n}")).await);
    }
    bench.youtube.gate.wait_for(4).await;
    bench.settle().await;
    assert_eq!(bench.youtube.gate.arrived(), 4);
    bench.youtube.gate.release(0);
    bench.youtube.gate.wait_for(5).await;
    bench.settle().await;
    assert_eq!(bench.youtube.gate.arrived(), 5);
    bench.youtube.gate.open();
    for (place, id) in asked.into_iter().enumerate() {
        assert_eq!(outcome(&mut alice, id).await.0, Ok(place as u64));
    }
    assert_eq!(bench.youtube.world.net.counts().max_live, 4);
    bench.server.shutdown().await;
}

/// What happens to a launch while it waits for YouTube.
#[derive(Debug, Clone, Copy)]
enum Meanwhile {
    Leaves,
    Moves,
    Demoted,
    RightClosed,
    SwitchedOff,
    TextReserved,
    TextDeleted,
    VoiceDeleted,
}

async fn happen(
    meanwhile: Meanwhile,
    root: &mut Session,
    alice: &mut Session,
    [salon, jeu, text]: [ChannelId; 3],
) {
    use Meanwhile::*;
    let admins = PlaybackPolicy::Admins;
    match meanwhile {
        Leaves => leave(alice).await,
        Moves => join(alice, jeu).await.unwrap(),
        Demoted => {
            let demoted = set_role(alice.user_id, Role::Member);
            root.ask(demoted).await.0.unwrap();
        }
        RightClosed => set_right(root, salon, admins).await.unwrap(),
        SwitchedOff => switch(root, OFF).await.unwrap(),
        TextReserved => {
            let request = ClientMessage::SetChannelAudience {
                channel_id: text,
                audience: ChannelAudience::Admins,
            };
            root.ask(request).await.0.unwrap();
        }
        TextDeleted | VoiceDeleted => {
            let channel_id = match meanwhile {
                TextDeleted => text,
                _ => salon,
            };
            let request = ClientMessage::DeleteChannel { channel_id };
            root.ask(request).await.0.unwrap();
        }
    }
}

/// F516, F525, F541, F542: the requester goes elsewhere, loses their right,
/// or one of the channels is gone: nothing is launched, and they are told so.
#[tokio::test]
async fn what_is_lost_meanwhile_launches_nothing() {
    use Meanwhile::*;
    for meanwhile in [
        Leaves,
        Moves,
        Demoted,
        RightClosed,
        SwitchedOff,
        TextReserved,
        TextDeleted,
        VoiceDeleted,
    ] {
        let mut bench = Bench::with_channels(&format!("{CHANNELS}{ASIDE}")).await;
        let (salon, jeu) = (bench.channel("salon"), bench.channel("jeu"));
        let text = bench.channel("aparté");
        let admins = PlaybackPolicy::Admins;
        let mut alice = bench.seated("alice", salon).await;
        if matches!(meanwhile, Demoted) {
            let promoted = set_role(alice.user_id, Role::Admin);
            bench.root.ask(promoted).await.0.unwrap();
            set_right(&mut bench.root, salon, admins).await.unwrap();
        }
        bench.youtube.gate.hold();
        let id = ask(&bench, &mut alice, text, "perdue").await;
        bench.youtube.gate.wait_for(1).await;
        happen(meanwhile, &mut bench.root, &mut alice, [salon, jeu, text]).await;
        bench.youtube.gate.open();
        let became = outcome(&mut alice, id).await.0;
        assert_eq!(became, TOO_LATE, "{meanwhile:?}");
        for channel in [salon, jeu] {
            if channel != salon || !matches!(meanwhile, VoiceDeleted) {
                assert_eq!(bench.state(channel).await.current, None);
            }
        }
        bench.server.shutdown().await;
    }
}

/// The session that asked is over: neither its replacement, which numbers its
/// requests anew, nor anyone else receives its answer; nothing is launched by
/// someone who is no longer there.
#[tokio::test]
async fn a_replaced_session_leaves_no_answer_behind() {
    let mut bench = Bench::start().await;
    let (salon, text) = (bench.channel("salon"), bench.channel("général"));
    let client = Client::new();
    let address = bench.server.local_addr();
    let mut alice = Session::open(address, &client, "alice").await;
    join(&mut alice, salon).await.unwrap();
    let mut bob = bench.seated("bob", salon).await;
    bench.youtube.gate.hold();
    ask(&bench, &mut alice, text, "perdue").await;
    let next = ask(&bench, &mut bob, text, "suivante").await;
    bench.youtube.gate.wait_for(2).await;
    let mut again = Session::open(address, &client, "alice").await;
    bench.youtube.gate.open();
    // The turn of the lost one is over before that of bob.
    assert_eq!(outcome(&mut bob, next).await.0, Ok(0));
    let told: Vec<ServerMessage> = bench.told(&mut again).await;
    assert_eq!(answers(&told), 0, "{told:?}");
    assert_eq!(bench.state(salon).await.titles(), ["suivante"]);
    bench.server.shutdown().await;
}
