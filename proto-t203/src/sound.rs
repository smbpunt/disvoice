//! The sound of one video, read while it downloads.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::thread;
use std::time::Duration;

use anyhow::Result;

use crate::growing::{Shared, Writer};
use crate::webm::{Demuxer, Frame};
use crate::ytdlp::Running;

pub struct Opened {
    pub demuxer: Result<Demuxer>,
    pub shared: Shared,
    stderr: std::sync::mpsc::Receiver<Vec<u8>>,
    pub running: Running,
}

/// Copies stdout to `path`, `limit` bytes at most, and opens the demuxer on it.
pub fn open(mut running: Running, path: &Path, limit: u64) -> Result<Opened> {
    let stderr = running.stderr();
    let mut stdout = running.stdout();
    let mut writer = Writer::create(path)?;
    let shared = writer.shared();
    thread::spawn(move || {
        let mut buffer = [0; 32 * 1024];
        let mut total = 0;
        while let Ok(read @ 1..) = stdout.read(&mut buffer) {
            total += read as u64;
            if total > limit || writer.push(&buffer[..read]).is_err() {
                break;
            }
        }
        writer.shared().finish();
        // Dropping the pipe here stops `yt-dlp` at its next write.
    });
    let demuxer = Demuxer::open(File::open(path)?, Some(shared.clone()));
    Ok(Opened {
        demuxer,
        shared,
        stderr,
        running,
    })
}

impl Opened {
    pub fn first(&mut self) -> Option<Frame> {
        self.demuxer.as_mut().ok()?.next().ok().flatten()
    }

    /// Text of stderr once the process has ended or has been killed.
    pub fn stop(self) -> String {
        drop(self.running);
        let bytes = self.stderr.recv_timeout(Duration::from_secs(2));
        String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned()
    }
}
