//! A program whose `yt-dlp` is updated from a fake site.

use std::sync::Arc;

use disvoice_music::update::Updates;
use disvoice_music::ytdlp::{Gate, RunLimits, YtDlp, YtDlpSettings};
use disvoice_music::{Extractor, SoundPart};
use disvoice_protocol::VideoId;
use disvoice_protocol::companion::{CompanionFault, CompanionHealth, CompanionVersion};
use tempfile::TempDir;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::PATIENCE;
use super::clock::Clock;
use super::releases::{FakeSite, once};
use super::yt_dlp::{PROGRAM, plays};

pub const FIRST: &str = "2026.12.20.000000";
pub const SECOND: &str = "2026.12.21.000000";
pub const THIRD: &str = "2026.12.22.000000";

pub const SOUND: &str = "/bin/cat \"$here/_internal/sound\"";

/// Describes whatever is asked.
pub const DESCRIBES: &str = "for target; do :; done\n\
    printf '{\"id\":\"%s\",\"title\":\"x\",\"duration\":19,\"format_id\":\"251\"}\\n' \"${target##*=}\"\n";

/// A `yt-dlp` that works.
pub fn works() -> String {
    plays(SOUND, DESCRIBES).replace("$here/tries", "$notes/tries")
}

/// One whose sounds are refused.
pub fn has_no_sound() -> String {
    let sound = "echo 'ERROR: something new' >&2; exit 1";
    plays(sound, DESCRIBES).replace("$here/tries", "$notes/tries")
}

/// The program: its extractor, and its updates in progress.
pub struct Program {
    pub yt_dlp: Arc<YtDlp>,
    updates: Option<JoinHandle<()>>,
    _work: TempDir,
}

impl Drop for Program {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Program {
    pub fn new() -> Self {
        let work = tempfile::tempdir().unwrap();
        let settings = YtDlpSettings {
            launcher: PROGRAM.into(),
            work: work.path().into(),
            engine: None,
            limits: RunLimits::default(),
            gate: Gate::open(work.path(), Clock::default().shared()),
        };
        Self {
            yt_dlp: Arc::new(YtDlp::new(settings)),
            updates: None,
            _work: work,
        }
    }

    pub fn stop(&mut self) {
        if let Some(updates) = self.updates.take() {
            updates.abort();
        }
    }

    /// A program that has just started, with one look at the site.
    pub async fn started(site: &FakeSite) -> Self {
        let mut program = Self::new();
        program.run(site.updates(&program.yt_dlp, once())).await;
        program
    }

    pub async fn run(&mut self, mut updates: Updates) {
        updates.start().await;
        self.updates = Some(tokio::spawn(async move { match updates.run().await {} }));
    }

    pub fn health(&self) -> CompanionHealth {
        self.yt_dlp.health().borrow().clone()
    }

    pub async fn becomes(&self, expected: CompanionHealth) {
        let mut health = self.yt_dlp.health();
        let reached = tokio::time::timeout(PATIENCE, health.wait_for(|h| *h == expected)).await;
        assert!(reached.is_ok(), "{expected:?}, not {:?}", self.health());
    }

    /// Downloads the sound of a video.
    pub async fn sound(&self) -> Vec<u8> {
        let (parts, mut received) = mpsc::channel(4);
        let video = VideoId::new("aaaaaaaaaaa").unwrap();
        let bytes = async {
            let mut bytes = Vec::new();
            while let Some(part) = received.recv().await {
                if let SoundPart::Bytes(more) = part {
                    bytes.extend(more);
                }
            }
            bytes
        };
        let (result, bytes) = tokio::join!(self.yt_dlp.sound(&video, parts), bytes);
        result.unwrap();
        bytes
    }
}

pub fn ready(version: &str) -> CompanionHealth {
    let yt_dlp = CompanionVersion::new(version).unwrap();
    CompanionHealth::Ready { yt_dlp }
}

pub fn degraded(version: Option<&str>, reason: CompanionFault) -> CompanionHealth {
    let yt_dlp = version.map(|version| CompanionVersion::new(version).unwrap());
    CompanionHealth::Degraded { yt_dlp, reason }
}

pub fn missing() -> CompanionHealth {
    degraded(None, CompanionFault::ExtractorMissing)
}

/// A site whose first release is installed.
pub async fn with_the_first() -> FakeSite {
    let site = FakeSite::start().await;
    site.publish(FIRST, &works());
    Program::started(&site).await.becomes(ready(FIRST)).await;
    site
}
