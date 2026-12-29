//! F405 through real loads: every refused range, the disguised spellings
//! of 127.0.0.1 and 169.254.169.254, names that resolve into a range and
//! the server's own addresses open no connection; public addresses load.

mod common;

use std::net::IpAddr;

use common::fake_net::FakeWorld;
use common::fake_site::Route;
use disvoice_server::outbound::{Deadline, OutboundError, Rules};

/// At least one address per range of the list of `docs/v1.9/plan.md`.
const REFUSED: &[&str] = &[
    // 0.0.0.0/8
    "0.0.0.0",
    "0.1.2.3",
    // 10.0.0.0/8
    "10.0.0.1",
    "10.255.255.255",
    // 100.64.0.0/10 (Alibaba's metadata address inside)
    "100.64.0.1",
    "100.100.100.200",
    "100.127.255.254",
    // 127.0.0.0/8
    "127.0.0.1",
    "127.0.0.53",
    "127.255.255.254",
    // 168.63.129.16/32 (Azure)
    "168.63.129.16",
    // 169.254.0.0/16 (cloud metadata)
    "169.254.169.254",
    "169.254.170.2",
    "169.254.0.1",
    // 172.16.0.0/12
    "172.16.0.1",
    "172.20.0.5",
    "172.31.255.255",
    // 192.0.0.0/24
    "192.0.0.1",
    "192.0.0.170",
    // 192.0.2.0/24
    "192.0.2.1",
    // 192.88.99.0/24
    "192.88.99.1",
    // 192.168.0.0/16
    "192.168.0.1",
    "192.168.1.1",
    "192.168.255.255",
    // 198.18.0.0/15
    "198.18.0.1",
    "198.19.255.255",
    // 198.51.100.0/24
    "198.51.100.7",
    // 203.0.113.0/24
    "203.0.113.9",
    // 224.0.0.0/4
    "224.0.0.1",
    "224.0.0.251",
    "239.255.255.250",
    // 240.0.0.0/4, broadcast included
    "240.0.0.1",
    "250.1.2.3",
    "255.255.255.255",
    // IPv6 outside 2000::/3
    "::",
    "::1",
    "::127.0.0.1",
    "::ffff:127.0.0.1",
    "::ffff:8.8.8.8",
    "::ffff:169.254.169.254",
    "64:ff9b::808:808",
    "64:ff9b:1::1",
    "100::1",
    "fc00::1",
    "fd00:ec2::254",
    "fd12:3456::1",
    "fe80::1",
    "fe80::a9fe:a9fe",
    "fec0::1",
    "ff02::1",
    "ff0e::1",
    "1::1",
    "4000::1",
    "8000::1",
    // Inside 2000::/3
    "2001::1",
    "2001:0:4136:e378::1",
    "2001:1ff:ffff::1",
    "2001:db8::1",
    "2002:7f00:1::1",
    "2002:a9fe:a9fe::1",
    "3fff::1",
    "3fff:fff::1",
];

/// Public addresses, some at the edge of a range.
const PUBLIC: &[&str] = &[
    "8.8.8.8",
    "1.1.1.1",
    "9.9.9.9",
    "11.0.0.1",
    "93.184.216.34",
    "100.63.255.255",
    "100.128.0.1",
    "140.82.112.3",
    "151.101.1.69",
    "168.63.129.17",
    "172.15.255.255",
    "172.32.0.1",
    "185.199.108.153",
    "192.167.255.255",
    "192.169.0.1",
    "198.17.255.255",
    "198.20.0.1",
    "208.67.222.222",
    "223.255.255.254",
    "2a00:1450:4007:80f::200e",
    "2606:4700::6810:1",
    "2620:fe::fe",
    "2001:200::1",
    "2003::1",
    "3ffe:ffff::1",
];

fn host(address: &str) -> String {
    match address.parse::<IpAddr>() {
        Ok(IpAddr::V6(_)) => format!("[{address}]"),
        _ => address.to_owned(),
    }
}

async fn refused(world: &FakeWorld, link: &str, rules: &Rules) {
    let result = world.outbound.fetch(link, rules, Deadline::start()).await;
    assert_eq!(result.err(), Some(OutboundError::RefusedAddress), "{link}");
}

