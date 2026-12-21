//! Hosts and domains of the link previews: the real host of a link shown
//! on the card (F418) and the domains of the allowed and blocked lists
//! (F398). Both are lowercase ASCII, without a final dot: a name with
//! accents is converted (`xn--`) before being built.

use std::net::{Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

use crate::constants::{MAX_PREVIEW_DOMAINS, MAX_PREVIEW_HOST_CHARS};
use crate::error::ValidationError;
use crate::types::lists::{BoundedList, ListRule, unique_by};
use crate::types::text::check_chars;

/// Host of a link (F418): a host name (labels of `a-z 0-9 _ -`, 1 to 63
/// characters each, never starting nor ending with `-`, without a final
/// dot), an IPv4 address in dotted form, or an IPv6 address between
/// brackets, in lowercase. 1 to 253 characters. A name whose last label is
/// made of digits only must be an IPv4 address. In JSON: a string.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PreviewHost(String);

impl PreviewHost {
    /// Validates and builds the host.
    pub fn new(value: impl Into<String>) -> Result<Self, ValidationError> {
        let value = value.into();
        check_chars("host", &value, 1, MAX_PREVIEW_HOST_CHARS)?;
        if let Some(inner) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
            let lowercase = !inner.bytes().any(|b| b.is_ascii_uppercase());
            if lowercase && inner.parse::<Ipv6Addr>().is_ok() {
                return Ok(Self(value));
            }
            return Err(ValidationError::ForbiddenCharacter { field: "host" });
        }
        check_name("host", &value)?;
        Ok(Self(value))
    }

    /// Content of the host.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Domain of the allowed or blocked list (F398): a host name of at least
/// two labels, with the rules of [`PreviewHost`], never an IP address. It
/// stands for itself and its subdomains. In JSON: a string.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PreviewDomain(String);

impl PreviewDomain {
    /// Validates and builds the domain.
    pub fn new(value: impl Into<String>) -> Result<Self, ValidationError> {
        let value = value.into();
        check_chars("domain", &value, 1, MAX_PREVIEW_HOST_CHARS)?;
        check_name("domain", &value)?;
        let labels = value.split('.').count();
        if labels < 2 || value.parse::<Ipv4Addr>().is_ok() {
            return Err(ValidationError::Inconsistent { field: "domain" });
        }
        Ok(Self(value))
    }

    /// Content of the domain.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A host name: dot-separated labels, none empty (so no final dot); a last
/// label of digits only makes it an IPv4 address, which must parse.
fn check_name(field: &'static str, value: &str) -> Result<(), ValidationError> {
    let refused = ValidationError::ForbiddenCharacter { field };
    if !value.split('.').all(valid_label) {
        return Err(refused);
    }
    let numeric = value
        .rsplit('.')
        .next()
        .is_some_and(|last| last.bytes().all(|b| b.is_ascii_digit()));
    if numeric && value.parse::<Ipv4Addr>().is_err() {
        return Err(refused);
    }
    Ok(())
}

fn valid_label(label: &str) -> bool {
    let allowed = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_');
    (1..=63).contains(&label.len())
        && label.bytes().all(allowed)
        && !label.starts_with('-')
        && !label.ends_with('-')
}

/// Rule of [`PreviewDomains`]: 0 to 100 domains, each once.
#[derive(Debug)]
pub enum PreviewDomainsRule {}
impl ListRule for PreviewDomainsRule {
    type Item = PreviewDomain;
    const FIELD: &'static str = "domains";
    const MIN: usize = 0;
    const MAX: usize = MAX_PREVIEW_DOMAINS;
    fn check(items: &[PreviewDomain]) -> Result<(), ValidationError> {
        unique_by(items, |domain| domain.0.clone(), Self::FIELD)
    }
}

/// Allowed or blocked domains of the link previews (F398).
pub type PreviewDomains = BoundedList<PreviewDomainsRule>;

impl TryFrom<String> for PreviewHost {
    type Error = ValidationError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<PreviewHost> for String {
    fn from(host: PreviewHost) -> Self {
        host.0
    }
}

impl TryFrom<String> for PreviewDomain {
    type Error = ValidationError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<PreviewDomain> for String {
    fn from(domain: PreviewDomain) -> Self {
        domain.0
    }
}
