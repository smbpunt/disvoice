//! Tests of the queue of the loads (F421), on test instants.

use super::*;

fn domain(host: &str) -> Domain {
    Domain::of(host)
}

fn address(text: &str) -> IpAddr {
    text.parse().unwrap()
}

/// 200 demands at once: 4 start, 2 at most per domain, 32 wait, the rest
/// is refused at once.
#[test]
fn four_start_thirty_two_wait_the_rest_is_refused() {
    let now = Instant::now();
    let mut queue = Queue::default();
    let mut refused = 0;
    for index in 0..200 {
        let host = format!("site{}.example", index % 10);
        if queue.push(domain(&host), now).is_none() {
            refused += 1;
        }
    }
    let turn = queue.turn(now);
    assert_eq!(turn.started.len(), MAX_LOADS);
    // 32 pushed then 4 started: 28 left waiting, 4 more could have come in.
    assert_eq!(refused, 200 - MAX_WAITING);
    assert_eq!(queue.sizes(), (MAX_LOADS, MAX_WAITING - MAX_LOADS));
}

/// Ten sub-domains of a same domain: two loads at once.
#[test]
fn sub_domains_share_their_domain() {
    let now = Instant::now();
    let mut queue = Queue::default();
    for index in 0..10 {
        queue.push(domain(&format!("s{index}.slow.example")), now);
    }
    let turn = queue.turn(now);
    assert_eq!(turn.started.len(), PER_DOMAIN);
    queue.finish(turn.started[0]);
    assert_eq!(queue.turn(now).started.len(), 1);
}

/// Ten domains on one address: two connect, the others give their place
/// back and wait for the address; another domain is not held up.
#[test]
fn domains_on_one_address_share_it() {
    let now = Instant::now();
    let mut queue = Queue::default();
    let shared = vec![address("93.184.216.34")];
    for index in 0..6 {
        queue.push(domain(&format!("name{index}.example")), now);
    }
    let started = queue.turn(now).started;
    assert_eq!(started.len(), MAX_LOADS);
    let verdicts: Vec<Resolved> = started
        .iter()
        .enumerate()
        .map(|(index, ticket)| {
            let own = domain(&format!("name{index}.example"));
            queue.resolved(*ticket, own, shared.clone())
        })
        .collect();
    assert_eq!(
        verdicts,
        [
            Resolved::Go,
            Resolved::Go,
            Resolved::Parked,
            Resolved::Parked
        ]
    );
    // The two parked loads gave their places back: two more start.
    let turn = queue.turn(now);
    assert_eq!(turn.started.len(), 2);
    assert!(turn.resumed.is_empty());
    for (index, ticket) in turn.started.iter().enumerate() {
        let own = domain(&format!("name{}.example", index + 4));
        let verdict = queue.resolved(*ticket, own, shared.clone());
        assert_eq!(verdict, Resolved::Parked);
    }
    let other = queue.push(domain("other.example"), now).unwrap();
    let turn = queue.turn(now);
    assert_eq!(turn.started, [other]);
    // One of the two connected loads ends: the oldest parked one connects.
    queue.finish(started[0]);
    let turn = queue.turn(now);
    assert_eq!(turn.resumed, [started[2]]);
}

/// A demand that waited 30 seconds is dropped; a parked load is dropped by
/// its own deadline.
#[test]
fn a_demand_waits_thirty_seconds_at_most() {
    let start = Instant::now();
    let mut queue = Queue::default();
    let tickets: Vec<Ticket> = (0..6)
        .map(|index| queue.push(domain(&format!("d{index}.example")), start))
        .map(Option::unwrap)
        .collect();
    assert_eq!(queue.turn(start).started.len(), MAX_LOADS);
    assert_eq!(queue.next_expiry(), Some(start + MAX_WAIT));
    let later = start + MAX_WAIT - Duration::from_millis(1);
    assert!(queue.turn(later).expired.is_empty());
    let turn = queue.turn(start + MAX_WAIT);
    assert_eq!(turn.expired, tickets[MAX_LOADS..]);
    assert_eq!(queue.sizes(), (MAX_LOADS, 0));
    assert_eq!(queue.next_expiry(), None);
}

/// A load that ends frees its place, its domain and its addresses.
#[test]
fn an_ended_load_frees_everything() {
    let now = Instant::now();
    let mut queue = Queue::default();
    let first = queue.push(domain("a.example"), now).unwrap();
    queue.turn(now);
    assert_eq!(
        queue.resolved(first, domain("a.example"), vec![address("93.184.216.34")]),
        Resolved::Go
    );
    queue.finish(first);
    assert!(queue.domains.is_empty());
    assert!(queue.addresses.is_empty());
    assert_eq!(queue.sizes(), (0, 0));
}

/// Each step of a load (a redirect, its thumbnail) gives the domain and
/// the addresses of the previous one back before it takes its own.
#[test]
fn each_step_of_a_load_moves_its_domain_and_addresses() {
    let now = Instant::now();
    let mut queue = Queue::default();
    let first = queue.push(domain("a.example"), now).unwrap();
    queue.turn(now);
    let page = vec![address("93.184.216.34")];
    let step = queue.resolved(first, domain("a.example"), page.clone());
    assert_eq!(step, Resolved::Go);
    let thumbnail = vec![address("93.184.216.35")];
    let step = queue.resolved(first, domain("cdn.example"), thumbnail);
    assert_eq!(step, Resolved::Go);
    assert!(!queue.addresses.contains_key(&page[0]));
    assert!(!queue.domains.contains_key(&domain("a.example")));
    queue.finish(first);
    assert!(queue.addresses.is_empty());
    assert!(queue.domains.is_empty());
}

/// Loads of two other domains that both redirect to a third one: the
/// third one is held by two loads at most, the next one is parked until
/// one of them moves on.
#[test]
fn a_redirect_counts_in_the_domain_it_reaches() {
    let now = Instant::now();
    let mut queue = Queue::default();
    let tickets: Vec<Ticket> = (0..3)
        .map(|index| queue.push(domain(&format!("link{index}.example")), now))
        .map(Option::unwrap)
        .collect();
    assert_eq!(queue.turn(now).started, tickets);
    let slow = domain("slow.example");
    let verdicts: Vec<Resolved> = tickets
        .iter()
        .enumerate()
        .map(|(index, ticket)| {
            let at = vec![address(&format!("93.184.216.{}", index + 1))];
            queue.resolved(*ticket, slow.clone(), at)
        })
        .collect();
    assert_eq!(verdicts, [Resolved::Go, Resolved::Go, Resolved::Parked]);
    let elsewhere = vec![address("93.184.216.9")];
    let step = queue.resolved(tickets[0], domain("other.example"), elsewhere);
    assert_eq!(step, Resolved::Go);
    assert_eq!(queue.turn(now).resumed, [tickets[2]]);
}
