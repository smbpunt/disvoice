//! Addresses of a link preview: the link as written in the message, to find
//! it in the text, and its normalised form, shown and opened by the card
//! (F417).

use serde::{Deserialize, Serialize};

use crate::constants::{MAX_MESSAGE_CHARS, MAX_PREVIEW_ADDRESS_CHARS};
use crate::error::ValidationError;
use crate::types::text::check_chars;

/// Schemes of a link (F201).
const SCHEMES: [&str; 2] = ["https://", "http://"];

/// Link of a message as written (F201, F382): `http://` or `https://`
/// (ASCII case ignored) followed by at least one character, no blank nor
/// control character, 1 to 2,000 characters. In JSON: a string.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PreviewUrl(String);

impl PreviewUrl {
    /// Validates and builds the link.
    pub fn new(value: impl Into<String>) -> Result<Self, ValidationError> {
        let value = value.into();
        let field = "url";
        check_chars(field, &value, 1, MAX_MESSAGE_CHARS)?;
        if value.chars().any(char::is_control) {
            return Err(ValidationError::ControlCharacter { field });
        }
        if value.chars().any(char::is_whitespace) {
            return Err(ValidationError::ForbiddenCharacter { field });
        }
        let scheme = SCHEMES.iter().find(|scheme| {
            value
                .get(..scheme.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
        });
        match scheme {
            Some(scheme) if value.len() > scheme.len() => Ok(Self(value)),
            Some(_) | None => Err(ValidationError::Inconsistent { field }),
        }
    }

    /// The link, as written.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Normalised address of a link (F417): printable ASCII only (`!` to `~`,
/// so no blank, no control, no invisible nor bidi character), starting
/// with `http://` or `https://` in lowercase followed by at least one
/// character, 1 to 4,096 characters. The server writes it with the host in
/// ASCII and special characters encoded with `%`. In JSON: a string.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PreviewAddress(String);

impl PreviewAddress {
    /// Validates and builds the address.
    pub fn new(value: impl Into<String>) -> Result<Self, ValidationError> {
        let value = value.into();
        let field = "address";
        check_chars(field, &value, 1, MAX_PREVIEW_ADDRESS_CHARS)?;
        if !value.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(ValidationError::ForbiddenCharacter { field });
        }
        match after_scheme(&value) {
            Some(rest) if !rest.is_empty() && !authority(rest).contains('@') => Ok(Self(value)),
            Some(_) | None => Err(ValidationError::Inconsistent { field }),
        }
    }

    /// The address.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// What follows `http://` or `https://`: the host, then its port, path,
    /// query and fragment, if any. Never empty: checked at construction.
    pub(crate) fn after_scheme(&self) -> &str {
        after_scheme(&self.0).unwrap_or_default()
    }
}

/// Host and port of what follows the scheme: up to the first `/`, `?` or
/// `#`. An `@` there is a user name (`https://bank.example:x@evil.test/`
/// opens `evil.test`): refused.
fn authority(after_scheme: &str) -> &str {
    let end = after_scheme
        .find(['/', '?', '#'])
        .unwrap_or(after_scheme.len());
    &after_scheme[..end]
}

/// What follows `http://` or `https://` (lowercase), if the address
/// starts with one of them.
fn after_scheme(value: &str) -> Option<&str> {
    SCHEMES.iter().find_map(|scheme| value.strip_prefix(scheme))
}

impl TryFrom<String> for PreviewUrl {
    type Error = ValidationError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<PreviewUrl> for String {
    fn from(url: PreviewUrl) -> Self {
        url.0
    }
}

impl TryFrom<String> for PreviewAddress {
    type Error = ValidationError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<PreviewAddress> for String {
    fn from(address: PreviewAddress) -> Self {
        address.0
    }
}
