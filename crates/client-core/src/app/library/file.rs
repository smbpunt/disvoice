//! `library.json` file, next to `servers.json` (F179). Tolerant
//! reading: an unreadable value loses only itself (address,
//! folder with a refused name, unknown color or sort), an unreadable file
//! gives an empty arrangement. Blocking calls, outside Tokio tasks.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::super::audio_prefs::lenient;
use super::super::monogram::Tint;
use super::{Folder, FolderName, Library, SortMode};
use crate::address::ServerAddress;
use crate::files::{Visibility, write_atomic};

/// Name of the arrangement file in the client folder.
pub(crate) const LIBRARY_FILE: &str = "library.json";

/// Copy of an unreadable `library.json`, kept before it is rewritten.
pub(crate) const LIBRARY_BACKUP: &str = "library.json.bak";

/// Version of the file format.
const FORMAT_VERSION: u32 = 1;

/// Error reading or writing the arrangement.
#[derive(Debug, thiserror::Error)]
pub(crate) enum LibraryError {
    /// Reading or writing the file.
    #[error("rangement des serveurs : {0}")]
    Io(#[from] std::io::Error),
    /// Unreadable content.
    #[error("rangement des serveurs invalide : {0}")]
    Invalid(String),
    /// File of another version.
    #[error("rangement des serveurs invalide : version {0} inconnue")]
    Version(u32),
}

/// Content of the file; on reading, the folders are read back one by one
/// (`F` is `serde_json::Value`): a damaged folder loses only itself.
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

/// List of texts read back without making the file fail: what is not
/// a text is ignored, and what is not a list is an empty list.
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

/// Readable addresses of a list, the others ignored.
fn addresses(texts: &[String]) -> impl Iterator<Item = ServerAddress> + '_ {
    texts.iter().filter_map(|text| text.parse().ok())
}

impl Library {
    /// Reads the arrangement back from the folder: empty if there is none; error if
    /// the file is not a JSON object of the right version.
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

    /// Reads the arrangement back; unreadable, an empty arrangement and a
    /// log line, without a banner: the servers all stay displayed. The
    /// unreadable file is first copied to `library.json.bak`, so as not
    /// to be lost on the first rewrite.
    pub(crate) fn load_or_default(dir: &Path) -> Self {
        Self::load(dir).unwrap_or_else(|error| {
            let backup = dir.join(LIBRARY_BACKUP);
            match std::fs::copy(dir.join(LIBRARY_FILE), &backup) {
                Ok(_) => tracing::warn!(
                    "{error}: empty server arrangement, old file copied to {}",
                    backup.display()
                ),
                Err(copy) => {
                    tracing::warn!("{error}: empty server arrangement, copy impossible ({copy})")
                }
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
            // A server already arranged stays in the first folder read.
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
        // Stable order from one write to the next.
        servers.sort();
        FolderFile {
            name: folder.name.as_str().to_owned(),
            color: Some(folder.color),
            collapsed: folder.collapsed,
            servers,
        }
    }

    /// Saves the arrangement in the folder (F179).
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
