//! Non-lus (F35, F56) : un nouveau venu n'a aucun non-lu, quel que soit le
//! réglage d'historique ; seuls les messages postés après son arrivée
//! comptent.

mod common;
mod policy_common;
mod support;

use common::{Client, config_with_admin, start_server};
use disvoice_protocol::{HistoryMode, UnreadCount};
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
        .set_channel_history(full, HistoryMode::Full)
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
    // L'historique complet reste lisible, sans compter comme non-lu.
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
    };
    assert_eq!(
        bob.welcome().server.unread,
        [count(since_join), count(full)]
    );
    server.shutdown().await;
}
