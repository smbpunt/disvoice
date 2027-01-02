//! Reading of a file that may lack lines, to complete it (F627): which options
//! it writes, where its sections are and how it names the roles. What is there
//! is only judged by the strict reading, once the file is complete.

use toml_edit::{Document, Table};

use super::super::document::RoleEntry;
use super::fields::Fields;
use super::{ParseError, VersionRule, check_version, roles, toml_of, unknown};

/// File of the current version, where lines may be missing.
pub(in crate::config) struct PartialFile<'a> {
    text: &'a str,
    toml: Document<&'a str>,
}

/// Reads the syntax and the version of a file, and nothing else.
pub(in crate::config) fn partial(text: &str) -> Result<PartialFile<'_>, ParseError> {
    let toml = toml_of(text)?;
    check_version(text, toml.as_table(), VersionRule::Required)?;
    Ok(PartialFile { text, toml })
}

impl<'a> PartialFile<'a> {
    /// Text of the file.
    pub(in crate::config) fn text(&self) -> &'a str {
        self.text
    }

    /// Fields out of any section, and the sections.
    pub(in crate::config) fn root(&self) -> &Table {
        self.toml.as_table()
    }

    /// A section, unless the file has none.
    pub(in crate::config) fn section(
        &self,
        name: &'static str,
    ) -> Result<Option<&Table>, ParseError> {
        Fields::any(self.text, self.root()).optional_table(name)
    }

    /// Its roles, by themselves.
    pub(in crate::config) fn roles(&self) -> Result<Vec<RoleEntry>, ParseError> {
        roles::roles(&Fields::any(self.text, self.root()))
            .map_err(|error| unknown::with_others(error, self.root()))
    }
}
