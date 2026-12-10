//! Servers added by the user (F01, F05), in the order of the
//! "Your servers" list (F164), kept from one launch to the next.
//!
//! The server password is never written to this file. Since
//! V1.3, an accepted password is kept apart, in `passwords.json`,
//! readable by the owner only (`passwords` module, F130 to F132): this
//! file stays readable by everyone and can be copied or shared without
//! secrets.

use std::path::Path;

use disvoice_protocol::Nickname;
use serde::{Deserialize, Serialize};

use crate::address::ServerAddress;
use crate::files::{Visibility, write_atomic};

/// Name of the list file in the client folder.
pub const SERVER_LIST_FILE: &str = "servers.json";

/// Version of the file format.
const FORMAT_VERSION: u32 = 1;

/// Error reading or writing the list.
#[derive(Debug, thiserror::Error)]
pub enum ServerListError {
    /// Reading or writing the file.
    #[error("liste des serveurs : {0}")]
    Io(#[from] std::io::Error),
    /// Unreadable content.
    #[error("liste des serveurs invalide : {0}")]
    Invalid(String),
}

/// Added server: what the user typed, without the password (F01).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedServer {
    /// Host and port.
    pub address: ServerAddress,
    /// Nickname on this server.
    pub nickname: Nickname,
}

/// Effect of an addition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Added {
    /// New server, placed at the end of the list.
    New,
    /// Server already present: nickname updated, place kept.
    Updated,
}

/// Ordered list of added servers; one entry per address (a given
/// identity has only one session per server).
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
    /// Adds a server, or updates the nickname of a server already present.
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

    /// Removes a server; returns `true` if it was present.
    pub fn remove(&mut self, address: &ServerAddress) -> bool {
        let before = self.servers.len();
        self.servers.retain(|server| server.address != *address);
        self.servers.len() != before
    }

    /// Server at this address.
    pub fn get(&self, address: &ServerAddress) -> Option<&SavedServer> {
        self.servers
            .iter()
            .find(|server| server.address == *address)
    }

    /// Servers, in the order they were added.
    pub fn iter(&self) -> impl Iterator<Item = &SavedServer> {
        self.servers.iter()
    }

    /// JSON text of the file.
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

    /// Reads the file's JSON text back; addresses are re-validated.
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

    /// Loads the list from the client folder; empty if the file does not exist.
    pub fn load(dir: &Path) -> Result<Self, ServerListError> {
        let path = dir.join(SERVER_LIST_FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        Self::from_json(&std::fs::read_to_string(path)?)
    }

    /// Writes the list to the client folder.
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
