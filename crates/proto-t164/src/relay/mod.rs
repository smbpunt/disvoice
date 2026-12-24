//! Prototype relay: one UDP port, a receive loop, a voice task and one or
//! several screen shards, in the shape of `crates/server/src/voice`.

#[path = "../../../server/src/voice/demux.rs"]
#[allow(dead_code)]
mod demux;
mod fit;
#[path = "../../../server/src/voice/screen/keyframe.rs"]
#[allow(dead_code)]
mod keyframe;
mod link;
mod meter;
mod outbox;
mod screen;
mod voice;

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{MediaSession, UserId};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{mpsc, oneshot};

use crate::generator::Role;
use crate::signal::{Plane, Request, Response, Stats, TaskStats};
use demux::{Datagram, Demux, RouteChange};
use link::Opener;
use meter::Meter;

const DATAGRAM_QUEUE: usize = 4096;
const DATAGRAM_BATCH: usize = 64;
const IDLE: Duration = Duration::from_secs(1);

/// What is being tried.
#[derive(Debug, Clone, clap::Args)]
pub struct RelaySettings {
    /// UDP port of the media.
    #[arg(long, default_value = "127.0.0.1:7600")]
    pub udp: SocketAddr,
    /// Address announced to the clients, when `udp` listens everywhere.
    #[arg(long)]
    pub announce: Option<IpAddr>,
    /// Screen tasks; a viewer belongs to `user % shards`.
    #[arg(long, default_value_t = 1)]
    pub shards: usize,
    /// `SO_RCVBUF`, in bytes.
    #[arg(long)]
    pub receive_buffer: Option<usize>,
    /// `SO_SNDBUF`, in bytes.
    #[arg(long)]
    pub send_buffer: Option<usize>,
    /// `enable_bwe` on the screen sessions, with this first estimate, in
    /// kbit/s.
    #[arg(long)]
    pub first_estimate: Option<u32>,
    /// Lowers the versions served to a slow viewer.
    #[arg(long)]
    pub fit: bool,
    /// `set_bitrate` minimum: the next step up instead of 0.
    #[arg(long)]
    pub climb: bool,
    /// `set_bitrate` desired: counts the full version of every view, even
    /// asked light, so that the estimate is ready when one grows.
    #[arg(long)]
    pub wish_full: bool,
    /// Asks str0m for a new probe this often while the estimate is below what
    /// the viewer wants, in milliseconds.
    #[arg(long)]
    pub probe_ms: Option<u64>,
    /// Turns off the smoothing of the reported estimate.
    #[arg(long)]
    pub raw_estimate: bool,
    /// Does not write the view mark.
    #[arg(long)]
    pub no_marks: bool,
    /// Goes back to the runtime for each deadline, like today's `Link`.
    #[arg(long)]
    pub loose_poll: bool,
    /// Keeps the datagrams that the socket refuses, instead of losing them.
    #[arg(long)]
    pub outbox: bool,
    /// Age of the packets kept to be sent again, in milliseconds (str0m
    /// keeps 3 s, at most 1 000 packets per track).
    #[arg(long)]
    pub resend_ms: Option<u64>,
    /// Runs the screen shards in a runtime of their own, so that a long turn
    /// never holds a thread that the voice waits for.
    #[arg(long)]
    pub screen_runtime: bool,
    /// Minimum time between two key frames obtained by the losses of one
    /// viewer, in milliseconds.
    #[arg(long, default_value_t = 2000)]
    pub viewer_interval_ms: u64,
}

