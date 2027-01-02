//! Configuration file that the server cannot write (F629), in a folder apart
//! from that of the data.

use std::path::{Path, PathBuf};

use disvoice_server::RunningServer;

use super::{Paths, logs};
use crate::common::Client;

/// Test folder whose configuration file has its own folder.
pub fn paths_apart() -> Paths {
    let paths = Paths::new();
    let folder = paths.dir.path().join("config");
    std::fs::create_dir(&folder).expect("configuration folder");
    let file = folder.join("disvoice.toml");
    Paths { file, ..paths }
}

/// Keeps the server from writing the file, whoever runs the test, root
/// included: a folder has the place of the temporary file that it goes through.
/// Everything else still works, and the file can be edited.
pub struct Blocked(PathBuf);

impl Blocked {
    pub fn new(paths: &Paths) -> Self {
        let place = paths.file.with_file_name(".disvoice.toml.tmp");
        std::fs::create_dir(&place).expect("place of the temporary file");
        Self(place)
    }

    /// The file can be written again.
    pub fn lift(self) {
        std::fs::remove_dir(&self.0).expect("place given back");
    }
}

/// Read-only folder, until dropped; `None` for who writes there all the same,
/// root: the test would prove nothing.
#[cfg(unix)]
pub struct ReadOnlyFolder(PathBuf);

#[cfg(unix)]
impl ReadOnlyFolder {
    pub fn new(folder: &Path) -> Option<Self> {
        set_mode(folder, 0o555);
        let locked = Self(folder.to_owned());
        let probe = folder.join("probe");
        if std::fs::write(&probe, "").is_ok() {
            eprintln!("skipped: a read-only folder does not stop this user");
            let _ = std::fs::remove_file(&probe);
            return None;
        }
        Some(locked)
    }
}

#[cfg(unix)]
impl Drop for ReadOnlyFolder {
    fn drop(&mut self) {
        set_mode(&self.0, 0o755);
    }
}

#[cfg(unix)]
pub fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let permissions = std::fs::Permissions::from_mode(mode);
    std::fs::set_permissions(path, permissions).expect("permissions");
}

/// Identifiers and names of the channels, as a new session sees them.
pub async fn channels(admin: &Client, server: &RunningServer) -> Vec<(u64, String)> {
    let session = admin.connect(server.local_addr(), "chef", None).await;
    let session = session.expect("connection");
    let channels = session.welcome().server.channels.iter();
    channels
        .map(|channel| (channel.id.get(), channel.name.as_str().to_owned()))
        .collect()
}

/// How many times the logs say that the file of `paths` cannot be written.
pub fn warnings(paths: &Paths) -> usize {
    let said = format!("{} cannot be written", paths.file.display());
    let logs = logs();
    let lines = logs.lines().filter(|line| line.contains(&said));
    lines.inspect(|line| assert!(line.contains("WARN"))).count()
}
