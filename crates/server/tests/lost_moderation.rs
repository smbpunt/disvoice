//! « Modérer le vocal » lost (F607): the priority ends, and neither the
//! watchers of a share nor the queue of a channel where one is not are told any
//! more, whatever takes the right away. Where a moderator does not see, they
//! moderate nothing, even moved there (F600, X201, X202).

mod access_common;
mod common;
mod files_common;
mod last_seen_common;
mod play_common;
mod profile_common;
mod raw_common;
mod role_common;
mod storage_common;
mod voice_common;
mod youtube_common;

use access_common::agreed;
use common::roles::{EVERYONE, grant, new_role, role_id};
use common::settings::{allow_roles, set_in};
use disvoice_protocol::{
    ChannelAction, ChannelId, ClientMessage, ErrorCode, PlaybackMedia, PlaybackRequest,
    PriorityEvent, PriorityRequest, PriorityState, RightState, RoleRequest, ServerMessage,
    ServerMute, ServerRight, ShareAudio, ShareEnd, ShareSource, SpeakingState, UserId, VideoEvent,
};
use files_common::Session;
use play_common::{Bench, ask, join, leave};
use role_common::{FIRST_CREATED, revoke, set_parent};
use voice_common::{full_view, set_views};

const MODERATES: ServerRight = ServerRight::ModerateVoice;
/// Parent of the first role created.
const PARENT: u64 = FIRST_CREATED + 1;

fn priority(state: PriorityState) -> ClientMessage {
    ClientMessage::Priority(PriorityRequest::SetPrioritySpeaker { state })
}

fn share() -> ClientMessage {
    ClientMessage::StartShare {
        source: ShareSource::Screen,
        audio: ShareAudio::Silent,
    }
}

async fn done(session: &mut Session, request: ClientMessage) {
    let answer = session.ask(request.clone()).await.0;
    assert_eq!(answer, Ok(()), "{request:?}");
}

/// The watchers of a share that these messages tell, in order.
fn watchers(told: &[ServerMessage]) -> Vec<Vec<UserId>> {
    let lists = told.iter().filter_map(|message| match message {
        ServerMessage::Video(VideoEvent::ShareWatchers { watchers, .. }) => Some(watchers.clone()),
        _ => None,
    });
    lists.collect()
}

fn ends_of(user_id: UserId, told: &[ServerMessage]) -> usize {
    let over = told.iter().filter(|message| {
        matches!(message, ServerMessage::Priority(PriorityEvent::PrioritySpeakerChanged {
            user_id: who, state: PriorityState::Normal, ..
        }) if *who == user_id)
    });
    over.count()
}

