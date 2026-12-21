//! Measure (f): 200 requests at once to a slow fake site.

use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use crate::fake::{self, FakeConnector, FakeResolver};
use crate::net::{Client, LOAD_TIME, PAGE_LIMIT, webpki_tls};
use crate::queue::{Admission, Gate, Queue};
use crate::rule::{TargetHost, domain};

pub async fn run() {
    println!("== (f) load: 200 requests at once, fake site answering in 1.5 s");
    let site = fake::start();
    let mixed = (0..200)
        .map(|i| {
            let j = i % 10;
            // Two domains per address.
            (
                format!("s{}.site{j}.com", i / 10),
                format!("93.184.216.{}", j / 2 + 1).parse().unwrap(),
            )
        })
        .collect();
    case(&site, "10 domains, 2 domains per address", mixed).await;
    let one = (0..200)
        .map(|i| {
            (
                format!("s{i}.slow-domain.com"),
                "93.184.217.1".parse().unwrap(),
            )
        })
        .collect();
    case(&site, "200 subdomains of one domain", one).await;
    let same = (0..200)
        .map(|i| (format!("www.name{i}.com"), "93.184.218.1".parse().unwrap()))
        .collect();
    case(&site, "200 different domains, one address", same).await;
}

async fn case(site: &fake::Site, name: &str, list: Vec<(String, IpAddr)>) {
    println!("  -- {name}");
    let mut resolve = FakeResolver::default();
    let mut hosts = vec![];
    for (host, ip) in list {
        resolve.names.insert(host.clone(), vec![ip]);
        hosts.push(host);
    }
    let connect = FakeConnector::new(site);
    let counts = connect.counts.clone();
    let client = Arc::new(Client {
        resolve,
        connect: Gate {
            inner: connect,
            per_ip: Default::default(),
        },
        tls: webpki_tls(),
        own: vec![],
        keep_truncated: false,
    });
    let queue = Arc::new(Queue::default());
    let done = Arc::new(AtomicU32::new(0));
    let ok = Arc::new(AtomicU32::new(0));
    let abandoned = Arc::new(AtomicU32::new(0));
    let (mut started, mut waiting, mut dropped) = (0, 0, 0);
    let mut worst_drop = 0f64;
    let mut handles = vec![];
    let t0 = Instant::now();
    for host in &hosts {
        let d = domain(&TargetHost::Name(host.clone()));
        let t = Instant::now();
        let adm = Queue::submit(&queue, d);
        let el = t.elapsed().as_secs_f64() * 1000.0;
        let link = format!("http://{host}/slow");
        let (client, done, ok, abandoned) =
            (client.clone(), done.clone(), ok.clone(), abandoned.clone());
        match adm {
            Admission::Dropped => {
                dropped += 1;
                worst_drop = worst_drop.max(el);
            }
            Admission::Started(p) => {
                started += 1;
                handles.push(tokio::spawn(async move {
                    let r = client.load(&link, PAGE_LIMIT, LOAD_TIME).await;
                    drop(p);
                    done.fetch_add(1, Ordering::Relaxed);
                    if r.is_ok() {
                        ok.fetch_add(1, Ordering::Relaxed);
                    }
                }));
            }
            Admission::Waiting(rx) => {
                waiting += 1;
                handles.push(tokio::spawn(async move {
                    match rx.await {
                        Ok(p) => {
                            let r = client.load(&link, PAGE_LIMIT, LOAD_TIME).await;
                            drop(p);
                            done.fetch_add(1, Ordering::Relaxed);
                            if r.is_ok() {
                                ok.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                        Err(_) => {
                            abandoned.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }));
            }
        }
    }
    let submit_ms = t0.elapsed().as_secs_f64() * 1000.0;
    for h in handles {
        let _ = h.await;
    }
    let c = counts.lock().unwrap();
    let (max_waiting, max_domain, expired) = queue.stats();
    println!(
        "  submitted 200 in {submit_ms:.3} ms: started {started}, waiting {waiting}, dropped {dropped} (worst drop {worst_drop:.4} ms)"
    );
    println!(
        "  done {} (ok {}), abandoned while waiting {}, expired {expired}; total {:.1} s",
        done.load(Ordering::Relaxed),
        ok.load(Ordering::Relaxed),
        abandoned.load(Ordering::Relaxed),
        t0.elapsed().as_secs_f64()
    );
    println!(
        "  max connections at once {}, per address {}, per domain {max_domain}, max waiting {max_waiting}, connections total {}",
        c.max_live,
        c.max_live_ip,
        c.per_ip.values().sum::<u32>()
    );
}
