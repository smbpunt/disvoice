//! One `yt-dlp` process: fixed arguments, empty environment, bounded output,
//! bounded time, and its whole process group killed at the end.

use std::fs;
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use rustix::process::{Pid, Signal, WaitOptions, kill_process_group, waitpgid};

use crate::ids::{PlaylistId, SearchText, VideoId};

static NEXT: AtomicU64 = AtomicU64::new(0);

const STDERR_LIMIT: usize = 64 * 1024;
const JSON_LIMIT: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Tools {
    pub ytdlp: PathBuf,
    /// Folder of `qjs` and `deno`.
    pub engines: PathBuf,
    /// Player code already prepared by `yt-dlp`; `None`: nothing kept.
    pub cache: Option<PathBuf>,
    pub tmp: PathBuf,
    pub client: Client,
}

/// Which of its own YouTube clients `yt-dlp` uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Client {
    /// `visionos` alone, its choice without a JavaScript engine: no player
    /// code to run, so neither the seconds nor the memory of QuickJS.
    Plain,
    /// Its own default, which runs the player code of YouTube.
    Script(Engine),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    /// Slow, and its scripts can start programs.
    QuickJs,
    /// Fast, and closed: no file, no network, no program.
    Deno,
}

pub enum Job<'a> {
    Search(&'a SearchText, u8),
    Describe(&'a VideoId),
    List(&'a PlaylistId, u16),
    /// Information on stderr, sound on stdout, in one extraction.
    Sound(&'a VideoId),
    /// Sound from the information of an earlier `Describe`.
    SoundFrom(&'a Path),
}

impl Tools {
    fn engine(&self, engine: Engine) -> PathBuf {
        self.engines.join(match engine {
            Engine::QuickJs => "qjs",
            Engine::Deno => "deno",
        })
    }

    fn arguments(&self, job: &Job) -> Vec<String> {
        let mut args: Vec<String> = [
            "--ignore-config",
            "--no-plugin-dirs",
            "--no-remote-components",
            "--no-js-runtimes",
            "--no-cookies",
            "--no-cookies-from-browser",
            "--no-update",
            "--no-playlist",
            "--no-progress",
            "--color=never",
            "--socket-timeout=10",
            "--retries=2",
            "--extractor-retries=1",
            "--fixup=never",
            "--downloader=native",
            "--use-extractors=youtube,youtube:search,youtube:playlist,youtube:tab",
        ]
        .map(String::from)
        .to_vec();
        match self.client {
            Client::Plain => args.push(
                "--extractor-args=youtube:player_client=visionos;skip=hls,dash,translated_subs"
                    .into(),
            ),
            Client::Script(engine) => {
                let name = match engine {
                    Engine::QuickJs => "quickjs",
                    Engine::Deno => "deno",
                };
                let program = self.engine(engine);
                args.push(format!("--js-runtimes={name}:{}", program.display()));
                args.push("--extractor-args=youtube:skip=hls,dash,translated_subs".into());
            }
        }
        match &self.cache {
            Some(dir) => args.push(format!("--cache-dir={}", dir.display())),
            None => args.push("--no-cache-dir".into()),
        }
        let format = "--format=bestaudio[ext=webm][acodec=opus]";
        let target = match job {
            Job::Search(text, count) => {
                args.extend(["--flat-playlist", "--dump-single-json"].map(String::from));
                text.query(*count)
            }
            Job::Describe(id) => {
                // Without this, a live video is only "No video formats found".
                args.push("--ignore-no-formats-error".into());
                args.extend([format, "--dump-single-json"].map(String::from));
                id.url()
            }
            Job::List(id, count) => {
                args.extend(
                    ["--flat-playlist", "--yes-playlist", "--dump-single-json"].map(String::from),
                );
                args.push(format!("--playlist-items=1:{count}"));
                id.url()
            }
            Job::Sound(id) => {
                args.extend([format, "--output=-", "--no-simulate"].map(String::from));
                args.push(
                    "--print=before_dl:INFO %(.{id,title,duration,live_status,age_limit,format_id,filesize,language})j".into(),
                );
                id.url()
            }
            Job::SoundFrom(path) => {
                args.extend([format, "--output=-"].map(String::from));
                args.push(format!("--load-info-json={}", path.display()));
                return args;
            }
        };
        args.extend(["--".into(), target]);
        args
    }

    pub fn start(&self, job: &Job) -> Result<Running> {
        // Its own folder: killed, `yt-dlp` leaves the 4 MB script of QuickJS.
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = self.tmp.join(format!("run-{number}"));
        fs::create_dir_all(&dir)?;
        let child = Command::new(&self.ytdlp)
            .args(self.arguments(job))
            .env_clear()
            .env("HOME", &dir)
            .env("TMPDIR", &dir)
            .env("PATH", "/nonexistent")
            .env("LANG", "C.UTF-8")
            .env("PYTHONUTF8", "1")
            .current_dir(&dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .context("yt-dlp does not start")?;
        Ok(Running {
            group: Group(child, dir),
            started: Instant::now(),
        })
    }

    /// Runs a job whose answer is a text on stdout.
    pub fn text(&self, job: &Job, limit: Duration) -> Result<Answer> {
        self.start(job)?.collect(limit)
    }
}

/// Killed with its children when dropped, whatever happened.
pub struct Group(Child, PathBuf);

impl Group {
    fn kill(&mut self) {
        if let Some(pid) = Pid::from_raw(self.0.id() as i32) {
            let _ = kill_process_group(pid, Signal::KILL);
        }
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.kill();
        let _ = self.0.wait();
        // Its orphans fall to process 1 of the container, us: reaped here.
        if let Some(pid) = Pid::from_raw(self.0.id() as i32) {
            while let Ok(Some(_)) = waitpgid(pid, WaitOptions::empty()) {}
        }
        let _ = fs::remove_dir_all(&self.1);
    }
}

pub struct Running {
    pub group: Group,
    pub started: Instant,
}

#[derive(Debug)]
pub struct Answer {
    pub ok: bool,
    pub timed_out: bool,
    pub stdout: Vec<u8>,
    pub stderr: String,
    pub took: Duration,
}

/// Reads to the end but keeps `limit` bytes only.
pub fn bounded(mut from: impl Read + Send + 'static, limit: usize) -> mpsc::Receiver<Vec<u8>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut kept = Vec::new();
        let mut buffer = [0; 16 * 1024];
        while let Ok(read @ 1..) = from.read(&mut buffer) {
            let room = limit.saturating_sub(kept.len()).min(read);
            kept.extend_from_slice(&buffer[..room]);
        }
        let _ = sender.send(kept);
    });
    receiver
}

impl Running {
    pub fn stderr(&mut self) -> mpsc::Receiver<Vec<u8>> {
        bounded(self.group.0.stderr.take().expect("piped"), STDERR_LIMIT)
    }

    pub fn stdout(&mut self) -> impl Read + Send + 'static {
        self.group.0.stdout.take().expect("piped")
    }

    /// Waits for the end; `None` when the time is over. The caller drops the
    /// group, which kills it.
    pub fn wait(&mut self, limit: Duration) -> Option<bool> {
        while self.started.elapsed() < limit {
            if let Ok(Some(status)) = self.group.0.try_wait() {
                return Some(status.success());
            }
            thread::sleep(Duration::from_millis(10));
        }
        None
    }

    fn collect(mut self, limit: Duration) -> Result<Answer> {
        let stderr = self.stderr();
        let stdout = bounded(self.stdout(), JSON_LIMIT);
        let status = self.wait(limit);
        let took = self.started.elapsed();
        self.group.kill();
        let text =
            |r: mpsc::Receiver<Vec<u8>>| r.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
        Ok(Answer {
            ok: status == Some(true),
            timed_out: status.is_none(),
            stdout: text(stdout),
            stderr: String::from_utf8_lossy(&text(stderr)).into_owned(),
            took,
        })
    }
}
