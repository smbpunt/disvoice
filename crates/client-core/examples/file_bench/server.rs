//! T76 PROTOTYPE: the real server (patched router) in a child process, so that
//! its resident memory is its own.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};

use anyhow::{Context, Result, bail};
use disvoice_server::{Config, ServerOptions, start};

const READY: &str = "READY ";

/// Child mode: runs the server until standard input closes.
pub fn serve(data: &Path, config: &Path) -> Result<()> {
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

/// Server process.
pub struct Server {
    process: Child,
    stdin: Option<ChildStdin>,
    pub address: SocketAddr,
    pub data: PathBuf,
}

/// Router settings passed to the child.
#[derive(Clone, Debug)]
pub struct RouterEnv {
    pub track: &'static str,
    pub writer: &'static str,
    pub header_timeout_ms: u64,
    pub body_timeout_ms: u64,
}

impl Server {
    /// Writes the configuration and starts the child.
    pub fn spawn(root: &Path, env: &RouterEnv) -> Result<Self> {
        let data = root.join("data");
        std::fs::create_dir_all(&data)?;
        let config = root.join("disvoice.toml");
        std::fs::write(
            &config,
            "name = \"Banc T76\"\nmax_users = 200\ndefault_bitrate_kbps = 64\n\
             [[channels]]\nname = \"general\"\ntype = \"text\"\n\
             [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n",
        )?;
        let mut process = Command::new(std::env::current_exe()?)
            .arg("--serve")
            .arg(&data)
            .arg(&config)
            .env("DISVOICE_PROTO_TRACK", env.track)
            .env("DISVOICE_PROTO_WRITER", env.writer)
            .env(
                "DISVOICE_PROTO_HEADER_TIMEOUT_MS",
                env.header_timeout_ms.to_string(),
            )
            .env(
                "DISVOICE_PROTO_BODY_TIMEOUT_MS",
                env.body_timeout_ms.to_string(),
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(File::create(root.join("server.log"))?)
            .spawn()?;
        let stdout = process.stdout.take().context("server output")?;
        let mut line = String::new();
        BufReader::new(stdout).read_line(&mut line)?;
        let Some(address) = line.trim().strip_prefix(READY) else {
            bail!("server not started (see {})", root.display());
        };
        Ok(Self {
            address: address.parse()?,
            stdin: process.stdin.take(),
            process,
            data,
        })
    }

    pub fn pid(&self) -> u32 {
        self.process.id()
    }

    /// Announces an upload (stands for `begin_upload`).
    pub fn announce(&self, id: u64, size: u64) -> Result<()> {
        std::fs::write(
            self.data.join("proto").join("uploads").join(id.to_string()),
            size.to_string(),
        )?;
        Ok(())
    }

    pub fn tmp_file(&self, id: u64) -> PathBuf {
        self.data
            .join("files")
            .join("tmp")
            .join(format!("{id}.part"))
    }

    pub fn stored_file(&self, id: u64) -> PathBuf {
        self.data.join("files").join(id.to_string())
    }

    /// Entries of the temporary folder.
    pub fn tmp_entries(&self) -> usize {
        std::fs::read_dir(self.data.join("files").join("tmp"))
            .map(|dir| dir.count())
            .unwrap_or(0)
    }

    pub fn stop(mut self) -> Result<()> {
        drop(self.stdin.take());
        let status = self.process.wait()?;
        if !status.success() {
            bail!("server shutdown: {status}");
        }
        Ok(())
    }
}

/// Resident memory of a process (KiB), read through `ps`.
pub fn rss_kib(pid: u32) -> Option<u64> {
    let out = Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}
