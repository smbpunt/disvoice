//! The limits of the loads (F420, F421, F422) and the server that keeps
//! answering while pictures are decoded (F414), against a real server, its
//! clock in hand.

mod common;
mod direct_common;
mod files_common;
mod preview_common;
mod raw_common;

use std::time::{Duration, Instant};

use common::Client;
use common::fake_site::Route;
use direct_common::direct_with;
use disvoice_protocol::{ClientMessage, ServerMessage};
use files_common::Session;
use preview_common::{
    Previews, SITE_ADDRESS, STUCK, eventually, flood, is_preview_of, members, no_preview, page,
    picture, preview_lines, preview_of,
};

const QUIET: Duration = Duration::from_millis(800);

/// F420: a member triggers 5 loads a minute; the sixth message goes out
/// without preview and without any word; a reused preview does not count;
/// a minute later, loads come back.
#[tokio::test]
async fn a_member_triggers_five_loads_a_minute() {
    let previews = Previews::start("").await;
    previews.site("news.example");
    for n in 0..8 {
        let path = format!("/a{n}");
        previews
            .world
            .site
            .route(&path, Route::page("text/html", page("Article", "")));
    }
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let mut bob = previews.member("bob").await;
    let first = bob
        .send(general, Some("http://news.example/a7"), &[])
        .await
        .unwrap();
    preview_of(&mut bob, first.id).await;
    for n in 0..5 {
        let text = format!("http://news.example/a{n}");
        let sent = alice.send(general, Some(&text), &[]).await.unwrap();
        preview_of(&mut alice, sent.id).await;
    }
    let refused = alice
        .send(general, Some("http://news.example/a5"), &[])
        .await
        .unwrap();
    assert_eq!(refused.link_preview, None);
    no_preview(&mut alice, QUIET).await;
    let reused = alice
        .send(general, Some("http://news.example/a7"), &[])
        .await
        .unwrap();
    preview_of(&mut alice, reused.id).await;
    assert_eq!(previews.requests(), 6);
    previews.clock.advance_seconds(60);
    let later = alice
        .send(general, Some("http://news.example/a6"), &[])
        .await
        .unwrap();
    preview_of(&mut alice, later.id).await;
    assert_eq!(previews.requests(), 7);
    previews.server.shutdown().await;
}

/// `session` posts the links `/a{n}` in `channel`, each loaded.
async fn loads(
    session: &mut Session,
    channel: disvoice_protocol::ChannelId,
    numbers: std::ops::Range<usize>,
) {
    for n in numbers {
        let text = format!("http://news.example/a{n}");
        let sent = session.send(channel, Some(&text), &[]).await.unwrap();
        preview_of(session, sent.id).await;
    }
}

/// `session` posts `/a{n}` over the rate: the message goes out, without
/// preview.
async fn over_the_rate(session: &mut Session, channel: disvoice_protocol::ChannelId, n: usize) {
    let text = format!("http://news.example/a{n}");
    let sent = session.send(channel, Some(&text), &[]).await.unwrap();
    assert_eq!(sent.link_preview, None);
    no_preview(session, QUIET).await;
}

/// F420: the rate follows the member, not the session nor the place: 3
/// loads from a session in a channel, then 2 from a new session of the
/// same member in a direct message, use the 5 of the minute; the sixth,
/// in either place, has no preview and goes out normally.
#[tokio::test]
async fn the_rate_follows_the_member_across_sessions_and_places() {
    let previews = Previews::start("").await;
    previews.site("news.example");
    for n in 0..7 {
        let path = format!("/a{n}");
        previews
            .world
            .site
            .route(&path, Route::page("text/html", page("Article", "")));
    }
    let server = previews.server.local_addr();
    let alice = Client::new();
    let bob = previews.member("bob").await;
    let mut first = Session::open(server, &alice, "alice").await;
    let general = first.channel("général");
    loads(&mut first, general, 0..3).await;
    drop(first);
    let mut second = Session::open(server, &alice, "alice").await;
    let place = direct_with(&mut second, bob.user_id).await;
    loads(&mut second, place, 3..5).await;
    over_the_rate(&mut second, general, 5).await;
    over_the_rate(&mut second, place, 6).await;
    assert_eq!(previews.requests(), 5);
    previews.server.shutdown().await;
}

/// F422: a failed link is not loaded again for 5 minutes; a domain that
/// failed 3 times (connection) in 5 minutes is no longer contacted for 5
/// minutes, under any of its names.
#[tokio::test]
async fn failed_links_and_domains_rest_five_minutes() {
    let previews = Previews::start("").await;
    previews.site("news.example");
    previews.world.site.route("/gone", Route::status(404));
    let down = "93.184.216.90";
    for name in [
        "a.down.example",
        "b.down.example",
        "c.down.example",
        "d.down.example",
    ] {
        previews.host_at(name, down);
    }
    previews.world.net.unreachable(down);
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let gone = Some("http://news.example/gone");
    alice.send(general, gone, &[]).await.unwrap();
    no_preview(&mut alice, QUIET).await;
    previews.clock.advance_seconds(4 * 60 + 59);
    alice.send(general, gone, &[]).await.unwrap();
    no_preview(&mut alice, QUIET).await;
    assert_eq!(previews.requests(), 1, "not loaded again within 5 minutes");
    previews.clock.advance_seconds(1);
    alice.send(general, gone, &[]).await.unwrap();
    no_preview(&mut alice, QUIET).await;
    assert_eq!(previews.requests(), 2, "loaded again after 5 minutes");
    let net = &previews.world.net;
    for name in ["a", "b", "c"] {
        let text = format!("http://{name}.down.example/");
        alice.send(general, Some(&text), &[]).await.unwrap();
        previews.clock.advance_seconds(30);
    }
    no_preview(&mut alice, QUIET).await;
    assert_eq!(net.connections_to(down), 3);
    alice
        .send(general, Some("http://d.down.example/"), &[])
        .await
        .unwrap();
    no_preview(&mut alice, QUIET).await;
    assert_eq!(net.connections_to(down), 3, "domain closed");
    previews.clock.advance_seconds(5 * 60 + 30);
    alice
        .send(general, Some("http://d.down.example/"), &[])
        .await
        .unwrap();
    no_preview(&mut alice, QUIET).await;
    assert_eq!(net.connections_to(down), 4, "domain open again");
    previews.server.shutdown().await;
}

