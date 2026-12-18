//! A profile link typed by the member (F294): the address of their account
//! or their account name, after choosing the site. Only a site of the list
//! and an account name come out: no typed address is kept or sent. The
//! address of a link is rebuilt from the table of `docs/PROTOCOL.md`.

use disvoice_protocol::{LinkHandle, LinkSite, MAX_PROFILE_LINKS, ProfileLink, ProfileLinks};

/// The sites of the list, in the order the page offers them (F294).
pub(crate) const SITES: [LinkSite; 11] = [
    LinkSite::Github,
    LinkSite::Gitlab,
    LinkSite::Twitch,
    LinkSite::Youtube,
    LinkSite::X,
    LinkSite::Bluesky,
    LinkSite::Instagram,
    LinkSite::Tiktok,
    LinkSite::Steam,
    LinkSite::Reddit,
    LinkSite::Linkedin,
];

/// Why a typed link is refused (F294).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinkRefusal {
    /// An address whose host is not a site of the list.
    OtherSite,
    /// Not an account name of this site.
    InvalidHandle(LinkSite),
    /// Already 5 links.
    TooMany,
    /// Same site and same account name as a link of the list.
    Duplicate,
}

/// How the addresses of a site are written: its hosts (without `www.`),
/// the first the one rebuilt; the paths before the account name, the
/// first the one rebuilt; and what may follow the account name.
struct Shape {
    hosts: &'static [&'static str],
    prefixes: &'static [&'static str],
    tail: Tail,
}

/// What an address may carry after the account name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tail {
    /// Nothing: `github.com/alice/repo` is not an account.
    Nothing,
    /// Pages of the account (`youtube.com/@alice/videos`).
    Pages,
}

/// The table of the sites: exact hosts and path prefixes, compared
/// strictly, never "contains" nor "ends with".
fn shape(site: LinkSite) -> Shape {
    let (hosts, prefixes, tail): (&[&str], &[&str], Tail) = match site {
        LinkSite::Github => (&["github.com"], &["/"], Tail::Nothing),
        LinkSite::Gitlab => (&["gitlab.com"], &["/"], Tail::Nothing),
        LinkSite::Twitch => (&["twitch.tv", "m.twitch.tv"], &["/"], Tail::Nothing),
        LinkSite::Youtube => (&["youtube.com", "m.youtube.com"], &["/@"], Tail::Pages),
        LinkSite::X => (
            &["x.com", "twitter.com", "mobile.twitter.com", "mobile.x.com"],
            &["/"],
            Tail::Nothing,
        ),
        LinkSite::Bluesky => (&["bsky.app"], &["/profile/"], Tail::Nothing),
        LinkSite::Instagram => (&["instagram.com"], &["/"], Tail::Nothing),
        LinkSite::Tiktok => (&["tiktok.com", "m.tiktok.com"], &["/@"], Tail::Nothing),
        LinkSite::Steam => (&["steamcommunity.com"], &["/id/"], Tail::Nothing),
        LinkSite::Reddit => (
            &["reddit.com", "old.reddit.com", "new.reddit.com"],
            &["/user/", "/u/"],
            Tail::Nothing,
        ),
        LinkSite::Linkedin => (LINKEDIN_HOSTS, &["/in/"], Tail::Nothing),
    };
    Shape {
        hosts,
        prefixes,
        tail,
    }
}

/// LinkedIn, and its usual country hosts.
const LINKEDIN_HOSTS: &[&str] = &[
    "linkedin.com",
    "fr.linkedin.com",
    "be.linkedin.com",
    "ch.linkedin.com",
    "ca.linkedin.com",
    "uk.linkedin.com",
    "de.linkedin.com",
    "es.linkedin.com",
    "it.linkedin.com",
    "nl.linkedin.com",
    "pt.linkedin.com",
    "br.linkedin.com",
];

/// Does the address of this site start with `www.` (PROTOCOL.md table)?
fn with_www(site: LinkSite) -> bool {
    match site {
        LinkSite::Twitch
        | LinkSite::Youtube
        | LinkSite::Instagram
        | LinkSite::Tiktok
        | LinkSite::Reddit
        | LinkSite::Linkedin => true,
        LinkSite::Github | LinkSite::Gitlab | LinkSite::X | LinkSite::Bluesky | LinkSite::Steam => {
            false
        }
    }
}

