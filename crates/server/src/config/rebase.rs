//! Carrying of changes over a document other than the one they come from.
//!
//! The mirror computes the changes of the file since its last
//! synchronized version, then carries them over to the current state: what the clients
//! changed in the meantime stays. The carrying goes through the patching
//! (`patch`) of the canonical form of the state, then through parsing: no
//! rule is rewritten here.

use toml_edit::DocumentMut;

use super::diff::Change;
use super::document::ConfigDocument;
use super::parse::{ParseError, parse};
use super::patch::{PatchError, patch};
use super::render::canonical;

/// The changes do not apply to the current state.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum RebaseError {
    /// A targeted element disappeared from the state (deleted from a client).
    #[error("{0}")]
    Patch(#[from] PatchError),
    /// The result is not a valid document (duplicate, for example).
    #[error("{0}")]
    Parse(#[from] ParseError),
    /// The canonical form could not be re-read: engine defect.
    #[error("forme canonique illisible : {0}")]
    Canonical(String),
}

/// Document obtained by applying `changes` to `state`.
pub(crate) fn rebase(
    state: &ConfigDocument,
    changes: &[Change],
) -> Result<ConfigDocument, RebaseError> {
    let mut file: DocumentMut = canonical(state)
        .parse()
        .map_err(|error: toml_edit::TomlError| RebaseError::Canonical(error.to_string()))?;
    patch(&mut file, changes)?;
    Ok(parse(&file.to_string())?)
}

#[cfg(test)]
mod tests {
    use super::super::diff::diff;
    use super::*;
    use crate::channel_settings::fixtures::STARTING_DEFAULTS;

    const BASE: &str = "config_version = 3\nname = \"S\"\nmax_users = 10\nadmins = []\n\
        [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 1\naudio_port = 2\n";

    fn doc(blocks: &str) -> ConfigDocument {
        parse(&format!("{BASE}{STARTING_DEFAULTS}{blocks}")).unwrap()
    }

    const ROOT: &str = "[[channels]]\nid = 1\nname = \"a\"\ntype = \"text\"\n";
    const CLIENT: &str = "[[channels]]\nid = 2\nname = \"client\"\ntype = \"text\"\n";

    /// The file renames "a" while a client created a channel: the
    /// renaming is carried over, the client's channel stays.
    #[test]
    fn file_changes_keep_what_clients_did_meanwhile() {
        let synced = doc(ROOT);
        let file = doc(&ROOT.replace("\"a\"", "\"b\""));
        let state = doc(&format!("{ROOT}{CLIENT}"));
        let target = rebase(&state, &diff(&synced, &file)).unwrap();
        let expected = doc(&format!("{}{CLIENT}", ROOT.replace("\"a\"", "\"b\"")));
        assert_eq!(target, expected);
    }

    #[test]
    fn creations_without_id_are_carried() {
        let synced = doc(ROOT);
        let file = doc(&format!(
            "{ROOT}[[channels]]\nname = \"neuf\"\ntype = \"voice\"\n"
        ));
        let state = doc(ROOT);
        let target = rebase(&state, &diff(&synced, &file)).unwrap();
        assert_eq!(target, file);
    }

    #[test]
    fn a_change_to_a_channel_deleted_meanwhile_is_refused() {
        let synced = doc(ROOT);
        let file = doc(&ROOT.replace("\"a\"", "\"b\""));
        let state = doc("");
        let error = rebase(&state, &diff(&synced, &file)).unwrap_err();
        assert!(matches!(
            error,
            RebaseError::Patch(PatchError::MissingChannel(_))
        ));
    }
}
