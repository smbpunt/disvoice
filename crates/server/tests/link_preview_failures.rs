//! A failure says nothing (F424): whatever its cause (refused address,
//! blocked domain, unknown name, closed port, slow site, error status,
//! certificate, heavy or untitled page, refused or unreadable picture,
//! member rate), every client, the author included, receives exactly what
//! a message without link brings.
//! The causes are read in the server's log (F425) only to know that each
//! load is over.

mod common;
mod files_common;
mod preview_common;
mod raw_common;

use std::time::Duration;

use common::fake_site::Route;
use disvoice_protocol::{FeatureState, ServerMessage};
use files_common::Session;
use preview_common::{Previews, eventually, log_buffer, page, preview_lines, preview_of, received};

/// The `type` of each message, in order.
fn kinds(messages: &[ServerMessage]) -> Vec<String> {
    messages
        .iter()
        .map(|message| {
            let value = serde_json::to_value(message).unwrap();
            value["type"].as_str().unwrap_or("?").to_owned()
        })
        .collect()
}

/// The failing links of the test, and the cause the log gives each.
const CASES: [(&str, &str); 12] = [
    ("http://private.fail.example/", "refused_address"),
    ("http://unknown.fail.example/", "resolution"),
    ("http://closed.fail.example/", "connection"),
    ("http://slow.fail.example/", "deadline"),
    ("http://error.fail.example/error", "status"),
    ("https://cert.fail.example/", "tls"),
    ("http://heavy.fail.example/heavy", "too_large"),
    ("http://untitled.fail.example/untitled", "no_card"),
    (
        "http://broken.fail.example/broken.png",
        "picture_unreadable",
    ),
    ("http://huge.fail.example/huge.png", "picture_size"),
    ("http://blocked.fail.example/", "blocked"),
    ("http://rate.fail.example/", "member_rate"),
];

/// A GIF of a few bytes that announces 30,000 × 30,000 pixels: an image
/// refused on its header (F412), served as `image/png`.
fn huge_gif() -> Vec<u8> {
    let side = 30_000u16.to_le_bytes();
    let mut out = b"GIF89a".to_vec();
    out.extend_from_slice(&side);
    out.extend_from_slice(&side);
    out.extend_from_slice(&[0x80, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0x2C, 0, 0, 0, 0]);
    out.extend_from_slice(&side);
    out.extend_from_slice(&side);
    out.extend_from_slice(&[0, 2, 2, 0x4C, 0x01, 0, 0x3B]);
    out
}

fn failing_world(previews: &Previews) {
    let world = &previews.world;
    previews.host_at("private.fail.example", "10.0.0.5");
    previews.host_at("closed.fail.example", "93.184.210.1");
    world.net.unreachable("93.184.210.1");
    previews.host_at("slow.fail.example", "93.184.210.2");
    previews.host_at("error.fail.example", "93.184.210.3");
    previews.host_at("cert.fail.example", "93.184.210.4");
    let other_name = world.authority.acceptor(&["other.example"]);
    world.net.tls("93.184.210.4", other_name);
    previews.host_at("heavy.fail.example", "93.184.210.5");
    previews.host_at("untitled.fail.example", "93.184.210.6");
    previews.host_at("broken.fail.example", "93.184.210.7");
    previews.host_at("huge.fail.example", "93.184.210.10");
    previews.host_at("blocked.fail.example", "93.184.210.11");
    previews.host_at("rate.fail.example", "93.184.210.8");
    previews.host_at("good.example", "93.184.210.9");
    let site = &world.site;
    site.route("/", Route::Silent);
    let mut heavy = page("Lourde", "").into_bytes();
    heavy.resize(1024 * 1024 + 1, b' ');
    site.route("/heavy", Route::page("text/html", heavy));
    site.route(
        "/untitled",
        Route::page("text/html", "<html><head></head><body>rien</body></html>"),
    );
    let mut broken = preview_common::png();
    broken.truncate(broken.len() / 2);
    site.route("/broken.png", Route::page("image/png", broken));
    site.route("/huge.png", Route::page("image/png", huge_gif()));
    site.route("/error", Route::status(500));
    for n in 0..5 {
        site.route(
            &format!("/good{n}"),
            Route::page("text/html", page("Bon", "")),
        );
    }
}

/// Each cause of failure gives the author and another reader the same
/// messages as a message without link: nothing more.
#[tokio::test]
async fn a_failure_brings_what_a_message_without_link_brings() {
    log_buffer();
    let previews = Previews::start("").await;
    failing_world(&previews);
    let blocked = ["blocked.fail.example"];
    previews.set(FeatureState::Enabled, &[], &blocked).await;
    let mut bob = previews.member("bob").await;
    let mut authors: Vec<Session> = Vec::new();
    for n in 0..CASES.len() {
        authors.push(previews.member(&format!("auteur{n}")).await);
    }
    let general = bob.channel("général");
    // The author of the last case has used its 5 loads of the minute.
    let rate = authors.last_mut().unwrap();
    for n in 0..5 {
        let text = format!("http://good.example/good{n}");
        let sent = rate.send(general, Some(&text), &[]).await.unwrap();
        preview_of(rate, sent.id).await;
    }
    received(&mut bob, Duration::from_millis(300)).await;
    for author in &mut authors {
        received(author, Duration::from_millis(50)).await;
    }
    // Baseline: a message without link.
    authors[0]
        .send(general, Some("sans lien"), &[])
        .await
        .unwrap();
    let reader_plain = kinds(&received(&mut bob, Duration::from_millis(300)).await);
    assert!(
        reader_plain.contains(&"message_created".to_owned()),
        "{reader_plain:?}"
    );
    let before = preview_lines().len();
    for ((link, _), author) in CASES.iter().zip(authors.iter_mut()) {
        author.send(general, Some(link), &[]).await.unwrap();
    }
    let ended = || {
        let lines = preview_lines();
        CASES.iter().all(|(link, cause)| {
            let host = link.split('/').nth(2).unwrap();
            let wanted = format!("host {host}, cause {cause}");
            lines[before..].iter().any(|line| line.contains(&wanted))
        })
    };
    eventually(Duration::from_secs(15), ended).await;
    let reader = kinds(&received(&mut bob, Duration::from_millis(300)).await);
    let expected: Vec<String> = (0..CASES.len())
        .flat_map(|_| reader_plain.clone())
        .collect();
    assert_eq!(reader, expected);
    for author in &mut authors {
        let after = kinds(&received(author, Duration::from_millis(100)).await);
        let told = |kind: &String| kind.starts_with("link_preview") || kind == "error";
        assert!(!after.iter().any(told), "{after:?}");
    }
    previews.server.shutdown().await;
}
