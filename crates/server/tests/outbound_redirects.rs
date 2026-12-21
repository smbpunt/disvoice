//! Redirects followed by hand (F404, F402 for a redirect) and the exact
//! headers of an outbound request (F406).

mod common;

use common::fake_net::FakeWorld;
use common::fake_site::Route;
use disvoice_server::outbound::{Deadline, OutboundError, Rules, Step, TargetRefusal};

const SITE: &str = "93.184.216.34";

fn world() -> FakeWorld {
    let world = FakeWorld::new();
    world.resolver.set("site.example", &[SITE]);
    world.site.route("/ok", Route::page("text/html", "final"));
    world
}

async fn load(world: &FakeWorld, link: &str, rules: &Rules) -> Result<Vec<u8>, OutboundError> {
    world.load(link, rules, 1_000_000).await
}

/// F404: three redirects arrive; the final address is the last one.
#[tokio::test]
async fn three_redirects_arrive() {
    let world = world();
    world.site.route("/r1", Route::redirect("/r2"));
    world
        .site
        .route("/r2", Route::redirect("http://site.example/r3"));
    world.site.route("/r3", Route::redirect("/ok?x=1"));
    world
        .site
        .route("/ok?x=1", Route::page("text/html", "final"));
    let response = world
        .outbound
        .fetch("http://site.example/r1", &Rules::none(), Deadline::start())
        .await
        .unwrap();
    assert_eq!(response.final_url().as_str(), "http://site.example/ok?x=1");
    assert_eq!(response.read_to_end(100).await.unwrap(), b"final");
    assert_eq!(world.resolver.calls("site.example"), 4);
    assert_eq!(world.net.connections(), 4);
}

/// F404: a fourth redirect fails, without contacting its target; a loop
/// of redirects stops at the fourth.
#[tokio::test]
async fn a_fourth_redirect_fails_and_a_loop_stops() {
    let chain = world();
    for (from, to) in [
        ("/r1", "/r2"),
        ("/r2", "/r3"),
        ("/r3", "/r4"),
        ("/r4", "/ok"),
    ] {
        chain.site.route(from, Route::redirect(to));
    }
    let result = load(&chain, "http://site.example/r1", &Rules::none()).await;
    assert_eq!(result, Err(OutboundError::Redirects));
    assert_eq!(chain.net.connections(), 4);
    let paths: Vec<String> = chain.site.requests().into_iter().map(|r| r.path).collect();
    assert_eq!(paths, ["/r1", "/r2", "/r3", "/r4"]);

    let looping = world();
    looping.site.route("/loop", Route::redirect("/loop"));
    let result = load(&looping, "http://site.example/loop", &Rules::none()).await;
    assert_eq!(result, Err(OutboundError::Redirects));
    assert_eq!(looping.net.connections(), 4);
}

/// F404, F402, F424: a redirect from a public site to a refused target
/// opens no connection towards it.
#[tokio::test]
async fn a_redirect_to_a_refused_target_opens_no_connection() {
    let world = world();
    world.resolver.set("private.example", &["10.0.0.5"]);
    let cases = [
        ("http://127.0.0.1/", OutboundError::RefusedAddress),
        (
            "http://169.254.169.254/latest/meta-data/",
            OutboundError::RefusedAddress,
        ),
        ("http://2130706433/", OutboundError::RefusedAddress),
        ("http://private.example/", OutboundError::RefusedAddress),
        (
            "http://site.example:8080/",
            OutboundError::RefusedTarget(TargetRefusal::Port),
        ),
        (
            "https://site.example:80/",
            OutboundError::RefusedTarget(TargetRefusal::Port),
        ),
        (
            "http://site.example:443/",
            OutboundError::RefusedTarget(TargetRefusal::Port),
        ),
        (
            "file:///etc/passwd",
            OutboundError::RefusedTarget(TargetRefusal::Scheme),
        ),
        (
            "ftp://site.example/",
            OutboundError::RefusedTarget(TargetRefusal::Scheme),
        ),
        (
            "gopher://site.example/",
            OutboundError::RefusedTarget(TargetRefusal::Scheme),
        ),
        (
            "data:text/html,x",
            OutboundError::RefusedTarget(TargetRefusal::Scheme),
        ),
        (
            "javascript:alert(1)",
            OutboundError::RefusedTarget(TargetRefusal::Scheme),
        ),
        (
            "http://a:b@site.example/",
            OutboundError::RefusedTarget(TargetRefusal::Credentials),
        ),
        (
            "http://a@site.example/",
            OutboundError::RefusedTarget(TargetRefusal::Credentials),
        ),
    ];
    for (i, (location, error)) in cases.iter().enumerate() {
        let path = format!("/to{i}");
        world.site.route(&path, Route::redirect(location));
        let link = format!("http://site.example{path}");
        assert_eq!(
            load(&world, &link, &Rules::none()).await,
            Err(*error),
            "{location}"
        );
    }
    assert_eq!(world.net.connections(), cases.len());
    assert_eq!(world.net.connections_to(SITE), cases.len());
    assert_eq!(world.resolver.calls("private.example"), 1);
}

