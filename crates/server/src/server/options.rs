//! Startup parameters of the server and their defaults.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{QuotaBytes, ServerPassword};

use crate::clock::{Clock, SystemClock, SystemTimer, Timer};
use crate::config::{Config, PublicAudioAddress};
use crate::outbound::Outbound;

/// Default polling period of the mirror file.
pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(2);
/// Delay without progress after which a file transfer is cut.
pub const DEFAULT_TRANSFER_IDLE_TIMEOUT: Duration = Duration::from_secs(30);
/// Period of the retention passes (F258).
pub const DEFAULT_RETENTION_INTERVAL: Duration = Duration::from_secs(60 * 60);
/// Period of the sweeps of the GIF drop folder (F274).
pub const DEFAULT_GIF_DROP_INTERVAL: Duration = Duration::from_secs(30);

/// Where the configuration comes from.
#[derive(Debug, Clone)]
pub enum ConfigSource {
    /// Watched mirror file (F52): the file follows the state and the state
    /// follows the file, live. Absent on an empty database, the default
    /// file is written there.
    Mirror(PathBuf),
    /// Configuration fixed by the code (tests, integration), without a file:
    /// it creates an empty database, and its network is served at each start.
    Fixed(Config),
}

/// Startup parameters.
pub struct ServerOptions {
    /// Source of the configuration.
    pub config: ConfigSource,
    /// Data folder: SQLite database, TLS certificate, backups and
    /// last synchronized version of the file.
    pub data_dir: PathBuf,
    /// Clock (system in production, manual in tests).
    pub clock: Arc<dyn Clock>,
    /// Time that paces the music and the videos, and counts the delays of the
    /// music program (system in production, manual in tests).
    pub playback_timer: Arc<dyn Timer>,
    /// Password of a new database (`DISVOICE_INITIAL_PASSWORD`, F78);
    /// ignored if the database already exists.
    pub initial_password: Option<ServerPassword>,
    /// Imposed public audio address (`DISVOICE_PUBLIC_AUDIO_ADDRESS`):
    /// takes precedence over that of the file, without being written to it.
    pub public_audio_address: Option<PublicAudioAddress>,
    /// Imposed total quota (`DISVOICE_TOTAL_QUOTA_MB`, F271): written in
    /// the settings at startup, over the file and the database; neither
    /// the protocol nor the file can change it then.
    pub total_quota: Option<QuotaBytes>,
    /// Polling period of the mirror file (short in tests).
    pub poll_interval: Duration,
    /// Delay without progress after which a file transfer is cut.
    pub transfer_idle_timeout: Duration,
    /// Period of the retention passes, the first one at startup (F258);
    /// zero: only the startup pass and those a setting change asks for.
    pub retention_interval: Duration,
    /// Period of the sweeps of `<data>/gifs/`, the first one at startup
    /// (F274); zero: only the startup sweep.
    pub gif_drop_interval: Duration,
    /// Resolver, connector and authorities of the link previews (F403, F426)
    /// and of the launch of a video (F515).
    pub outbound: Outbound,
}

impl ServerOptions {
    /// Options of a configuration fixed by the code, system clock.
    pub fn new(config: Config, data_dir: PathBuf) -> Self {
        Self::with_source(ConfigSource::Fixed(config), data_dir)
    }

    /// Options of a watched mirror file, system clock.
    pub fn mirrored(file: PathBuf, data_dir: PathBuf) -> Self {
        Self::with_source(ConfigSource::Mirror(file), data_dir)
    }

    fn with_source(config: ConfigSource, data_dir: PathBuf) -> Self {
        Self {
            config,
            data_dir,
            clock: Arc::new(SystemClock),
            playback_timer: Arc::new(SystemTimer::default()),
            initial_password: None,
            public_audio_address: None,
            total_quota: None,
            poll_interval: DEFAULT_POLL_INTERVAL,
            transfer_idle_timeout: DEFAULT_TRANSFER_IDLE_TIMEOUT,
            retention_interval: DEFAULT_RETENTION_INTERVAL,
            gif_drop_interval: DEFAULT_GIF_DROP_INTERVAL,
            outbound: Outbound::system(),
        }
    }
}
