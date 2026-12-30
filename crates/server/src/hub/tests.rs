//! Session registry driven by its messages.

use super::*;
use crate::rights::HistoryFloor;
use disvoice_protocol::Nickname;

fn user(id: u64) -> OnlineUser {
    OnlineUser {
        user_id: UserId::new(id).unwrap(),
        nickname: Nickname::new(format!("user{id}")).unwrap(),
        role: Role::Member,
        status: disvoice_protocol::Status::Online,
        avatar: None,
    }
}

fn session(id: u64) -> OnlineSession {
    OnlineSession::new(user(id), HistoryFloor::default())
}

fn hub() -> HubHandle {
    spawn(&Layout::default(), Arc::new(crate::SystemClock)).0
}

fn limit(value: u32) -> MaxUsers {
    MaxUsers::new(value).unwrap()
}

#[tokio::test]
async fn join_broadcasts_and_respects_max_users() {
    let hub = hub();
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
        Ok(Err(ServerFull))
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
    assert!(matches!(refused, Ok(Err(ServerFull))));
    assert_eq!(hub.sessions().await.unwrap().len(), 3);
}

#[tokio::test]
async fn new_session_replaces_old_one() {
    let hub = hub();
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
    hub.set_role(user(1).user_id, Role::Admin).await.unwrap();
    let expected = ServerMessage::RoleChanged {
        user_id: user(1).user_id,
        role: Role::Admin,
    };
    assert_eq!(new_rx.recv().await, Some(expected));
    assert_ne!(old.serial, new.serial);
}

#[tokio::test]
async fn shutdown_disconnects_everyone() {
    let hub = hub();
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