/// F404, F398: a redirect to a blocked domain fails, unresolved.
#[tokio::test]
async fn a_redirect_to_a_blocked_domain_fails() {
    let world = world();
    world.resolver.set("tracker.example", &["151.101.1.69"]);
    world
        .site
        .route("/out", Route::redirect("https://ads.tracker.example./x"));
    let rules = Rules::new(|host| host.ends_with("tracker.example"), Vec::new());
    let result = load(&world, "http://site.example/out", &rules).await;
    assert_eq!(result, Err(OutboundError::BlockedDomain));
    assert_eq!(world.resolver.calls("ads.tracker.example"), 0);
    assert_eq!(world.net.connections(), 1);
}

/// F404: a redirect without `Location`, and any status other than `200`,
/// fail.
#[tokio::test]
async fn other_statuses_fail() {
    let world = world();
    world.site.route("/nowhere", Route::status(302));
    world.site.route("/gone", Route::status(404));
    world.site.route("/same", Route::status(304));
    let result = load(&world, "http://site.example/nowhere", &Rules::none()).await;
    assert_eq!(result, Err(OutboundError::Protocol));
    let result = load(&world, "http://site.example/gone", &Rules::none()).await;
    assert_eq!(result, Err(OutboundError::Status(404)));
    let result = load(&world, "http://site.example/same", &Rules::none()).await;
    assert_eq!(result, Err(OutboundError::Status(304)));
}

/// F406: the request carries exactly `Host`, `User-Agent`, `Accept` and
/// `Accept-Encoding: gzip`, the same for every load.
#[tokio::test]
async fn a_request_carries_exactly_four_headers() {
    let world = world();
    load(&world, "http://site.example/ok", &Rules::none())
        .await
        .unwrap();
    load(&world, "http://site.example/ok", &Rules::none())
        .await
        .unwrap();
    let requests = world.site.requests();
    let names: Vec<&str> = requests[0]
        .headers
        .iter()
        .map(|(n, _)| n.as_str())
        .collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, ["accept", "accept-encoding", "host", "user-agent"]);
    assert_eq!(requests[0].header("host"), Some("site.example"));
    let agent = format!("Disvoice/{}", env!("CARGO_PKG_VERSION"));
    assert_eq!(requests[0].header("user-agent"), Some(agent.as_str()));
    assert_eq!(requests[0].header("accept-encoding"), Some("gzip"));
    assert!(requests[0].raw.starts_with(b"GET /ok HTTP/1.1\r\n"));
    assert_eq!(requests[0].raw, requests[1].raw);
}

/// F406: a cookie set before a redirect is sent neither to the next step
/// nor to the next load.
#[tokio::test]
async fn a_cookie_is_never_sent_back() {
    let world = world();
    world.site.route(
        "/login",
        Route::Page {
            status: 302,
            headers: vec![
                ("Set-Cookie".into(), "session=secret; Path=/".into()),
                ("Location".into(), "/ok".into()),
            ],
            body: Vec::new(),
        },
    );
    load(&world, "http://site.example/login", &Rules::none())
        .await
        .unwrap();
    load(&world, "http://site.example/ok", &Rules::none())
        .await
        .unwrap();
    let requests = world.site.requests();
    assert_eq!(requests.len(), 3);
    for request in &requests {
        assert!(request.header("cookie").is_none());
        assert!(!String::from_utf8_lossy(&request.raw).contains("secret"));
    }
    assert_eq!(requests[1].raw, requests[2].raw);
}

/// F406: the `Host` of a link written with an IPv6 has its brackets.
#[tokio::test]
async fn the_host_of_an_ipv6_link_has_brackets() {
    let world = world();
    load(&world, "http://[2a00:1450:4007::1]/ok", &Rules::none())
        .await
        .unwrap();
    let requests = world.site.requests();
    assert_eq!(requests[0].header("host"), Some("[2a00:1450:4007::1]"));
}

/// F404: the body of a redirect is never read: an endless body in an
/// encoding that would fail does not stop the redirect.
#[tokio::test]
async fn the_body_of_a_redirect_is_never_read() {
    let world = world();
    let mut redirect =
        b"HTTP/1.1 302 Found\r\nLocation: /ok\r\nContent-Encoding: br\r\n\r\n".to_vec();
    redirect.extend_from_slice(&vec![b'x'; 10_000_000]);
    world.site.route("/heavy", Route::Raw(redirect));
    let body = load(&world, "http://site.example/heavy", &Rules::none()).await;
    assert_eq!(body.unwrap(), b"final");
}

/// One step at a time: a redirect comes back checked and resolved, its host
/// and addresses known, not yet connected; the fourth one still fails.
#[tokio::test]
async fn each_step_is_shown_before_it_connects() {
    let world = world();
    world.resolver.set("other.example", &["93.184.216.35"]);
    world
        .site
        .route("/r1", Route::redirect("http://other.example/r2"));
    world.site.route("/r2", Route::redirect("/ok"));
    let rules = Rules::none();
    let opened = world
        .outbound
        .open("http://site.example/r1", &rules, Deadline::start())
        .await
        .unwrap();
    let Step::Redirect(next) = opened.send_once().await.unwrap() else {
        panic!("a redirect");
    };
    assert_eq!(next.host(), "other.example");
    assert_eq!(next.addresses()[0].ip().to_string(), "93.184.216.35");
    assert_eq!(world.net.connections(), 1, "not connected yet");
    let Step::Redirect(last) = next.send_once().await.unwrap() else {
        panic!("a redirect");
    };
    let Step::Response(response) = last.send_once().await.unwrap() else {
        panic!("the page");
    };
    assert_eq!(response.read_to_end(100).await.unwrap(), b"final");
    assert_eq!(world.net.connections(), 3);
}
