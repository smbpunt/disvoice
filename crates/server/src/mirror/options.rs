//! Options that the configuration file does not write, pure logic (F627, F628).
//!
//! One that the last synchronized version does not have either is new: this
//! server knows it, and the one that wrote the file did not. The file is read as
//! if it had it, with the value of the server, and gets it at the next writing.
//! One that only the file lacks was removed by its admin, and its absence has a
//! meaning.

use super::startup::{Content, classify_read};
use super::sync::Synced;
use super::{described, record::Header, record::Record};
use crate::config::{
    CompleteError, ConfigDocument, ConfigOption, ParseError, absent_options, complete,
};
use crate::provisioning::InvalidConfig;

/// `text`, with those of `options` that it does not write, as `state` has them.
/// What is refused is located in `text`; one that cannot be completed without
/// changing the rest is refused too: read without its options, it would undo
/// them.
pub(super) fn with_options(
    text: &str,
    options: &[ConfigOption],
    state: &ConfigDocument,
) -> Result<Synced, ParseError> {
    if options.is_empty() {
        return Synced::parse(text);
    }
    match complete(text, options, state) {
        Ok(completed) => Ok(Synced {
            text: completed.text,
            document: completed.document,
        }),
        Err(CompleteError::Refused(error)) => Err(error),
        Err(CompleteError::Altered) => Err(ParseError::not_completed()),
    }
}

/// The same with every option: nothing says that one was removed.
pub(super) fn with_every_option(text: &str, state: &ConfigDocument) -> Result<Synced, ParseError> {
    with_options(text, &ConfigOption::all(), state)
}

/// Options that `file` has and that its content on disk, `disk`, does not.
pub(super) fn unshown(disk: &str, file: &Synced) -> Result<Vec<ConfigOption>, ParseError> {
    let still_absent = absent_options(&file.text)?;
    let mut unshown = absent_options(disk)?;
    unshown.retain(|option| !still_absent.contains(option));
    Ok(unshown)
}

/// The last synchronized version `text`, with the options that the server which
/// wrote it did not know, as `state`, the database, has them.
///
/// Of an older format, only its network, already in `state`, still says
/// something: the database stands for the rest, which nothing but the clients
/// and that version changed.
pub(super) fn caught_up(
    (header, text): (Header, &str),
    state: &ConfigDocument,
) -> Result<Record, InvalidConfig> {
    // Empty for a text that the reading refuses, and says why.
    let mut new = absent_options(text).unwrap_or_default();
    new.retain(|option| !header.left_out.contains(option));
    match classify_read(text, with_options(text, &new, state)) {
        Content::Current(synced) => {
            let mut options = unshown(text, &synced)?;
            options.extend(header.options);
            Ok(Record {
                synced,
                unwritten: header.unwritten,
                options,
                gone: header.gone,
            })
        }
        Content::Legacy(_) => Ok(Record::from(described(state.clone()))),
        Content::Invalid(error) => Err(error),
    }
}
