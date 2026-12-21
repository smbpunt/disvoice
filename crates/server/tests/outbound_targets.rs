//! Outbound loads, targets and addresses (F402, F403, F405, and the "no
//! connection" part of F424): a refused link or address never reaches the
//! connector, which only ever receives checked addresses.

mod common;

use common::fake_net::FakeWorld;
use common::fake_site::Route;
use disvoice_server::outbound::{Deadline, OutboundError, Rules, TargetRefusal, VerifiedAddress};

/// A public address of the fake site (never contacted: the connector is fake).
const SITE: &str = "93.184.216.34";
const PAGE: usize = 1_000_000;

async fn load(world: &FakeWorld, link: &str, rules: &Rules) -> Result<Vec<u8>, OutboundError> {
    world.load(link, rules, PAGE).await
}

fn world() -> FakeWorld {
    let world = FakeWorld::new();
    world.resolver.set("site.example", &[SITE]);
    world
        .site
        .route("/", Route::page("text/html", "<title>ok</title>"));
    world
}

/// F402, F424: refused links open no connection, whatever the cause.
#[tokio::test]
async fn refused_links_open_no_connection() {
    let world = world();
    let refused = [
        ("ftp://site.example/", TargetRefusal::Scheme),
        ("file:///etc/passwd", TargetRefusal::Scheme),
        ("gopher://site.example/", TargetRefusal::Scheme),
        ("data:text/html,<title>x</title>", TargetRefusal::Scheme),
        ("javascript:alert(1)", TargetRefusal::Scheme),
        ("http://site.example:8080/", TargetRefusal::Port),
        ("https://site.example:80/", TargetRefusal::Port),
        ("http://site.example:443/", TargetRefusal::Port),
        ("http://a:b@site.example/", TargetRefusal::Credentials),
        ("http://a@site.example/", TargetRefusal::Credentials),
    ];
    for (link, cause) in refused {
        let result = load(&world, link, &Rules::none()).await;
        assert_eq!(result, Err(OutboundError::RefusedTarget(cause)), "{link}");
    }
    assert_eq!(world.net.connections(), 0);
    assert_eq!(world.resolver.total_calls(), 0);
}

/// F402: `http` on 80 and `https` on 443, port absent or written, load.
#[tokio::test]
async fn http_on_80_and_https_on_443_load() {
    let world = world();
    world
        .net
        .tls(SITE, world.authority.acceptor(&["site.example"]));
    for link in ["https://site.example/", "https://site.example:443/"] {
        let body = load(&world, link, &Rules::none()).await.unwrap();
        assert_eq!(body, b"<title>ok</title>", "{link}");
    }
    let plain = FakeWorld::new();
    plain.resolver.set("site.example", &[SITE]);
    plain.site.route("/", Route::page("text/html", "plain"));
    for link in ["http://site.example", "http://site.example:80/"] {
        assert_eq!(load(&plain, link, &Rules::none()).await.unwrap(), b"plain");
    }
    let sent: Vec<u16> = world
        .net
        .counts()
        .received
        .iter()
        .chain(plain.net.counts().received.iter())
        .map(|a| a.socket_addr().port())
        .collect();
    assert_eq!(sent, [443, 443, 80, 80]);
}

/// F403: a resolver that answers a public address then a private one (DNS
/// rebinding) is called once, and the connector gets the public address.
#[tokio::test]
async fn a_rebinding_name_is_resolved_once_and_connected_on_the_checked_address() {
    let world = FakeWorld::new();
    world
        .resolver
        .sequence("rebind.example", &[&[SITE], &["127.0.0.1"]]);
    world.site.route("/", Route::page("text/html", "ok"));
    let body = load(&world, "http://rebind.example/", &Rules::none()).await;
    assert_eq!(body.unwrap(), b"ok");
    assert_eq!(world.resolver.calls("rebind.example"), 1);
    let received: Vec<String> = world
        .net
        .counts()
        .received
        .iter()
        .map(|a| a.socket_addr().to_string())
        .collect();
    assert_eq!(received, [format!("{SITE}:80")]);
}

/// F403: a name with a public and a private address opens no connection;
/// so does a name without any address.
#[tokio::test]
async fn a_name_with_one_refused_address_is_refused_whole() {
    let world = FakeWorld::new();
    world.resolver.set("mixed.example", &[SITE, "10.0.0.7"]);
    world
        .resolver
        .set("mixed6.example", &["2a00:1450:4007::1", "fe80::1"]);
    world.resolver.set("empty.example", &[]);
    for link in ["http://mixed.example/", "https://mixed6.example/"] {
        let result = load(&world, link, &Rules::none()).await;
        assert_eq!(result, Err(OutboundError::RefusedAddress), "{link}");
    }
    let result = load(&world, "http://empty.example/", &Rules::none()).await;
    assert_eq!(result, Err(OutboundError::Resolution));
    let result = load(&world, "http://unknown.example/", &Rules::none()).await;
    assert_eq!(result, Err(OutboundError::Resolution));
    assert_eq!(world.net.connections(), 0);
}

/// F403: the connector receives a checked address, never a name: its only
/// argument is a `VerifiedAddress`, which only the rule of F405 builds.
#[tokio::test]
async fn the_connector_receives_checked_addresses_only() {
    let world = world();
    load(&world, "http://site.example/", &Rules::none())
        .await
        .unwrap();
    let received: Vec<VerifiedAddress> = world.net.counts().received;
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].ip().to_string(), SITE);
}

/// F403: the addresses are tried in order, the next one when the first
/// refuses; none answering fails without a library text.
#[tokio::test]
async fn the_next_checked_address_is_tried_when_one_refuses() {
    let world = world();
    world
        .resolver
        .set("two.example", &["151.101.1.69", "151.101.65.69"]);
    world.net.unreachable("151.101.1.69");
    let rules = Rules::none();
    let opened = world
        .outbound
        .open("http://two.example/", &rules, Deadline::start())
        .await
        .unwrap();
    assert_eq!(opened.host(), "two.example");
    assert_eq!(opened.addresses().len(), 2);
    let response = opened.send().await.unwrap();
    assert_eq!(response.address().ip().to_string(), "151.101.65.69");
    world.net.unreachable("151.101.65.69");
    let result = load(&world, "http://two.example/", &Rules::none()).await;
    assert_eq!(result, Err(OutboundError::Connection));
}

/// F398: a blocked host fails before any resolution.
#[tokio::test]
async fn a_blocked_domain_is_neither_resolved_nor_contacted() {
    let world = world();
    let rules = Rules::new(|host| host == "site.example", Vec::new());
    let result = load(&world, "http://SITE.example./", &rules).await;
    assert_eq!(result, Err(OutboundError::BlockedDomain));
    assert_eq!(world.resolver.total_calls(), 0);
    assert_eq!(world.net.connections(), 0);
}