/// The ways to lose a right of a role: what gives it to alice, and what takes
/// it away.
fn causes(alice: UserId) -> [(&'static str, Vec<ClientMessage>, ClientMessage); 4] {
    let first = role_id(FIRST_CREATED);
    let holder = || {
        let mut requests = new_role(FIRST_CREATED, &[MODERATES]);
        requests.push(grant(alice, FIRST_CREATED));
        requests
    };
    let mut child = new_role(FIRST_CREATED, &[]);
    child.extend(new_role(PARENT, &[MODERATES]));
    child.push(set_parent(first, role_id(PARENT)));
    child.push(grant(alice, FIRST_CREATED));
    let unticked = RoleRequest::SetRoleRight {
        role_id: first,
        right: MODERATES,
        state: RightState::NotGiven,
    };
    let deleted = RoleRequest::DeleteRole {
        role_id: first,
        confirmed: None,
    };
    [
        ("role taken back", holder(), revoke(alice, FIRST_CREATED)),
        (
            "parent changed",
            child,
            set_parent(first, role_id(EVERYONE)),
        ),
        ("right unticked", holder(), ClientMessage::Roles(unticked)),
        ("role deleted", holder(), ClientMessage::Roles(deleted)),
    ]
}

#[tokio::test]
async fn the_priority_and_the_lists_end_with_the_right() {
    for cause in 0..4 {
        let mut bench = Bench::start().await;
        let (salon, jeu) = (bench.channel("salon"), bench.channel("jeu"));
        let mut alice = bench.member("alice").await;
        let (name, given, lost) = causes(alice.user_id)[cause].clone();
        for request in given {
            done(&mut bench.root, request).await;
        }
        join(&mut alice, salon).await.unwrap();
        let mut bob = bench.seated("bob", salon).await;
        let mut carol = bench.seated("carole", salon).await;
        done(&mut bob, share()).await;
        done(&mut alice, priority(PriorityState::Priority)).await;
        let fetch = || PlaybackRequest::FetchPlayback { channel_id: jeu };
        assert_eq!(ask(&mut alice, fetch()).await, Ok(()), "{name}");
        done(&mut carol, set_views(&[full_view(bob.user_id)])).await;
        let told = bench.told(&mut alice).await;
        assert_eq!(watchers(&told), [[carol.user_id]], "{name}");
        bench.told(&mut bob).await;

        agreed(&mut bench.root, lost).await;
        let told = bench.told(&mut bob).await;
        assert_eq!(ends_of(alice.user_id, &told), 1, "{name}");
        let again = alice.ask(priority(PriorityState::Priority)).await.0;
        assert_eq!(again, Err(ErrorCode::Forbidden), "{name}");
        let refused = ask(&mut alice, fetch()).await;
        assert_eq!(refused, Err(ErrorCode::Forbidden), "{name}");
        bench.told(&mut alice).await;
        done(&mut carol, set_views(&[])).await;
        let told = bench.told(&mut bob).await;
        assert_eq!(watchers(&told), [[]; 1], "{name}");
        let told = bench.told(&mut alice).await;
        assert!(watchers(&told).is_empty(), "{name}: {told:?}");
        bench.server.shutdown().await;
    }
}

fn mute(user_id: UserId) -> ClientMessage {
    let state = ServerMute::Muted;
    ClientMessage::ServerMute { user_id, state }
}

/// What a moderator does to bob, who shares in « coulisses », and to what plays
/// there; the answers to: reading the queue, stopping what plays, stopping his
/// share, muting him, removing him.
async fn moderates(alice: &mut Session, bench: &Bench, bob: UserId) -> [Result<(), ErrorCode>; 5] {
    let channel_id = bench.channel("coulisses");
    let stop = ClientMessage::StopShare {
        user_id: bob,
        reason: ShareEnd::Requested,
    };
    let media = PlaybackMedia::Video;
    [
        ask(alice, PlaybackRequest::FetchPlayback { channel_id }).await,
        ask(alice, PlaybackRequest::StopPlayback { channel_id, media }).await,
        alice.ask(stop).await.0,
        alice.ask(mute(bob)).await.0,
        alice
            .ask(ClientMessage::RemoveFromVoice { user_id: bob })
            .await
            .0,
    ]
}

fn moved(user_id: UserId, channel_id: ChannelId) -> ClientMessage {
    ClientMessage::MoveVoice {
        user_id,
        channel_id,
    }
}

/// Alice, who moderates the voice, then bob and carol, taken from her channel to
/// one that she does not see: bob shares and launched there, carol, whom alice
/// cut before, watches him.
async fn hidden_voice(bench: &mut Bench) -> [Session; 3] {
    let (salon, backstage) = (bench.channel("salon"), bench.channel("coulisses"));
    let mut alice = bench.seated("alice", salon).await;
    for request in new_role(FIRST_CREATED, &[MODERATES]) {
        done(&mut bench.root, request).await;
    }
    done(&mut bench.root, grant(alice.user_id, FIRST_CREATED)).await;
    let mut bob = bench.seated("bob", salon).await;
    let mut carol = bench.seated("carole", salon).await;
    done(&mut alice, mute(carol.user_id)).await;
    for member in [bob.user_id, carol.user_id] {
        done(&mut bench.root, moved(member, backstage)).await;
    }
    done(&mut bob, share()).await;
    bench.launch(&mut bob, "de bob").await.unwrap();
    done(&mut carol, set_views(&[full_view(bob.user_id)])).await;
    [alice, bob, carol]
}

/// F600, X201, X202, X222: in a reserved voice, a moderator who does not see it
/// reaches nobody, as if they were out of voice; moved there, they see the queue
/// like whoever is in it, and moderate nothing more; seeing it, they do. A cut
/// made where they see holds everywhere.
#[tokio::test]
async fn a_moderator_moderates_only_where_they_see() {
    let mut bench = Bench::start().await;
    let backstage = bench.channel("coulisses");
    let [mut alice, mut bob, mut carol] = hidden_voice(&mut bench).await;
    let nowhere = Err(ErrorCode::InvalidState);
    let hidden = Err(ErrorCode::NotFound);
    let answers = moderates(&mut alice, &bench, bob.user_id).await;
    let expected = [
        hidden.clone(),
        hidden.clone(),
        hidden.clone(),
        nowhere.clone(),
        nowhere.clone(),
    ];
    assert_eq!(answers, expected, "outside");
    // The cut made where they saw carol holds where they do not.
    let speaks = ClientMessage::SetSpeaking {
        state: SpeakingState::Speaking,
    };
    assert_eq!(bob.ask(speaks.clone()).await.0, Ok(()));
    assert_eq!(carol.ask(speaks).await.0, nowhere);

    done(&mut bench.root, moved(alice.user_id, backstage)).await;
    let answers = moderates(&mut alice, &bench, bob.user_id).await;
    let forbidden = Err(ErrorCode::Forbidden);
    let expected = [Ok(()), forbidden, hidden, nowhere.clone(), nowhere];
    assert_eq!(answers, expected, "invited");
    done(&mut carol, set_views(&[])).await;
    let told = bench.told(&mut alice).await;
    assert!(watchers(&told).is_empty(), "{told:?}");
    assert_eq!(bench.state(backstage).await.titles(), ["de bob"]);

    leave(&mut alice).await;
    let seen = set_in(
        backstage,
        allow_roles(ChannelAction::View, &[FIRST_CREATED]),
    );
    done(&mut bench.root, seen).await;
    done(&mut carol, set_views(&[full_view(bob.user_id)])).await;
    let told = bench.told(&mut alice).await;
    assert_eq!(watchers(&told).last(), Some(&vec![carol.user_id]));
    let answers = moderates(&mut alice, &bench, bob.user_id).await;
    assert_eq!(answers, [const { Ok(()) }; 5], "seen");
    assert!(bench.state(backstage).await.titles().is_empty());
    bench.server.shutdown().await;
}
