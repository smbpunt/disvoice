//! Prototype T202, throwaway: the official YouTube player in a gpui 0.2.2
//! window, then two of them kept together by a small server.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac as sys;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod sound;
#[cfg(windows)]
use win as sys;
mod guide;
mod net;
mod observe;
mod rules;
mod sync;

pub const ORIGIN: &str = "https://io.github.smbpunt.disvoice";
pub const PAGE: &str = include_str!("page.html");

/// What the page is told at its start.
#[derive(Clone, Default)]
pub struct Open {
    pub video: String,
    pub start: u32,
    pub volume: u32,
    pub raw: bool,
    pub offline: bool,
    /// macOS: `loadSimulatedRequest` rather than `loadHTMLString`.
    pub simulated: bool,
    /// Control: no address for the page, so no `Referer`.
    pub anonymous: bool,
    /// Control: the right address, but no `Referer` sent.
    pub no_referrer: bool,
    /// macOS: `inactiveSchedulingPolicy = none`.
    pub awake: bool,
    /// The client asks for each sample: timers of a covered page sleep.
    pub polled: bool,
    /// Windows: owned window that follows the client rather than a child.
    pub owned: bool,
}

impl Open {
    pub fn boot(&self) -> String {
        serde_json::json!({"video": self.video, "start": self.start, "volume": self.volume, "raw": self.raw, "offline": self.offline, "polled": self.polled}).to_string()
    }
}

/// `--name value` pairs, repeated names kept.
pub struct Args(Vec<String>);
impl Args {
    pub fn all(&self, name: &str) -> Vec<String> {
        self.0.windows(2).filter(|w| w[0] == format!("--{name}")).map(|w| w[1].clone()).collect()
    }
    pub fn get(&self, name: &str) -> Option<String> { self.all(name).pop() }
    pub fn num(&self, name: &str, or: f64) -> f64 { self.get(name).and_then(|v| v.parse().ok()).unwrap_or(or) }
    pub fn has(&self, name: &str) -> bool { self.0.iter().any(|a| *a == format!("--{name}")) }
}

fn main() -> anyhow::Result<()> {
    let args = Args(std::env::args().collect());
    #[cfg(target_os = "macos")]
    if !args.has("by-hand") && sys::idle() < 600. {
        eprintln!("someone is at this Mac ({:.0} s): nothing opened", sys::idle());
        std::process::exit(3);
    }
    if args.has("guide") { return guide::all(args); }
    if args.has("stage") { return guide::stage(args); }
    if args.has("sync") { return sync::run(args); }
    observe::run(args)
}
