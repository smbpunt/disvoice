//! F398: the lists of domains, pure.

use super::*;

fn lists(allowed: &[&str], blocked: &[&str]) -> DomainLists {
    let domains = |names: &[&str]| {
        let parsed = names.iter().map(|name| PreviewDomain::new(*name).unwrap());
        PreviewDomains::new(parsed.collect()).unwrap()
    };
    DomainLists {
        allowed: domains(allowed),
        blocked: domains(blocked),
    }
}

fn host(name: &str) -> PreviewHost {
    PreviewHost::new(name).unwrap()
}

#[test]
fn empty_lists_admit_everything_and_block_nothing() {
    let empty = DomainLists::default();
    assert!(empty.admits(&host("evil.example")));
    assert!(empty.admits(&host("93.184.216.34")));
    assert!(empty.admits(&host("[2606:4700::1]")));
    assert!(!empty.blocks("evil.example"));
}

/// A domain stands for itself and its subdomains, compared label by label.
#[test]
fn a_domain_covers_itself_and_its_subdomains_only() {
    let only = lists(&["example.com"], &[]);
    assert!(only.admits(&host("example.com")));
    assert!(only.admits(&host("www.example.com")));
    assert!(only.admits(&host("a.b.example.com")));
    assert!(!only.admits(&host("notexample.com")));
    assert!(!only.admits(&host("example.com.evil.test")));
    assert!(!only.admits(&host("com")));
    let blocked = lists(&[], &["evil.example"]);
    assert!(blocked.blocks("evil.example"));
    assert!(blocked.blocks("new.sub.evil.example"), "a new subdomain");
    assert!(!blocked.blocks("notevil.example"));
    assert!(!blocked.admits(&host("www.evil.example")));
}

/// The blocked list always wins over the allowed one.
#[test]
fn a_blocked_domain_wins_over_an_allowed_one() {
    let both = lists(&["example.com"], &["bad.example.com"]);
    assert!(both.admits(&host("good.example.com")));
    assert!(!both.admits(&host("bad.example.com")));
    assert!(!both.admits(&host("x.bad.example.com")));
    let same = lists(&["example.com"], &["example.com"]);
    assert!(!same.admits(&host("example.com")));
}

/// `evil.example.` is `evil.example`.
#[test]
fn a_final_dot_is_removed_before_comparing() {
    let blocked = lists(&[], &["evil.example"]);
    assert!(blocked.blocks("evil.example."));
    assert!(blocked.blocks("www.evil.example."));
    let allowed = lists(&["good.example"], &[]);
    assert!(!allowed.blocks("good.example."));
}

/// A link written with an address belongs to no domain: not admitted by a
/// non-empty allowed list, never blocked by a domain.
#[test]
fn an_address_belongs_to_no_domain() {
    let allowed = lists(&["example.com"], &[]);
    assert!(!allowed.admits(&host("93.184.216.34")));
    assert!(!allowed.admits(&host("[2606:4700::1]")));
    let blocked = lists(&[], &["example.com"]);
    assert!(blocked.admits(&host("93.184.216.34")));
    assert!(!blocked.blocks("93.184.216.34"));
    assert!(!blocked.blocks("[2606:4700::1]"));
}

#[test]
fn an_entry_is_normalized_or_refused() {
    let accepted = [
        ("example.com", "example.com"),
        ("Example.COM", "example.com"),
        ("evil.example.", "evil.example"),
        ("sub.example.co.uk", "sub.example.co.uk"),
        ("bücher.example", "xn--bcher-kva.example"),
        ("pаypal.com", "xn--pypal-4ve.com"),
        ("xn--bcher-kva.example", "xn--bcher-kva.example"),
    ];
    for (entry, kept) in accepted {
        let parsed = parse_domain(entry).unwrap_or_else(|_| panic!("{entry}"));
        assert_eq!(parsed.as_str(), kept, "{entry}");
        assert!(is_canonical(&parsed), "{entry}");
    }
    let refused = [
        "",
        " example.com",
        "example.com ",
        "com",
        "localhost",
        "https://example.com",
        "example.com/path",
        "example.com:443",
        "user@example.com",
        "*.example.com",
        "1.2.3.4",
        "127.1",
        "0x7f.0.0.1",
        "[::1]",
        "::1",
        "a..example",
        "example.com..",
        "a b.example",
        "exa%6dple.com",
        "-a.example",
    ];
    for entry in refused {
        assert_eq!(parse_domain(entry), Err(InvalidDomain), "{entry:?}");
    }
}

/// A domain that the type of the protocol accepts but that does not decode
/// is not kept.
#[test]
fn a_domain_received_must_be_canonical() {
    let fine = PreviewDomain::new("example.com").unwrap();
    assert!(is_canonical(&fine));
    let broken = PreviewDomain::new("xn--a.example").unwrap();
    assert!(!is_canonical(&broken));
}
