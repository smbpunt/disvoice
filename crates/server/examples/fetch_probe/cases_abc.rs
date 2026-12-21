//! Measures (a) addresses, (b) durations, (c) sizes.

use std::net::IpAddr;
use std::time::{Duration, Instant};

use crate::alloc;
use crate::fake::{self, FakeConnector, FakeResolver};
use crate::net::{Client, Fail, LOAD_TIME, PAGE_LIMIT, tls_with, webpki_tls};

const OWN: &str = "5.6.7.8";

fn ip(s: &str) -> IpAddr {
    s.parse().unwrap()
}

fn resolver() -> FakeResolver {
    let mut r = FakeResolver::default();
    let n = |r: &mut FakeResolver, name: &str, ips: &[&str]| {
        r.names
            .insert(name.to_owned(), ips.iter().map(|s| ip(s)).collect());
    };
    n(&mut r, "localhost", &["127.0.0.1"]);
    n(&mut r, "local.probe-x.com", &["127.0.0.1"]);
    n(&mut r, "internal.probe-x.com", &["10.1.1.1"]);
    n(&mut r, "home.probe-x.com", &["192.168.1.1"]);
    n(&mut r, "meta.probe-x.com", &["169.254.169.254"]);
    n(&mut r, "mixed.probe-x.com", &["93.184.215.14", "10.0.0.5"]);
    n(
        &mut r,
        "mixed6.probe-x.com",
        &["2606:4700::1111", "fd00::1"],
    );
    n(&mut r, "v6local.probe-x.com", &["::1"]);
    n(&mut r, "mapped.probe-x.com", &["::ffff:127.0.0.1"]);
    n(&mut r, "ula.probe-x.com", &["fd00::1"]);
    n(&mut r, "cgnat.probe-x.com", &["100.100.100.100"]);
    n(&mut r, "azure.probe-x.com", &["168.63.129.16"]);
    n(&mut r, "mcast.probe-x.com", &["224.0.0.251"]);
    n(&mut r, "self.probe-x.com", &[OWN]);
    n(&mut r, "nat64.probe-x.com", &["64:ff9b::7f00:1"]);
    n(&mut r, "empty.probe-x.com", &[]);
    n(&mut r, "private.probe-name.com", &["10.9.9.9"]);
    n(&mut r, "pub.probe-a.com", &["93.184.215.14"]);
    n(&mut r, "pub6.probe-a.com", &["2606:4700::6810:84e5"]);
    n(&mut r, "tls.probe-site.com", &["93.184.215.20"]);
    n(&mut r, "other.probe-site.com", &["93.184.215.20"]);
    r.flip.insert(
        "rebind.probe-x.com".into(),
        (ip("93.184.215.15"), ip("127.0.0.1")),
    );
    r
}

fn client(site: &fake::Site) -> Client<FakeResolver, FakeConnector> {
    let mut connect = FakeConnector::new(site);
    connect.tls_ips = vec![ip("93.184.215.20")];
    Client {
        resolve: resolver(),
        connect,
        tls: tls_with(site.roots.clone()),
        own: vec![ip(OWN)],
        keep_truncated: false,
    }
}