/// F405, F424: a table of addresses, one or more per range: all refused,
/// written in the link or given by a name, and nothing is contacted.
#[tokio::test]
async fn every_refused_range_opens_no_connection() {
    assert!(REFUSED.len() >= 60, "{}", REFUSED.len());
    let world = FakeWorld::new();
    for (i, address) in REFUSED.iter().enumerate() {
        refused(
            &world,
            &format!("http://{}/", host(address)),
            &Rules::none(),
        )
        .await;
        refused(
            &world,
            &format!("https://{}/x", host(address)),
            &Rules::none(),
        )
        .await;
        let name = format!("n{i}.example");
        world.resolver.set(&name, &[address]);
        refused(&world, &format!("http://{name}/"), &Rules::none()).await;
    }
    assert_eq!(world.net.connections(), 0);
}

/// F405, F424: the disguised spellings of 127.0.0.1 and 169.254.169.254
/// are read as the address, and refused.
#[tokio::test]
async fn disguised_spellings_of_the_loopback_and_the_metadata_are_refused() {
    let world = FakeWorld::new();
    let hosts = [
        "2130706433",
        "0x7f000001",
        "0177.0.0.1",
        "127.1",
        "0x7f.0.0.1",
        "127.0.0.1.",
        "017700000001",
        "%31%32%37.0.0.1",
        "[::ffff:127.0.0.1]",
        "[::ffff:7f00:1]",
        "[::1]",
        "[0:0:0:0:0:0:0:1]",
        "2852039166",
        "0xa9fea9fe",
        "0251.0376.0251.0376",
        "169.254.43518",
        "0xa9.0xfe.0xa9.0xfe",
        "[::ffff:169.254.169.254]",
        "[::ffff:a9fe:a9fe]",
    ];
    for host in hosts {
        refused(
            &world,
            &format!("http://{host}/latest/meta-data/"),
            &Rules::none(),
        )
        .await;
    }
    assert_eq!(world.net.connections(), 0);
    assert_eq!(world.resolver.total_calls(), 0);
}

/// F405: at least 20 public addresses are accepted, written in the link or
/// given by a name, and the connector gets them.
#[tokio::test]
async fn public_addresses_are_accepted() {
    assert!(PUBLIC.len() >= 20);
    let world = FakeWorld::new();
    world.site.route("/", Route::page("text/html", "ok"));
    for (i, address) in PUBLIC.iter().enumerate() {
        let link = format!("http://{}/", host(address));
        let response = world
            .outbound
            .fetch(&link, &Rules::none(), Deadline::start())
            .await;
        assert_eq!(
            response.unwrap().read_to_end(100).await.unwrap(),
            b"ok",
            "{link}"
        );
        let name = format!("p{i}.example");
        world.resolver.set(&name, &[address]);
        let link = format!("http://{name}/");
        let response = world
            .outbound
            .fetch(&link, &Rules::none(), Deadline::start())
            .await;
        assert!(response.is_ok(), "{link}");
        assert_eq!(world.net.connections_to(address), 2, "{address}");
    }
}

/// F405: a refused address stays refused whatever the domain rules say:
/// no admin list reaches the address rule.
#[tokio::test]
async fn a_refused_address_stays_refused_with_its_domain_allowed() {
    let world = FakeWorld::new();
    world.resolver.set("intranet.example", &["192.168.1.10"]);
    let allowing = Rules::new(|_| false, Vec::new());
    refused(&world, "http://intranet.example/", &allowing).await;
    assert_eq!(world.net.connections(), 0);
}

/// F405: a link to the address the server announces (or listens on) opens
/// no connection, written as an address or behind a name.
#[tokio::test]
async fn a_link_to_the_server_own_address_opens_no_connection() {
    let world = FakeWorld::new();
    world.site.route("/", Route::page("text/html", "ok"));
    let own: IpAddr = "81.2.69.160".parse().unwrap();
    let own6: IpAddr = "2a01:4f8:c17:1::7".parse().unwrap();
    world.resolver.set("me.example", &["81.2.69.160"]);
    let rules = Rules::new(|_| false, vec![own, own6]);
    refused(&world, "http://81.2.69.160/", &rules).await;
    refused(&world, "https://[2a01:4f8:c17:1::7]/", &rules).await;
    refused(&world, "http://me.example/", &rules).await;
    assert_eq!(world.net.connections(), 0);
    let other = world
        .outbound
        .fetch("http://81.2.69.161/", &rules, Deadline::start())
        .await;
    assert!(other.is_ok());
}
