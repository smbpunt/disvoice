//! Server passwords kept by the client (F130 to F133).
//!
//! A password accepted by the server is kept in `passwords.json`,
//! readable by the owner only like the identity key, next to
//! `servers.json` which contains none. The server manager attaches it
//! to each connection; it erases it when the server refuses it, when
//! the server becomes public and when the server is removed.
//!
//! The rules (what to keep, what to erase) are in [`SavedPasswords::apply`],
//! with no disk; reading and writing the file are blocking
//! calls, to be made outside Tokio tasks.

// Only the graphical application (`share` feature) keeps the passwords:
// without it, this module is unused.
#![cfg_attr(not(feature = "share"), allow(dead_code))]

use std::fmt;
use std::path::{Path, PathBuf};

use disvoice_protocol::{ServerAccess, ServerPassword};
use serde::{Deserialize, Serialize};

use crate::address::ServerAddress;
use crate::files::{Visibility, write_atomic};

/// Name of the passwords file in the client folder.
pub(crate) const PASSWORD_FILE: &str = "passwords.json";

/// Version of the file format.
const FORMAT_VERSION: u32 = 1;

/// Error reading or writing the passwords. Never contains
/// a password: unreadable content is described only by its position.
#[derive(Debug, thiserror::Error)]
pub(crate) enum PasswordsError {
    /// Reading or writing the file.
    #[error("saved passwords: {0}")]
    Io(#[from] std::io::Error),
    /// Unreadable content.
    #[error("unreadable saved passwords: {0}")]
    Invalid(String),
}

/// What happens to a server's password.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PasswordEvent<'a> {
    /// Connection accepted (`welcome`): the snapshot gives the server's access,
    /// `sent` is the password sent.
    Welcomed {
        access: ServerAccess,
        sent: Option<&'a ServerPassword>,
    },
    /// The server refused the connection for lack of the right password
    /// (`wrong_password`, `password_required`).
    Refused,
    /// The server changed its access (`server_access_changed`).
    AccessChanged(ServerAccess),
    /// This client's `set_server_password` accepted: new password,
    /// or `None` for a server that became public (F133).
    Changed(Option<&'a ServerPassword>),
    /// The server is removed from the list.
    Removed,
}

/// Effect of an event on the kept password.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Effect<'a> {
    Keep(&'a ServerPassword),
    Forget,
    Nothing,
}

/// Rule of F130 to F133: an accepted password is kept, a refused or
/// no-longer-useful one is erased.
fn effect(event: PasswordEvent<'_>) -> Effect<'_> {
    match event {
        PasswordEvent::Welcomed {
            access: ServerAccess::Public,
            ..
        }
        | PasswordEvent::Refused
        | PasswordEvent::AccessChanged(ServerAccess::Public)
        | PasswordEvent::Changed(None)
        | PasswordEvent::Removed => Effect::Forget,
        PasswordEvent::Welcomed {
            access: ServerAccess::PasswordProtected,
            sent: Some(password),
        }
        | PasswordEvent::Changed(Some(password)) => Effect::Keep(password),
        // Accepted without a password on a protected server: nothing to keep.
        // Protected by another admin: the old one will be refused, then erased.
        PasswordEvent::Welcomed {
            access: ServerAccess::PasswordProtected,
            sent: None,
        }
        | PasswordEvent::Welcomed {
            access: ServerAccess::Unknown,
            ..
        }
        | PasswordEvent::AccessChanged(ServerAccess::PasswordProtected | ServerAccess::Unknown) => {
            Effect::Nothing
        }
    }
}

/// New password to send on the next connections, if
/// the event changes it: nothing after a refusal or when the server is
/// public (F131, F132), the one changed by this client (F133).
pub(crate) fn next_sent(event: PasswordEvent<'_>) -> Option<Option<ServerPassword>> {
    match event {
        PasswordEvent::Refused
        | PasswordEvent::Welcomed {
            access: ServerAccess::Public,
            ..
        }
        | PasswordEvent::AccessChanged(ServerAccess::Public) => Some(None),
        PasswordEvent::Changed(password) => Some(password.cloned()),
        PasswordEvent::Welcomed {
            access: ServerAccess::PasswordProtected | ServerAccess::Unknown,
            ..
        }
        | PasswordEvent::AccessChanged(ServerAccess::PasswordProtected | ServerAccess::Unknown)
        | PasswordEvent::Removed => None,
    }
}

/// Kept passwords, by server address, and the folder of their
/// file. Its `Debug` shows only the addresses.
#[derive(Clone)]
pub(crate) struct SavedPasswords {
    dir: PathBuf,
    entries: Vec<(ServerAddress, ServerPassword)>,
}

#[derive(Serialize, Deserialize)]
struct PasswordsFile {
    version: u32,
    servers: Vec<EntryFile>,
}

#[derive(Serialize, Deserialize)]
struct EntryFile {
    address: String,
    password: ServerPassword,
}

impl SavedPasswords {
    /// No password kept, file in `dir`.
    pub(crate) fn empty(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            entries: Vec::new(),
        }
    }

    /// Password kept for this server.
    pub(crate) fn get(&self, address: &ServerAddress) -> Option<&ServerPassword> {
        self.entries
            .iter()
            .find(|(known, _)| known == address)
            .map(|(_, password)| password)
    }

    /// Applies an event; `true` if the file must be rewritten.
    pub(crate) fn apply(&mut self, address: &ServerAddress, event: PasswordEvent<'_>) -> bool {
        match effect(event) {
            Effect::Keep(password) => self.keep(address, password),
            Effect::Forget => self.forget(address),
            Effect::Nothing => false,
        }
    }

    fn keep(&mut self, address: &ServerAddress, password: &ServerPassword) -> bool {
        match self.entries.iter_mut().find(|(known, _)| known == address) {
            Some((_, kept)) if kept == password => false,
            Some((_, kept)) => {
                *kept = password.clone();
                true
            }
            None => {
                self.entries.push((address.clone(), password.clone()));
                true
            }
        }
    }

    fn forget(&mut self, address: &ServerAddress) -> bool {
        let before = self.entries.len();
        self.entries.retain(|(known, _)| known != address);
        self.entries.len() != before
    }

    fn to_json(&self) -> Result<String, PasswordsError> {
        let file = PasswordsFile {
            version: FORMAT_VERSION,
            servers: self
                .entries
                .iter()
                .map(|(address, password)| EntryFile {
                    address: address.to_string(),
                    password: password.clone(),
                })
                .collect(),
        };
        serde_json::to_string_pretty(&file).map_err(|error| invalid(&error))
    }

    /// Reads the file text back; addresses and passwords are re-validated.
    fn from_json(dir: &Path, text: &str) -> Result<Self, PasswordsError> {
        let file: PasswordsFile = serde_json::from_str(text).map_err(|error| invalid(&error))?;
        if file.version != FORMAT_VERSION {
            return Err(PasswordsError::Invalid(format!(
                "version {} inconnue",
                file.version
            )));
        }
        let mut saved = Self::empty(dir);
        for entry in file.servers {
            let address: ServerAddress = entry
                .address
                .parse()
                .map_err(|error| PasswordsError::Invalid(format!("{error}")))?;
            saved.keep(&address, &entry.password);
        }
        Ok(saved)
    }

    /// Loads the passwords from the client folder; none if the file
    /// does not exist. Blocking call.
    pub(crate) fn load(dir: &Path) -> Result<Self, PasswordsError> {
        let path = dir.join(PASSWORD_FILE);
        if !path.exists() {
            return Ok(Self::empty(dir));
        }
        Self::from_json(dir, &std::fs::read_to_string(path)?)
    }

    /// Writes the file, readable by the owner only. Blocking call.
    pub(crate) fn save(&self) -> Result<(), PasswordsError> {
        let text = self.to_json()?;
        write_atomic(
            &self.dir.join(PASSWORD_FILE),
            text.as_bytes(),
            Visibility::Private,
        )?;
        Ok(())
    }
}

/// JSON error described only by its position: the `serde_json` message
/// could quote the content.
fn invalid(error: &serde_json::Error) -> PasswordsError {
    PasswordsError::Invalid(format!(
        "ligne {}, colonne {}",
        error.line(),
        error.column()
    ))
}

impl fmt::Debug for SavedPasswords {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let addresses: Vec<String> = self
            .entries
            .iter()
            .map(|(address, _)| address.to_string())
            .collect();
        f.debug_struct("SavedPasswords")
            .field("dir", &self.dir)
            .field("servers", &addresses)
            .finish()
    }
}

#[cfg(test)]
mod tests;
