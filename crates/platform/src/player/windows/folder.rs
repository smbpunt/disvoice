//! The data folder of one player (F537): WebView2 cannot do without one, even
//! for a session kept in memory. Each player has its own, removed once its
//! browser has ended; what a client that stopped too soon left behind goes at
//! the next launch.
//!
//! ```text
//! <temporary folder>\disvoice-player\<process>-<number>.lock   held open
//! <temporary folder>\disvoice-player\<process>-<number>\       WebView2's
//! ```

use std::cell::RefCell;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt as _;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
};

/// Time left to the browser to end by itself; it takes one or two seconds
/// (T202).
const ENDS_WITHIN_MS: u32 = 10_000;

/// Attempts to remove a folder whose files are still being let go.
const ATTEMPTS: u32 = 60;
const BETWEEN_ATTEMPTS: Duration = Duration::from_millis(250);

/// Names tried for a new folder: those of a former process of the same number
/// may still be there.
const NAMES: u32 = 1000;

/// Where the folders of all the players go.
pub(super) fn root() -> PathBuf {
    std::env::temp_dir().join("disvoice-player")
}

/// The folder of a player, removed on a thread of its own when dropped.
pub(super) struct DataFolder {
    /// `None` only while being dropped.
    held: Option<Held>,
    /// Browser that writes in it, once started.
    browser: RefCell<Option<OwnedHandle>>,
}

struct Held {
    folder: PathBuf,
    lock_path: PathBuf,
    /// Open without sharing: nobody else opens it while we live, and it is let
    /// go however this process ends.
    lock: File,
}

impl DataFolder {
    /// Takes a new empty folder.
    pub(super) fn create(root: &Path) -> io::Result<Self> {
        fs::create_dir_all(root)?;
        for number in 0..NAMES {
            let name = format!("{}-{number}", std::process::id());
            let lock_path = root.join(format!("{name}.lock"));
            // Created and held in one step: never seen as abandoned.
            let lock = match exclusive().create_new(true).open(&lock_path) {
                Ok(lock) => lock,
                Err(_) if lock_path.exists() => continue,
                Err(error) => return Err(error),
            };
            let folder = root.join(name);
            match fs::create_dir(&folder) {
                Ok(()) => {}
                // Its lock was taken away: left to the next launch.
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
            let held = Held {
                folder,
                lock_path,
                lock,
            };
            return Ok(Self {
                held: Some(held),
                browser: RefCell::new(None),
            });
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    pub(super) fn path(&self) -> &Path {
        self.held
            .as_ref()
            .map_or(Path::new(""), |held| &held.folder)
    }

    /// This process, the browser of this folder alone, writes in it.
    pub(super) fn written_by(&self, process: u32) {
        let rights = PROCESS_SYNCHRONIZE | PROCESS_TERMINATE;
        // SAFETY: takes a number and gives a new handle, or an error.
        match unsafe { OpenProcess(rights, false, process) } {
            Ok(handle) => {
                // SAFETY: a handle just opened, ours alone.
                let handle = unsafe { OwnedHandle::from_raw_handle(handle.0) };
                *self.browser.borrow_mut() = Some(handle);
            }
            Err(error) => tracing::debug!("browser of the player not followed: {error}"),
        }
    }
}

impl Drop for DataFolder {
    fn drop(&mut self) {
        let Some(held) = self.held.take() else {
            return;
        };
        let browser = self.browser.take();
        // The interface never waits. A client that stops before the end leaves
        // the rest to the next launch.
        let started = thread::Builder::new()
            .name("disvoice-player-folder".into())
            .spawn(move || {
                if let Some(browser) = browser {
                    end(&browser);
                }
                held.remove();
            });
        if let Err(error) = started {
            tracing::warn!("folder of the player left until the next launch: {error}");
        }
    }
}

impl Held {
    fn remove(self) {
        for _ in 0..ATTEMPTS {
            if gone(&self.folder) {
                drop(self.lock);
                let _ = fs::remove_file(&self.lock_path);
                return;
            }
            thread::sleep(BETWEEN_ATTEMPTS);
        }
        tracing::warn!("folder of the player left until the next launch");
    }
}

/// Removes the folders that no living client holds, on a thread of its own.
pub(super) fn remove_abandoned_later() {
    let started = thread::Builder::new()
        .name("disvoice-player-sweep".into())
        .spawn(|| remove_abandoned(&root()));
    if let Err(error) = started {
        tracing::debug!("folders of former players not looked at: {error}");
    }
}

/// Removes the folders of this root that no living client holds.
pub(super) fn remove_abandoned(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        // From the folder as from its lock: either may be alone. Refused while
        // its player lives, here or in another client.
        let folder = entry.path().with_extension("");
        let lock_path = folder.with_extension("lock");
        let Ok(lock) = exclusive().create(true).open(&lock_path) else {
            continue;
        };
        if gone(&folder) {
            drop(lock);
            let _ = fs::remove_file(&lock_path);
        }
    }
}

/// Opens a file that nobody else may open meanwhile.
fn exclusive() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.read(true).write(true).share_mode(0);
    options
}

/// Removes this folder; is there nothing left of it?
fn gone(folder: &Path) -> bool {
    match fs::remove_dir_all(folder) {
        Ok(()) => true,
        Err(error) => error.kind() == io::ErrorKind::NotFound && !folder.exists(),
    }
}

/// Waits for the end of this browser, asked for already; forces it if late.
fn end(browser: &OwnedHandle) {
    let process = HANDLE(browser.as_raw_handle());
    // SAFETY: a process handle we own, with the right to wait for it and to
    // end it. The browser serves this player alone: nothing else ends with it.
    unsafe {
        if WaitForSingleObject(process, ENDS_WITHIN_MS) == WAIT_OBJECT_0 {
            return;
        }
        tracing::warn!("browser of the player still there: ended");
        let _ = TerminateProcess(process, 1);
        let _ = WaitForSingleObject(process, ENDS_WITHIN_MS);
    }
}
