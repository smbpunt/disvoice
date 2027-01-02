//! Format version of a configuration file, read before anything else.

use toml_edit::Table;

use super::super::document::SUPPORTED_VERSION;
use super::super::vocabulary as word;
use super::{Location, ParseError, Problem, toml_of};

/// Rule for `config_version`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum VersionRule {
    /// File on disk: the version is mandatory, a file without
    /// version is in the old format (V1).
    Required,
    /// Text given by the code: the version, if written, is 3.
    Implied,
}

/// `config_version` equal to 3, present if the rule requires it.
pub(super) fn check_version(text: &str, root: &Table, rule: VersionRule) -> Result<(), ParseError> {
    let Some(item) = root.get(word::CONFIG_VERSION) else {
        return match rule {
            VersionRule::Implied => Ok(()),
            VersionRule::Required => Err(ParseError {
                location: Location::START,
                problem: Problem::MissingVersion,
            }),
        };
    };
    if item.as_integer() == Some(SUPPORTED_VERSION) {
        return Ok(());
    }
    if item.as_integer() == Some(SUPPORTED_VERSION - 1) {
        return Err(ParseError {
            location: Location::of_span(text, item.span()),
            problem: Problem::PreviousVersion,
        });
    }
    let shown = item
        .as_value()
        .map_or_else(|| item.type_name().to_owned(), |v| v.to_string());
    Err(ParseError {
        location: Location::of_span(text, item.span()),
        problem: Problem::UnsupportedVersion(shown.trim().to_owned()),
    })
}

/// Version of a file written for a more recent server, which this one must not
/// guess at (F630); `None` for any other text.
pub(crate) fn newer_version(text: &str) -> Option<i64> {
    let toml = toml_of(text).ok()?;
    let version = toml.as_table().get(word::CONFIG_VERSION)?.as_integer()?;
    (version > SUPPORTED_VERSION).then_some(version)
}