/// Runs the relay until the process ends.
pub async fn run(settings: RelaySettings, signaling: SocketAddr) -> anyhow::Result<()> {
    let socket = UdpSocket::bind(settings.udp).await?;
    let raw = socket2::SockRef::from(&socket);
    if let Some(bytes) = settings.receive_buffer {
        raw.set_recv_buffer_size(bytes)?;
    }
    if let Some(bytes) = settings.send_buffer {
        raw.set_send_buffer_size(bytes)?;
    }
    let buffers = (raw.recv_buffer_size()?, raw.send_buffer_size()?);
    let local = socket.local_addr()?;
    let candidate = SocketAddr::new(settings.announce.unwrap_or(local.ip()), local.port());
    let socket = Arc::new(socket);
    let (routes, route_changes) = mpsc::unbounded_channel();
    let opener = Opener {
        crypto: Arc::new(str0m::crypto::from_feature_flags()),
        candidate,
        routes,
        settings: Arc::new(settings.clone()),
    };
    let (voice_datagrams, voice_inbox) = mpsc::channel(DATAGRAM_QUEUE);
    let (voice, voice_commands) = mpsc::unbounded_channel();
    tokio::spawn(voice::run(
        Arc::clone(&socket),
        opener.clone(),
        voice_inbox,
        voice_commands,
    ));
    let count = settings.shards.max(1);
    let (mut screen_datagrams, mut shards, mut inboxes) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..count {
        let (datagrams, inbox) = mpsc::channel(DATAGRAM_QUEUE);
        let (commands, receiver) = mpsc::unbounded_channel();
        screen_datagrams.push(datagrams);
        shards.push(commands);
        inboxes.push((inbox, receiver));
    }
    let screen_runtime = if settings.screen_runtime {
        let mut builder = tokio::runtime::Builder::new_multi_thread();
        let runtime = builder.worker_threads(count).enable_time().build()?;
        // Never dropped: the prototype runs until it is killed.
        Box::leak(Box::new(runtime)).handle().clone()
    } else {
        tokio::runtime::Handle::current()
    };
    for (index, (inbox, receiver)) in inboxes.into_iter().enumerate() {
        let shard = screen::Shard::new(index, shards.clone(), opener.clone(), Arc::clone(&socket));
        screen_runtime.spawn(screen::run(shard, inbox, receiver));
    }
    let (receive_stats, receive_commands) = mpsc::unbounded_channel();
    let targets = Targets {
        voice: voice_datagrams,
        screen: screen_datagrams,
    };
    tokio::spawn(receive(socket, route_changes, targets, receive_commands));
    let desk = Desk {
        voice,
        shards,
        receive: receive_stats,
        buffers,
        since: Arc::new(std::sync::Mutex::new((Instant::now(), 0))),
    };
    let listener = TcpListener::bind(signaling).await?;
    println!("relay ready on {local}, buffers {buffers:?}, {count} shard(s)");
    loop {
        let (stream, _) = listener.accept().await?;
        tokio::spawn(desk.clone().serve(stream));
    }
}

struct Targets {
    voice: mpsc::Sender<Datagram>,
    screen: Vec<mpsc::Sender<Datagram>>,
}

type StatsReply<T> = oneshot::Sender<T>;

/// Same loop as `voice/receive.rs`, with one more counter.
async fn receive(
    socket: Arc<UdpSocket>,
    mut route_changes: mpsc::UnboundedReceiver<RouteChange>,
    targets: Targets,
    mut commands: mpsc::UnboundedReceiver<StatsReply<(TaskStats, u64)>>,
) {
    let mut demux = Demux::default();
    let mut buffer = vec![0u8; 2048];
    let mut meter = Meter::default();
    let mut overflow = 0;
    loop {
        tokio::select! {
            biased;
            change = route_changes.recv() => match change {
                Some(change) => demux.apply(change),
                None => break,
            },
            reply = commands.recv() => {
                let Some(reply) = reply else { break };
                let _ = reply.send((meter.take(), std::mem::take(&mut overflow)));
            }
            received = socket.recv_from(&mut buffer) => {
                let Ok((length, source)) = received else { continue };
                let turn = meter.start();
                let data = &buffer[..length];
                if let Some(key) = demux.route(source, data) {
                    let target = match key.session {
                        MediaSession::Voice => &targets.voice,
                        MediaSession::Screen => {
                            &targets.screen[key.user.get() as usize % targets.screen.len()]
                        }
                    };
                    let datagram = Datagram {
                        user: key.user,
                        at: Instant::now(),
                        source,
                        data: data.to_vec(),
                    };
                    if target.try_send(datagram).is_err() {
                        overflow += 1;
                    }
                }
                meter.end(turn);
            }
        }
    }
}

