//! The program without `yt-dlp`, connected to a fake server.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use disvoice_music::CompanionKey;
use disvoice_music::link::{Delays, Link};
use disvoice_music::sounds::{SoundLimits, Sounds};
use disvoice_protocol::PublicKey;
use tempfile::TempDir;
use tokio::task::JoinHandle;

use super::extractor::FakeExtractor;
use super::server::FakeServer;

/// Stopped with the test.
pub struct Program {
    pub extractor: Arc<FakeExtractor>,
    pub public_key: PublicKey,
    pub task: JoinHandle<()>,
    folder: TempDir,
}

impl Drop for Program {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Program {
    /// Files of the sounds, with their size.
    pub fn sounds(&self) -> Vec<(PathBuf, u64)> {
        let files = fs::read_dir(self.folder.path().join("sounds")).unwrap();
        // One can go in the meantime.
        files
            .filter_map(|file| {
                let file = file.unwrap();
                Some((file.path(), file.metadata().ok()?.len()))
            })
            .collect()
    }
}

/// Short waits; the long ones never end during a test.
pub fn quick() -> Delays {
    Delays {
        lost: Duration::from_millis(20),
        lost_most: Duration::from_millis(50),
        refused: Duration::from_millis(1_500),
        refused_most: Duration::from_millis(1_500),
        ..Delays::default()
    }
}

pub fn program(server: &FakeServer, delays: Delays) -> Program {
    program_with(server, delays, SoundLimits::default())
}

pub fn program_with(server: &FakeServer, delays: Delays, limits: SoundLimits) -> Program {
    let folder = tempfile::tempdir().unwrap();
    let key = CompanionKey::load_or_create(folder.path()).unwrap();
    let public_key = key.public_key();
    let extractor = Arc::new(FakeExtractor::new());
    let link = Link {
        address: server.address().parse().unwrap(),
        key,
        delays,
    };
    let folder_of_sounds = folder.path().join("sounds");
    let sounds = Sounds::new(Arc::clone(&extractor), &folder_of_sounds, limits).unwrap();
    let task = tokio::spawn(async move {
        link.run(&Arc::new(sounds)).await;
    });
    Program {
        extractor,
        public_key,
        task,
        folder,
    }
}
