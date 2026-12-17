//! "Show in folder" of a downloaded file (F269): the system's file
//! browser shows the file selected (Finder: `open -R`; File Explorer:
//! `explorer /select,`), otherwise its folder (Linux, file gone, or the
//! first command failing). The client never opens the file itself: no
//! plan ever passes the file to a command that could open or run it.
//!
//! The plan is pure, tested for each system without running anything;
//! [`show`] only looks at the disk and runs it. The path is the one the
//! client wrote (`Saved::path`), never one made from a received name.
//! Each argument is passed on its own, never through a shell, so a name
//! starting with `-`, or holding commas or spaces, stays one path.

use std::path::{Path, PathBuf};

use crate::desktop::DesktopSystem;

/// What is on the disk at the time of the click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OnDisk {
    /// The written path is still a regular file (not a link).
    pub(crate) file: bool,
    /// Its folder is still a directory.
    pub(crate) folder: bool,
}

/// An argument of a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Arg {
    /// Passed as one argument, quoted by the system's rules if needed.
    Plain(String),
    /// Windows only: put on the command line as it is. File Explorer
    /// splits its arguments on commas and wants `/select,"path"`, which
    /// the standard quoting cannot give.
    Verbatim(String),
}

/// One command to try.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Launch {
    /// The program, found by the system (never in the current folder).
    pub(crate) program: &'static str,
    pub(crate) args: Vec<Arg>,
    pub(crate) status: ExitStatus,
}

/// What a command's exit status says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExitStatus {
    /// Non-zero means it failed: the next command is tried.
    Meaningful,
    /// File Explorer exits with 1 even when it showed the file.
    Ignored,
}

/// A written path, by the rules of `system`: the file and its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Written {
    file: String,
    folder: String,
}

impl Written {
    /// `path` and its folder; none if it is not an absolute path of
    /// `system` (a relative one could start with `-`), or not Unicode.
    pub(crate) fn of(system: DesktopSystem, path: &Path) -> Option<Self> {
        let file = path.to_str()?.to_owned();
        let (absolute, separators): (bool, &[char]) = match system {
            DesktopSystem::MacOs | DesktopSystem::Other => (file.starts_with('/'), &['/']),
            DesktopSystem::Windows => (windows_absolute(&file), &['\\', '/']),
        };
        if !absolute {
            return None;
        }
        let cut = file.rfind(separators)?;
        let root = file[..cut].ends_with(':') || cut == 0;
        let folder = if root { &file[..=cut] } else { &file[..cut] };
        let folder = folder.to_owned();
        (cut + 1 < file.len()).then_some(Self { file, folder })
    }

    /// The folder the file was written in.
    pub(crate) fn folder(&self) -> &Path {
        Path::new(&self.folder)
    }
}

/// `C:\...` or `\\server\share\...`.
fn windows_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    let drive = bytes.len() > 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    drive || path.starts_with("\\\\")
}

/// The commands to try in order, until one works; none if there is
/// nothing left to show.
pub(crate) fn plan(system: DesktopSystem, written: &Written, on_disk: OnDisk) -> Vec<Launch> {
    let mut launches = Vec::new();
    if on_disk.file
        && let Some(select) = select(system, &written.file)
    {
        launches.push(select);
    }
    if on_disk.folder
        && let Some(open) = open_folder(system, &written.folder)
    {
        launches.push(open);
    }
    launches
}

/// The file shown selected in its folder, where the system can.
fn select(system: DesktopSystem, file: &str) -> Option<Launch> {
    match system {
        // `-R` reveals in Finder; `open` without it would open the file.
        DesktopSystem::MacOs => Some(Launch {
            program: "open",
            args: vec![plain("-R"), plain(file)],
            status: ExitStatus::Meaningful,
        }),
        DesktopSystem::Windows => Some(Launch {
            program: "explorer.exe",
            args: vec![Arg::Verbatim(format!("/select,{}", quoted(file)?))],
            status: ExitStatus::Ignored,
        }),
        DesktopSystem::Other => None,
    }
}

/// The folder itself, in the file browser. On macOS it is shown selected
/// in its parent rather than opened: `open` on a folder that is an
/// application bundle would launch it.
fn open_folder(system: DesktopSystem, folder: &str) -> Option<Launch> {
    match system {
        DesktopSystem::MacOs => Some(Launch {
            program: "open",
            args: vec![plain("-R"), plain(folder)],
            status: ExitStatus::Meaningful,
        }),
        DesktopSystem::Windows => Some(Launch {
            program: "explorer.exe",
            args: vec![Arg::Verbatim(quoted(folder)?)],
            status: ExitStatus::Ignored,
        }),
        DesktopSystem::Other => Some(Launch {
            program: "xdg-open",
            args: vec![plain(folder)],
            status: ExitStatus::Meaningful,
        }),
    }
}

fn plain(text: &str) -> Arg {
    Arg::Plain(text.to_owned())
}

/// `"path"` for a Windows command line; none if the path holds a quote,
/// which no Windows name can.
fn quoted(path: &str) -> Option<String> {
    (!path.contains('"')).then(|| format!("\"{path}\""))
}

/// Shows `path` (written by the client) in the system's file browser,
/// otherwise its folder.
/// Blocking (looks at the disk, waits for the commands): run it outside
/// the async tasks.
pub(crate) fn show(path: PathBuf) {
    let system = DesktopSystem::current();
    let Some(written) = Written::of(system, &path) else {
        tracing::warn!("show in folder: not an absolute path");
        return;
    };
    let on_disk = OnDisk {
        file: path
            .symlink_metadata()
            .is_ok_and(|metadata| metadata.is_file()),
        folder: written.folder().is_dir(),
    };
    let launches = plan(system, &written, on_disk);
    if launches.is_empty() {
        tracing::info!("show in folder: neither the file nor its folder is there");
    }
    for launch in launches {
        match run(&launch) {
            Ok(()) => return,
            Err(error) => tracing::warn!("show in folder: {} failed: {error}", launch.program),
        }
    }
}

/// Runs one command, its output dropped, and waits for it.
fn run(launch: &Launch) -> std::io::Result<()> {
    let mut command = std::process::Command::new(launch.program);
    for arg in &launch.args {
        push(&mut command, arg);
    }
    let status = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()?;
    if launch.status == ExitStatus::Meaningful && !status.success() {
        return Err(std::io::Error::other(format!("exit status {status}")));
    }
    Ok(())
}

#[cfg(windows)]
fn push(command: &mut std::process::Command, arg: &Arg) {
    use std::os::windows::process::CommandExt as _;
    match arg {
        Arg::Plain(text) => {
            command.arg(text);
        }
        Arg::Verbatim(text) => {
            command.raw_arg(text);
        }
    }
}

/// Only Windows plans verbatim arguments; elsewhere one stays one argument.
#[cfg(not(windows))]
fn push(command: &mut std::process::Command, arg: &Arg) {
    match arg {
        Arg::Plain(text) => command.arg(text),
        Arg::Verbatim(text) => command.arg(text),
    };
}

#[cfg(test)]
#[path = "reveal_tests.rs"]
mod tests;