/// F421: 200 demands to 200 slow sites: 4 loads at once, 32 waiting, the
/// 164 others abandoned without connection; meanwhile a message goes from
/// one client to another in the usual delay; the stop of the server does
/// not wait for the loads.
#[tokio::test]
async fn two_hundred_demands_keep_four_loads_and_thirty_two_waiting() {
    let previews = Previews::start("").await;
    for n in 0..200 {
        let address = format!("93.184.{}.{}", 100 + n / 200, n % 200 + 1);
        previews.host_at(&format!("flood{n}.example"), &address);
    }
    previews.world.site.route("/", Route::Silent);
    let before = preview_lines().len();
    let mut senders = members(&previews, 5).await;
    flood(&previews, &mut senders, 200, |n| {
        format!("http://flood{n}.example/")
    })
    .await;
    let full = || {
        let lines = preview_lines();
        let mine = lines[before..].iter();
        mine.filter(|line| line.contains("flood") && line.contains("cause queue_full"))
            .count()
    };
    eventually(Duration::from_secs(5), || full() == 164).await;
    let counts = previews.world.net.counts();
    assert_eq!(counts.received.len(), 4);
    assert_eq!(counts.max_live, 4);
    let mut bob = previews.member("bob").await;
    let mut carol = previews.member("carol").await;
    let general = bob.channel("général");
    let started = Instant::now();
    let sent = bob.send(general, Some("bonjour"), &[]).await.unwrap();
    carol
        .wait_for(
            |m| matches!(m, ServerMessage::MessageCreated { message } if message.id == sent.id),
        )
        .await;
    assert!(started.elapsed() < Duration::from_millis(500));
    let stopping = Instant::now();
    previews.server.shutdown().await;
    assert!(stopping.elapsed() < Duration::from_secs(3), "stop waits");
    assert_eq!(previews.world.net.connections(), 4);
    let closed = || previews.world.net.counts().live == 0;
    eventually(Duration::from_secs(2), closed).await;
}

/// F421: 10 sub-domains of one domain are loaded 2 at once; 10 domains on
/// one address too.
#[tokio::test]
async fn two_loads_at_once_by_domain_and_by_address() {
    let previews = Previews::start("").await;
    for n in 0..10 {
        let address = format!("93.184.200.{}", n + 1);
        previews.host_at(&format!("s{n}.shared.example"), &address);
        previews.host_at(&format!("same{n}.example"), "93.184.201.1");
    }
    previews.world.site.route("/", Route::Silent);
    let mut senders = members(&previews, 2).await;
    flood(&previews, &mut senders, 10, |n| {
        format!("http://s{n}.shared.example/")
    })
    .await;
    let net = &previews.world.net;
    eventually(Duration::from_secs(5), || net.connections() == 2).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(net.connections(), 2, "2 by domain");
    flood(&previews, &mut senders, 10, |n| {
        format!("http://same{n}.example/")
    })
    .await;
    eventually(Duration::from_secs(5), || net.connections() == 4).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let counts = net.counts();
    assert_eq!(counts.received.len(), 4);
    assert_eq!(counts.max_live_by_address, 2, "2 by address");
    previews.server.shutdown().await;
}

/// F414: while a picture is decoded, the server goes on answering: ten
/// requests at least before its preview comes, none of which waits for a good
/// part of the decode. The decode is the yardstick, not a delay in
/// milliseconds: a loaded machine slows both down alike.
#[tokio::test]
async fn the_server_answers_during_a_decode() {
    let previews = Previews::start("").await;
    previews.site("pics.example");
    let large = picture(1000, 1000, image::ImageFormat::Jpeg);
    let site = &previews.world.site;
    site.route("/large", Route::page("image/jpeg", large));
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let sent = alice
        .send(general, Some("http://pics.example/large"), &[])
        .await
        .unwrap();
    eventually(Duration::from_secs(5), || site.requests().len() == 1).await;
    let decoding = Instant::now();
    let (mut answers, mut slowest) = (0, Duration::ZERO);
    loop {
        let started = Instant::now();
        let request = ClientMessage::FetchPins {
            channel_id: general,
            before: None,
        };
        let (answer, before) = alice.ask(request).await;
        answer.unwrap();
        slowest = slowest.max(started.elapsed());
        if before.iter().any(|m| is_preview_of(m, sent.id)) {
            break;
        }
        answers += 1;
        assert!(decoding.elapsed() < STUCK, "no preview");
        // Then slower: past its burst of 50, a session gets 10 answers a second.
        let pause = if answers < 20 { 10 } else { 150 };
        tokio::time::sleep(Duration::from_millis(pause)).await;
    }
    let decoding = decoding.elapsed();
    assert!(answers >= 10, "{answers} answers in {decoding:?}");
    assert!(slowest < decoding / 4, "{slowest:?} of {decoding:?}");
    assert_eq!(previews.world.net.connections_to(SITE_ADDRESS), 1);
    previews.server.shutdown().await;
}
