//! Throwaway signaling: one JSON request per line over TCP, one JSON answer
//! per line. It plays the WebSocket: a connection apart from the media.

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

use crate::generator::Role;

/// Voice or video session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Plane {
    Voice,
    Screen,
}

/// Share or webcam, full or light.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Stream {
    pub user: u32,
    pub webcam: bool,
    pub light: bool,
}

/// One entry of `set_video_views`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewRequest {
    pub slot: u8,
    pub mark: u8,
    pub stream: Stream,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Request {
    Offer {
        user: u32,
        plane: Plane,
        sdp: String,
        roles: Vec<(String, Role)>,
    },
    Views {
        user: u32,
        views: Vec<ViewRequest>,
    },
    /// Counters since the last call.
    Stats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Response {
    Answer(String),
    Done,
    Stats(Box<Stats>),
    Error(String),
}

/// Counters of one task of the relay.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TaskStats {
    /// Processor time spent handling, in microseconds.
    pub busy_us: u64,
    pub sent: u64,
    pub sent_bytes: u64,
    /// `EWOULDBLOCK`: no room in the socket.
    pub refused: u64,
    /// No room at first, sent a little later (`--outbox`).
    pub deferred: u64,
    /// Other errors (`ENOBUFS` on macOS).
    pub failed: u64,
    /// Longest turn of the task, in microseconds.
    pub longest_us: u64,
    /// Wait of the datagrams between the receive loop and the task:
    /// 95th percentile and maximum, in microseconds.
    pub wait_p95_us: u64,
    pub wait_max_us: u64,
    /// Key frame requests sent to the senders.
    pub requests: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Stats {
    pub elapsed_us: u64,
    /// Processor time of the whole process, in microseconds.
    pub process_us: u64,
    pub receive: TaskStats,
    /// Datagrams dropped by the receive loop: task too late.
    pub overflow: u64,
    pub voice: TaskStats,
    pub shards: Vec<TaskStats>,
    /// Real sizes of the socket buffers (receive, send).
    pub buffers: (usize, usize),
    /// Per viewer: time, user, estimate in kbit/s.
    pub estimates: Vec<(u64, u32, u32)>,
    /// Per viewer: time, user, (full, light, cut) videos served.
    pub served: Vec<(u64, u32, [u8; 3])>,
    pub rss_kib: u64,
}

/// Client side of the signaling.
pub struct Signal {
    read: BufReader<OwnedReadHalf>,
    write: OwnedWriteHalf,
}

impl Signal {
    pub async fn connect(address: &str) -> anyhow::Result<Self> {
        let stream = TcpStream::connect(address).await?;
        stream.set_nodelay(true)?;
        let (read, write) = stream.into_split();
        Ok(Self {
            read: BufReader::new(read),
            write,
        })
    }

    pub async fn ask(&mut self, request: &Request) -> anyhow::Result<Response> {
        let mut line = serde_json::to_string(request)?;
        line.push('\n');
        self.write.write_all(line.as_bytes()).await?;
        let mut answer = String::new();
        self.read.read_line(&mut answer).await?;
        match serde_json::from_str(&answer)? {
            Response::Error(error) => Err(anyhow::anyhow!("refused: {error}")),
            response => Ok(response),
        }
    }
}
