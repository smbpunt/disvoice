//! The allowed and blocked domains of the link previews (F398), pure rules.
//! A domain stands for itself and its subdomains. A non-empty allowed list
//! keeps only its domains, for the link of the message (S3); the blocked
//! list always wins, and applies to every request of a load (page,
//! redirects, picture: it is the predicate of `outbound::Rules`). A final
//! dot is removed before any comparison; a link written with an IP address
//! belongs to no domain. An address refused by F405 stays refused whatever
//! the lists: they are asked only after that rule, never instead of it.

use std::net::Ipv4Addr;

use disvoice_protocol::{PreviewDomain, PreviewDomains, PreviewHost};

/// The two lists of domains.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DomainLists {
    /// Non-empty: only the links of these domains have a preview.
    pub(crate) allowed: PreviewDomains,
    /// The links, redirects and pictures of these domains are never loaded.
    pub(crate) blocked: PreviewDomains,
}

impl DomainLists {
    /// May the link of `host` have a preview: in the allowed list when it
    /// is not empty, and in no blocked domain? A host written as an
    /// address is in no domain: it passes only an empty allowed list.
    pub(crate) fn admits(&self, host: &PreviewHost) -> bool {
        let allowed = self.allowed.as_slice();
        match name_of(host.as_str()) {
            None => allowed.is_empty(),
            Some(name) => {
                let listed = allowed.is_empty() || allowed.iter().any(|d| within(name, d));
                listed && !self.blocks(name)
            }
        }
    }

    /// Is the host name `name` in a blocked domain? Asked for the link and
    /// for every redirect and picture (F398). An address is in no domain.
    pub(crate) fn blocks(&self, name: &str) -> bool {
        name_of(name).is_some_and(|name| {
            let blocked = self.blocked.as_slice();
            blocked.iter().any(|domain| within(name, domain))
        })
    }
}

/// The name of a host, without its final dot; `None` for an IP address,
/// which belongs to no domain.
fn name_of(host: &str) -> Option<&str> {
    let name = host.strip_suffix('.').unwrap_or(host);
    let address = name.starts_with('[') || name.parse::<Ipv4Addr>().is_ok();
    (!address && !name.is_empty()).then_some(name)
}

/// Is `name` the domain `domain` or one of its subdomains? Compared label by
/// label from the end: `notexample.com` is not under `example.com`.
fn within(name: &str, domain: &PreviewDomain) -> bool {
    let domain = domain.as_str();
    name == domain
        || name
            .strip_suffix(domain)
            .is_some_and(|parent| parent.ends_with('.'))
}

/// An entry that is not a domain (F398, « Domaine invalide. »).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid domain")]
pub(crate) struct InvalidDomain;

/// The domain written by an admin, as it is kept: without scheme, path,
/// port nor identifier, in lowercase ASCII (a name with accents is
/// converted to its `xn--` form), its final dot removed, in two labels at
/// least, never an IP address.
pub(crate) fn parse_domain(text: &str) -> Result<PreviewDomain, InvalidDomain> {
    let forbidden = |c: char| c.is_whitespace() || c.is_control() || "/\\:@?#[]%*".contains(c);
    if text.is_empty() || text.chars().any(forbidden) {
        return Err(InvalidDomain);
    }
    let text = text.strip_suffix('.').unwrap_or(text);
    match url::Host::parse(text) {
        Ok(url::Host::Domain(name)) => PreviewDomain::new(name).map_err(|_| InvalidDomain),
        Ok(url::Host::Ipv4(_) | url::Host::Ipv6(_)) | Err(_) => Err(InvalidDomain),
    }
}

/// Is `domain`, received from a client, already in the form the server
/// keeps? The protocol type checks its characters; this checks that the
/// name is the one `parse_domain` gives (an `xn--` label that decodes).
pub(crate) fn is_canonical(domain: &PreviewDomain) -> bool {
    parse_domain(domain.as_str()).is_ok_and(|parsed| parsed == *domain)
}

#[cfg(test)]
#[path = "domains_tests.rs"]
mod tests;
