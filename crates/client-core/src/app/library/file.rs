//! Fichier `library.json`, à côté de `servers.json` (F179). Lecture
//! tolérante : une valeur illisible ne fait perdre qu'elle-même (adresse,
//! dossier au nom refusé, couleur ou tri inconnus), un fichier illisible
//! donne un rangement vide. Appels bloquants, hors des tâches Tokio.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::super::audio_prefs::lenient;
use super::super::monogram::Tint;
use super::{Folder, FolderName, Library, SortMode};
use crate::address::ServerAddress;
use crate::files::{Visibility, write_atomic};

/// Nom du fichier du rangement dans le dossier du client.
pub(crate) const LIBRARY_FILE: &str = "library.json";

/// Copie d'un `library.json` illisible, gardée avant qu'il soit réécrit.
pub(crate) const LIBRARY_BACKUP: &str = "library.json.bak";

/// Version du format du fichier.
const FORMAT_VERSION: u32 = 1;

/// Erreur de lecture ou d'écriture du rangement.
#[derive(Debug, thiserror::Error)]
pub(crate) enum LibraryError {
    /// Lecture ou écriture du fichier.
    #[error("rangement des serveurs : {0}")]
    Io(#[from] std::io::Error),
    /// Contenu illisible.
    #[error("rangement des serveurs invalide : {0}")]
    Invalid(String),
    /// Fichier d'une autre version.
    #[error("rangement des serveurs invalide : version {0} inconnue")]
    Version(u32),
}

/// Contenu du fichier ; à la lecture, les dossiers sont relus un à un
/// (`F` vaut `serde_json::Value`) : un dossier abîmé ne fait perdre que lui.
#[derive(Serialize, Deserialize, Default)]
#[serde(
    default,
    bound(deserialize = "F: serde::de::DeserializeOwned + Default")
)]
struct LibraryFile<F> {
    version: u32,
    #[serde(deserialize_with = "lenient")]
    sort: SortMode,
    #[serde(deserialize_with = "strings")]
    favorites: Vec<String>,
    #[serde(deserialize_with = "strings")]
    manual: Vec<String>,
    #[serde(deserialize_with = "lenient")]
    folders: Vec<F>,
}

#[derive(Serialize, Deserialize)]
struct FolderFile {
    name: String,
    #[serde(default, deserialize_with = "lenient")]
    color: Option<Tint>,
    #[serde(default, deserialize_with = "lenient")]
    collapsed: bool,
    #[serde(default, deserialize_with = "strings")]
    servers: Vec<String>,
}

/// Liste de textes relue sans faire échouer le fichier : ce qui n'est pas
/// un texte est ignoré, et ce qui n'est pas une liste vaut une liste vide.
fn strings<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let items = match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::Array(items) => items,
        _ => Vec::new(),
    };
    Ok(items
        .into_iter()
        .filter_map(|item| item.as_str().map(str::to_owned))
        .collect())
}

/// Adresses lisibles d'une liste, les autres ignorées.
fn addresses(texts: &[String]) -> impl Iterator<Item = ServerAddress> + '_ {
    texts.iter().filter_map(|text| text.parse().ok())
}

impl Library {
    /// Relit le rangement du dossier : vide s'il n'y en a pas ; erreur si
    /// le fichier n'est pas un objet JSON de la bonne version.
    pub(crate) fn load(dir: &Path) -> Result<Self, LibraryError> {
        let path = dir.join(LIBRARY_FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path)?;
        let file: LibraryFile<serde_json::Value> = serde_json::from_str(&text)
            .map_err(|error| LibraryError::Invalid(error.to_string()))?;
        if file.version != FORMAT_VERSION {
            return Err(LibraryError::Version(file.version));
        }
        Ok(Self::from_file(file))
    }

    /// Relit le rangement ; illisible, un rangement vide et une ligne de
    /// journal, sans bandeau : les serveurs restent tous affichés. Le
    /// fichier illisible est d'abord copié dans `library.json.bak`, pour
    /// ne pas être perdu à la première réécriture.
    pub(crate) fn load_or_default(dir: &Path) -> Self {
        Self::load(dir).unwrap_or_else(|error| {
            let backup = dir.join(LIBRARY_BACKUP);
            match std::fs::copy(dir.join(LIBRARY_FILE), &backup) {
                Ok(_) => tracing::warn!(
                    "{error} : rangement des serveurs vide, ancien fichier copié dans {}",
                    backup.display()
                ),
                Err(copy) => tracing::warn!(
                    "{error} : rangement des serveurs vide, copie impossible ({copy})"
                ),
            }
            Self::default()
        })
    }

    fn from_file(file: LibraryFile<serde_json::Value>) -> Self {
        let mut library = Self {
            sort: file.sort,
            ..Self::default()
        };
        for server in addresses(&file.favorites) {
            if !library.is_favorite(&server) {
                library.favorites.push(server);
            }
        }
        for server in addresses(&file.manual) {
            if !library.manual.contains(&server) {
                library.manual.push(server);
            }
        }
        for value in file.folders {
            let Ok(folder) = serde_json::from_value::<FolderFile>(value) else {
                continue;
            };
            let Ok(name) = FolderName::new(&folder.name) else {
                continue;
            };
            let id = library.create_folder(name);
            if let Some(color) = folder.color {
                library.set_color(id, color);
            }
            if folder.collapsed {
                library.toggle_collapsed(id);
            }
            // Un serveur déjà rangé reste dans le premier dossier lu.
            for server in addresses(&folder.servers) {
                library.placement.entry(server).or_insert(id);
            }
        }
        library
    }

    fn to_file(&self) -> LibraryFile<FolderFile> {
        let texts = |servers: &[ServerAddress]| servers.iter().map(ToString::to_string).collect();
        LibraryFile {
            version: FORMAT_VERSION,
            sort: self.sort,
            favorites: texts(&self.favorites),
            manual: texts(&self.manual),
            folders: self
                .folders
                .iter()
                .map(|folder| self.folder_file(folder))
                .collect(),
        }
    }

    fn folder_file(&self, folder: &Folder) -> FolderFile {
        let mut servers: Vec<String> = self
            .placement
            .iter()
            .filter(|(_, id)| **id == folder.id)
            .map(|(server, _)| server.to_string())
            .collect();
        // Ordre stable d'une écriture à l'autre.
        servers.sort();
        FolderFile {
            name: folder.name.as_str().to_owned(),
            color: Some(folder.color),
            collapsed: folder.collapsed,
            servers,
        }
    }

    /// Enregistre le rangement dans le dossier (F179).
    pub(crate) fn save(&self, dir: &Path) -> Result<(), LibraryError> {
        let text = serde_json::to_string_pretty(&self.to_file())
            .map_err(|error| LibraryError::Invalid(error.to_string()))?;
        write_atomic(
            &dir.join(LIBRARY_FILE),
            text.as_bytes(),
            Visibility::Default,
        )?;
        Ok(())
    }
}
