//! Server started by the load test itself, on the loopback interface.

use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use disvoice_protocol::{
    DEFAULT_VIDEO_BITRATE_KBPS, DEFAULT_WEBCAM_BITRATE_KBPS, MAX_VIDEO_BITRATE_KBPS,
    MAX_WEBCAM_BITRATE_KBPS, PublicKey,
};

use super::args::VideoArgs;

/// Maximum startup time of a server started by the test.
const START_TIMEOUT: Duration = Duration::from_secs(15);

/// Its roles, those that no server goes without, and the settings of its
/// channels: the speakers of the test have no role.
const OPEN_TO_EVERYONE: &str = "\
    [[roles]]\nkind = \"admin\"\nname = \"Admin\"\ncolor = \"orange\"\n\
    [[roles]]\nkind = \"visitor\"\nname = \"Visiteur\"\ncolor = \"gray\"\n\
    [[roles]]\nkind = \"everyone\"\nname = \"Tout le monde\"\ncolor = \"white\"\n\
    rights = []\n\
    [defaults]\n\
    view = [\"Tout le monde\"]\nwrite = [\"Tout le monde\"]\nreact = [\"Tout le monde\"]\n\
    send_files = [\"Tout le monde\"]\nmention_everyone = []\n\
    speak = [\"Tout le monde\"]\nshare = [\"Tout le monde\"]\nwebcam = [\"Tout le monde\"]\n\
    launch = [\"Tout le monde\"]\ncontrol = []\n\
    history = \"since_join\"\nformatting = \"enabled\"\n\
    keep_files = \"forever\"\nkeep_messages = \"forever\"\nbitrate_kbps = 64\n";

/// Server started by the test, in a temporary directory, on the loopback
/// interface; stopped (SIGTERM) and cleaned up at the end.
pub(super) struct SpawnedServer {
    child: Child,
    dir: PathBuf,
    address: SocketAddr,
}

impl SpawnedServer {
    /// Starts `binary` with a configuration where `admin` is admin and which
    /// accepts `max_users` users, these videos and the music program that has
    /// this key, then waits for its WebSocket port.
    pub(super) fn start(
        binary: &Path,
        admin: PublicKey,
        max_users: usize,
        (video, music): (&VideoArgs, Option<PublicKey>),
    ) -> anyhow::Result<Self> {
        let stamp = crate::synthetic::now_us();
        let dir =
            std::env::temp_dir().join(format!("disvoice-charge-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let (websocket_port, audio_port) = free_ports()?;
        let config = format!(
            "config_version = 3\nname = \"Test de charge\"\nmax_users = {max_users}\n\
             {}\
             admins = [\"{}\"]\n{OPEN_TO_EVERYONE}[network]\nbind_address = \"127.0.0.1\"\n\
             websocket_port = {websocket_port}\naudio_port = {audio_port}\n{}",
            video_keys(video),
            admin.to_hex(),
            music.map_or_else(String::new, music_keys)
        );
        let config_path = dir.join("disvoice.toml");
        std::fs::write(&config_path, config)?;
        let log = std::fs::File::create(dir.join("server.log"))?;
        let child = Command::new(binary)
            .arg("--config")
            .arg(&config_path)
            .arg("--data-dir")
            .arg(dir.join("data"))
            .env("RUST_LOG", "warn")
            .stdout(Stdio::from(log.try_clone()?))
            .stderr(Stdio::from(log))
            .spawn()
            .with_context(|| format!("starting {}", binary.display()))?;
        let address = SocketAddr::from(([127, 0, 0, 1], websocket_port));
        let server = Self {
            child,
            dir,
            address,
        };
        server.wait_ready()?;
        Ok(server)
    }

    fn wait_ready(&self) -> anyhow::Result<()> {
        let deadline = Instant::now() + START_TIMEOUT;
        while TcpStream::connect(self.address).is_err() {
            if Instant::now() > deadline {
                bail!("the server is not listening on {}", self.address);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    /// WebSocket address.
    pub(super) fn address(&self) -> SocketAddr {
        self.address
    }

    /// Server PID.
    pub(super) fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Temporary directory of the test (including the client's known servers).
    pub(super) fn dir(&self) -> &Path {
        &self.dir
    }

    /// Clean stop (SIGTERM), then cleanup.
    pub(super) fn stop(mut self) {
        let terminated = Command::new("kill")
            .args(["-TERM", &self.child.id().to_string()])
            .status()
            .is_ok_and(|status| status.success());
        if !terminated {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Keys of the configuration that let these videos through; a bitrate that no
/// server allows is refused with the others, once connected.
fn video_keys(video: &VideoArgs) -> String {
    let share = video.share_kbps;
    let webcam = video.webcam_kbps;
    format!(
        "webcams_per_channel = {}\nshare_max_bitrate_kbps = {}\nwebcam_max_bitrate_kbps = {}\n",
        video.webcams.unwrap_or(1),
        share.clamp(DEFAULT_VIDEO_BITRATE_KBPS, MAX_VIDEO_BITRATE_KBPS),
        webcam.clamp(DEFAULT_WEBCAM_BITRATE_KBPS, MAX_WEBCAM_BITRATE_KBPS)
    )
}

/// Keys of the configuration that let this music program in.
fn music_keys(key: PublicKey) -> String {
    format!("[playback]\ncompanion_key = \"{}\"\n", key.to_hex())
}

/// Two free ports on the loopback interface (TCP and UDP).
fn free_ports() -> anyhow::Result<(u16, u16)> {
    let tcp = std::net::TcpListener::bind("127.0.0.1:0")?;
    let udp = std::net::UdpSocket::bind("127.0.0.1:0")?;
    Ok((tcp.local_addr()?.port(), udp.local_addr()?.port()))
}
