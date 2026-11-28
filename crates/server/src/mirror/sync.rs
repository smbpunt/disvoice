//! Décisions du miroir, logique pure : que faire d'un contenu du fichier,
//! d'un changement de la base, et comment retoucher le fichier pour qu'il
//! décrive l'état (F52, F80 à F82).
//!
//! Un changement du fichier est sa différence avec la dernière version
//! synchronisée, reportée sur l'état courant par `provisioning` ; jamais le
//! fichier entier imposé à l'état. Ce que les clients ont changé pendant
//! que le fichier était invalide n'est donc pas annulé.

use disvoice_protocol::ChannelId;
use toml_edit::DocumentMut;

use crate::config::{
    Change, ConfigDocument, MessageCounts, NetworkConfig, ParseError, PatchError, diff, parse,
    patch,
};
use crate::provisioning::{InvalidConfig, parse_text, plan_for};

/// Contenu du fichier : son texte, commentaires compris, et ce qu'il dit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Synced {
    /// Texte du fichier.
    pub(crate) text: String,
    /// Document qu'il décrit.
    pub(crate) document: ConfigDocument,
}

impl Synced {
    /// Lit un texte version 2.
    pub(crate) fn read(text: String) -> Result<Self, InvalidConfig> {
        let document = parse_text(&text)?;
        Ok(Self { text, document })
    }

    /// Réseau décrit par le fichier.
    pub(crate) fn network(&self) -> &NetworkConfig {
        self.document.network()
    }
}

/// Changements d'un fichier à appliquer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileChange {
    /// Le fichier lu.
    pub(crate) file: Synced,
    /// Sa différence avec la dernière version synchronisée ; vide si seuls
    /// les commentaires ont changé.
    pub(crate) changes: Vec<Change>,
    /// La section `[network]` a changé : signalé, sans effet à chaud (F79).
    pub(crate) network_changed: bool,
}

/// Que faire d'un contenu du fichier, stable sur deux lectures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FileDecision {
    /// Rien : c'est la dernière version synchronisée.
    Ignore,
    /// Fichier invalide : signalé dans les logs, jamais écrasé (F82).
    Reject(InvalidConfig),
    /// Changements à appliquer à la base, puis fichier à réécrire.
    Apply(FileChange),
}

/// Que faire quand un client a changé la configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BaseDecision {
    /// Réécrire le fichier depuis l'état (F80).
    Rewrite,
    /// Attendre : le fichier est invalide ou en conflit, on n'y touche
    /// pas ; ses changements seront réécrits une fois le fichier corrigé.
    Wait,
}

/// Le fichier suit-il l'état ?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileStatus {
    /// Le fichier est la dernière version synchronisée.
    InSync,
    /// Son dernier contenu a été refusé.
    Rejected,
}

/// Mémoire du miroir : dernière version synchronisée, état du fichier.
#[derive(Debug, Clone)]
pub(crate) struct Mirror {
    synced: Synced,
    status: FileStatus,
}

/// Aucun message : les plans du miroir ne servent qu'à valider.
struct NoMessages;

impl MessageCounts for NoMessages {
    fn message_count(&self, _channel: ChannelId) -> u64 {
        0
    }
}

impl Mirror {
    /// Miroir synchronisé.
    pub(crate) fn new(synced: Synced) -> Self {
        Self {
            synced,
            status: FileStatus::InSync,
        }
    }

    /// Dernière version synchronisée.
    pub(crate) fn synced(&self) -> &Synced {
        &self.synced
    }

    /// Décision devant le contenu `text` du fichier.
    pub(crate) fn on_file(&self, text: &str) -> FileDecision {
        if self.status == FileStatus::InSync && text == self.synced.text {
            return FileDecision::Ignore;
        }
        match change_from(&self.synced.document, text) {
            Ok(change) => FileDecision::Apply(change),
            Err(error) => FileDecision::Reject(error),
        }
    }

    /// Décision quand la base a changé.
    pub(crate) fn on_base_change(&self) -> BaseDecision {
        match self.status {
            FileStatus::InSync => BaseDecision::Rewrite,
            FileStatus::Rejected => BaseDecision::Wait,
        }
    }

    /// Le dernier contenu du fichier est refusé.
    pub(crate) fn reject(&mut self) {
        self.status = FileStatus::Rejected;
    }

    /// Fichier et base de nouveau d'accord sur `synced`.
    pub(crate) fn settle(&mut self, synced: Synced) {
        self.synced = synced;
        self.status = FileStatus::InSync;
    }
}

/// Changements de `text` depuis `synced`, validés : syntaxe, identifiants
/// connus, dernier admin, type de canal inchangé ; chaque refus situé.
pub(crate) fn change_from(
    synced: &ConfigDocument,
    text: &str,
) -> Result<FileChange, InvalidConfig> {
    let file = Synced::read(text.to_owned())?;
    let plan = plan_for(synced, &file.document, text, &NoMessages)?;
    Ok(FileChange {
        network_changed: file.network() != synced.network(),
        changes: plan.changes().to_vec(),
        file,
    })
}

/// Retouche impossible : défaut du moteur, le fichier n'est pas écrit.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum RewriteError {
    /// Le texte du fichier n'est pas du TOML.
    #[error("fichier illisible : {0}")]
    Toml(String),
    /// Un élément à retoucher manque au fichier.
    #[error(transparent)]
    Patch(#[from] PatchError),
    /// Le fichier retouché n'est pas valide.
    #[error("fichier retouché invalide : {0}")]
    Parse(#[from] ParseError),
}

/// Fichier `file` retouché pour décrire `state`, commentaires conservés et
/// identifiants des éléments créés écrits (F80) ; `None` s'il le décrit
/// déjà. `state` doit être lu avec le réseau du fichier.
pub(crate) fn rewrite(
    file: &Synced,
    state: &ConfigDocument,
) -> Result<Option<Synced>, RewriteError> {
    let changes = diff(&file.document, state);
    if changes.is_empty() {
        return Ok(None);
    }
    let mut toml: DocumentMut = file
        .text
        .parse()
        .map_err(|error: toml_edit::TomlError| RewriteError::Toml(error.to_string()))?;
    patch(&mut toml, &changes)?;
    let text = toml.to_string();
    let document = parse(&text)?;
    Ok(Some(Synced { text, document }))
}

#[cfg(test)]
mod tests;
