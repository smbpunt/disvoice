//! The engine publishes the very messages of the last screen while I type,
//! and draws them again when one arrives.

use std::sync::Arc;

use super::{Client, server, shown};
use crate::app::intent::{Field, Intent};
use crate::app::view::{AppView, MessageView};

fn messages(view: &AppView) -> Option<&Arc<[MessageView]>> {
    Some(&shown(view)?.chat()?.messages)
}

fn draft(view: &AppView) -> Option<&str> {
    Some(&shown(view)?.chat()?.composer.draft.text)
}

/// Sends `text`, and waits for `count` messages.
async fn post(alice: &mut Client, text: &str, count: usize) -> Arc<AppView> {
    alice.send(Intent::Edit(Field::Composer, text.into()));
    alice.send(Intent::SendDraft);
    alice
        .wait("the message", |view| {
            messages(view).is_some_and(|all| all.len() == count) && draft(view) == Some("")
        })
        .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn typing_publishes_the_same_messages() {
    let data = tempfile::tempdir().expect("folder");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    post(&mut alice, "un", 1).await;
    // Whatever the server still sends may draw the messages again between
    // two keys, never at each of them.
    let mut same = 0;
    let mut before = alice.views.borrow().clone();
    for text in ["a", "ab", "abc", "abcd", "abcde"] {
        alice.send(Intent::Edit(Field::Composer, text.into()));
        let after = alice
            .wait("the draft", |view| draft(view) == Some(text))
            .await;
        let (old, new) = (messages(&before), messages(&after));
        same += usize::from(Arc::ptr_eq(old.expect("a thread"), new.expect("a thread")));
        before = after;
    }
    assert!(same > 0, "the messages were drawn again at each key");
    post(&mut alice, "deux", 2).await;
    alice.shutdown().await;
    server.shutdown().await;
}
