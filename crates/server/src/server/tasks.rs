//! Background tasks started with the server: the mirror of the configuration
//! file and the sweep of the GIF drop folder.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;

use crate::gifs::{DROP_FOLDER, DepositTask, RunningDeposit};
use crate::mirror::{self, Booted, MirrorLink, MirrorPaths, MirrorTask};
use crate::net::Context;

/// Mirror ready to run.
pub(super) type PendingMirror = (MirrorPaths, Booted, mpsc::Receiver<()>);

/// Link through which sessions notify the mirror, if there is one.
pub(super) fn link_mirror(
    mirror: Option<(MirrorPaths, Booted)>,
) -> (MirrorLink, Option<PendingMirror>) {
    match mirror {
        Some((paths, booted)) => {
            let (link, signals) = MirrorLink::channel();
            (link, Some((paths, booted, signals)))
        }
        None => (MirrorLink::Off, None),
    }
}

/// Starts the mirror of the configuration file, if there is one.
pub(super) fn spawn_mirror(
    context: &Arc<Context>,
    mirror: Option<PendingMirror>,
    poll_interval: Duration,
) -> Option<MirrorTask> {
    mirror.map(|(paths, booted, signals)| {
        mirror::spawn(Arc::clone(context), paths, booted, signals, poll_interval)
    })
}

/// Starts the sweep of the GIF drop folder (F274).
pub(super) fn spawn_gif_drop(
    context: &Arc<Context>,
    data_dir: &Path,
    interval: Duration,
) -> RunningDeposit {
    let drop_folder = data_dir.join(DROP_FOLDER);
    DepositTask::new(drop_folder, interval).spawn(Arc::clone(context))
}
