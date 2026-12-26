//! Fake `yt-dlp`, a script whose behaviour each test writes.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::Duration;

use disvoice_music::Engine;
use disvoice_music::ytdlp::{RunLimits, YtDlp, YtDlpSettings};
use rustix::process::{Pid, test_kill_process};
use tempfile::TempDir;

/// This crate's binary, which sets the limits.
pub const PROGRAM: &str = env!("CARGO_BIN_EXE_disvoice-music");

pub struct FakeYtDlp {
    folder: TempDir,
}

impl FakeYtDlp {
    /// `behaviour` is shell; `$here` is the folder of this fake.
    pub fn new(behaviour: &str) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake/yt-dlp");
        symlink(script, folder.path().join("yt-dlp")).unwrap();
        fs::write(folder.path().join("behaviour"), behaviour).unwrap();
        fs::create_dir(folder.path().join("work")).unwrap();
        Self { folder }
    }

    pub fn executable(&self) -> PathBuf {
        self.folder.path().join("yt-dlp")
    }

    pub fn work(&self) -> PathBuf {
        self.folder.path().join("work")
    }

    /// The real extractor on this fake, with these limits.
    pub async fn extractor_with(&self, limits: RunLimits, engine: Option<Engine>) -> YtDlp {
        let extractor = YtDlp::new(YtDlpSettings {
            launcher: PROGRAM.into(),
            work: self.work(),
            engine,
            limits,
        });
        extractor.install(&self.executable()).await.unwrap();
        extractor
    }

    pub async fn extractor(&self) -> YtDlp {
        self.extractor_with(RunLimits::default(), None).await
    }

    /// One that stops its runs after `millis`.
    pub async fn extractor_for(&self, millis: u64) -> YtDlp {
        // The version is asked under the same limit: not too short.
        let limits = RunLimits {
            duration: Duration::from_millis(millis),
            ..RunLimits::default()
        };
        self.extractor_with(limits, None).await
    }

    /// Arguments of each run so far, in no particular order.
    pub fn runs(&self) -> Vec<Vec<String>> {
        let mut runs = Vec::new();
        for entry in fs::read_dir(self.folder.path()).unwrap() {
            let entry = entry.unwrap();
            if entry
                .file_name()
                .to_string_lossy()
                .starts_with("arguments.")
            {
                let text = fs::read_to_string(entry.path()).unwrap();
                runs.push(text.lines().map(str::to_owned).collect());
            }
        }
        runs
    }

    /// Something the behaviour wrote; empty as long as it did not.
    pub fn noted(&self, name: &str) -> String {
        fs::read_to_string(self.folder.path().join(name)).unwrap_or_default()
    }

    /// Makes an empty file the behaviour waits for.
    pub fn note(&self, name: &str) {
        fs::write(self.folder.path().join(name), "").unwrap();
    }

    /// Processes whose numbers the behaviour wrote in `pids`.
    pub fn pids(&self) -> Vec<Pid> {
        self.noted("pids")
            .lines()
            .map(|line| Pid::from_raw(line.trim().parse().unwrap()).unwrap())
            .collect()
    }

    /// Folders of the runs that remain.
    pub fn folders(&self) -> usize {
        fs::read_dir(self.work()).unwrap().count()
    }
}

/// Does this process exist?
pub fn alive(pid: Pid) -> bool {
    test_kill_process(pid).is_ok()
}

/// Behaviour that answers a video.
pub fn describes(id: &str, title: &str) -> String {
    let json = serde_json::json!({"id": id, "title": title, "duration": 212,
        "live_status": "not_live", "format_id": "251"});
    says(&json)
}

/// Behaviour that answers `json`.
pub fn says(json: &serde_json::Value) -> String {
    format!(
        "printf '%s\\n' '{}'\n",
        json.to_string().replace('\'', "'\\''")
    )
}

/// Behaviour that fails with this error line.
pub fn fails(error: &str) -> String {
    format!("echo null\necho 'ERROR: {error}' >&2\nexit 1\n")
}
