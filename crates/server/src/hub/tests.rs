//! Session registry driven by its messages.

use super::*;
use crate::rights::fixtures::{Rank, roles_told, standing_of, standings_told};
use crate::rights::{Met, Powers, table_of};
use crate::server_info::Layout;
use disvoice_protocol::Nickname;

fn user(id: u64) -> OnlineUser {
    OnlineUser {
        user_id: UserId::new(id).unwrap(),
        nickname: Nickname::new(format!("user{id}")).unwrap(),
        standing: standing_of(Rank::Member),
        status: disvoice_protocol::Status::Online,
        avatar: None,
    }
}

fn session(id: u64) -> OnlineSession {
    OnlineSession {
        powers: Powers::member(),
        ..OnlineSession::new(user(id))
    }
}

/// Registry that knows users 1 to 4, all members.
async fn hub() -> HubHandle {
    let hub = spawn(Arc::new(crate::SystemClock)).0;
    let members = [1, 2, 3, 4].map(|id| (id, Rank::Member));
    hub.follow(table_of(1, &members, Layout::default())).await;
    hub
}

fn limit(value: u32) -> MaxUsers {
    MaxUsers::new(value).unwrap()
}

#[tokio::test]
async fn join_broadcasts_and_respects_max_users() {
    let hub = hub().await;
    let (first_tx, mut first_rx) = mpsc::channel(8);
    let ticket = hub
        .join(session(1), first_tx, limit(2))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(ticket.users, vec![user(1)]);
    let (second_tx, _second_rx) = mpsc::channel(8);
    let ticket = hub
        .join(session(2), second_tx, limit(2))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(ticket.users.len(), 2);
    assert_eq!(
        first_rx.recv().await,
        Some(ServerMessage::UserConnected { user: user(2) })
    );
    let (third_tx, _third_rx) = mpsc::channel(8);
    assert!(matches!(
        hub.join(session(3), third_tx, limit(2)).await,
        Ok(Err(JoinRefused::Full(ServerFull)))
    ));
    assert_eq!(hub.sessions().await.unwrap(), [session(1), session(2)]);
    // Limit raised live: the next connection passes; lowered,
    // it disconnects nobody but refuses the following ones.
    let (third_tx, _third_rx) = mpsc::channel(8);
    assert!(
        hub.join(session(3), third_tx, limit(3))
            .await
            .unwrap()
            .is_ok()
    );
    let (fourth_tx, _fourth_rx) = mpsc::channel(8);
    let refused = hub.join(session(4), fourth_tx, limit(1)).await;
    let full = JoinRefused::Full(ServerFull);
    assert!(matches!(refused, Ok(Err(why)) if why == full));
    assert_eq!(hub.sessions().await.unwrap().len(), 3);
}

#[tokio::test]
async fn new_session_replaces_old_one() {
    let hub = hub().await;
    let (old_tx, mut old_rx) = mpsc::channel(8);
    let old = hub
        .join(session(1), old_tx, limit(1))
        .await
        .unwrap()
        .unwrap();
    let (new_tx, mut new_rx) = mpsc::channel(8);
    let new = hub
        .join(session(1), new_tx, limit(1))
        .await
        .unwrap()
        .unwrap();
    let reason = DisconnectReason::SessionReplaced;
    assert_eq!(
        old_rx.recv().await,
        Some(ServerMessage::Disconnected { reason })
    );
    // The late departure of the old session does not remove the new one.
    hub.leave(user(1).user_id, old.serial).await.unwrap();
    let promoted = [(1, Rank::Admin)];
    hub.follow(table_of(2, &promoted, Layout::default())).await;
    assert_eq!(new_rx.recv().await, Some(roles_told(&promoted, 1)));
    assert_eq!(new_rx.recv().await, Some(standings_told(&promoted)));
    assert_ne!(old.serial, new.serial);
}

