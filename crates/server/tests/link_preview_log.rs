//! What the server logs of a preview (F425): one line per preview added or
//! not, its cause from a closed list, the message, and the host for a
//! channel only; never a path, a parameter, a title nor a byte of the page.
//! For a conversation, neither the address nor the host (F330). The log of
//! this binary is captured whole, at every level; the lines of the
//! server's crates are checked (the WebSocket library dumps the frames at
//! the `trace` level, which the server leaves off by default).

mod common;
mod direct_common;
mod files_common;
mod preview_common;
mod raw_common;

use std::time::Duration;

use common::fake_site::Route;
use direct_common::direct_with;
use preview_common::{Previews, eventually, lines_of, log_buffer, page};

const TITLE: &str = "Titre-Secret-42";
const PATH: &str = "chemin-secret-42";
const PARAMETER: &str = "jeton-secret-42";

/// The lines of the server's crates in the captured log.
fn server_log() -> Vec<String> {
    let buffer = log_buffer();
    let bytes = buffer.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let ours = text.lines().filter(|line| line.contains(" disvoice_"));
    ours.map(str::to_owned).collect()
}

/// A success and a failure (certificate of another name), in a channel
/// then in a conversation: one line each, with the host in the channel
/// only, and nothing of the link but its host anywhere in the log.
#[tokio::test]
async fn the_log_tells_the_cause_and_the_host_of_channels_only() {
    log_buffer();
    let previews = Previews::start("").await;
    let world = &previews.world;
    previews.host_at("news.example", "93.184.220.1");
    previews.host_at("cert.example", "93.184.220.2");
    previews.host_at("private-news.example", "93.184.220.3");
    previews.host_at("private-cert.example", "93.184.220.4");
    for address in ["93.184.220.2", "93.184.220.4"] {
        world
            .net
            .tls(address, world.authority.acceptor(&["other.example"]));
    }
    let path = format!("/{PATH}?q={PARAMETER}");
    world
        .site
        .route(&path, Route::page("text/html", page(TITLE, "")));
    let mut alice = previews.member("alice").await;
    let bob = previews.member("bob").await;
    let general = alice.channel("général");
    let conversation = direct_with(&mut alice, bob.user_id).await;
    let mut ids = Vec::new();
    for (place, host) in [
        (general, "news.example"),
        (general, "cert.example"),
        (conversation, "private-news.example"),
        (conversation, "private-cert.example"),
    ] {
        let scheme = if host.ends_with("cert.example") {
            "https"
        } else {
            "http"
        };
        let text = format!("{scheme}://{host}{path}");
        let sent = alice.send(place, Some(&text), &[]).await.unwrap();
        ids.push(sent.id);
    }
    let all_logged = || ids.iter().all(|id| lines_of(*id).len() == 1);
    eventually(Duration::from_secs(10), all_logged).await;
    let line = |n: usize| lines_of(ids[n]).remove(0);
    let ending = |n: usize, text: &str| {
        let found = line(n);
        assert!(found.ends_with(text), "{found}");
    };
    ending(
        0,
        &format!("message {}, host news.example, loaded", ids[0].get()),
    );
    ending(
        1,
        &format!("message {}, host cert.example, cause tls", ids[1].get()),
    );
    ending(2, &format!("message {}, host -, loaded", ids[2].get()));
    ending(3, &format!("message {}, host -, cause tls", ids[3].get()));
    assert!(line(0).contains("link preview added"));
    assert!(line(1).contains("link preview failed"));
    previews.server.shutdown().await;
    let log = server_log();
    assert!(log.len() > 4);
    for secret in [TITLE, PATH, PARAMETER, "private-news", "private-cert"] {
        let found: Vec<&String> = log.iter().filter(|l| l.contains(secret)).collect();
        assert!(found.is_empty(), "{secret} in the log: {found:#?}");
    }
}
