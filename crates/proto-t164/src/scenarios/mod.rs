//! Measurements of T164, one module per point of the table. Throwaway.

pub mod audio;
pub mod load;
pub mod slow;
pub mod switch;
pub mod uplink;

use std::net::IpAddr;

use crate::generator::{Client, Media, Role, Settings, VideoSpec};
use crate::signal::{Plane, Request, Response, Signal, Stats, Stream, TaskStats, ViewRequest};

/// Where the relay is, and how this side connects.
#[derive(Debug, Clone, clap::Args)]
pub struct Target {
    /// Signaling of the relay.
    #[arg(long, default_value = "127.0.0.1:7601")]
    pub signal: String,
    /// Local address of the media sockets.
    #[arg(long, default_value = "127.0.0.1")]
    pub local: IpAddr,
    /// First estimate of the clients, in kbit/s (`INITIAL_ESTIMATE_KBPS`).
    #[arg(long, default_value_t = 6000)]
    pub client_estimate: u32,
    /// `SO_RCVBUF` of the clients.
    #[arg(long)]
    pub client_buffer: Option<usize>,
    /// Reordering window of the clients, in packets (30 in str0m).
    #[arg(long, default_value_t = 30)]
    pub reordering_packets: usize,
}

/// A person: its session and its signaling.
pub struct Person {
    pub user: u32,
    pub client: Client,
    pub signal: Signal,
    plane: Plane,
    /// Largest offer, answer and JSON request seen, in bytes.
    pub largest: [usize; 3],
    pub negotiations: u32,
}

impl Person {
    pub async fn join(target: &Target, user: u32, plane: Plane) -> anyhow::Result<Self> {
        let settings = Settings {
            user,
            local_ip: target.local,
            first_estimate_kbps: (plane == Plane::Screen).then_some(target.client_estimate),
            receive_buffer: target.client_buffer,
            reordering_packets: target.reordering_packets,
        };
        Ok(Self {
            user,
            client: Client::start(settings).await?,
            signal: Signal::connect(&target.signal).await?,
            plane,
            largest: [0; 3],
            negotiations: 0,
        })
    }

    /// One negotiation that adds these tracks.
    pub async fn open(&mut self, roles: Vec<Role>) -> anyhow::Result<()> {
        let offer = self.client.open(roles).await?;
        let request = Request::Offer {
            user: self.user,
            plane: self.plane,
            sdp: offer.sdp.clone(),
            roles: offer.roles,
        };
        let json = serde_json::to_string(&request)?.len();
        let Response::Answer(answer) = self.signal.ask(&request).await? else {
            anyhow::bail!("no answer");
        };
        for (largest, size) in self
            .largest
            .iter_mut()
            .zip([offer.sdp.len(), answer.len(), json])
        {
            *largest = (*largest).max(size);
        }
        self.negotiations += 1;
        self.client.answer(answer).await
    }

    /// `set_video_views`: the client expects the marks as soon as it asks.
    pub async fn watch(&mut self, views: Vec<ViewRequest>) -> anyhow::Result<()> {
        for view in &views {
            self.client.expect(view.slot, Some(view.mark));
        }
        let request = Request::Views {
            user: self.user,
            views,
        };
        self.signal.ask(&request).await?;
        Ok(())
    }

    pub async fn stats(&mut self) -> anyhow::Result<Stats> {
        match self.signal.ask(&Request::Stats).await? {
            Response::Stats(stats) => Ok(*stats),
            _ => anyhow::bail!("no stats"),
        }
    }
}

pub fn stream(user: u32, webcam: bool, light: bool) -> Stream {
    Stream {
        user,
        webcam,
        light,
    }
}

/// Usual fake video of a role.
pub fn video(role: Role) -> Media {
    let (size, fps, kbps) = match role {
        Role::ShareFull => ((1920, 1080), 30, 6000),
        Role::ShareLight => ((960, 540), 15, 800),
        Role::WebcamFull => ((1280, 720), 30, 1500),
        _ => ((640, 360), 15, 300),
    };
    Media::Video(VideoSpec {
        size,
        fps,
        kbps,
        keyframe_weight: 8,
        adaptive: false,
        ramp_from: None,
    })
}

/// Stereo sound of a share: 128 kbit/s.
pub const SHARE_SOUND: Media = Media::Sound(320);

pub fn percentile(values: &mut [f64], percent: usize) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    values.sort_unstable_by(f64::total_cmp);
    values[((values.len() - 1) * percent).div_ceil(100)]
}

/// "median / p95 / p99 / max".
pub fn spread(values: &mut [f64]) -> String {
    format!(
        "median {:.2} p95 {:.2} p99 {:.2} max {:.2} (n={})",
        percentile(values, 50),
        percentile(values, 95),
        percentile(values, 99),
        percentile(values, 100),
        values.len()
    )
}

pub fn print_stats(stats: &Stats) {
    let seconds = stats.elapsed_us as f64 / 1e6;
    println!(
        "relay: process {:.1} % of a core over {seconds:.1} s, rss {} MiB, buffers {:?}, overflow {}",
        stats.process_us as f64 / stats.elapsed_us as f64 * 100.0,
        stats.rss_kib / 1024,
        stats.buffers,
        stats.overflow
    );
    let line = |name: &str, task: &TaskStats| {
        println!(
            "  {name:<9} busy {:5.1} % | sent {:.0}/s {:.1} Mbit/s | refused {} deferred {} failed {} | longest turn {:.2} ms | wait p95 {:.2} max {:.2} ms | key requests {}",
            task.busy_us as f64 / stats.elapsed_us as f64 * 100.0,
            task.sent as f64 / seconds,
            task.sent_bytes as f64 * 8.0 / 1e6 / seconds,
            task.refused,
            task.deferred,
            task.failed,
            task.longest_us as f64 / 1000.0,
            task.wait_p95_us as f64 / 1000.0,
            task.wait_max_us as f64 / 1000.0,
            task.requests,
        );
    };
    line("receive", &stats.receive);
    line("voice", &stats.voice);
    for (index, shard) in stats.shards.iter().enumerate() {
        line(&format!("screen {index}"), shard);
    }
}
