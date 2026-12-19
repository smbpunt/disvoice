//! What a blocked member sees (T124, F336, F337), frame by frame as the
//! server sends them, against a real server: their `welcome`, the profile,
//! status and presence of the blocker, their search, all unchanged by the
//! block; their refusals the same frames as those of a member who refuses
//! direct messages.

mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod profile_common;
mod raw_common;
mod storage_common;

use std::net::SocketAddr;

use blocking_common::{GENERAL, block, set_policy, unblock};
use common::{Client, config};
use direct_common::{direct_with, group_with};
use disvoice_protocol::{
    ClientMessage, DirectEvent, DirectPolicy, DirectRequest, ErrorCode, GroupInvitees, MemberQuery,
    ProfileEvent, ProfileRequest, RequestId, ServerMessage, Status, UserId,
};
use files_common::Session;
use profile_common::set_status;
use storage_common::start_server;

/// Frames `session` receives, as sent, until the `ack` of request `id`
/// and an answer that `is_answer` accepts, in any order.
async fn frames_answering(
    session: &mut Session,
    id: u32,
    is_answer: impl Fn(&ServerMessage) -> bool,
) -> Vec<String> {
    let mut frames = Vec::new();
    let (mut acked, mut answered) = (false, false);
    while !(acked && answered) {
        let frame = session.raw.receive_frame().await.expect("frame");
        let message: ServerMessage = serde_json::from_str(&frame).unwrap();
        acked |= message
            == ServerMessage::Ack {
                request_id: RequestId(id),
            };
        answered |= is_answer(&message);
        frames.push(frame);
    }
    frames
}

/// Frames `session` receives, as sent, up to the first one that `last`
/// accepts.
async fn frames_up_to(session: &mut Session, last: impl Fn(&ServerMessage) -> bool) -> Vec<String> {
    let mut frames = Vec::new();
    loop {
        let frame = session.raw.receive_frame().await.expect("frame");
        let done = last(&serde_json::from_str(&frame).unwrap());
        frames.push(frame);
        if done {
            return frames;
        }
    }
}

/// The `welcome` frame without its file token, the only part that changes
/// from one session to the next.
fn without_token(welcome: &str) -> String {
    let mut value: serde_json::Value = serde_json::from_str(welcome).unwrap();
    let token = value.pointer_mut("/file_token").expect("file token");
    *token = serde_json::Value::Null;
    value.to_string()
}

/// The frames of a profile and of a search: the answer and its `ack`.
async fn profile_and_search(bob: &mut Session, alice_id: UserId) -> Vec<String> {
    let fetch = ClientMessage::Profile(ProfileRequest::FetchProfile { user_id: alice_id });
    bob.raw.send(11, fetch).await;
    let is_profile =
        |m: &ServerMessage| matches!(m, ServerMessage::Profile(ProfileEvent::Profile { .. }));
    let mut seen = frames_answering(bob, 11, is_profile).await;
    let query = MemberQuery::new("al").unwrap();
    bob.raw
        .send(
            12,
            ClientMessage::Direct(DirectRequest::SearchMembers { query }),
        )
        .await;
    let is_members =
        |m: &ServerMessage| matches!(m, ServerMessage::Direct(DirectEvent::Members { .. }));
    seen.extend(frames_answering(bob, 12, is_members).await);
    seen
}

/// What `bob` sees of `alice` from a new session: his whole `welcome`
/// (her entry, his unread), her profile, his search, her two changes of
/// status, her departure and her return, and her profile and his search
/// again, each frame as the server sent it. `alice` comes back as a new
/// session.
async fn view_of(
    address: SocketAddr,
    (bob, alice_client): (&Client, &Client),
    mut alice: Session,
) -> (Vec<String>, Session) {
    let (mut bob, welcome) = Session::open_framed(address, bob, "bob", Status::Online).await;
    let alice_id = alice.user_id;
    let mut seen = vec![without_token(&welcome)];
    seen.extend(profile_and_search(&mut bob, alice_id).await);
    assert_eq!(set_status(&mut alice, Status::Away).await.0, Ok(()));
    assert_eq!(set_status(&mut alice, Status::Online).await.0, Ok(()));
    drop(alice);
    let gone = ServerMessage::UserDisconnected { user_id: alice_id };
    seen.extend(frames_up_to(&mut bob, |m| *m == gone).await);
    let alice = Session::open(address, alice_client, "alice").await;
    let back = |m: &ServerMessage| matches!(m, ServerMessage::UserConnected { user } if user.user_id == alice_id);
    seen.extend(frames_up_to(&mut bob, back).await);
    seen.extend(profile_and_search(&mut bob, alice_id).await);
    (seen, alice)
}

