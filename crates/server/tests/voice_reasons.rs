//! Raisons des arrivées et des départs du vocal (F136) sur un vrai
//! serveur : `joined`, `left`, `disconnected`, `moved`, `removed`,
//! `restricted`. `kicked`, `banned` et `deleted` sont dans
//! `voice_admin.rs`.

mod common;
mod voice_common;

use common::Client;
use disvoice_protocol::{
    ChannelAudience, ChannelId, ClientMessage, Role, SelfVoice, ServerMessage, UserId,
    VoiceJoinReason, VoiceLeaveReason,
};
use voice_common::{Member, VoiceServer, join, left, start, start_with_admin};

/// Prochaine arrivée ou prochain départ concernant `user`.
async fn presence_of(member: &mut Member, user: UserId) -> ServerMessage {
    member
        .expect(|message| {
            matches!(message,
                ServerMessage::VoiceJoined { user_id, .. } | ServerMessage::VoiceLeft { user_id, .. }
                    if *user_id == user)
        })
        .await
}

/// Raison d'une arrivée annoncée.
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

/// `joined` à l'arrivée ; `left` pour `leave_voice` et pour `join_voice`
/// ailleurs ; `disconnected` pour une connexion fermée ou remplacée.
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

    // Connexion remplacée par la même identité, puis fermée.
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

/// `move_voice` : `moved` au départ comme à l'arrivée, état micro/casque
/// gardé ; `remove_from_voice` : `removed`, reçu aussi par la cible.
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
    // Son départ de `other` (celui du salon, `moved`, est arrivé avant).
    let own = alice
        .expect(|message| {
            matches!(message, ServerMessage::VoiceLeft { channel_id, .. } if *channel_id == other)
        })
        .await;
    assert_eq!(own, removed);
}

/// `restricted` : un canal devenu réservé fait partir le membre, qui
/// reçoit son propre départ après la disposition sans ce canal ; un admin
/// rétrogradé quitte de même un canal réservé.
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
        .set_channel_audience(lobby, ChannelAudience::Admins)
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

    // Admin rétrogradé dans le canal réservé.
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