/// Address of a link, rebuilt from its site and its account name; the
/// client never contacts it (F295).
pub(crate) fn link_address(link: &ProfileLink) -> String {
    let shape = shape(link.site);
    let www = if with_www(link.site) { "www." } else { "" };
    let (host, path) = (shape.hosts[0], shape.prefixes[0]);
    format!("https://{www}{host}{path}{}", link.handle.as_str())
}

/// Link typed for `site`: an address (with or without `https://` and
/// `www.`, a final `/`, parameters) or an account name (with or without
/// `@`). An address of a site of the list is taken for that site, whatever
/// the one chosen; the host of a site alone is not an account name.
pub(crate) fn parse_link(site: LinkSite, typed: &str) -> Result<ProfileLink, LinkRefusal> {
    let typed = typed.trim();
    if typed.contains('/') {
        return parse_address(typed);
    }
    if site_of_host(typed).is_some() {
        return Err(LinkRefusal::InvalidHandle(site));
    }
    let name = typed.strip_prefix('@').unwrap_or(typed);
    let handle = LinkHandle::new(name).map_err(|_| LinkRefusal::InvalidHandle(site))?;
    Ok(ProfileLink { site, handle })
}

/// The site whose host is `host` (case ignored, with or without `www.`,
/// with or without the port `:443`).
fn site_of_host(host: &str) -> Option<LinkSite> {
    let host = host.to_ascii_lowercase();
    let host = host.strip_suffix(":443").unwrap_or(&host);
    let host = host.strip_prefix("www.").unwrap_or(host);
    SITES
        .into_iter()
        .find(|site| shape(*site).hosts.contains(&host))
}

/// An address: its host gives the site, its path the account name.
fn parse_address(typed: &str) -> Result<ProfileLink, LinkRefusal> {
    let lower = typed.to_ascii_lowercase();
    let scheme = ["https://", "http://"]
        .into_iter()
        .find(|scheme| lower.starts_with(scheme))
        .map_or(0, str::len);
    let rest = &typed[scheme..];
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let site = site_of_host(host).ok_or(LinkRefusal::OtherSite)?;
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let path = path.strip_suffix('/').unwrap_or(path);
    let name = account_name(&shape(site), path).ok_or(LinkRefusal::InvalidHandle(site))?;
    let handle = LinkHandle::new(name).map_err(|_| LinkRefusal::InvalidHandle(site))?;
    Ok(ProfileLink { site, handle })
}

/// The account name in the path of an address of a site of this shape.
fn account_name<'a>(shape: &Shape, path: &'a str) -> Option<&'a str> {
    let rest = shape.prefixes.iter().find_map(|prefix| {
        path.get(..prefix.len())
            .filter(|start| start.eq_ignore_ascii_case(prefix))
            .map(|_| &path[prefix.len()..])
    })?;
    match (rest.split_once('/'), shape.tail) {
        (None, Tail::Nothing | Tail::Pages) => Some(rest),
        (Some((name, _)), Tail::Pages) => Some(name),
        (Some(_), Tail::Nothing) => None,
    }
}

/// The list with `link` added at its end: 5 links at most, no duplicate
/// (same site and account name, case ignored, `ProfileLink::same_as`).
pub(crate) fn add_link(
    links: &[ProfileLink],
    link: ProfileLink,
) -> Result<Vec<ProfileLink>, LinkRefusal> {
    if links.iter().any(|known| known.same_as(&link)) {
        return Err(LinkRefusal::Duplicate);
    }
    if links.len() >= MAX_PROFILE_LINKS {
        return Err(LinkRefusal::TooMany);
    }
    let mut added = links.to_vec();
    added.push(link);
    // The protocol's own rule, checked once more.
    ProfileLinks::new(added.clone()).map_err(|_| LinkRefusal::TooMany)?;
    Ok(added)
}

#[cfg(test)]
#[path = "link_tests.rs"]
mod tests;
