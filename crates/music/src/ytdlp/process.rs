//! One `yt-dlp` and everything it starts: a group of processes, in a folder
//! of its own, killed whole at the end whatever happened.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use rustix::process::{
    Pid, Signal, WaitId, WaitIdOptions, WaitOptions, kill_process_group, waitid, waitpgid,
};
use tokio::io::AsyncWriteExt;
use tokio::process::{Child, ChildStderr, ChildStdout, Command};

use super::limits::LAUNCHER_ARGUMENT;

/// Name, in the folder of a run, of the information given to `yt-dlp`.
pub(super) const INFO_FILE: &str = "info.json";

/// How often the end of a process is looked for.
const LOOK: Duration = Duration::from_millis(20);

/// Longest wait for a killed process, which the kernel can hold in a disk
/// access.
const DEATH: Duration = Duration::from_secs(5);

/// Something to run.
#[derive(Debug, Clone)]
pub(super) struct Launch {
    /// This program, which sets the limits.
    pub(super) launcher: PathBuf,
    /// Absolute path of `yt-dlp`.
    pub(super) executable: PathBuf,
    /// Its arguments.
    pub(super) arguments: Vec<OsString>,
    /// Private memory of each process, in bytes.
    pub(super) memory: u64,
    /// Folder in which each run has its own.
    pub(super) work: PathBuf,
    /// Content of [`INFO_FILE`], if the run needs one.
    pub(super) info: Option<Vec<u8>>,
}

/// Running group of processes. Dropped, it is killed; [`Process::finish`]
/// also waits for its end and removes its folder.
pub(super) struct Process {
    child: Child,
    folder: PathBuf,
}

impl Process {
    /// Starts `launch` with an empty environment, in a folder that holds its
    /// information at most.
    pub(super) async fn start(launch: &Launch) -> io::Result<Self> {
        let folder = make_folder(&launch.work).await?;
        let started = match write_info(launch, &folder).await {
            Ok(()) => Self::spawn(launch, &folder),
            Err(error) => Err(error),
        };
        match started {
            Ok(child) => Ok(Self { child, folder }),
            Err(error) => {
                remove_folder(&folder).await;
                Err(error)
            }
        }
    }

    fn spawn(launch: &Launch, folder: &Path) -> io::Result<Child> {
        Command::new(&launch.launcher)
            .arg(LAUNCHER_ARGUMENT)
            .arg(launch.memory.to_string())
            .arg(&launch.executable)
            .args(&launch.arguments)
            // Neither the settings of the program, nor its secrets, nor
            // anything that changes Python. Files looked for in the home
            // folder are looked for in the empty one.
            .env_clear()
            .env("HOME", folder)
            .env("TMPDIR", folder)
            .env("PATH", "/nonexistent")
            .env("LANG", "C.UTF-8")
            .env("PYTHONUTF8", "1")
            .current_dir(folder)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
    }

    /// Standard output and error, the first time.
    pub(super) fn outputs(&mut self) -> io::Result<(ChildStdout, ChildStderr)> {
        let taken = || io::Error::other("outputs already taken");
        let output = self.child.stdout.take().ok_or_else(taken)?;
        let error = self.child.stderr.take().ok_or_else(taken)?;
        Ok((output, error))
    }

    /// Number of the group: that of its first process, kept as long as that
    /// one is not waited for.
    fn group(&self) -> Option<Pid> {
        Pid::from_raw(self.child.id()?.try_into().ok()?)
    }

    /// Waits for the end of the first process without freeing its number:
    /// the group can still be killed without touching another one.
    pub(super) async fn first_ended(&self) {
        let look = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT | WaitIdOptions::NOHANG;
        while let Some(first) = self.group()
            && matches!(waitid(WaitId::Pid(first), look), Ok(None))
        {
            tokio::time::sleep(LOOK).await;
        }
    }

    /// Kills the whole group. Without effect once it is waited for.
    pub(super) fn kill(&self) {
        if let Some(group) = self.group() {
            // Fails when nothing is left to kill.
            let _ = kill_process_group(group, Signal::KILL);
        }
    }

    /// Kills what remains, waits for it, removes the folder. `true` if the
    /// first process had ended by itself, successfully.
    pub(super) async fn finish(mut self) -> bool {
        let group = self.group();
        self.kill();
        let status = tokio::time::timeout(DEATH, self.child.wait()).await;
        if let Some(group) = group {
            reap(group).await;
        }
        remove_folder(&self.folder).await;
        matches!(status, Ok(Ok(status)) if status.success())
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.kill();
    }
}

/// Process 1 of a container inherits the orphans of the group, which stay in
/// the table until they are waited for. Anywhere else, there is none.
async fn reap(group: Pid) {
    let all = async {
        loop {
            match waitpgid(group, WaitOptions::NOHANG) {
                Ok(Some(_)) => {}
                Ok(None) => tokio::time::sleep(LOOK).await,
                Err(_) => return,
            }
        }
    };
    let _ = tokio::time::timeout(DEATH, all).await;
}

/// Makes the folder of one run.
async fn make_folder(work: &Path) -> io::Result<PathBuf> {
    let mut name = [0; 8];
    getrandom::fill(&mut name)?;
    let folder = work.join(format!("run-{}", hex::encode(name)));
    tokio::fs::DirBuilder::new()
        .mode(0o700)
        .create(&folder)
        .await?;
    Ok(folder)
}

/// Writes the information of the run: signed links, for `yt-dlp` alone.
async fn write_info(launch: &Launch, folder: &Path) -> io::Result<()> {
    let Some(info) = &launch.info else {
        return Ok(());
    };
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(folder.join(INFO_FILE))
        .await?;
    file.write_all(info).await?;
    file.flush().await
}

async fn remove_folder(folder: &Path) {
    if let Err(error) = tokio::fs::remove_dir_all(folder).await {
        tracing::warn!("folder of a run not removed: {}", error.kind());
    }
}
