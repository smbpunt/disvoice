//! Limits the kernel keeps on `yt-dlp` and on everything it starts. Setting
//! them between `fork` and `exec` takes `unsafe`: the program starts itself
//! instead, with [`LAUNCHER_ARGUMENT`], lowers its own limits, then becomes
//! `yt-dlp`, which so never runs without them.

use std::ffi::OsString;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::Command;

use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

/// First argument of the program when it starts itself as the launcher.
/// The limits of [`KernelLimits`], the executable and its arguments follow.
pub const LAUNCHER_ARGUMENT: &str = "--launch-limited";

/// Stands for a number of processes without a limit.
const UNLIMITED: &str = "unlimited";

/// Limits that depend on the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct KernelLimits {
    /// Private memory of each process, in bytes.
    pub(super) memory: u64,
    /// Processes and threads of the account of this program, everything it
    /// runs on this machine included; `None`: no limit.
    pub(super) processes: Option<u64>,
}

impl KernelLimits {
    /// As the launcher reads them.
    pub(super) fn arguments(self) -> [String; 2] {
        let processes = self.processes.map(|processes| processes.to_string());
        [
            self.memory.to_string(),
            processes.unwrap_or_else(|| UNLIMITED.to_owned()),
        ]
    }

    fn read(memory: Option<OsString>, processes: Option<OsString>) -> Option<Self> {
        let processes = processes?;
        let processes = match processes.to_str()? {
            UNLIMITED => None,
            processes => Some(processes.parse().ok()?),
        };
        Some(Self {
            memory: memory?.to_str()?.parse().ok()?,
            processes,
        })
    }
}

/// Largest file `yt-dlp` can write, in bytes: the scripts of a JavaScript
/// engine take 4 MB, everything else goes through its outputs.
const FILE_BYTES: u64 = 32 << 20;

/// Lowers the limits, then becomes the program named by `arguments`. Only
/// returns if that fails.
pub fn launch(mut arguments: impl Iterator<Item = OsString>) -> io::Error {
    let limits = KernelLimits::read(arguments.next(), arguments.next());
    let (Some(limits), Some(program)) = (limits, arguments.next()) else {
        return io::Error::other("incomplete command");
    };
    let processes = |limit| lower(Resource::Nproc, limit);
    let kept = limit_memory(limits.memory)
        .and_then(|()| limits.processes.map_or(Ok(()), processes))
        .and_then(|()| lower(Resource::Fsize, FILE_BYTES))
        // A memory dump would hold signed links.
        .and_then(|()| lower(Resource::Core, 0));
    if let Err(error) = kept {
        return error;
    }
    Command::new(program).args(arguments).exec()
}

/// Bounds the private memory of each process. Not its address space, of which
/// a JavaScript engine reserves far more than it uses.
#[cfg(target_os = "linux")]
fn limit_memory(bytes: u64) -> io::Result<()> {
    lower(Resource::Data, bytes)
}

/// The other systems, macOS among them, refuse any such limit: they are for
/// development, the published program runs on Linux.
#[cfg(not(target_os = "linux"))]
fn limit_memory(_: u64) -> io::Result<()> {
    Ok(())
}

/// Sets both values of a limit, for good; one already lower stays.
fn lower(resource: Resource, value: u64) -> io::Result<()> {
    let allowed = getrlimit(resource).maximum;
    let value = Some(allowed.map_or(value, |allowed| allowed.min(value)));
    let limit = Rlimit {
        current: value,
        maximum: value,
    };
    Ok(setrlimit(resource, limit)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What cannot be read starts nothing: never `yt-dlp` without its limits.
    #[test]
    fn limits_reach_the_launcher_or_nothing_starts() {
        for processes in [None, Some(256)] {
            let limits = KernelLimits {
                memory: 1 << 28,
                processes,
            };
            let [memory, processes] = limits.arguments().map(|text| Some(OsString::from(text)));
            assert_eq!(KernelLimits::read(memory, processes), Some(limits));
        }
        for command in [
            &[][..],
            &["1000"],
            &["1000", "256"],
            &["1000", "many", "/bin/echo"],
            &["", "256", "/bin/echo"],
            &["1000", "", "/bin/echo"],
        ] {
            let error = launch(command.iter().map(OsString::from));
            assert_eq!(error.to_string(), "incomplete command", "{command:?}");
        }
    }
}
