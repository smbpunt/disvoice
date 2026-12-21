//! Certificates of the sites (F426): checked against the injected
//! authorities (those of `webpki-roots` in production).

mod common;

use common::fake_net::FakeWorld;
use common::fake_site::Route;
use common::fake_tls::self_signed_acceptor;
use disvoice_server::outbound::{Authorities, Deadline, Outbound, OutboundError, Rules};

const SITE: &str = "93.184.216.34";

fn world() -> FakeWorld {
    let world = FakeWorld::new();
    world.resolver.set("site.example", &[SITE]);
    world.site.route("/", Route::page("text/html", "secure"));
    world
}

async fn load(world: &FakeWorld, link: &str) -> Result<Vec<u8>, OutboundError> {
    world.load(link, &Rules::none(), 1000).await
}

/// F426: a certificate valid for the test authority loads, by name and by
/// address.
#[tokio::test]
async fn a_valid_certificate_loads() {
    let world = world();
    world
        .net
        .tls(SITE, world.authority.acceptor(&["site.example", SITE]));
    assert_eq!(
        load(&world, "https://site.example/").await.unwrap(),
        b"secure"
    );
    assert_eq!(
        load(&world, &format!("https://{SITE}/")).await.unwrap(),
        b"secure"
    );
}

/// F426: a self-signed certificate, a certificate of another name and an
/// expired one fail, without reading the page.
#[tokio::test]
async fn invalid_certificates_fail() {
    let world = world();
    world.resolver.set("other.example", &["151.101.1.69"]);
    world.resolver.set("expired.example", &["151.101.65.69"]);
    world.net.tls(SITE, self_signed_acceptor(&["site.example"]));
    world.net.tls(
        "151.101.1.69",
        world.authority.acceptor(&["not-this-one.example"]),
    );
    world.net.tls(
        "151.101.65.69",
        world.authority.expired_acceptor(&["expired.example"]),
    );
    for link in [
        "https://site.example/",
        "https://other.example/",
        "https://expired.example/",
    ] {
        assert_eq!(load(&world, link).await, Err(OutboundError::Tls), "{link}");
    }
    assert!(world.site.requests().is_empty());
}

/// F426: the production authorities (`webpki-roots`) refuse a certificate
/// of the test authority: the authorities in use are the injected ones.
#[tokio::test]
async fn the_production_authorities_do_not_know_the_test_authority() {
    let world = world();
    world
        .net
        .tls(SITE, world.authority.acceptor(&["site.example"]));
    let production = Outbound::new(
        world.resolver.clone(),
        world.net.clone(),
        &Authorities::webpki(),
    );
    let result = production
        .fetch("https://site.example/", &Rules::none(), Deadline::start())
        .await;
    assert_eq!(result.err(), Some(OutboundError::Tls));
}
