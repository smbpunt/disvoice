//! A fake YouTube for the launches of videos: its oEmbed, in TLS, on the fake
//! network of `common::fake_net`. The calls can be held, then let go one by
//! one, so that no test waits for real time. The real one is never contacted.

#![allow(dead_code)]

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use disvoice_protocol::VideoId;
use disvoice_server::outbound::{Connect, ConnectFuture, Outbound, ResolveName, VerifiedAddress};
use tokio::sync::watch;

use crate::common::fake_net::{FakeNet, FakeWorld};
use crate::common::fake_site::Route;

/// The only name a launch asks.
pub const HOST: &str = "www.youtube.com";

/// Its address here: a public one, apart from that of the other fake sites,
/// never contacted.
pub const ADDRESS: &str = "93.184.216.35";

/// Title of the videos that need none.
pub const TITLE: &str = "Un titre";

/// The fake YouTube.
pub struct Youtube {
    pub world: FakeWorld,
    pub gate: Arc<Gate>,
    videos: AtomicU32,
}

impl Youtube {
    pub fn new() -> Self {
        let world = FakeWorld::new();
        open_on(&world);
        let gate = Arc::new(Gate {
            net: Arc::clone(&world.net),
            calls: watch::Sender::default(),
        });
        Self {
            world,
            gate,
            videos: AtomicU32::new(0),
        }
    }

    /// The outbound client of a server that reaches it, through the gate.
    pub fn outbound(&self) -> Outbound {
        Outbound::new(
            Arc::clone(&self.world.resolver) as Arc<dyn ResolveName>,
            Arc::clone(&self.gate) as Arc<dyn Connect>,
            &self.world.authority.authorities(),
        )
    }

    /// A new video of this title.
    pub fn video(&self, title: &str) -> VideoId {
        self.answering(titled(title))
    }

    /// A new video whose oEmbed answers `route`.
    pub fn answering(&self, route: Route) -> VideoId {
        let number = self.videos.fetch_add(1, Ordering::SeqCst);
        // Capitals and signs too: they go through the address untouched.
        let video = VideoId::new(format!("-Vi_{number:07}")).unwrap();
        self.world.site.route(&oembed_path(&video), route);
        video
    }

    /// Paths asked so far.
    pub fn paths(&self) -> Vec<String> {
        let requests = self.world.site.requests();
        requests.into_iter().map(|request| request.path).collect()
    }
}

/// [`HOST`] answers in this world, in TLS, on [`ADDRESS`].
pub fn open_on(world: &FakeWorld) {
    world.resolver.set(HOST, &[ADDRESS]);
    world.net.tls(ADDRESS, world.authority.acceptor(&[HOST]));
}

/// The only path that a launch of this video asks.
pub fn oembed_path(video: &VideoId) -> String {
    let watch = "https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3D";
    format!("/oembed?format=json&url={watch}{}", video.as_str())
}

/// The answer of the oEmbed for a video of this title.
pub fn titled(title: &str) -> Route {
    let body = serde_json::json!({
        "title": title, "author_name": "Une chaîne", "type": "video",
        "provider_name": "YouTube", "html": "<iframe></iframe>",
    });
    Route::page("application/json", body.to_string())
}

/// Calls that reached the gate.
#[derive(Debug, Default)]
struct Calls {
    arrived: usize,
    held: bool,
    released: HashSet<usize>,
}

/// The connections to the fake network, numbered from 0 as they come: open,
/// or held until each is let go.
pub struct Gate {
    net: Arc<FakeNet>,
    calls: watch::Sender<Calls>,
}

impl Gate {
    /// Holds every call from now on.
    pub fn hold(&self) {
        self.calls.send_modify(|calls| calls.held = true);
    }

    /// Lets this call go.
    pub fn release(&self, call: usize) {
        self.calls.send_modify(|calls| {
            calls.released.insert(call);
        });
    }

    /// Lets every call go, those to come too.
    pub fn open(&self) {
        self.calls.send_modify(|calls| calls.held = false);
    }

    /// Calls that arrived so far.
    pub fn arrived(&self) -> usize {
        self.calls.borrow().arrived
    }

    /// Waits for this number of calls.
    pub async fn wait_for(&self, count: usize) {
        let mut calls = self.calls.subscribe();
        let there = calls.wait_for(|calls| calls.arrived >= count);
        let waited = tokio::time::timeout(std::time::Duration::from_secs(15), there).await;
        waited.expect("a call to YouTube").expect("the gate");
    }
}

impl Connect for Gate {
    fn connect(&self, address: VerifiedAddress) -> ConnectFuture<'_> {
        let mut call = 0;
        self.calls.send_modify(|calls| {
            call = calls.arrived;
            calls.arrived += 1;
        });
        let mut calls = self.calls.subscribe();
        Box::pin(async move {
            // The sender is `self`, borrowed: it cannot be gone.
            let free = |calls: &Calls| !calls.held || calls.released.contains(&call);
            let _ = calls.wait_for(free).await;
            self.net.connect(address).await
        })
    }
}