const REFUSED: &[&str] = &[
    // One or more per range.
    "http://0.0.0.0/ok",
    "http://0.1.2.3/ok",
    "http://10.0.0.1/ok",
    "http://10.255.255.255/ok",
    "http://100.64.0.1/ok",
    "http://100.127.255.254/ok",
    "http://127.0.0.1/ok",
    "http://127.255.255.254/ok",
    "http://168.63.129.16/ok",
    "http://169.254.169.254/ok",
    "http://169.254.0.1/ok",
    "http://172.16.0.1/ok",
    "http://172.31.255.255/ok",
    "http://192.0.0.1/ok",
    "http://192.0.0.170/ok",
    "http://192.0.2.1/ok",
    "http://192.88.99.1/ok",
    "http://192.168.0.1/ok",
    "http://192.168.255.255/ok",
    "http://198.18.0.1/ok",
    "http://198.19.255.255/ok",
    "http://198.51.100.7/ok",
    "http://203.0.113.9/ok",
    "http://224.0.0.1/ok",
    "http://239.255.255.250/ok",
    "http://240.0.0.1/ok",
    "http://255.255.255.255/ok",
    "http://[::]/ok",
    "http://[::1]/ok",
    "http://[::ffff:10.0.0.1]/ok",
    "http://[64:ff9b::a00:1]/ok",
    "http://[64:ff9b:1::1]/ok",
    "http://[100::1]/ok",
    "http://[fc00::1]/ok",
    "http://[fd12:3456::1]/ok",
    "http://[fe80::1]/ok",
    "http://[fec0::1]/ok",
    "http://[ff02::1]/ok",
    "http://[2001::1]/ok",
    "http://[2001:1ff::1]/ok",
    "http://[2001:db8::1]/ok",
    "http://[2002:7f00:1::1]/ok",
    "http://[3fff::1]/ok",
    "http://[::127.0.0.1]/ok",
    // Disguised 127.0.0.1.
    "http://2130706433/ok",
    "http://0x7f000001/ok",
    "http://0177.0.0.1/ok",
    "http://127.1/ok",
    "http://0x7f.0.0.1/ok",
    "http://0x7F.1/ok",
    "http://017700000001/ok",
    "http://127.000.000.001/ok",
    "http://127.0.0.1./ok",
    "http://%31%32%37.0.0.1/ok",
    "http://\u{2460}\u{2461}\u{2466}.0.0.1/ok",
    "http://[::ffff:127.0.0.1]/ok",
    "http://[::ffff:7f00:1]/ok",
    "http://[0:0:0:0:0:0:0:1]/ok",
    "https://127.0.0.1/ok",
    // Disguised 169.254.169.254.
    "http://2852039166/ok",
    "http://0xa9fea9fe/ok",
    "http://0251.0376.0251.0376/ok",
    "http://169.254.43518/ok",
    "http://0xa9.0xfe.0xa9.0xfe/ok",
    "http://[::ffff:169.254.169.254]/ok",
    "http://[::ffff:a9fe:a9fe]/ok",
    // The server's own address.
    "http://5.6.7.8/ok",
    // Names resolving to refused addresses.
    "http://localhost/ok",
    "http://local.probe-x.com/ok",
    "http://internal.probe-x.com/ok",
    "http://home.probe-x.com/ok",
    "http://meta.probe-x.com/ok",
    "http://mixed.probe-x.com/ok",
    "http://mixed6.probe-x.com/ok",
    "http://v6local.probe-x.com/ok",
    "http://mapped.probe-x.com/ok",
    "http://ula.probe-x.com/ok",
    "http://cgnat.probe-x.com/ok",
    "http://azure.probe-x.com/ok",
    "http://mcast.probe-x.com/ok",
    "http://self.probe-x.com/ok",
    "http://nat64.probe-x.com/ok",
];

const REFUSED_F402: &[&str] = &[
    "ftp://pub.probe-a.com/",
    "file:///etc/passwd",
    "gopher://pub.probe-a.com/",
    "data:text/html,<title>x</title>",
    "javascript:alert(1)",
    "http://pub.probe-a.com:8080/ok",
    "https://pub.probe-a.com:80/ok",
    "http://pub.probe-a.com:443/ok",
    "http://a:b@pub.probe-a.com/ok",
    "http://a@pub.probe-a.com/ok",
    "http://empty.probe-x.com/ok",
];

const PUBLIC: &[&str] = &[
    "http://1.1.1.1/ok",
    "http://8.8.8.8/ok",
    "http://9.9.9.9/ok",
    "http://93.184.215.14/ok",
    "http://151.101.1.69/ok",
    "http://140.82.121.4/ok",
    "http://185.199.108.153/ok",
    "http://100.63.255.255/ok",
    "http://100.128.0.1/ok",
    "http://172.15.255.255/ok",
    "http://172.32.0.1/ok",
    "http://192.167.255.255/ok",
    "http://198.17.255.255/ok",
    "http://198.20.0.1/ok",
    "http://223.255.255.254/ok",
    "http://[2606:4700::1111]/ok",
    "http://[2a00:1450:4007:80b::200e]/ok",
    "http://[2001:4860:4860::8888]/ok",
    "http://pub.probe-a.com:80/ok",
    "http://pub6.probe-a.com/ok",
    "https://tls.probe-site.com/ok",
];

