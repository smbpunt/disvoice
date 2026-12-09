//! Le vrai serveur dans un processus à part : sa mémoire résidente est la
//! sienne seule, et son journal dit combien de temps la migration a pris.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use disvoice_server::{Config, ServerOptions, start};

/// Ligne écrite par le processus serveur quand il écoute.
const READY: &str = "PRÊT ";

/// Mode « serveur » du banc : démarre `disvoice_server::start` sur `data`
/// avec la configuration `config`, annonce son adresse, s'arrête quand
/// l'entrée standard se ferme. Journal sur la sortie d'erreur.
pub(crate) fn serve(data: &Path, config: &Path) -> Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_ansi(false)
        .with_writer(std::io::stderr)
        .init();
    let text = std::fs::read_to_string(config)?;
    let config = Config::from_toml(&text)?;
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        let server = start(ServerOptions::new(config, data.to_path_buf())).await?;
        println!("{READY}{}", server.local_addr());
        std::io::stdout().flush()?;
        tokio::task::spawn_blocking(|| {
            let mut sink = Vec::new();
            std::io::stdin().read_to_end(&mut sink)
        })
        .await??;
        server.shutdown().await;
        anyhow::Ok(())
    })
}

/// Processus serveur lancé par le banc.
pub(crate) struct Server {
    process: Child,
    stdin: Option<ChildStdin>,
    /// Adresse WebSocket.
    pub(crate) address: SocketAddr,
    /// Délai entre le lancement et l'écoute (migrations comprises).
    pub(crate) ready_after: Duration,
    log: PathBuf,
}

impl Server {
    /// Lance le banc en mode serveur ; attend qu'il écoute.
    pub(crate) fn spawn(data: &Path, config: &Path, log: &Path) -> Result<Self> {
        let started = Instant::now();
        let mut process = Command::new(std::env::current_exe()?)
            .arg("--serve")
            .arg(data)
            .arg(config)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(File::create(log)?)
            .spawn()?;
        let stdout = process.stdout.take().context("sortie du serveur")?;
        let mut line = String::new();
        BufReader::new(stdout).read_line(&mut line)?;
        let Some(address) = line.trim().strip_prefix(READY) else {
            bail!("serveur non démarré (voir {})", log.display());
        };
        Ok(Self {
            address: address.parse()?,
            ready_after: started.elapsed(),
            stdin: process.stdin.take(),
            process,
            log: log.to_path_buf(),
        })
    }

    /// Identifiant du processus serveur.
    pub(crate) fn pid(&self) -> u32 {
        self.process.id()
    }

    /// Durée de la migration `version` notée dans le journal, en ms.
    pub(crate) fn migration_ms(&self, version: u32) -> Option<u64> {
        let text = std::fs::read_to_string(&self.log).ok()?;
        let prefix = format!("migration {version} appliquée en ");
        text.lines().find_map(|line| {
            let rest = &line[line.find(&prefix)? + prefix.len()..];
            rest.strip_suffix(" ms")?.parse().ok()
        })
    }

    /// Arrête le serveur proprement (entrée standard fermée).
    pub(crate) fn stop(mut self) -> Result<()> {
        drop(self.stdin.take());
        let status = self.process.wait()?;
        if !status.success() {
            bail!("arrêt du serveur : {status}");
        }
        Ok(())
    }
}

/// Mémoire résidente d'un processus (Kio), lue par `ps`.
pub(crate) fn rss_kib(pid: u32) -> Option<u64> {
    let out = Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}