#[tokio::test]
async fn shutdown_disconnects_everyone() {
    let hub = hub().await;
    let (tx, mut rx) = mpsc::channel(8);
    hub.join(session(1), tx, limit(2)).await.unwrap().unwrap();
    hub.shutdown().await.unwrap();
    let reason = DisconnectReason::ServerShutdown;
    assert_eq!(
        rx.recv().await,
        Some(ServerMessage::Disconnected { reason })
    );
    assert_eq!(rx.recv().await, None);
    // Nobody comes in after: their departure would not be dated (F586).
    let (tx, _rx) = mpsc::channel(8);
    let late = hub.join(session(2), tx, limit(2)).await;
    assert!(matches!(late, Err(HubClosed)));
    assert!(hub.sessions().await.unwrap().is_empty());
}

/// A session enters with the roles of the last table, not with the one its
/// login read before it; an identity that the table does not know has no
/// right, and does not enter.
#[tokio::test]
async fn a_session_enters_with_the_roles_of_the_last_table() {
    let hub = hub().await;
    let promoted = OnlineSession::new(OnlineUser {
        standing: standing_of(Rank::Admin),
        ..user(1)
    });
    let (tx, _rx) = mpsc::channel(8);
    let ticket = hub.join(promoted, tx, limit(5)).await.unwrap().unwrap();
    assert_eq!(ticket.users, [user(1)]);
    let (tx, _rx) = mpsc::channel(8);
    let unknown = hub.join(session(9), tx, limit(5)).await.unwrap();
    assert_eq!(unknown.unwrap_err(), JoinRefused::Unknown);
    assert_eq!(hub.sessions().await.unwrap(), [session(1)]);
}

/// A full state begun before a change of the rights is not sent after it: it
/// would show again what the change took away.
#[tokio::test]
async fn a_state_older_than_the_rights_is_not_sent() {
    let hub = hub().await;
    let (tx, mut rx) = mpsc::channel(8);
    hub.join(session(1), tx, limit(5)).await.unwrap().unwrap();
    // Anything recognizable stands for the state.
    let state = || {
        Some(ServerMessage::UserDisconnected {
            user_id: user(7).user_id,
        })
    };
    let begun = hub.rights_revision().await.unwrap();
    let members = [1, 2].map(|id| (id, Rank::Member));
    hub.follow(table_of(2, &members, Layout::default())).await;
    let late = hub.send_state(user(1).user_id, begun, state()).await;
    assert_eq!(late.unwrap(), StateSent::Outdated);
    assert!(rx.try_recv().is_err());

    let begun = hub.rights_revision().await.unwrap();
    let sent = hub.send_state(user(1).user_id, begun, state()).await;
    assert_eq!(sent.unwrap(), StateSent::Current);
    assert_eq!(rx.try_recv().ok(), state());
}

/// F40: a kick is judged when it takes place: an admin demoted just before
/// disconnects nobody.
#[tokio::test]
async fn a_demoted_admin_kicks_nobody() {
    let hub = hub().await;
    let (tx, _rx) = mpsc::channel(8);
    hub.join(session(1), tx, limit(5)).await.unwrap().unwrap();
    let (admin, target) = (user(2).user_id, user(1).user_id);
    let table =
        |revision, rank| table_of(revision, &[(1, Rank::Member), (2, rank)], Layout::default());
    hub.follow(table(2, Rank::Admin)).await;
    hub.follow(table(3, Rank::Member)).await;
    assert!(
        hub.kick(admin, (target, Met::NOWHERE))
            .await
            .unwrap()
            .is_err()
    );
    assert_eq!(hub.sessions().await.unwrap().len(), 1);
    hub.follow(table(4, Rank::Admin)).await;
    assert_eq!(
        hub.kick(admin, (target, Met::NOWHERE)).await.unwrap().ok(),
        Some(true)
    );
    assert_eq!(
        hub.kick(admin, (target, Met::NOWHERE)).await.unwrap().ok(),
        Some(false)
    );
}
