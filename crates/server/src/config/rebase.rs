//! Carrying of changes over a document other than the one they come from.
//!
//! The mirror computes the changes of the file since its last
//! synchronized version, then carries them over to the current state: what the clients
//! changed in the meantime stays. The carrying goes through the patching
//! (`patch`) of the canonical form of the state, then through parsing: no
//! rule is rewritten here.

use disvoice_protocol::{RoleName, ValidationError};
use toml_edit::DocumentMut;

use super::diff::{Change, diff};
use super::document::{ConfigDocument, DocumentError, Renames, RoleEntry};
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
    /// A role that a client renamed has the name of another one of the file.
    #[error(transparent)]
    Document(#[from] DocumentError),
    /// A name could not be given to a role that is gone.
    #[error("{0}")]
    Name(#[from] ValidationError),
    /// The canonical form could not be re-read: engine defect.
    #[error("forme canonique illisible : {0}")]
    Canonical(String),
}

/// Changes of the file since its last synchronized version, to apply to `state`.
/// The file quotes the roles by their names, and the clients may have changed
/// them meanwhile: both versions are first named as in `state`.
pub(crate) fn since(
    (synced, file): (&ConfigDocument, &ConfigDocument),
    state: &ConfigDocument,
) -> Result<Vec<Change>, RebaseError> {
    let synced = &synced.identified(state.roles());
    let mut names = Meanwhile::default();
    for role in synced.roles() {
        names.follow(role, file, state)?;
    }
    Ok(diff(
        &synced.renamed(&names.synced)?,
        &file.renamed(&names.file)?,
    ))
}

/// The names that the roles of each version of the file have from now on.
#[derive(Default)]
struct Meanwhile {
    synced: Renames,
    file: Renames,
}

impl Meanwhile {
    /// `role`, of the synchronized version, is named as in `state`; but one that
    /// the file renames has the name that the file says. One that a client
    /// deleted leaves its name to whoever took it.
    fn follow(
        &mut self,
        role: &RoleEntry,
        file: &ConfigDocument,
        state: &ConfigDocument,
    ) -> Result<(), RebaseError> {
        let Some(id) = role.id else { return Ok(()) };
        let named = |document: &ConfigDocument| {
            let role = document.roles().iter().find(|role| role.id == Some(id))?;
            Some(role.name.clone())
        };
        let taken = || {
            let mut others = state.roles().iter();
            others.any(|other| other.name.key() == role.name.key())
        };
        let now = match named(state) {
            Some(now) if now == role.name => return Ok(()),
            Some(now) => now,
            None if taken() => RoleName::new(format!("rôle supprimé {id}"))?,
            None => return Ok(()),
        };
        if named(file).as_ref() == Some(&role.name) {
            self.file.insert(role.name.key(), now.clone());
        }
        self.synced.insert(role.name.key(), now);
        Ok(())
    }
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
