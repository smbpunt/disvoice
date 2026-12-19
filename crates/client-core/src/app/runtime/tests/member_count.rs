//! Number of members end to end, against a real server (F314): a first
//! arrival raises it for the others without reloading; an Invisible
//! member leaves the online count of the others, not the members.

use disvoice_protocol::Status;

use super::presence::choose;
use super::{Client, server, shown};
use crate::app::view::AppView;

/// « {n} en ligne · {m} membres » of the displayed server.
fn online(view: &AppView) -> Option<&str> {
    shown(view).map(|server| server.online.as_str())
}

/// F314, F286: alone, then Bob's first connection counted, then Bob
/// Invisible: no longer online for Alice, still a member.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_member_count_follows_a_first_arrival() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    alice.add_server(&server, "alice").await;
    alice
        .wait("alone", |view| {
            online(view) == Some("1 en ligne · 1 membre")
        })
        .await;
    let mut bob = Client::launch().await;
    bob.add_server(&server, "bob").await;
    alice
        .wait("bob counted", |view| {
            online(view) == Some("2 en ligne · 2 membres")
        })
        .await;
    choose(&bob, Status::Invisible);
    alice
        .wait("bob invisible", |view| {
            online(view) == Some("1 en ligne · 2 membres")
        })
        .await;
}
