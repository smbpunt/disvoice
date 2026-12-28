//! `yt-dlp` kept up to date (F550). Nothing of a release is run before the
//! signature of its project and its sum are found right; it then has to say
//! the version it was published under, and to give the sound of a known
//! video, before it is put in service. The previous version stays on the disk,
//! and the music in progress ends with the version that started it.

use std::convert::Infallible;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::VideoId;
use disvoice_protocol::companion::{CompanionFault, CompanionHealth};
use tokio::task::spawn_blocking;
use tokio::time::Instant;

use crate::extractor::Extractor;
use crate::ytdlp::{InstallError, YtDlp};

mod archive;
mod rhythm;
mod site;
mod trial;
mod trust;
mod version;
mod versions;

pub use archive::ArchiveError;
pub use rhythm::UpdateDelays;
pub use site::{ReleaseSite, SiteError};
pub use trial::WITNESS;
pub use trust::{ReleaseKey, TrustError};
pub use version::{ReleaseVersion, VersionError};

use archive::ArchiveLimits;
use rhythm::{Left, Rhythm};
use site::FileLimits;
use trial::Refused;
use versions::Versions;

/// List of the sums of a release, and its signature.
const SUMS: &str = "SHA2-256SUMS";
const SIGNATURE: &str = "SHA2-256SUMS.sig";

/// Real ones take 1.5 KB and 566 bytes.
const SUMS_LIMITS: FileLimits = FileLimits {
    bytes: 64 << 10,
    duration: Duration::from_secs(60),
};
const SIGNATURE_LIMITS: FileLimits = FileLimits {
    bytes: 16 << 10,
    ..SUMS_LIMITS
};

/// A real one takes 40 to 56 MB: six minutes on a line of 1 Mbit/s.
const ARCHIVE_LIMITS: FileLimits = FileLimits {
    bytes: 120 << 20,
    duration: Duration::from_secs(1_800),
};

/// Archive of `yt-dlp` for this machine, with Python inside; `None` if its
/// project publishes none. That of Linux depends on the C library: the one
/// this program is built for.
pub const ARCHIVE: Option<&str> = if cfg!(target_os = "macos") {
    Some("yt-dlp_macos.zip")
} else if cfg!(all(target_env = "musl", target_arch = "x86_64")) {
    Some("yt-dlp_musllinux.zip")
} else if cfg!(all(target_env = "musl", target_arch = "aarch64")) {
    Some("yt-dlp_musllinux_aarch64.zip")
} else if cfg!(all(target_env = "gnu", target_arch = "x86_64")) {
    Some("yt-dlp_linux.zip")
} else if cfg!(all(target_env = "gnu", target_arch = "aarch64")) {
    Some("yt-dlp_linux_aarch64.zip")
} else {
    None
};

