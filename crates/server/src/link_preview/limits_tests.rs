//! Tests of the limits of the link previews (F420, F421, F422), on a test
//! instant.

use super::*;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn at(seconds: i64) -> Timestamp {
    Timestamp(1_000_000_000 + seconds * 1000)
}

#[test]
fn the_domain_is_made_of_the_two_last_labels_or_the_address() {
    assert_eq!(Domain::of("a.b.example.com"), Domain::of("example.com"));
    assert_eq!(Domain::of("x.example.com"), Domain::of("y.example.com"));
    assert_ne!(Domain::of("example.com"), Domain::of("example.org"));
    // Without a list of public suffixes, `.co.uk` is shared (L5).
    assert_eq!(Domain::of("a.co.uk"), Domain::of("b.co.uk"));
    assert_eq!(Domain::of("localhost"), Domain("localhost".into()));
    assert_eq!(Domain::of("93.184.216.34"), Domain("93.184.216.34".into()));
    assert_ne!(Domain::of("93.184.216.34"), Domain::of("94.184.216.34"));
    assert_eq!(Domain::of("[2606:2800::1]"), Domain("2606:2800::1".into()));
}

/// F420: five loads a minute, then the sixth waits for the oldest to be a
/// minute old; another member is not touched.
#[test]
fn a_member_starts_five_loads_a_minute() {
    let mut rate = MemberRate::default();
    for second in 0..5 {
        assert!(rate.allows(user(1), at(second)));
        assert!(rate.take(user(1), at(second)));
    }
    assert!(!rate.allows(user(1), at(10)));
    assert!(!rate.take(user(1), at(10)));
    assert!(rate.take(user(2), at(10)), "another member");
    assert!(!rate.take(user(1), at(59)));
    assert!(rate.take(user(1), at(60)), "the first load is a minute old");
    assert!(!rate.take(user(1), at(60)));
}

/// The members without a recent load are forgotten.
#[test]
fn the_rate_forgets_the_quiet_members() {
    let mut rate = MemberRate::default();
    for id in 1..=1000 {
        rate.take(user(id), at(0));
    }
    rate.take(user(1), at(120));
    assert_eq!(rate.loads.len(), 1);
}

/// F422: a failed link is left alone 5 minutes, then loaded again.
#[test]
fn a_failed_link_is_left_alone_five_minutes() {
    let mut failures = Failures::default();
    let domain = Domain::of("dead.example");
    failures.link("https://dead.example/", at(0));
    assert!(failures.link_failed("https://dead.example/", at(299)));
    assert!(!failures.link_failed("https://dead.example/", at(300)));
    assert!(!failures.link_failed("https://dead.example/other", at(1)));
    assert!(
        !failures.domain_closed(&domain, at(1)),
        "a link failure only"
    );
}

/// F422: three failures of a site on three sub-domains close a fourth one
/// for 5 minutes; failures spread over more than 5 minutes do not.
#[test]
fn three_site_failures_close_the_domain() {
    let mut failures = Failures::default();
    for (index, host) in ["a.slow.example", "b.slow.example", "c.slow.example"]
        .into_iter()
        .enumerate()
    {
        let second = i64::try_from(index).unwrap() * 60;
        failures.strike(&Domain::of(host), at(second));
    }
    let fourth = Domain::of("d.slow.example");
    assert!(failures.domain_closed(&fourth, at(121)));
    assert!(failures.domain_closed(&fourth, at(419)));
    assert!(!failures.domain_closed(&fourth, at(420)));

    let mut spread = Failures::default();
    let domain = Domain::of("spread.example");
    for second in [0, 200, 400] {
        spread.strike(&domain, at(second));
    }
    assert!(!spread.domain_closed(&domain, at(401)));
}

/// F422: 100 000 distinct failed links keep the memory within its bound
/// and do not reopen a closed domain.
#[test]
fn the_memory_is_bounded_and_keeps_the_closed_domains() {
    let mut failures = Failures::default();
    let closed = Domain::of("closed.example");
    for _ in 0..STRIKES {
        failures.strike(&closed, at(0));
    }
    for index in 0..100_000 {
        let host = format!("h{index}.d{index}.example");
        let address = format!("https://{host}/{index}");
        failures.link(&address, at(1));
        if index % 2 == 1 {
            failures.strike(&Domain::of(&host), at(1));
        }
    }
    let (links, strikes, closings) = failures.sizes();
    assert!(links <= MAX_FAILED_LINKS, "{links}");
    assert!(strikes <= MAX_STRUCK_DOMAINS, "{strikes}");
    assert!(closings <= MAX_CLOSED_DOMAINS, "{closings}");
    assert!(failures.domain_closed(&closed, at(2)));
}
