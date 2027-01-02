//! Completion of a configuration file (F627): the options that it does not
//! write are added to its text, with their comment and the value of the
//! database. Everything else stays as it is, to the byte.
//!
//! Which ones to add is up to the caller: one that the admin removed is not a
//! new one (F628), and only the last synchronized version tells them apart.

use std::fmt;

use disvoice_protocol::RoleNameKey;

use super::document::{ConfigDocument, Renames, recognized};
use super::parse::{ParseError, PartialFile, parse, partial};
use super::render::{Style, build};
use super::vocabulary as word;
use insert::{Insertions, has_value};

mod check;
mod insert;

/// An option of the file, out of the blocks: a role, a ban, a channel or a
/// category is never completed, since what it does not say has a meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ConfigOption {
    /// Its section; none at the root of the file.
    section: Option<&'static str>,
    /// Its name.
    key: &'static str,
}

impl fmt::Display for ConfigOption {
    /// Its name, after the one of its section: `storage.gif_library`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.section {
            Some(section) => write!(f, "{section}.{}", self.key),
            None => f.write_str(self.key),
        }
    }
}

impl ConfigOption {
    /// Every option that the server reads.
    pub(crate) fn all() -> Vec<Self> {
        options().collect()
    }

    /// The option of this name, as [`fmt::Display`] writes it.
    pub(crate) fn named(name: &str) -> Option<Self> {
        options().find(|option| option.to_string() == name)
    }
}

/// Every option that the server reads, in the order of a new file; the version
/// of the format, which says how to read them, is not one.
fn options() -> impl Iterator<Item = ConfigOption> {
    let apart = |key: &str| {
        key == word::CONFIG_VERSION
            || word::BLOCKS.contains(&key)
            || word::SECTIONS.iter().any(|(section, _)| *section == key)
    };
    let root = word::ROOT_KEYS.iter().filter(move |key| !apart(key));
    let root = root.map(|key| ConfigOption { section: None, key });
    let inside = word::SECTIONS.iter().flat_map(|(section, keys)| {
        keys.iter().map(|key| ConfigOption {
            section: Some(section),
            key,
        })
    });
    root.chain(inside)
}

/// Completed file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Completed {
    /// Its text; the one received if nothing was added.
    pub(crate) text: String,
    /// What it says, read strictly.
    pub(crate) document: ConfigDocument,
    /// The options added.
    pub(crate) added: Vec<ConfigOption>,
}

/// File that cannot be completed; it must stay as it is.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum CompleteError {
    /// It is refused for something else than the lines added. The location is
    /// the one in the text received.
    #[error(transparent)]
    Refused(#[from] ParseError),
    /// Engine defect: completed, it would say something else.
    #[error("the completed file would not say the same thing")]
    Altered,
}

/// The options that a file does not write, those without a starting value
/// included. Refuses a text that is not a file of the current version.
pub(crate) fn absent_options(text: &str) -> Result<Vec<ConfigOption>, ParseError> {
    absent(&partial(text)?)
}

fn absent(file: &PartialFile<'_>) -> Result<Vec<ConfigOption>, ParseError> {
    let mut absent = Vec::new();
    for option in options() {
        let table = match option.section {
            Some(section) => file.section(section)?,
            None => Some(file.root()),
        };
        if !table.is_some_and(|table| table.contains_key(option.key)) {
            absent.push(option);
        }
    }
    Ok(absent)
}

/// The options that a file, which says `document`, could write and does not:
/// each has the value that its absence means. Those without a value are not
/// among them.
pub(crate) fn left_out(
    text: &str,
    document: &ConfigDocument,
) -> Result<Vec<ConfigOption>, ParseError> {
    let rendered = build(document, Style::Bare);
    let mut absent = absent_options(text)?;
    absent.retain(|option| has_value(&rendered, *option));
    Ok(absent)
}

/// Adds to a file those of `options` that it does not write, as `state` has
/// them. One that `state` does not have, such as a quota, is left out. The
/// result is a file that the strict reading accepts.
pub(crate) fn complete(
    text: &str,
    options: &[ConfigOption],
    state: &ConfigDocument,
) -> Result<Completed, CompleteError> {
    let file = partial(text)?;
    let mut wanted = absent(&file)?;
    wanted.retain(|option| options.contains(option));
    let quotes = |option: &ConfigOption| option.section == Some(word::DEFAULTS);
    let state = if wanted.iter().any(quotes) {
        &quoted_as_in(&file, state)?
    } else {
        state
    };
    let (insertions, added) = Insertions::of(&file, &wanted, &build(state, Style::Commented))?;
    let completed = insertions.apply();
    let document = parse(&completed).map_err(|error| insertions.located_before(error))?;
    if !check::adds_only(text, &completed, &added) || !check::says(&document, state, &added) {
        return Err(CompleteError::Altered);
    }
    Ok(Completed {
        text: completed,
        document,
        added,
    })
}

/// `state`, its roles quoted by the names that the file gives them: either side
/// may have renamed one without the other. A role that the file does not have
/// is quoted no more, as when it is deleted: a name that it has left behind
/// must not open anything to another role.
fn quoted_as_in(
    file: &PartialFile<'_>,
    state: &ConfigDocument,
) -> Result<ConfigDocument, ParseError> {
    let roles = file.roles()?;
    let ranks = recognized(state.roles(), &roles);
    let known = ranks.iter().map(|rank| state.roles().get((*rank)?));
    let names: Renames = known
        .zip(&roles)
        .filter_map(|(known, role)| Some((known?.name.key(), role.name.clone())))
        .collect();
    let all = state.roles().iter().map(|role| role.name.key());
    let gone: Vec<RoleNameKey> = all.filter(|key| !names.contains_key(key)).collect();
    Ok(state.unquoted(&gone).requoted(&names))
}
