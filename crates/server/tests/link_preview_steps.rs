//! The limits hold for every step of a load, not only for its link (F421,
//! F422): a redirect and a thumbnail count in the domain they reach, a
//! closed domain is reached by neither, and a site that does not answer is
//! struck in its own domain.

mod common;
mod files_common;
mod preview_common;
mod raw_common;

use std::time::Duration;

use common::fake_site::Route;
use disvoice_protocol::PreviewContent;
use preview_common::{
    Previews, eventually, flood, log_buffer, members, no_preview, page_with_image, preview_lines,
    preview_of,
};

const QUIET: Duration = Duration::from_millis(800);

/// Connections asked so far to these addresses.
fn connections_to(previews: &Previews, addresses: &[String]) -> usize {
    let net = &previews.world.net;
    addresses.iter().map(|a| net.connections_to(a)).sum()
}

/// Ten links of ten domains that redirect to one slow domain: two
/// connections to it at once, the others wait.
#[tokio::test]
async fn redirects_to_one_domain_connect_two_at_once() {
    let previews = Previews::start("").await;
    let mut slow = Vec::new();
    for n in 0..10 {
        previews.host_at(
            &format!("link{n}.example"),
            &format!("93.184.230.{}", n + 1),
        );
        let address = format!("93.184.231.{}", n + 1);
        previews.host_at(&format!("s{n}.slow.example"), &address);
        slow.push(address);
        let target = format!("http://s{n}.slow.example/slow{n}");
        let site = &previews.world.site;
        site.route(&format!("/go{n}"), Route::redirect(&target));
        site.route(&format!("/slow{n}"), Route::Silent);
    }
    let mut senders = members(&previews, 2).await;
    flood(&previews, &mut senders, 10, |n| {
        format!("http://link{n}.example/go{n}")
    })
    .await;
    eventually(Duration::from_secs(5), || {
        connections_to(&previews, &slow) == 2
    })
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(connections_to(&previews, &slow), 2);
    previews.server.shutdown().await;
}

/// Ten pages of ten domains whose thumbnails are on one slow domain: two
/// thumbnails at once.
#[tokio::test]
async fn thumbnails_on_one_domain_connect_two_at_once() {
    let previews = Previews::start("").await;
    let mut slow = Vec::new();
    for n in 0..10 {
        previews.host_at(
            &format!("page{n}.example"),
            &format!("93.184.232.{}", n + 1),
        );
        let address = format!("93.184.233.{}", n + 1);
        previews.host_at(&format!("i{n}.images.example"), &address);
        slow.push(address);
        let image = format!("http://i{n}.images.example/image{n}");
        let site = &previews.world.site;
        let body = page_with_image("Page", &image);
        site.route(&format!("/page{n}"), Route::page("text/html", body));
        site.route(&format!("/image{n}"), Route::Silent);
    }
    let mut senders = members(&previews, 2).await;
    flood(&previews, &mut senders, 10, |n| {
        format!("http://page{n}.example/page{n}")
    })
    .await;
    eventually(Duration::from_secs(5), || {
        connections_to(&previews, &slow) == 2
    })
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(connections_to(&previews, &slow), 2);
    previews.server.shutdown().await;
}

/// A domain closed after 3 failures is reached neither by a redirect nor by
/// a thumbnail for 5 minutes: no connection; then it is again.
#[tokio::test]
async fn a_closed_domain_is_reached_by_no_step() {
    let previews = Previews::start("").await;
    let down = "93.184.234.1";
    for name in ["a", "b", "c", "d", "e"] {
        previews.host_at(&format!("{name}.down.example"), down);
    }
    previews.world.net.unreachable(down);
    previews.host_at("news.example", "93.184.234.2");
    let site = &previews.world.site;
    site.route("/moved", Route::redirect("http://d.down.example/"));
    let body = page_with_image("Page", "http://e.down.example/image.png");
    site.route("/page", Route::page("text/html", body));
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    for name in ["a", "b", "c"] {
        let text = format!("http://{name}.down.example/");
        alice.send(general, Some(&text), &[]).await.unwrap();
        previews.clock.advance_seconds(30);
    }
    no_preview(&mut alice, QUIET).await;
    let net = &previews.world.net;
    assert_eq!(net.connections_to(down), 3);
    alice
        .send(general, Some("http://news.example/moved"), &[])
        .await
        .unwrap();
    no_preview(&mut alice, QUIET).await;
    let sent = alice
        .send(general, Some("http://news.example/page"), &[])
        .await
        .unwrap();
    let preview = preview_of(&mut alice, sent.id).await;
    let PreviewContent::Page { thumbnail, .. } = preview.content() else {
        panic!("a page");
    };
    assert_eq!(*thumbnail, None);
    assert_eq!(net.connections_to(down), 3, "closed: no connection");
    previews.clock.advance_seconds(5 * 60 + 30);
    alice
        .send(general, Some("http://news.example/moved"), &[])
        .await
        .unwrap();
    no_preview(&mut alice, QUIET).await;
    assert_eq!(net.connections_to(down), 4, "open again");
    previews.server.shutdown().await;
}

