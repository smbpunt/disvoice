//! Reasons for voice arrivals and departures (F136) on a real
//! server: `joined`, `left`, `disconnected`, `moved`, `removed`,
//! `restricted`. `kicked`, `banned` and `deleted` are in
//! `voice_admin.rs`.

mod common;
mod voice_common;

use common::Client;
use common::settings::{Whom, allow};
use disvoice_client_core::Role;
use disvoice_protocol::{
    ChannelAction, ChannelId, ClientMessage, SelfVoice, ServerMessage, UserId, VoiceJoinReason,
    VoiceLeaveReason,
};
use voice_common::{Member, VoiceServer, join, left, start, start_with_admin};

/// Next arrival or next departure concerning `user`.
async fn presence_of(member: &mut Member, user: UserId) -> ServerMessage {
    member
        .expect(|message| {
            matches!(message,
                ServerMessage::VoiceJoined { user_id, .. } | ServerMessage::VoiceLeft { user_id, .. }
                    if *user_id == user)
        })
        .await
}

/// Reason of an announced arrival.
fn join_reason(message: &ServerMessage) -> Option<(ChannelId, VoiceJoinReason)> {
    let ServerMessage::VoiceJoined {
        channel_id, reason, ..
    } = message
    else {
        return None;
    };
    Some((*channel_id, *reason))
}

async fn with_admin() -> (VoiceServer, Member) {
    let client = Client::new();
    let server = start_with_admin(&client).await;
    let admin = Member::connect_as(&server, client, "chef").await;
    (server, admin)
}

/// `joined` at arrival; `left` for `leave_voice` and for `join_voice`
/// elsewhere; `disconnected` for a closed or replaced connection.
#[tokio::test]
async fn joining_leaving_and_disconnecting_carry_their_reasons() {
    let server = start().await;
    let (lobby, other) = (server.lobby, server.other);
    let mut watcher = Member::connect(&server, "temoin").await;
    let mut alice = Member::connect(&server, "alice").await;
    let alice_id = alice.user_id;

    alice.request(join(lobby)).await.unwrap();
    let arrival = presence_of(&mut watcher, alice_id).await;
    assert_eq!(
        join_reason(&arrival),
        Some((lobby, VoiceJoinReason::Joined))
    );
    alice.request(join(other)).await.unwrap();
    let departure = presence_of(&mut watcher, alice_id).await;
    assert_eq!(departure, left(alice_id, lobby, VoiceLeaveReason::Left));
    let arrival = presence_of(&mut watcher, alice_id).await;
    assert_eq!(
        join_reason(&arrival),
        Some((other, VoiceJoinReason::Joined))
    );
    alice.request(ClientMessage::LeaveVoice).await.unwrap();
    let departure = presence_of(&mut watcher, alice_id).await;
    assert_eq!(departure, left(alice_id, other, VoiceLeaveReason::Left));

    // Connection replaced by the same identity, then closed.
    alice.request(join(lobby)).await.unwrap();
    presence_of(&mut watcher, alice_id).await;
    let twin = Member::connect_as(&server, alice.client.twin(), "alice").await;
    let departure = presence_of(&mut watcher, alice_id).await;
    let disconnected = left(alice_id, lobby, VoiceLeaveReason::Disconnected);
    assert_eq!(departure, disconnected);
    let mut twin = twin;
    twin.request(join(lobby)).await.unwrap();
    presence_of(&mut watcher, alice_id).await;
    twin.connection.close().await.unwrap();
    assert_eq!(presence_of(&mut watcher, alice_id).await, disconnected);
}

/// `move_voice`: `moved` at departure as at arrival, mic/headset state
/// kept; `remove_from_voice`: `removed`, received by the target too.
#[tokio::test]
async fn moved_and_removed_users_carry_their_reasons() {
    let (server, mut admin) = with_admin().await;
    let (lobby, other) = (server.lobby, server.other);
    let mut watcher = Member::connect(&server, "temoin").await;
    let mut alice = Member::connect(&server, "alice").await;
    let alice_id = alice.user_id;
    let muted = ClientMessage::JoinVoice {
        channel_id: lobby,
        self_voice: SelfVoice::Muted,
    };
    alice.request(muted).await.unwrap();
    presence_of(&mut watcher, alice_id).await;

    let order = ClientMessage::MoveVoice {
        user_id: alice_id,
        channel_id: other,
    };
    admin.request(order).await.unwrap();
    let departure = presence_of(&mut watcher, alice_id).await;
    assert_eq!(departure, left(alice_id, lobby, VoiceLeaveReason::Moved));
    let arrival = presence_of(&mut watcher, alice_id).await;
    assert!(
        matches!(arrival, ServerMessage::VoiceJoined {
            channel_id,
            reason: VoiceJoinReason::Moved,
            self_voice: SelfVoice::Muted,
            ..
        } if channel_id == other),
        "{arrival:?}"
    );

    let order = ClientMessage::RemoveFromVoice { user_id: alice_id };
    admin.request(order).await.unwrap();
    let removed = left(alice_id, other, VoiceLeaveReason::Removed);
    assert_eq!(presence_of(&mut watcher, alice_id).await, removed);
    // Their departure from `other` (the lounge one, `moved`, arrived before).
    let own = alice
        .expect(|message| {
            matches!(message, ServerMessage::VoiceLeft { channel_id, .. } if *channel_id == other)
        })
        .await;
    assert_eq!(own, removed);
}

/// `restricted`: a channel that became reserved makes the member leave, who
/// receives their own departure after the layout without this channel; a demoted
/// admin leaves a reserved channel likewise.
#[tokio::test]
async fn losing_access_to_the_channel_is_restricted() {
    let (server, mut admin) = with_admin().await;
    let lobby = server.lobby;
    let mut alice = Member::connect(&server, "alice").await;
    let alice_id = alice.user_id;
    alice.request(join(lobby)).await.unwrap();
    presence_of(&mut admin, alice_id).await;

    admin
        .connection
        .set_channel_setting(lobby, allow(ChannelAction::View, Whom::Admins))
        .await
        .unwrap();
    let restricted = left(alice_id, lobby, VoiceLeaveReason::Restricted);
    assert_eq!(presence_of(&mut admin, alice_id).await, restricted);
    let layout = alice
        .expect(|message| {
            matches!(
                message,
                ServerMessage::LayoutChanged { .. } | ServerMessage::VoiceLeft { .. }
            )
        })
        .await;
    assert!(
        matches!(layout, ServerMessage::LayoutChanged { .. }),
        "{layout:?}"
    );
    let own = alice
        .expect(|message| matches!(message, ServerMessage::VoiceLeft { .. }))
        .await;
    assert_eq!(own, restricted);

    // Admin demoted in the reserved channel.
    let mut bob = Member::connect(&server, "bob").await;
    let bob_id = bob.user_id;
    admin
        .connection
        .set_role(bob_id, Role::Admin)
        .await
        .unwrap();
    bob.expect(|message| matches!(message, ServerMessage::ViewRefreshed { .. }))
        .await;
    bob.request(join(lobby)).await.unwrap();
    presence_of(&mut admin, bob_id).await;
    admin
        .connection
        .set_role(bob_id, Role::Member)
        .await
        .unwrap();
    let demoted = left(bob_id, lobby, VoiceLeaveReason::Restricted);
    assert_eq!(presence_of(&mut admin, bob_id).await, demoted);
    let own = bob
        .expect(|message| matches!(message, ServerMessage::VoiceLeft { .. }))
        .await;
    assert_eq!(own, demoted);
}
