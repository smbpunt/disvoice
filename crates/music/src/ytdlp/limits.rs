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
/// The memory limit, the executable and its arguments follow.
pub const LAUNCHER_ARGUMENT: &str = "--launch-limited";

/// Largest file `yt-dlp` can write, in bytes: the scripts of a JavaScript
/// engine take 4 MB, everything else goes through its outputs.
const FILE_BYTES: u64 = 32 << 20;

/// Lowers the limits, then becomes the program named by `arguments`. Only
/// returns if that fails.
pub fn launch(mut arguments: impl Iterator<Item = OsString>) -> io::Error {
    let memory = arguments
        .next()
        .and_then(|text| text.to_str()?.parse().ok());
    let (Some(memory), Some(program)) = (memory, arguments.next()) else {
        return io::Error::other("incomplete command");
    };
    let kept = limit_memory(memory)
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