type AnswerReply = oneshot::Sender<Result<String, String>>;

/// Signaling side.
#[derive(Clone)]
struct Desk {
    voice: mpsc::UnboundedSender<voice::Command>,
    shards: Vec<mpsc::UnboundedSender<screen::Message>>,
    receive: mpsc::UnboundedSender<StatsReply<(TaskStats, u64)>>,
    buffers: (usize, usize),
    since: Arc<std::sync::Mutex<(Instant, u64)>>,
}

impl Desk {
    async fn serve(self, stream: TcpStream) {
        let _ = stream.set_nodelay(true);
        let (read, mut write) = stream.into_split();
        let mut lines = BufReader::new(read).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let response = match serde_json::from_str(&line) {
                Ok(request) => self.answer(request).await,
                Err(error) => Response::Error(error.to_string()),
            };
            let mut text = serde_json::to_string(&response).unwrap_or_default();
            text.push('\n');
            if write.write_all(text.as_bytes()).await.is_err() {
                return;
            }
        }
    }

    fn shard(&self, user: u32) -> &mpsc::UnboundedSender<screen::Message> {
        &self.shards[user as usize % self.shards.len()]
    }

    async fn answer(&self, request: Request) -> Response {
        match request {
            Request::Offer {
                user,
                plane,
                sdp,
                roles,
            } => match self.offer(user, plane, sdp, roles).await {
                Ok(Ok(sdp)) => Response::Answer(sdp),
                Ok(Err(error)) => Response::Error(error),
                Err(_) => Response::Error("task stopped".into()),
            },
            Request::Views { user, views } => {
                let (reply, done) = oneshot::channel();
                let message = screen::Message::Views { user, views, reply };
                let _ = self.shard(user).send(message);
                let _ = done.await;
                Response::Done
            }
            Request::Stats => Response::Stats(Box::new(self.stats().await)),
        }
    }

    async fn offer(
        &self,
        user: u32,
        plane: Plane,
        sdp: String,
        roles: Vec<(String, Role)>,
    ) -> Result<Result<String, String>, oneshot::error::RecvError> {
        let (reply, done) = oneshot::channel();
        match plane {
            Plane::Voice => {
                let _ = self.voice.send(voice::Command::Offer {
                    user,
                    sdp,
                    roles,
                    reply,
                });
            }
            Plane::Screen => {
                let _ = self.shard(user).send(screen::Message::Offer {
                    user,
                    sdp,
                    roles,
                    reply,
                });
            }
        }
        done.await
    }

    async fn stats(&self) -> Stats {
        let mut stats = Stats {
            buffers: self.buffers,
            rss_kib: meter::rss_kib(),
            ..Stats::default()
        };
        let (reply, done) = oneshot::channel();
        let _ = self.receive.send(reply);
        (stats.receive, stats.overflow) = done.await.unwrap_or_default();
        let (reply, done) = oneshot::channel();
        let _ = self.voice.send(voice::Command::Stats(reply));
        stats.voice = done.await.unwrap_or_default();
        for shard in &self.shards {
            let (reply, done) = oneshot::channel();
            let _ = shard.send(screen::Message::Stats(reply));
            if let Ok(part) = done.await {
                stats.shards.push(part.task);
                stats.estimates.extend(part.estimates);
                stats.served.extend(part.served);
            }
        }
        let now = (Instant::now(), meter::process_cpu_us());
        let mut since = self.since.lock().unwrap_or_else(|e| e.into_inner());
        stats.elapsed_us = (now.0 - since.0).as_micros() as u64;
        stats.process_us = now.1 - since.1;
        *since = now;
        stats
    }
}

/// `UserId` of the real `demux` for a prototype user (numbered from 1).
fn user_id(user: u32) -> Option<UserId> {
    UserId::new(u64::from(user)).ok()
}