/// F336: the blocked member sees my profile, status, presence, search and
/// his own `welcome`, unread included, exactly as before; he gets
/// `direct_unavailable` when writing, the blocker too; unblocked, both
/// write again.
#[tokio::test]
async fn a_blocked_member_is_refused_and_sees_nothing_else_change() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let alice_client = Client::new();
    let mut alice = Session::open(address, &alice_client, "alice").await;
    let bob_client = Client::new();
    let bob_id = Session::open(address, &bob_client, "bob").await.user_id;
    let place = direct_with(&mut alice, bob_id).await;
    alice.send(place, Some("coucou"), &[]).await.unwrap();
    let clients = (&bob_client, &alice_client);
    let (before, mut alice) = view_of(address, clients, alice).await;
    let welcome: serde_json::Value = serde_json::from_str(&before[0]).unwrap();
    let unread = welcome.pointer("/server/unread").and_then(|u| u.as_array());
    assert!(unread.is_some_and(|u| !u.is_empty()), "{welcome}");
    assert_eq!(block(&mut alice, bob_id).await, Ok(()));
    let (after, mut alice) = view_of(address, clients, alice).await;
    assert_eq!(before, after, "the blocked member sees the same frames");
    let mut bob = Session::open(address, &bob_client, "bob").await;
    let refused = Err(ErrorCode::DirectUnavailable);
    let sent = bob.send(place, Some("salut"), &[]).await.map(|_| ());
    assert_eq!(sent, refused);
    assert_eq!(
        alice.send(place, Some("hé"), &[]).await.map(|_| ()),
        refused
    );
    assert_eq!(unblock(&mut alice, bob_id).await, Ok(()));
    assert!(alice.send(place, Some("hé"), &[]).await.is_ok());
    assert!(bob.send(place, Some("salut"), &[]).await.is_ok());
    server.shutdown().await;
}

/// The error frame that answers `request`, sent by `session` as request
/// `id`.
async fn error_frame(session: &mut Session, id: u32, request: ClientMessage) -> String {
    session.raw.send(id, request).await;
    loop {
        let frame = session.raw.receive_frame().await.expect("frame");
        match serde_json::from_str(&frame).unwrap() {
            ServerMessage::Error {
                request_id: Some(request_id),
                ..
            } if request_id.0 == id => return frame,
            ServerMessage::Ack { request_id } if request_id.0 == id => {
                panic!("refusal expected, got ack")
            }
            _ => {}
        }
    }
}

/// The requests of `bob` that reach `user`: open a direct message, create
/// a group with them and `dave`, add them to `group`.
fn reaching(user: UserId, dave: UserId, group: disvoice_protocol::ChannelId) -> [DirectRequest; 3] {
    [
        DirectRequest::OpenDirect { user_id: user },
        DirectRequest::CreateGroup {
            user_ids: GroupInvitees::new(vec![user, dave]).unwrap(),
            name: None,
        },
        DirectRequest::AddParticipant {
            channel_id: group,
            user_id: user,
        },
    ]
}

/// F336, F337: blocked by alice, bob receives for `open_direct`,
/// `create_group` and `add_participant` the very frame he receives when
/// carol refuses direct messages.
#[tokio::test]
async fn a_block_and_a_refusal_answer_the_same_frame() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let dave = Session::open(address, &Client::new(), "dave").await;
    let eve = Session::open(address, &Client::new(), "eve").await;
    assert_eq!(block(&mut alice, bob.user_id).await, Ok(()));
    assert_eq!(set_policy(&mut carol, DirectPolicy::Nobody).await, Ok(()));
    let group = group_with(&mut bob, &[dave.user_id, eve.user_id]).await;
    let blocked = reaching(alice.user_id, dave.user_id, group);
    let refusing = reaching(carol.user_id, dave.user_id, group);
    for (id, (by_block, by_refusal)) in (900..).zip(blocked.into_iter().zip(refusing)) {
        let from_block = error_frame(&mut bob, id, ClientMessage::Direct(by_block)).await;
        let from_refusal = error_frame(&mut bob, id, ClientMessage::Direct(by_refusal)).await;
        assert!(from_block.contains("direct_unavailable"), "{from_block}");
        assert_eq!(from_block, from_refusal);
    }
    server.shutdown().await;
}
