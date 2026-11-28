//! Report de changements sur un autre document que celui dont ils viennent.
//!
//! Le miroir calcule les changements du fichier depuis sa dernière version
//! synchronisée, puis les reporte sur l'état courant : ce que les clients
//! ont changé entre-temps reste. Le report passe par la retouche
//! (`patch`) de la forme canonique de l'état, puis par l'analyse : aucune
//! règle n'est réécrite ici.

use toml_edit::DocumentMut;

use super::diff::Change;
use super::document::ConfigDocument;
use super::parse::{ParseError, parse};
use super::patch::{PatchError, patch};
use super::render::canonical;

/// Les changements ne s'appliquent pas à l'état courant.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum RebaseError {
    /// Un élément visé a disparu de l'état (supprimé depuis un client).
    #[error("{0}")]
    Patch(#[from] PatchError),
    /// Le résultat n'est pas un document valide (doublon, par exemple).
    #[error("{0}")]
    Parse(#[from] ParseError),
    /// La forme canonique n'a pas pu être relue : défaut du moteur.
    #[error("forme canonique illisible : {0}")]
    Canonical(String),
}

/// Document obtenu en appliquant `changes` à `state`.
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

    const BASE: &str = "config_version = 2\nname = \"S\"\nmax_users = 10\n\
        default_bitrate_kbps = 64\nadmins = []\n\
        [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 1\naudio_port = 2\n";

    fn doc(blocks: &str) -> ConfigDocument {
        parse(&format!("{BASE}{blocks}")).unwrap()
    }

    const ROOT: &str = "[[channels]]\nid = 1\nname = \"a\"\ntype = \"text\"\n";
    const CLIENT: &str = "[[channels]]\nid = 2\nname = \"client\"\ntype = \"text\"\n";

    /// Le fichier renomme « a » pendant qu'un client a créé un canal : le
    /// renommage est reporté, le canal du client reste.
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
