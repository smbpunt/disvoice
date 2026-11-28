//! Serveur lancé par le test de charge lui-même, sur la boucle locale.

use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use disvoice_protocol::PublicKey;

/// Délai maximal de démarrage d'un serveur lancé par le test.
const START_TIMEOUT: Duration = Duration::from_secs(15);

/// Serveur lancé par le test, dans un dossier temporaire, sur la boucle
/// locale ; arrêté (SIGTERM) et nettoyé à la fin.
pub(super) struct SpawnedServer {
    child: Child,
    dir: PathBuf,
    address: SocketAddr,
}

impl SpawnedServer {
    /// Lance `binary` avec une configuration où `admin` est admin et qui
    /// accepte `max_users` utilisateurs, puis attend son port WebSocket.
    pub(super) fn start(binary: &Path, admin: PublicKey, max_users: usize) -> anyhow::Result<Self> {
        let stamp = crate::synthetic::now_us();
        let dir =
            std::env::temp_dir().join(format!("disvoice-charge-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let (websocket_port, audio_port) = free_ports()?;
        let config = format!(
            "config_version = 2\nname = \"Test de charge\"\nmax_users = {max_users}\ndefault_bitrate_kbps = 64\n\
             admins = [\"{}\"]\n[network]\nbind_address = \"127.0.0.1\"\n\
             websocket_port = {websocket_port}\naudio_port = {audio_port}\n",
            admin.to_hex()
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
            .with_context(|| format!("lancement de {}", binary.display()))?;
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
                bail!("le serveur n'écoute pas sur {}", self.address);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    /// Adresse WebSocket.
    pub(super) fn address(&self) -> SocketAddr {
        self.address
    }

    /// PID du serveur.
    pub(super) fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Dossier temporaire du test (serveurs connus du client compris).
    pub(super) fn dir(&self) -> &Path {
        &self.dir
    }

    /// Arrêt propre (SIGTERM), puis nettoyage.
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

/// Deux ports libres sur la boucle locale (TCP et UDP).
fn free_ports() -> anyhow::Result<(u16, u16)> {
    let tcp = std::net::TcpListener::bind("127.0.0.1:0")?;
    let udp = std::net::UdpSocket::bind("127.0.0.1:0")?;
    Ok((tcp.local_addr()?.port(), udp.local_addr()?.port()))
}
