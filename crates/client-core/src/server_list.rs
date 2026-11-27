//! Serveurs ajoutés par l'utilisateur (F01, F05), dans l'ordre de la barre
//! latérale, gardés d'un lancement à l'autre.
//!
//! Le mot de passe serveur n'est jamais écrit sur le disque : il ne sert
//! qu'à l'authentification, le gestionnaire de serveurs le garde en mémoire
//! pour les reconnexions, et l'interface le redemande au lancement quand le
//! serveur répond `wrong_password`. Un fichier en clair dans le dossier du
//! client ne protégerait rien de plus qu'une saisie, et exposerait un secret
//! partagé par tous les membres du serveur.

use std::path::Path;

use disvoice_protocol::Nickname;
use serde::{Deserialize, Serialize};

use crate::address::ServerAddress;
use crate::files::{Visibility, write_atomic};

/// Nom du fichier de la liste dans le dossier du client.
pub const SERVER_LIST_FILE: &str = "servers.json";

/// Version du format du fichier.
const FORMAT_VERSION: u32 = 1;

/// Erreur de lecture ou d'écriture de la liste.
#[derive(Debug, thiserror::Error)]
pub enum ServerListError {
    /// Lecture ou écriture du fichier.
    #[error("liste des serveurs : {0}")]
    Io(#[from] std::io::Error),
    /// Contenu illisible.
    #[error("liste des serveurs invalide : {0}")]
    Invalid(String),
}

/// Serveur ajouté : ce que l'utilisateur a saisi, sans le mot de passe (F01).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedServer {
    /// Hôte et port.
    pub address: ServerAddress,
    /// Pseudo sur ce serveur.
    pub nickname: Nickname,
}

/// Effet d'un ajout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Added {
    /// Nouveau serveur, placé en fin de liste.
    New,
    /// Serveur déjà présent : pseudo mis à jour, place conservée.
    Updated,
}

/// Liste ordonnée des serveurs ajoutés ; une entrée par adresse (une même
/// identité n'a qu'une session par serveur).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServerList {
    servers: Vec<SavedServer>,
}

#[derive(Serialize, Deserialize)]
struct ListFile {
    version: u32,
    servers: Vec<EntryFile>,
}

#[derive(Serialize, Deserialize)]
struct EntryFile {
    address: String,
    nickname: Nickname,
}

impl ServerList {
    /// Ajoute un serveur, ou met à jour le pseudo d'un serveur déjà présent.
    pub fn add(&mut self, server: SavedServer) -> Added {
        match self
            .servers
            .iter_mut()
            .find(|known| known.address == server.address)
        {
            Some(known) => {
                known.nickname = server.nickname;
                Added::Updated
            }
            None => {
                self.servers.push(server);
                Added::New
            }
        }
    }

    /// Retire un serveur ; rend `true` s'il était présent.
    pub fn remove(&mut self, address: &ServerAddress) -> bool {
        let before = self.servers.len();
        self.servers.retain(|server| server.address != *address);
        self.servers.len() != before
    }

    /// Serveur à cette adresse.
    pub fn get(&self, address: &ServerAddress) -> Option<&SavedServer> {
        self.servers
            .iter()
            .find(|server| server.address == *address)
    }

    /// Serveurs, dans l'ordre d'ajout.
    pub fn iter(&self) -> impl Iterator<Item = &SavedServer> {
        self.servers.iter()
    }

    /// Texte JSON du fichier.
    fn to_json(&self) -> Result<String, ServerListError> {
        let file = ListFile {
            version: FORMAT_VERSION,
            servers: self
                .servers
                .iter()
                .map(|server| EntryFile {
                    address: server.address.to_string(),
                    nickname: server.nickname.clone(),
                })
                .collect(),
        };
        serde_json::to_string_pretty(&file)
            .map_err(|error| ServerListError::Invalid(error.to_string()))
    }

    /// Relit le texte JSON du fichier ; les adresses sont revalidées.
    fn from_json(text: &str) -> Result<Self, ServerListError> {
        let invalid = |error: &dyn std::fmt::Display| ServerListError::Invalid(error.to_string());
        let file: ListFile = serde_json::from_str(text).map_err(|error| invalid(&error))?;
        if file.version != FORMAT_VERSION {
            return Err(invalid(&format!("version {} inconnue", file.version)));
        }
        let mut list = Self::default();
        for entry in file.servers {
            let address = entry.address.parse().map_err(|error| invalid(&error))?;
            list.add(SavedServer {
                address,
                nickname: entry.nickname,
            });
        }
        Ok(list)
    }

    /// Charge la liste du dossier du client ; vide si le fichier n'existe pas.
    pub fn load(dir: &Path) -> Result<Self, ServerListError> {
        let path = dir.join(SERVER_LIST_FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        Self::from_json(&std::fs::read_to_string(path)?)
    }

    /// Écrit la liste dans le dossier du client.
    pub fn save(&self, dir: &Path) -> Result<(), ServerListError> {
        let text = self.to_json()?;
        write_atomic(
            &dir.join(SERVER_LIST_FILE),
            text.as_bytes(),
            Visibility::Default,
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(address: &str, nickname: &str) -> SavedServer {
        SavedServer {
            address: address.parse().unwrap(),
            nickname: Nickname::new(nickname).unwrap(),
        }
    }

    #[test]
    fn one_entry_per_address_in_insertion_order() {
        let mut list = ServerList::default();
        assert_eq!(list.add(saved("a.org", "alice")), Added::New);
        assert_eq!(list.add(saved("b.org:9000", "bob")), Added::New);
        assert_eq!(list.add(saved("A.org:7443", "alicia")), Added::Updated);
        let names: Vec<&str> = list.iter().map(|s| s.nickname.as_str()).collect();
        assert_eq!(names, ["alicia", "bob"]);
        assert!(list.remove(&"a.org".parse().unwrap()));
        assert!(!list.remove(&"a.org".parse().unwrap()));
        assert_eq!(list.iter().count(), 1);
        assert!(list.get(&"b.org:9000".parse().unwrap()).is_some());
    }

    #[test]
    fn json_round_trip_and_validation() {
        let mut list = ServerList::default();
        list.add(saved("[::1]:8000", "alice"));
        list.add(saved("b.org", "bob"));
        let text = list.to_json().unwrap();
        assert!(!text.contains("password"));
        assert_eq!(ServerList::from_json(&text).unwrap(), list);
        let bad_address = r#"{"version":1,"servers":[{"address":"h:abc","nickname":"bob"}]}"#;
        assert!(ServerList::from_json(bad_address).is_err());
        let bad_nickname = r#"{"version":1,"servers":[{"address":"h","nickname":"b"}]}"#;
        assert!(ServerList::from_json(bad_nickname).is_err());
        let bad_version = r#"{"version":9,"servers":[]}"#;
        assert!(ServerList::from_json(bad_version).is_err());
    }

    #[test]
    fn list_survives_save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(ServerList::load(dir.path()).unwrap(), ServerList::default());
        let mut list = ServerList::default();
        list.add(saved("a.org", "alice"));
        list.save(dir.path()).unwrap();
        assert_eq!(ServerList::load(dir.path()).unwrap(), list);
    }
}
