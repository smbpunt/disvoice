//! The real server in a separate process: its resident memory is its
//! own alone, and its log says how long the migration took.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use disvoice_server::{Config, ServerOptions, start};

/// Line written by the server process when it listens.
const READY: &str = "PRÊT ";

/// "Server" mode of the bench: starts `disvoice_server::start` on `data`
/// with the `config` configuration, announces its address, stops when
/// standard input closes. Log on standard error.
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

/// Server process launched by the bench.
pub(crate) struct Server {
    process: Child,
    stdin: Option<ChildStdin>,
    /// WebSocket address.
    pub(crate) address: SocketAddr,
    /// Delay between launch and listening (migrations included).
    pub(crate) ready_after: Duration,
    log: PathBuf,
}

impl Server {
    /// Launches the bench in server mode; waits until it listens.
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
        let stdout = process.stdout.take().context("server output")?;
        let mut line = String::new();
        BufReader::new(stdout).read_line(&mut line)?;
        let Some(address) = line.trim().strip_prefix(READY) else {
            bail!("server not started (see {})", log.display());
        };
        Ok(Self {
            address: address.parse()?,
            ready_after: started.elapsed(),
            stdin: process.stdin.take(),
            process,
            log: log.to_path_buf(),
        })
    }

    /// Server process identifier.
    pub(crate) fn pid(&self) -> u32 {
        self.process.id()
    }

    /// Duration of migration `version` noted in the log, in ms.
    pub(crate) fn migration_ms(&self, version: u32) -> Option<u64> {
        let text = std::fs::read_to_string(&self.log).ok()?;
        let prefix = format!("migration {version} applied in ");
        text.lines().find_map(|line| {
            let rest = &line[line.find(&prefix)? + prefix.len()..];
            rest.strip_suffix(" ms")?.parse().ok()
        })
    }

    /// Stops the server cleanly (standard input closed).
    pub(crate) fn stop(mut self) -> Result<()> {
        drop(self.stdin.take());
        let status = self.process.wait()?;
        if !status.success() {
            bail!("server shutdown: {status}");
        }
        Ok(())
    }
}

/// Resident memory of a process (KiB), read through `ps`.
pub(crate) fn rss_kib(pid: u32) -> Option<u64> {
    let out = Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}
