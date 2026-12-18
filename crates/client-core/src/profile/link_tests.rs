//! F294, F295: a typed link, for each site of the list.

use super::*;

fn link(site: LinkSite, handle: &str) -> ProfileLink {
    ProfileLink {
        site,
        handle: LinkHandle::new(handle).expect("valid handle"),
    }
}

/// Each site, the address of its account as PROTOCOL.md writes it, and an
/// account name its address accepts.
const ADDRESSES: [(LinkSite, &str, &str); 11] = [
    (LinkSite::Github, "https://github.com/", "alice"),
    (LinkSite::Gitlab, "https://gitlab.com/", "alice-b"),
    (LinkSite::Twitch, "https://www.twitch.tv/", "alice_live"),
    (LinkSite::Youtube, "https://www.youtube.com/@", "AliceTube"),
    (LinkSite::X, "https://x.com/", "alice"),
    (
        LinkSite::Bluesky,
        "https://bsky.app/profile/",
        "alice.bsky.social",
    ),
    (LinkSite::Instagram, "https://www.instagram.com/", "alice.b"),
    (LinkSite::Tiktok, "https://www.tiktok.com/@", "alice"),
    (LinkSite::Steam, "https://steamcommunity.com/id/", "alice"),
    (LinkSite::Reddit, "https://www.reddit.com/user/", "alice"),
    (
        LinkSite::Linkedin,
        "https://www.linkedin.com/in/",
        "alice-b",
    ),
];

/// F295: the address rebuilt for each site is the one of PROTOCOL.md.
#[test]
fn the_address_of_each_site_is_rebuilt() {
    assert_eq!(ADDRESSES.len(), SITES.len());
    for (site, start, handle) in ADDRESSES {
        assert_eq!(
            link_address(&link(site, handle)),
            format!("{start}{handle}")
        );
    }
}

/// F294: the address of each site gives its site and account name, with or
/// without `www.`, `https://`, a final `/` and parameters; the chosen site
/// does not matter for an address.
#[test]
fn the_address_of_each_site_is_read() {
    for (site, start, handle) in ADDRESSES {
        let full = format!("{start}{handle}");
        let bare = full.trim_start_matches("https://");
        let without_www = bare.trim_start_matches("www.");
        let with_www = format!("www.{without_www}");
        let variants = [
            full.clone(),
            bare.to_owned(),
            without_www.to_owned(),
            with_www.clone(),
            format!("http://{with_www}"),
            format!("{full}/"),
            format!("{full}?tab=repositories&lang=fr"),
            format!("{full}/?utm_source=x#top"),
            format!("  {full}  "),
            full.to_uppercase().replace(&handle.to_uppercase(), handle),
        ];
        for typed in variants {
            assert_eq!(
                parse_link(LinkSite::Github, &typed),
                Ok(link(site, handle)),
                "{typed}"
            );
        }
    }
}

/// F294: an account name alone, with or without `@`, for the chosen site.
#[test]
fn an_account_name_is_taken_with_or_without_at() {
    for site in SITES {
        assert_eq!(parse_link(site, "alice"), Ok(link(site, "alice")));
        assert_eq!(parse_link(site, "@alice"), Ok(link(site, "alice")));
        assert_eq!(parse_link(site, " @alice.b "), Ok(link(site, "alice.b")));
    }
}

/// F294: an address of a site outside the list is refused.
#[test]
fn a_site_outside_the_list_is_refused() {
    for typed in [
        "https://mastodon.social/@alice",
        "https://example.com/alice",
        "https://github.com.evil.example/alice",
        "https://evil.example/github.com/alice",
        "https://gist.github.com/alice",
        "ftp://github.com/alice",
    ] {
        assert_eq!(
            parse_link(LinkSite::Github, typed),
            Err(LinkRefusal::OtherSite),
            "{typed}"
        );
    }
}

/// F294: an invalid account name, typed or in an address of the site, is
/// refused for that site.
#[test]
fn an_invalid_account_name_is_refused() {
    let github = LinkRefusal::InvalidHandle(LinkSite::Github);
    for typed in [
        "",
        "@",
        "alice smith",
        "élise",
        ".alice",
        "alice.",
        "@@alice",
        &"a".repeat(65),
    ] {
        assert_eq!(parse_link(LinkSite::Github, typed), Err(github), "{typed}");
    }
    for typed in [
        "https://github.com/",
        "https://github.com/alice/repo",
        "https://github.com/al ice",
    ] {
        assert_eq!(parse_link(LinkSite::Github, typed), Err(github), "{typed}");
    }
    // An address of the wrong shape for its site (a YouTube channel without
    // `@`, a numeric Steam profile) cannot be linked (L3).
    assert_eq!(
        parse_link(LinkSite::Github, "https://www.youtube.com/channel/UC123"),
        Err(LinkRefusal::InvalidHandle(LinkSite::Youtube))
    );
    assert_eq!(
        parse_link(LinkSite::Steam, "https://steamcommunity.com/profiles/7656"),
        Err(LinkRefusal::InvalidHandle(LinkSite::Steam))
    );
    assert_eq!(
        parse_link(LinkSite::Github, &"a".repeat(64)).map(|_| ()),
        Ok(())
    );
}