/// Why a release is not put in service.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    /// Not received.
    #[error(transparent)]
    Site(#[from] SiteError),
    /// Not the one of the project.
    #[error(transparent)]
    Trust(#[from] TrustError),
    /// Not unpacked.
    #[error(transparent)]
    Archive(#[from] ArchiveError),
    /// The disk.
    #[error("folder of yt-dlp: {0}")]
    Disk(#[from] io::Error),
    /// It does not run.
    #[error(transparent)]
    Run(#[from] InstallError),
    /// Signed, but published under another name: an old release passed off as
    /// a new one.
    #[error("the release {offered} says it is version {said}")]
    OtherVersion {
        /// Its name on the site.
        offered: ReleaseVersion,
        /// What it says.
        said: String,
    },
    /// It has no sound where the version in service has one.
    #[error("the release {0} works less well than the version in service")]
    Worse(ReleaseVersion),
    /// Refused after its trial, less than a day ago: not downloaded again.
    #[error("the release {0} was already refused")]
    AlreadyRefused(ReleaseVersion),
    /// YouTube refuses this machine (F564), so it cannot be tried. Not a
    /// failure: nothing is held against the release.
    #[error("YouTube refuses this machine, the release {0} is tried later")]
    PutOff(ReleaseVersion),
}

/// What the updates need.
pub struct UpdateSettings {
    /// Folder of the versions, private.
    pub folder: PathBuf,
    /// Name of the archive in a release: see [`ARCHIVE`].
    pub archive: String,
    /// Where the releases come from.
    pub site: ReleaseSite,
    /// Key that signs them.
    pub key: ReleaseKey,
    /// When to look for one.
    pub delays: UpdateDelays,
}

/// The updates of one `yt-dlp`.
pub struct Updates {
    yt_dlp: Arc<YtDlp>,
    archive: String,
    site: ReleaseSite,
    key: Arc<ReleaseKey>,
    delays: UpdateDelays,
    versions: Versions,
    in_service: Option<ReleaseVersion>,
    /// Last release that failed its trial, and when.
    refused: Option<(ReleaseVersion, Instant)>,
    witness: VideoId,
}

impl Updates {
    /// Updates of `yt_dlp`, from what is already on the disk. Blocks.
    pub fn open(yt_dlp: Arc<YtDlp>, settings: UpdateSettings) -> io::Result<Self> {
        let executable = settings.archive.trim_end_matches(".zip").to_owned();
        let versions = Versions::open(&settings.folder, executable)?;
        let witness = VideoId::new(WITNESS).map_err(io::Error::other)?;
        Ok(Self {
            yt_dlp,
            archive: settings.archive,
            site: settings.site,
            key: Arc::new(settings.key),
            delays: settings.delays,
            versions,
            in_service: None,
            refused: None,
            witness,
        })
    }

    /// Puts in service the version kept on the disk, or the previous one if
    /// it no longer runs. Contacts nobody.
    pub async fn start(&mut self) {
        for version in self.versions.kept() {
            match self
                .yt_dlp
                .install(&self.versions.executable(version))
                .await
            {
                Ok(_) => {
                    tracing::info!("yt-dlp {version}");
                    self.in_service = Some(version.clone());
                    return;
                }
                Err(error) => tracing::error!("yt-dlp {version}: {error}"),
            }
        }
    }

    /// Looks for a new version now, every day, and when `yt-dlp` no longer
    /// works.
    pub async fn run(mut self) -> Infallible {
        let mut rhythm = Rhythm::default();
        loop {
            if self.in_service.is_none() {
                // A machine that has just started can have been too slow.
                self.start().await;
            }
            if self.in_service.is_none() {
                tracing::info!("no yt-dlp yet: nothing can be found until it is there");
            }
            let result = self.look().await;
            let put_off = matches!(result, Err(UpdateError::PutOff(_)));
            match &result {
                Ok(()) => {}
                Err(error) if put_off => tracing::info!("yt-dlp not updated yet: {error}"),
                Err(error) => tracing::error!("yt-dlp not updated: {error}"),
            }
            self.remove_the_rest().await;
            if !put_off {
                self.yt_dlp.update_ended(result.is_ok());
            }
            let left = match self.in_service {
                None => Left::Missing,
                Some(_) if put_off => Left::PutOff,
                Some(_) => Left::Done,
            };
            let health = self.yt_dlp.health();
            rhythm.wait(&self.delays, left, health).await;
        }
    }

    /// Puts the last release in service, if it is a new one and works.
    async fn look(&mut self) -> Result<(), UpdateError> {
        let offered = self.site.latest().await?;
        if self.is_known(&offered) {
            return Ok(());
        }
        if self.is_refused(&offered) {
            return Err(UpdateError::AlreadyRefused(offered));
        }
        // Before 50 MB are downloaded for nothing.
        if self.in_service.is_some() && self.yt_dlp.is_refused() {
            return Err(UpdateError::PutOff(offered));
        }
        tracing::info!("yt-dlp {offered}: downloaded, then tried");
        self.fetch(&offered).await?;
        let works = self.try_new(&offered).await.inspect_err(|error| {
            if !matches!(error, UpdateError::PutOff(_)) {
                self.refused = Some((offered.clone(), Instant::now()));
            }
        })?;
        self.put_in_service(offered, works).await
    }

    /// Is there nothing to gain from this release? The site never brings back
    /// an older version than the ones already here, even if none of them runs.
    fn is_known(&self, offered: &ReleaseVersion) -> bool {
        let newest = self.versions.kept().iter().max();
        if newest.is_some_and(|newest| offered < newest) {
            tracing::warn!("yt-dlp {offered} is offered, older than the version here: left");
            return true;
        }
        self.in_service.as_ref() == Some(offered)
    }

    /// Was this release refused today? It is tried again all the same if there
    /// is nothing better any more.
    fn is_refused(&self, offered: &ReleaseVersion) -> bool {
        let refused = self
            .refused
            .as_ref()
            .is_some_and(|(refused, at)| refused == offered && at.elapsed() < self.delays.usual);
        let broken = matches!(
            *self.yt_dlp.health().borrow(),
            CompanionHealth::Degraded {
                reason: CompanionFault::ExtractorMissing | CompanionFault::ExtractorBroken,
                ..
            }
        );
        refused && !broken
    }

    /// Brings the files of a release on the disk, once they are proved to be
    /// those of its project. Runs nothing.
    async fn fetch(&self, offered: &ReleaseVersion) -> Result<(), UpdateError> {
        let sums = self.site.read(offered, SUMS, SUMS_LIMITS).await?;
        let signature = self.site.read(offered, SIGNATURE, SIGNATURE_LIMITS).await?;
        let (key, archive) = (Arc::clone(&self.key), self.archive.clone());
        let signed = blocking(move || Ok(key.signed_sum(&sums, &signature, &archive)?)).await?;
        // The rest of an update that failed, if it could not be removed then.
        let versions = self.versions.clone();
        blocking(move || Ok(versions.sweep()?)).await?;
        let (path, folder) = (self.versions.new_archive(), self.versions.new_folder());
        let received = self
            .site
            .save(offered, &self.archive, ARCHIVE_LIMITS, &path)
            .await?;
        if received != signed {
            return Err(TrustError::Sum.into());
        }
        blocking(move || {
            archive::unpack(&path, &folder, ArchiveLimits::default())?;
            Ok(archive::remove(&path)?)
        })
        .await
    }

    /// Runs the new version for the first time, apart from the music. Does it
    /// give a sound? Refused only if the version in service does better; put
    /// off if YouTube refuses this machine in the meantime. Without any version
    /// in service, there is nothing to compare it with: it is taken, tried or
    /// not.
    async fn try_new(&self, offered: &ReleaseVersion) -> Result<bool, UpdateError> {
        let new = self.beside();
        let said = new.install(&self.versions.new_executable()).await?;
        if said.as_str() != offered.as_str() {
            return Err(UpdateError::OtherVersion {
                offered: offered.clone(),
                said: said.as_str().to_owned(),
            });
        }
        let heard = trial::hears(&new, &self.witness).await;
        if heard == Ok(true) {
            return Ok(true);
        }
        if let Some(in_service) = &self.in_service {
            let put_off = |Refused| UpdateError::PutOff(offered.clone());
            heard.map_err(put_off)?;
            let old = self.beside();
            let executable = self.versions.executable(in_service);
            // One that no longer runs is not better.
            if old.install(&executable).await.is_ok()
                && trial::hears(&old, &self.witness).await.map_err(put_off)?
            {
                return Err(UpdateError::Worse(offered.clone()));
            }
        }
        tracing::warn!("yt-dlp {offered}: no sound to choose from, the last version is kept");
        Ok(false)
    }

    async fn put_in_service(
        &mut self,
        offered: ReleaseVersion,
        works: bool,
    ) -> Result<(), UpdateError> {
        let mut versions = self.versions.clone();
        // None could start: the newest may still be good.
        let others = versions.kept().iter().filter(|kept| **kept != offered);
        let previous = self.in_service.clone().or_else(|| others.max().cloned());
        let version = offered.clone();
        self.versions = blocking(move || {
            versions.keep_new(version, previous)?;
            Ok(versions)
        })
        .await?;
        let executable = self.versions.executable(&offered);
        if works {
            self.yt_dlp.install(&executable).await?;
        } else {
            self.yt_dlp.install_unproved(&executable).await?;
        }
        tracing::info!("yt-dlp {offered} in service");
        self.in_service = Some(offered);
        Ok(())
    }

    /// Another extractor: what it does is not that of the requests.
    fn beside(&self) -> YtDlp {
        self.yt_dlp.beside(trial::limits)
    }

    async fn remove_the_rest(&self) {
        let versions = self.versions.clone();
        if let Err(error) = blocking(move || Ok(versions.sweep()?)).await {
            tracing::warn!("folder of yt-dlp not cleaned: {error}");
        }
    }
}

/// Does `work`, which blocks, out of the way of everything else.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, UpdateError> + Send + 'static,
) -> Result<T, UpdateError> {
    spawn_blocking(work).await.map_err(io::Error::other)?
}