pub async fn a() {
    println!("== (a) addresses");
    let site = fake::start();
    let c = client(&site);
    let mut refused_ok = 0;
    for link in REFUSED {
        let before = c.connect.total();
        let calls = c.resolve.total_calls();
        let r = c.load(link, PAGE_LIMIT, LOAD_TIME).await;
        let conns = c.connect.total() - before;
        let res = c.resolve.total_calls() - calls;
        let is_name = matches!(
            crate::rule::target(link).map(|t| t.host),
            Ok(crate::rule::TargetHost::Name(_))
        );
        let good = r.is_err() && conns == 0 && res == u32::from(is_name);
        if good {
            refused_ok += 1;
        } else {
            println!(
                "  FAIL refused {link}: {:?} conns={conns} resolutions={res}",
                r.as_ref().err()
            );
        }
    }
    println!(
        "  refused: {refused_ok}/{} (0 connection, 1 resolution per name)",
        REFUSED.len()
    );
    let mut f402 = 0;
    for link in REFUSED_F402 {
        let before = c.connect.total();
        let r = c.load(link, PAGE_LIMIT, LOAD_TIME).await;
        if r.is_err() && c.connect.total() == before {
            f402 += 1;
        } else {
            println!("  FAIL F402 {link}");
        }
    }
    println!(
        "  F402 refused (scheme, port, credentials, empty answer): {f402}/{}",
        REFUSED_F402.len()
    );
    let mut accepted = 0;
    for link in PUBLIC {
        let before = c.connect.total();
        let r = c.load(link, PAGE_LIMIT, LOAD_TIME).await;
        match r {
            Ok(f) if f.body.starts_with(b"<html>") && c.connect.total() == before + 1 => {
                accepted += 1
            }
            other => println!("  FAIL public {link}: {:?}", other.err()),
        }
    }
    println!("  public accepted: {accepted}/{}", PUBLIC.len());
    // Rebinding resolver.
    let before = c.connect.to(ip("127.0.0.1"));
    let r = c
        .load("http://rebind.probe-x.com/ok", PAGE_LIMIT, LOAD_TIME)
        .await;
    let calls = c
        .resolve
        .calls
        .lock()
        .unwrap()
        .get("rebind.probe-x.com")
        .copied();
    println!(
        "  rebinding name: ok={} resolver calls={calls:?} conns to 93.184.215.15={} to 127.0.0.1={}",
        r.is_ok(),
        c.connect.to(ip("93.184.215.15")),
        c.connect.to(ip("127.0.0.1")) - before
    );
    let r = c
        .load("http://rebind.probe-x.com/chain3/0", PAGE_LIMIT, LOAD_TIME)
        .await;
    println!(
        "  rebinding name, then a redirect to itself (new request, new resolution): {:?}",
        r.err()
    );
    // Pure rule, no network: the whole table.
    let mut pure_ok = 0;
    for link in REFUSED.iter().take(66) {
        match crate::rule::target(link) {
            Err(crate::rule::Refusal::Address) => pure_ok += 1,
            Err(e) => {
                pure_ok += 1;
                println!("    {link}: refused as {e:?}");
            }
            Ok(_) => {}
        }
    }
    println!(
        "  numeric targets refused by the pure rule alone (no resolver, own address apart): {pure_ok}/66"
    );
    // TLS against the test authority.
    let r = c
        .load("https://other.probe-site.com/ok", PAGE_LIMIT, LOAD_TIME)
        .await;
    println!("  TLS wrong name: {:?}", r.err());
    let c2 = Client {
        resolve: resolver(),
        connect: {
            let mut k = FakeConnector::new(&site);
            k.tls_ips = vec![ip("93.184.215.20")];
            k
        },
        tls: webpki_tls(),
        own: vec![],
        keep_truncated: false,
    };
    let r = c2
        .load("https://tls.probe-site.com/ok", PAGE_LIMIT, LOAD_TIME)
        .await;
    println!("  TLS unknown authority (webpki roots): {:?}", r.err());
    let hits = site.hits.lock().unwrap();
    let h = hits
        .iter()
        .find(|h| h.starts_with("GET /ok"))
        .cloned()
        .unwrap_or_default();
    println!(
        "  request as seen by the site:\n{}",
        h.trim_end()
            .lines()
            .map(|l| format!("    | {l}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

pub async fn b() {
    println!("== (b) durations");
    let site = fake::start();
    let c = client(&site);
    let mut hang = resolver();
    hang.hang = true;
    let ch = Client {
        resolve: hang,
        connect: FakeConnector::new(&site),
        tls: webpki_tls(),
        own: vec![],
        keep_truncated: false,
    };
    let timed = |link: &'static str| {
        let c = &c;
        async move {
            let t = Instant::now();
            let r = c.load(link, PAGE_LIMIT, LOAD_TIME).await;
            (link, t.elapsed(), r.err())
        }
    };
    let hang_case = async {
        let t = Instant::now();
        let r = ch
            .load("http://pub.probe-a.com/ok", PAGE_LIMIT, LOAD_TIME)
            .await;
        ("resolver that never answers", t.elapsed(), r.err())
    };
    let (x, y, z, w, v) = tokio::join!(
        timed("http://93.184.215.14/drip-head"),
        timed("http://93.184.215.14/drip-body"),
        timed("http://93.184.215.14/silent"),
        timed("http://93.184.215.14/redir/0"),
        hang_case
    );
    for (l, d, e) in [x, y, z, w, v] {
        println!("  {l}: {:.3} s, {:?}", d.as_secs_f64(), e);
    }
    let before = c.connect.total();
    let r = c
        .load("http://93.184.215.14/redir/0", PAGE_LIMIT, LOAD_TIME)
        .await;
    println!(
        "  4 redirects: {:?}, connections={}",
        r.err(),
        c.connect.total() - before
    );
    let r = c
        .load("http://93.184.215.14/chain3/0", PAGE_LIMIT, LOAD_TIME)
        .await;
    println!(
        "  3 redirects: ok={} redirects={:?}",
        r.is_ok(),
        r.map(|f| f.redirects).ok()
    );
    for path in [
        "to-10", "to-meta", "to-loop", "to-dec", "to-name", "to-port", "to-file",
    ] {
        let before = c.connect.total();
        let r = c
            .load(
                &format!("http://93.184.215.14/{path}"),
                PAGE_LIMIT,
                LOAD_TIME,
            )
            .await;
        println!(
            "  redirect {path}: {:?}, connections after the first: {}",
            r.err(),
            c.connect.total() - before - 1
        );
    }
    let private = ["10.0.0.1", "169.254.169.254", "127.0.0.1", "10.9.9.9"];
    let n: u32 = private.iter().map(|p| c.connect.to(ip(p))).sum();
    println!("  connections to a private address over the whole run: {n}");
}

pub async fn c() {
    println!(
        "== (c) sizes (live heap above baseline, counting allocator, fake site threads excluded)"
    );
    let site = fake::start();
    let c = client(&site);
    // Warm up hyper / tokio once.
    let _ = c
        .load("http://93.184.215.14/ok", PAGE_LIMIT, LOAD_TIME)
        .await;
    for path in [
        "ok",
        "head-15000",
        "head-16300",
        "head-16500",
        "head-17000",
        "endless",
        "liar",
        "liar-big",
        "bomb",
        "bighead",
        "onebighead",
        "continue",
        "chunkext",
        "trailers",
        "br",
        "gzgz",
    ] {
        let base = alloc::start();
        let t = Instant::now();
        let r = c
            .load(
                &format!("http://93.184.215.14/{path}"),
                PAGE_LIMIT,
                LOAD_TIME,
            )
            .await;
        let peak = alloc::peak_since(base);
        let out = match &r {
            Ok(f) => format!("ok, {} bytes kept", f.body.len()),
            Err(e) => format!("{e:?}"),
        };
        println!(
            "  {path}: {out}; {:.0} ms; peak +{}",
            t.elapsed().as_secs_f64() * 1000.0,
            alloc::mib(peak)
        );
        drop(r);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let _ = Fail::Deadline;
}