/// F294: a sixth link is refused, as is a duplicate (same site and name,
/// case ignored); the same name on another site is not one.
#[test]
fn a_sixth_link_and_a_duplicate_are_refused() {
    let mut links = Vec::new();
    for site in &SITES[..5] {
        links = add_link(&links, link(*site, "alice")).expect("added");
    }
    assert_eq!(links.len(), 5);
    assert_eq!(
        add_link(&links, link(LinkSite::Steam, "alice")),
        Err(LinkRefusal::TooMany)
    );
    let four = &links[..4];
    assert_eq!(
        add_link(four, link(LinkSite::Github, "ALICE")),
        Err(LinkRefusal::Duplicate)
    );
    assert_eq!(
        add_link(four, link(LinkSite::Steam, "alice")).map(|links| links.len()),
        Ok(5)
    );
    assert_eq!(
        add_link(&links, link(LinkSite::Github, "alice")),
        Err(LinkRefusal::Duplicate)
    );
}

/// F294: usual forms of the addresses of a site, read through the table
/// of its hosts and paths.
#[test]
fn usual_forms_of_an_address_are_read() {
    for (typed, site, handle) in [
        ("m.youtube.com/@alice", LinkSite::Youtube, "alice"),
        (
            "https://www.youtube.com/@alice/videos",
            LinkSite::Youtube,
            "alice",
        ),
        ("old.reddit.com/user/alice", LinkSite::Reddit, "alice"),
        ("https://www.reddit.com/u/alice/", LinkSite::Reddit, "alice"),
        ("twitter.com/alice", LinkSite::X, "alice"),
        ("https://mobile.twitter.com/alice", LinkSite::X, "alice"),
        ("fr.linkedin.com/in/alice-b", LinkSite::Linkedin, "alice-b"),
        ("https://github.com:443/alice", LinkSite::Github, "alice"),
        ("m.twitch.tv/alice_live", LinkSite::Twitch, "alice_live"),
    ] {
        assert_eq!(
            parse_link(LinkSite::Steam, typed),
            Ok(link(site, handle)),
            "{typed}"
        );
    }
}

/// F294: the host of a site typed alone is not an account name; an account
/// name with dots still is.
#[test]
fn a_host_alone_is_not_an_account_name() {
    for typed in [
        "github.com",
        "x.com",
        "www.twitch.tv",
        "WWW.YouTube.com",
        "twitter.com",
        "reddit.com:443",
    ] {
        assert_eq!(
            parse_link(LinkSite::Github, typed),
            Err(LinkRefusal::InvalidHandle(LinkSite::Github)),
            "{typed}"
        );
    }
    assert_eq!(
        parse_link(LinkSite::Bluesky, "alice.bsky.social"),
        Ok(link(LinkSite::Bluesky, "alice.bsky.social"))
    );
    assert_eq!(
        parse_link(LinkSite::Instagram, "alice.b"),
        Ok(link(LinkSite::Instagram, "alice.b"))
    );
}

/// F294: hosts and paths are compared strictly.
#[test]
fn lookalike_hosts_and_paths_are_refused() {
    for typed in [
        "https://eviltwitter.com/alice",
        "https://twitter.com.evil.example/alice",
        "https://xx.linkedin.com.evil/in/alice",
        "https://github.com:8443/alice",
        "https://youtube.com.evil/@alice",
        "https://m.github.com/alice",
    ] {
        assert_eq!(
            parse_link(LinkSite::Github, typed),
            Err(LinkRefusal::OtherSite),
            "{typed}"
        );
    }
    assert_eq!(
        parse_link(LinkSite::Github, "https://reddit.com/r/rust"),
        Err(LinkRefusal::InvalidHandle(LinkSite::Reddit))
    );
    assert_eq!(
        parse_link(LinkSite::Github, "https://x.com/alice/status/1"),
        Err(LinkRefusal::InvalidHandle(LinkSite::X))
    );
}
