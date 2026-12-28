//! Fake `yt-dlp`, a script whose behaviour each test writes.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::Duration;

use disvoice_music::Engine;
use disvoice_music::ytdlp::{Gate, RunLimits, YtDlp, YtDlpSettings};
use rustix::process::{Pid, test_kill_process};
use tempfile::TempDir;

use super::clock::Clock;

/// This crate's binary, which sets the limits.
pub const PROGRAM: &str = env!("CARGO_BIN_EXE_disvoice-music");

pub struct FakeYtDlp {
    folder: TempDir,
    clock: Clock,
}

impl FakeYtDlp {
    /// `behaviour` is shell; `$here` is the folder of this fake.
    pub fn new(behaviour: &str) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake/yt-dlp");
        symlink(script, folder.path().join("yt-dlp")).unwrap();
        fs::write(folder.path().join("behaviour"), behaviour).unwrap();
        fs::create_dir(folder.path().join("work")).unwrap();
        let clock = Clock::default();
        Self { folder, clock }
    }

    pub fn executable(&self) -> PathBuf {
        self.folder.path().join("yt-dlp")
    }

    pub fn work(&self) -> PathBuf {
        self.folder.path().join("work")
    }

    /// The real extractor without `yt-dlp`. What it knows of the refusals of
    /// YouTube is in this folder, as after a restart.
    pub fn nothing_installed(&self, limits: RunLimits, engine: Option<Engine>) -> YtDlp {
        YtDlp::new(YtDlpSettings {
            launcher: PROGRAM.into(),
            work: self.work(),
            engine,
            limits,
            gate: Gate::open(self.folder.path(), self.clock.shared()),
        })
    }

    /// The real extractor on this fake, with these limits.
    pub async fn extractor_with(&self, limits: RunLimits, engine: Option<Engine>) -> YtDlp {
        let extractor = self.nothing_installed(limits, engine);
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

    /// Puts a file next to the behaviour.
    pub fn put(&self, name: &str, bytes: &[u8]) {
        fs::write(self.folder.path().join(name), bytes).unwrap();
    }

    /// Runs so far that asked for a description, then for a sound.
    pub fn descriptions_and_sounds(&self) -> (usize, usize) {
        let runs = self.runs();
        let with = |option: &str| {
            let has = |run: &&Vec<String>| run.iter().any(|a| a.starts_with(option));
            runs.iter().filter(has).count()
        };
        (with("--dump-single-json"), with("--load-info-json="))
    }

    /// Does this from the next run on.
    pub fn becomes(&self, behaviour: &str) {
        self.put("behaviour", behaviour.as_bytes());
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

/// Behaviour that does `sound` for a sound, and `other` for the rest. In
/// `sound`, `$try` is 1 the first time, then 2...
pub fn plays(sound: &str, other: &str) -> String {
    format!(
        "case \"$*\" in *--load-info-json=*)\n\
         echo >>\"$here/tries\"\ntry=0\n\
         while read -r _; do try=$((try + 1)); done <\"$here/tries\"\n\
         {sound}\nexit 0;;\nesac\n{other}"
    )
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
