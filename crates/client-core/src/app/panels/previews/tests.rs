//! F398: the domains typed are read as the protocol writes them before
//! anything is sent; a list holds 100 domains at most, each once.

use disvoice_protocol::{FeatureState, LinkPreviewSettings, PreviewDomain, PreviewDomains};

use super::*;

fn settings(allowed: &[&str], blocked: &[&str]) -> LinkPreviewSettings {
    let list = |names: &[&str]| {
        let items = names.iter().map(|name| PreviewDomain::new(*name).unwrap());
        PreviewDomains::new(items.collect()).unwrap()
    };
    LinkPreviewSettings {
        state: FeatureState::Enabled,
        allowed_domains: list(allowed),
        blocked_domains: list(blocked),
    }
}

fn names(settings: &LinkPreviewSettings, list: DomainList) -> Vec<&str> {
    domains(settings, list)
        .as_slice()
        .iter()
        .map(PreviewDomain::as_str)
        .collect()
}

#[test]
fn an_entry_is_kept_in_lowercase_ascii_without_its_final_dot() {
    for (typed, kept) in [
        ("example.com", "example.com"),
        ("  Example.COM  ", "example.com"),
        ("evil.example.", "evil.example"),
        ("a.b.c.example.org", "a.b.c.example.org"),
        ("xn--caf-dma.fr", "xn--caf-dma.fr"),
        ("Café.FR", "xn--caf-dma.fr"),
    ] {
        assert_eq!(parse_domain(typed).unwrap().as_str(), kept, "{typed}");
    }
}

#[test]
fn what_is_not_a_domain_is_invalid() {
    for typed in [
        "",
        " ",
        "localhost",
        "example",
        "https://example.com",
        "example.com/path",
        "example.com:443",
        "user@example.com",
        "192.168.1.1",
        "[::1]",
        "exa mple.com",
        "-bad.example",
        "a..example",
        "*.example.com",
    ] {
        assert_eq!(
            parse_domain(typed),
            Err(DomainRefusal::Invalid),
            "{typed:?}"
        );
    }
}

#[test]
fn a_domain_is_added_at_the_end_of_its_list_only() {
    let before = settings(&["a.example"], &["b.example"]);
    let after = added(&before, DomainList::Allowed, "C.example").unwrap();
    assert_eq!(
        names(&after, DomainList::Allowed),
        ["a.example", "c.example"]
    );
    assert_eq!(names(&after, DomainList::Blocked), ["b.example"]);
    let after = added(&before, DomainList::Blocked, "d.example").unwrap();
    assert_eq!(
        names(&after, DomainList::Blocked),
        ["b.example", "d.example"]
    );
    assert_eq!(after.state, FeatureState::Enabled);
}

#[test]
fn a_domain_already_listed_is_refused() {
    let before = settings(&["a.example"], &[]);
    assert_eq!(
        added(&before, DomainList::Allowed, "A.example."),
        Err(DomainRefusal::Duplicate)
    );
}

#[test]
fn a_list_holds_100_domains_at_most() {
    let full: Vec<String> = (0..100).map(|n| format!("d{n}.example")).collect();
    let full: Vec<&str> = full.iter().map(String::as_str).collect();
    let before = settings(&full[..99], &full);
    let after = added(&before, DomainList::Allowed, "last.example").unwrap();
    assert_eq!(domains(&after, DomainList::Allowed).as_slice().len(), 100);
    assert_eq!(
        added(&after, DomainList::Allowed, "more.example"),
        Err(DomainRefusal::Full)
    );
    assert_eq!(
        added(&before, DomainList::Blocked, "more.example"),
        Err(DomainRefusal::Full)
    );
}

#[test]
fn removing_keeps_the_other_domains_in_order() {
    let before = settings(&["a.example", "b.example", "c.example"], &["b.example"]);
    let b = PreviewDomain::new("b.example").unwrap();
    let after = removed(&before, DomainList::Allowed, &b).unwrap();
    assert_eq!(
        names(&after, DomainList::Allowed),
        ["a.example", "c.example"]
    );
    assert_eq!(names(&after, DomainList::Blocked), ["b.example"]);
}

#[test]
fn switching_keeps_the_lists() {
    let before = settings(&["a.example"], &["b.example"]);
    let after = switched(&before, FeatureState::Disabled);
    assert_eq!(after.state, FeatureState::Disabled);
    assert_eq!(after.allowed_domains, before.allowed_domains);
    assert_eq!(after.blocked_domains, before.blocked_domains);
}

#[test]
fn each_list_has_its_field() {
    assert_eq!(
        list_of(Field::PreviewAllowedDomain),
        Some(DomainList::Allowed)
    );
    assert_eq!(
        list_of(Field::PreviewBlockedDomain),
        Some(DomainList::Blocked)
    );
    assert_eq!(list_of(Field::Composer), None);
}
