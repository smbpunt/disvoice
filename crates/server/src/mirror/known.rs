//! What is known at startup: the configuration file, whether its version can be
//! read, and the last synchronized version.

use std::path::Path;

use super::options::{caught_up, with_every_option};
use super::record::{Header, Record, split};
use super::write::{blocking, read_optional};
use super::{MirrorPaths, state};
use crate::config::{SUPPORTED_VERSION, network_of, newer_version};
use crate::server::StartError;
use crate::storage::Database;

/// Refuses the configuration file of a more recent server (F630). To be called
/// before the database is opened: it would be copied and migrated for nothing.
pub(crate) fn refuse_newer(file: &Path) -> Result<(), StartError> {
    let text = read_optional(file).map_err(|error| {
        StartError::Config(format!("{} cannot be read: {error}", file.display()))
    })?;
    match text.as_deref().and_then(newer_version) {
        None => Ok(()),
        Some(version) => Err(StartError::Config(format!(
            "{} is in format version {version}, but this server only knows versions up to {SUPPORTED_VERSION}: a \
             more recent server wrote it. Update the server, or put back the configuration file \
             and the data folder that this version had. Nothing was changed",
            file.display()
        ))),
    }
}

/// Contents of the configuration file and of the last synchronized version.
pub(super) async fn read_files(
    paths: &MirrorPaths,
) -> std::io::Result<(Option<String>, Option<String>)> {
    let (file, synced) = (paths.file.clone(), paths.synced.clone());
    blocking(move || Ok((read_optional(&file)?, read_optional(&synced)?))).await
}

/// Reads the last synchronized version `text`, next to the content `file` of
/// the configuration file; an unreadable one is ignored.
pub(super) async fn last_record(
    database: &Database,
    text: String,
    file: Option<&str>,
) -> Result<Option<Record>, StartError> {
    let read = match read_last(text, file) {
        Ok((header, text)) => match network_of(&text) {
            Ok(network) => {
                let state = state(database, &network).await?;
                caught_up((header, &text), &state).map_err(|error| error.to_string())
            }
            Err(error) => Err(error.to_string()),
        },
        Err(error) => Err(error),
    };
    Ok(read
        .inspect_err(|error| {
            tracing::warn!("last synchronized version unreadable, ignored: {error}");
        })
        .ok())
}

/// The last synchronized version: the content `file` if the server was about to
/// write it, and was stopped just after.
fn read_last(text: String, file: Option<&str>) -> Result<(Header, String), String> {
    let (header, text) = split(text).map_err(|error| error.to_string())?;
    Ok(match file.filter(|file| header.announced(file)) {
        Some(file) => (header.once_written(), file.to_owned()),
        None => (header, text),
    })
}

/// The configuration file `text`, of which nothing is known, with all that it
/// does not write: the database is right. Left as it is if it is refused.
pub(super) async fn filled(database: &Database, text: &str) -> Result<String, StartError> {
    let Ok(network) = network_of(text) else {
        return Ok(text.to_owned());
    };
    let state = state(database, &network).await?;
    let filled = with_every_option(text, &state);
    Ok(filled.map_or_else(|_| text.to_owned(), |filled| filled.text))
}