/// Three thumbnails that reach their deadline close the domain of the
/// thumbnails, not the domain of the pages: a fourth page of that domain
/// still loads, its thumbnail is not asked.
#[tokio::test]
async fn a_slow_thumbnail_strikes_its_own_domain() {
    log_buffer();
    let previews = Previews::start("").await;
    let thumbs = "93.184.235.1";
    let mut pages = Vec::new();
    for n in 0..4 {
        let host = format!("p{n}.pages.example");
        previews.host_at(&host, &format!("93.184.235.{}", n + 10));
        previews.host_at(&format!("t{n}.thumbs.example"), thumbs);
        let image = format!("http://t{n}.thumbs.example/thumb{n}");
        let site = &previews.world.site;
        let body = page_with_image("Page", &image);
        site.route(&format!("/p{n}"), Route::page("text/html", body));
        site.route(&format!("/thumb{n}"), Route::Silent);
        pages.push(host);
    }
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    // Each thumbnail passes its deadline: past a limit of F390, the whole
    // preview goes. Two at once on the domain of the thumbnails, then the
    // third, so that each one reaches the site.
    let before = preview_lines().len();
    let failed = |count: usize| {
        move || {
            let lines = preview_lines();
            let failed = lines[before..].iter();
            failed
                .filter(|line| line.contains("pages.example, cause deadline"))
                .count()
                == count
        }
    };
    for (n, host) in pages.iter().enumerate().take(3) {
        let text = format!("http://{host}/p{n}");
        alice.send(general, Some(&text), &[]).await.unwrap();
        if n == 1 {
            eventually(Duration::from_secs(20), failed(2)).await;
        }
    }
    eventually(Duration::from_secs(20), failed(3)).await;
    let net = &previews.world.net;
    assert_eq!(net.connections_to(thumbs), 3);
    let sent = alice
        .send(general, Some("http://p3.pages.example/p3"), &[])
        .await
        .unwrap();
    let preview = preview_of(&mut alice, sent.id).await;
    let PreviewContent::Page { thumbnail, .. } = preview.content() else {
        panic!("a page");
    };
    assert_eq!(*thumbnail, None);
    assert_eq!(net.connections_to(thumbs), 3, "thumbnail domain closed");
    previews.server.shutdown().await;
}

/// A page whose thumbnail is on the same domain still loads it: moving from
/// a step to the next frees the place it held.
#[tokio::test]
async fn a_load_moves_from_step_to_step() {
    let previews = Previews::start("").await;
    previews.host_at("news.example", "93.184.236.1");
    let site = &previews.world.site;
    site.route("/old", Route::redirect("/new"));
    site.route(
        "/new",
        Route::page("text/html", page_with_image("Nouvelle", "/image.png")),
    );
    site.route(
        "/image.png",
        Route::page("image/png", preview_common::png()),
    );
    let mut alice = previews.member("alice").await;
    let general = alice.channel("général");
    let sent = alice
        .send(general, Some("http://news.example/old"), &[])
        .await
        .unwrap();
    let preview = preview_of(&mut alice, sent.id).await;
    let PreviewContent::Page { thumbnail, .. } = preview.content() else {
        panic!("a page");
    };
    assert!(thumbnail.is_some());
    assert_eq!(previews.paths(), ["/old", "/new", "/image.png"]);
    previews.server.shutdown().await;
}
