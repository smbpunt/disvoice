//! Unread counts (F35, F56): a newcomer has no unread, whatever the
//! history setting; only the messages posted after their arrival
//! count.

mod common;
mod policy_common;
mod support;

use common::{Client, config_with_admin, start_server};
use disvoice_protocol::{HistoryMode, SettingValue, UnreadCount};
use policy_common::{channel_named, post};

const CHANNELS: &str = "[[channels]]\nname = \"depuis\"\ntype = \"text\"\n\
                        [[channels]]\nname = \"complet\"\ntype = \"text\"\n";

#[tokio::test]
async fn a_newcomer_has_no_unread_whatever_the_setting() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let (since_join, full) = (
        channel_named(&chief, "depuis"),
        channel_named(&chief, "complet"),
    );
    chief
        .set_channel_setting(
            full,
            SettingValue::History {
                history: HistoryMode::Full,
            },
        )
        .await
        .unwrap();
    for index in 0..5 {
        post(&mut chief, since_join, &format!("ancien {index}")).await;
        post(&mut chief, full, &format!("ancien {index}")).await;
    }

    let bob_client = Client::new();
    let mut bob = bob_client
        .connect(server.local_addr(), "bob", None)
        .await
        .unwrap();
    assert_eq!(bob.welcome().server.unread, []);
    // The full history stays readable, without counting as unread.
    let page = bob.fetch_history(full, None).await.unwrap();
    assert_eq!(page.messages.len(), 5);
    bob.close().await.unwrap();

    post(&mut chief, since_join, "nouveau").await;
    post(&mut chief, full, "nouveau").await;
    let bob = bob_client
        .connect(server.local_addr(), "bob", None)
        .await
        .unwrap();
    let count = |channel_id| UnreadCount {
        mentions: 0,
        channel_id,
        count: 1,
        everyone_mentions: 0,
        replies: 0,
    };
    assert_eq!(
        bob.welcome().server.unread,
        [count(since_join), count(full)]
    );
    server.shutdown().await;
}

/// F152: unread counts count `@nickname` and `@tous` mentions apart,
/// in the `welcome` snapshot as in that of `view_refreshed`.
#[tokio::test]
async fn personal_and_everyone_mentions_are_counted_apart() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let channel = channel_named(&chief, "depuis");
    let bob_client = Client::new();
    let bob = bob_client
        .connect(server.local_addr(), "bob", None)
        .await
        .unwrap();
    let bob_id = bob.welcome().user_id;
    bob.close().await.unwrap();

    post(&mut chief, channel, "@tous réunion").await;
    post(&mut chief, channel, "@bob tu viens ?").await;
    post(&mut chief, channel, "@bob et @tous").await;
    post(&mut chief, channel, "sans mention").await;
    // "@bob and @tous" from an admin: `@tous` prevails, never both.
    let expected = UnreadCount {
        channel_id: channel,
        count: 4,
        mentions: 1,
        everyone_mentions: 2,
        replies: 0,
    };
    let mut bob = bob_client
        .connect(server.local_addr(), "bob", None)
        .await
        .unwrap();
    assert_eq!(bob.welcome().server.unread, [expected]);

    chief
        .set_role(bob_id, disvoice_client_core::Role::Admin)
        .await
        .unwrap();
    let received = policy_common::collect_until(&mut bob, |message| {
        matches!(
            message,
            disvoice_protocol::ServerMessage::ViewRefreshed { .. }
        )
    })
    .await;
    let Some(disvoice_protocol::ServerMessage::ViewRefreshed { server: view }) = received.last()
    else {
        unreachable!("filtered by collect_until")
    };
    assert_eq!(view.unread, [expected]);
    server.shutdown().await;
}
