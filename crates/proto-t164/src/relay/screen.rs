//! Screen shard: `voice/screen` of the server with one stream per (person,
//! kind, version), one slot per view, and optionally several tasks. A shard
//! owns whole sessions (their sending and their receiving side); a picture
//! received by one shard is handed to the others by reference.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::MediaSession;
use str0m::Event;
use str0m::bwe::{Bitrate, BweKind};
use str0m::media::{KeyframeRequestKind, MediaData, Mid};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};

use super::demux::{Datagram, RouteKey};
use super::fit::{Fit, cost_kbps};
use super::keyframe::KeyframeLimiter;
use super::link::{Link, Opener};
use super::meter::Meter;
use super::outbox::Outbox;
use super::{AnswerReply, DATAGRAM_BATCH, IDLE, StatsReply, user_id};
use crate::generator::Role;
use crate::mark::Mark;
use crate::picture::now_us;
use crate::signal::{Stream, TaskStats, ViewRequest};

/// How often the versions served are looked at again.
const FIT_INTERVAL: Duration = Duration::from_millis(250);

pub(super) struct ShardStats {
    pub(super) task: TaskStats,
    pub(super) estimates: Vec<(u64, u32, u32)>,
    pub(super) served: Vec<(u64, u32, [u8; 3])>,
}

pub(super) enum Message {
    Offer {
        user: u32,
        sdp: String,
        roles: Vec<(String, Role)>,
        reply: AnswerReply,
    },
    Views {
        user: u32,
        views: Vec<ViewRequest>,
        reply: oneshot::Sender<()>,
    },
    /// Picture or sound received by another shard.
    Frame(Content, Arc<MediaData>),
    /// Another shard wants a key frame of a stream sent to this one.
    Keyframe(Stream),
    Stats(StatsReply<ShardStats>),
}

/// What a received frame is.
#[derive(Debug, Clone, Copy)]
pub(super) enum Content {
    Picture(Stream),
    /// Sound of the share of this user.
    Sound(u32),
}

/// A view being served.
struct Slot {
    mark: u8,
    /// Asked by the viewer, or lowered by `fit`; `None`: cut.
    wanted: Option<Stream>,
    /// Relayed now: `wanted`, or the previous version until its key frame.
    serving: Option<Stream>,
    /// Share whose sound goes with it, once its picture started.
    sound: Option<u32>,
}

struct Peer {
    link: Link,
    tracks: HashMap<Role, Mid>,
    roles: HashMap<Mid, Role>,
    connected: bool,
    views: Vec<ViewRequest>,
    slots: HashMap<u8, Slot>,
    fit: Fit,
    /// Bitrate that would serve everything, in kbit/s.
    desired_kbps: u32,
    probed_at: Instant,
    estimate_kbps: Option<u32>,
    /// Last key frame obtained because of the losses of this viewer.
    own_request: Option<Instant>,
    reported: [u8; 3],
}

enum PeerEvent {
    Connected,
    Media(MediaData),
    KeyframeWanted(Mid),
    Estimate(u32),
}

pub(super) struct Shard {
    index: usize,
    all: Vec<mpsc::UnboundedSender<Message>>,
    opener: Opener,
    socket: Arc<UdpSocket>,
    peers: HashMap<u32, Peer>,
    /// Viewers of this shard interested in a stream.
    interested: HashMap<Stream, Vec<(u32, u8)>>,
    /// Streams sent by the sessions of this shard.
    limiters: HashMap<Stream, KeyframeLimiter>,
    events: VecDeque<(u32, PeerEvent)>,
    meter: Meter,
    outbox: Outbox,
    next_fit: Instant,
    estimates: Vec<(u64, u32, u32)>,
    served: Vec<(u64, u32, [u8; 3])>,
}

pub(super) async fn run(
    mut shard: Shard,
    mut datagrams: mpsc::Receiver<Datagram>,
    mut messages: mpsc::UnboundedReceiver<Message>,
) {
    loop {
        let deadline = shard.next_deadline();
        tokio::select! {
            datagram = datagrams.recv() => {
                let Some(datagram) = datagram else { break };
                let turn = shard.meter.start();
                shard.receive(&datagram);
                for _ in 0..DATAGRAM_BATCH {
                    let Ok(datagram) = datagrams.try_recv() else { break };
                    shard.receive(&datagram);
                }
                shard.request_keyframes();
                shard.meter.end(turn);
            }
            _ = shard.socket.writable(), if !shard.outbox.is_empty() => {
                let turn = shard.meter.start();
                shard.outbox.drain(&shard.socket, &mut shard.meter);
                shard.meter.end(turn);
            }
            message = messages.recv() => {
                let Some(message) = message else { break };
                let turn = shard.meter.start();
                shard.execute(message);
                for _ in 0..DATAGRAM_BATCH {
                    let Ok(message) = messages.try_recv() else { break };
                    shard.execute(message);
                }
                shard.request_keyframes();
                shard.meter.end(turn);
            }
            () = tokio::time::sleep_until(deadline.into()) => {
                let turn = shard.meter.start();
                shard.tick(Instant::now());
                shard.request_keyframes();
                shard.meter.end(turn);
            }
        }
    }
}

impl Shard {
    pub(super) fn new(
        index: usize,
        all: Vec<mpsc::UnboundedSender<Message>>,
        opener: Opener,
        socket: Arc<UdpSocket>,
    ) -> Self {
        Self {
            index,
            all,
            outbox: Outbox::new(opener.settings.outbox),
            opener,
            socket,
            peers: HashMap::new(),
            interested: HashMap::new(),
            limiters: HashMap::new(),
            events: VecDeque::new(),
            meter: Meter::default(),
            next_fit: Instant::now(),
            estimates: Vec::new(),
            served: Vec::new(),
        }
    }

    fn next_deadline(&self) -> Instant {
        let now = Instant::now();
        let requests = self.limiters.values().filter_map(|l| l.deadline(now));
        let fit = self.opener.settings.fit.then_some(self.next_fit);
        self.peers
            .values()
            .map(|peer| peer.link.deadline)
            .chain(requests)
            .chain(fit)
            .fold(now + IDLE, Instant::min)
    }

    fn execute(&mut self, message: Message) {
        match message {
            Message::Offer {
                user,
                sdp,
                roles,
                reply,
            } => {
                let _ = reply.send(self.offer(user, &sdp, &roles));
            }
            Message::Views { user, views, reply } => {
                self.set_views(user, views);
                let _ = reply.send(());
            }
            Message::Frame(content, frame) => self.relay(content, &frame),
            Message::Keyframe(stream) => self.limiters.entry(stream).or_default().ask(),
            Message::Stats(reply) => {
                let _ = reply.send(ShardStats {
                    task: self.meter.take(),
                    estimates: std::mem::take(&mut self.estimates),
                    served: std::mem::take(&mut self.served),
                });
            }
        }
    }

    fn offer(&mut self, user: u32, sdp: &str, roles: &[(String, Role)]) -> Result<String, String> {
        let key = RouteKey {
            user: user_id(user).ok_or("user 0")?,
            session: MediaSession::Screen,
        };
        if !self.peers.contains_key(&user) {
            let peer = Peer {
                link: self.opener.open(key, true, Instant::now())?,
                tracks: HashMap::new(),
                roles: HashMap::new(),
                connected: false,
                views: Vec::new(),
                slots: HashMap::new(),
                fit: Fit::default(),
                desired_kbps: 0,
                probed_at: Instant::now(),
                estimate_kbps: None,
                own_request: None,
                reported: [0; 3],
            };
            self.peers.insert(user, peer);
        }
        let Some(peer) = self.peers.get_mut(&user) else {
            return Err("no session".into());
        };
        let answer = peer.link.accept_offer(sdp)?;
        for (mid, role) in roles {
            let mid = Mid::from(mid.as_str());
            peer.tracks.insert(*role, mid);
            peer.roles.insert(mid, *role);
        }
        if let Some(age) = self.opener.settings.resend_ms {
            for (role, mid) in &peer.tracks {
                if let Role::View(_) = role
                    && let Some(stream) = peer.link.rtc.direct_api().stream_tx_by_mid(*mid, None)
                {
                    stream.set_rtx_cache(1000, Duration::from_millis(age), None);
                }
            }
        }
        self.poll(user);
        self.process();
        // Slots asked before their track was open.
        self.want_missing(user);
        Ok(answer)
    }

    fn set_views(&mut self, user: u32, views: Vec<ViewRequest>) {
        let Some(peer) = self.peers.get_mut(&user) else {
            return;
        };
        peer.views = views;
        self.serve(user);
    }

    /// Applies the asked views, lowered by `fit` if it is on.
    fn serve(&mut self, user: u32) {
        let fit_on = self.opener.settings.fit;
        let climb = self.opener.settings.climb;
        let Some(peer) = self.peers.get_mut(&user) else {
            return;
        };
        let estimate = peer.estimate_kbps.filter(|_| fit_on);
        let served = peer.fit.choose(&peer.views, estimate, Instant::now());
        let (next, all) = peer.fit.wishes(&peer.views);
        let kbps = |value: u32| Bitrate::kbps(u64::from(value));
        let minimum = if climb { next } else { 0 };
        let all = if self.opener.settings.wish_full {
            let full = |view: &ViewRequest| Stream {
                light: false,
                ..view.stream
            };
            peer.views.iter().map(|view| cost_kbps(full(view))).sum()
        } else {
            all
        };
        peer.desired_kbps = all * 11 / 10;
        peer.link
            .rtc
            .bwe()
            .set_bitrate(kbps(minimum), kbps(peer.desired_kbps));
        let mut report = [0; 3];
        for (view, stream) in peer.views.iter().zip(&served) {
            report[stream.map_or(2, |stream| usize::from(stream.light))] += 1;
            let slot = peer.slots.entry(view.slot).or_insert(Slot {
                mark: view.mark,
                wanted: None,
                serving: None,
                sound: None,
            });
            let same_video = slot.mark == view.mark;
            slot.mark = view.mark;
            slot.wanted = *stream;
            if !same_video || stream.is_none() {
                // Another video: nothing of the old one goes out anymore.
                slot.serving = None;
                slot.sound = None;
            }
        }
        let asked: HashSet<u8> = peer.views.iter().map(|view| view.slot).collect();
        peer.slots.retain(|slot, _| asked.contains(slot));
        if peer.reported != report {
            peer.reported = report;
            self.served.push((now_us(), user, report));
        }
        self.index_views();
        self.want_missing(user);
    }

    fn index_views(&mut self) {
        self.interested.clear();
        for (user, peer) in &self.peers {
            for (number, slot) in &peer.slots {
                let mut streams = vec![slot.wanted, slot.serving];
                streams.dedup();
                for stream in streams.into_iter().flatten() {
                    let list = self.interested.entry(stream).or_default();
                    list.push((*user, *number));
                }
            }
        }
    }

    /// Asks for the key frames that the slots of a viewer wait for.
    fn want_missing(&mut self, user: u32) {
        let Some(peer) = self.peers.get(&user) else {
            return;
        };
        if !peer.connected {
            return;
        }
        let missing: Vec<Stream> = peer
            .slots
            .iter()
            .filter(|(number, _)| peer.tracks.contains_key(&Role::View(**number)))
            .filter(|(_, slot)| slot.wanted != slot.serving)
            .filter_map(|(_, slot)| slot.wanted)
            .collect();
        for stream in missing {
            self.want_keyframe(stream);
        }
    }

    fn want_keyframe(&mut self, stream: Stream) {
        let owner = stream.user as usize % self.all.len();
        if owner == self.index {
            self.limiters.entry(stream).or_default().ask();
        } else {
            let _ = self.all[owner].send(Message::Keyframe(stream));
        }
    }

    fn receive(&mut self, datagram: &Datagram) {
        self.meter.waited(datagram.at.elapsed());
        let user = datagram.user.get() as u32;
        if let Some(peer) = self.peers.get_mut(&user) {
            peer.link
                .receive(datagram.at, datagram.source, &datagram.data);
            self.poll(user);
            self.process();
        }
    }

    fn tick(&mut self, now: Instant) {
        let due: Vec<u32> = self
            .peers
            .iter()
            .filter(|(_, peer)| peer.link.deadline <= now)
            .map(|(user, _)| *user)
            .collect();
        for user in due {
            if let Some(peer) = self.peers.get_mut(&user) {
                peer.link.timeout(now);
            }
            self.poll(user);
        }
        self.process();
        if self.opener.settings.fit && self.next_fit <= now {
            self.next_fit = now + FIT_INTERVAL;
            let waiting: Vec<u32> = self
                .peers
                .iter()
                .filter(|(_, peer)| peer.fit.is_waiting())
                .map(|(user, _)| *user)
                .collect();
            for user in waiting {
                self.serve(user);
            }
            if let Some(interval) = self.opener.settings.probe_ms {
                self.probe_again(now, Duration::from_millis(interval));
            }
        }
        let before = self.peers.len();
        self.peers.retain(|_, peer| peer.link.rtc.is_alive());
        if self.peers.len() != before {
            self.index_views();
        }
    }

    /// str0m probes when the desired bitrate grows, never when it repeats:
    /// lowers it for one turn, then puts it back.
    fn probe_again(&mut self, now: Instant, interval: Duration) {
        let below: Vec<u32> = self
            .peers
            .iter()
            .filter(|(_, peer)| {
                peer.estimate_kbps
                    .is_some_and(|estimate| estimate < peer.desired_kbps)
                    && now.saturating_duration_since(peer.probed_at) >= interval
            })
            .map(|(user, _)| *user)
            .collect();
        for user in below {
            if let Some(peer) = self.peers.get_mut(&user) {
                peer.probed_at = now;
                let low = peer.estimate_kbps.unwrap_or(0) / 2;
                peer.link
                    .rtc
                    .bwe()
                    .set_bitrate(Bitrate::ZERO, Bitrate::kbps(u64::from(low)));
                peer.link.timeout(now);
            }
            self.poll(user);
            self.serve(user);
            if let Some(peer) = self.peers.get_mut(&user) {
                peer.link.timeout(now);
            }
            self.poll(user);
        }
    }

    fn poll(&mut self, user: u32) {
        let Some(peer) = self.peers.get_mut(&user) else {
            return;
        };
        let events = &mut self.events;
        peer.link.poll(
            &self.socket,
            &mut self.outbox,
            &mut self.meter,
            |event| match event {
                Event::Connected => events.push_back((user, PeerEvent::Connected)),
                Event::MediaData(data) => events.push_back((user, PeerEvent::Media(data))),
                Event::KeyframeRequest(request) => {
                    events.push_back((user, PeerEvent::KeyframeWanted(request.mid)));
                }
                Event::EgressBitrateEstimate(BweKind::Twcc { estimate, .. }) => {
                    let kbps = (estimate.as_u64() / 1000) as u32;
                    events.push_back((user, PeerEvent::Estimate(kbps)));
                }
                _ => {}
            },
        );
    }

    fn process(&mut self) {
        while let Some((user, event)) = self.events.pop_front() {
            match event {
                PeerEvent::Connected => {
                    if let Some(peer) = self.peers.get_mut(&user) {
                        peer.connected = true;
                    }
                    self.want_missing(user);
                }
                PeerEvent::Media(data) => self.ingest(user, data),
                PeerEvent::KeyframeWanted(mid) => self.on_viewer_loss(user, mid),
                PeerEvent::Estimate(kbps) => {
                    self.estimates.push((now_us(), user, kbps));
                    if let Some(peer) = self.peers.get_mut(&user) {
                        peer.estimate_kbps = Some(kbps);
                    }
                    if self.opener.settings.fit {
                        self.serve(user);
                    }
                }
            }
        }
    }

    /// A viewer lost pictures: a key frame, but not more often than its own
    /// limit, so that it does not degrade the others.
    fn on_viewer_loss(&mut self, user: u32, mid: Mid) {
        let interval = Duration::from_millis(self.opener.settings.viewer_interval_ms);
        let Some(peer) = self.peers.get_mut(&user) else {
            return;
        };
        let Some(Role::View(number)) = peer.roles.get(&mid) else {
            return;
        };
        let Some(stream) = peer.slots.get(number).and_then(|slot| slot.serving) else {
            return;
        };
        let now = Instant::now();
        // The requests of one burst (one per slot) count as one.
        let burst = Duration::from_millis(20);
        let quiet = peer.own_request.is_none_or(|at| {
            let since = now.saturating_duration_since(at);
            since >= interval || since < burst
        });
        if quiet {
            peer.own_request.get_or_insert(now);
            if peer.own_request.is_some_and(|at| now - at >= burst) {
                peer.own_request = Some(now);
            }
            self.want_keyframe(stream);
        }
    }

    /// Frame received from a session of this shard.
    fn ingest(&mut self, user: u32, data: MediaData) {
        let role = self
            .peers
            .get(&user)
            .and_then(|peer| peer.roles.get(&data.mid));
        let content = match role {
            Some(Role::ShareFull) => picture(user, false, false),
            Some(Role::ShareLight) => picture(user, false, true),
            Some(Role::WebcamFull) => picture(user, true, false),
            Some(Role::WebcamLight) => picture(user, true, true),
            Some(Role::ShareAudio) => Content::Sound(user),
            _ => return,
        };
        if let Content::Picture(stream) = content
            && data.is_keyframe()
        {
            self.limiters.entry(stream).or_default().keyframe_arrived();
        }
        let data = Arc::new(data);
        for (index, shard) in self.all.iter().enumerate() {
            if index != self.index {
                let _ = shard.send(Message::Frame(content, Arc::clone(&data)));
            }
        }
        self.relay(content, &data);
    }

    fn relay(&mut self, content: Content, data: &MediaData) {
        match content {
            Content::Picture(stream) => self.relay_picture(stream, data),
            Content::Sound(user) => self.relay_sound(user, data),
        }
    }

    fn relay_picture(&mut self, stream: Stream, data: &MediaData) {
        let Some(targets) = self.interested.get(&stream).cloned() else {
            return;
        };
        let keyframe = data.is_keyframe();
        let (mut waiting, mut switched) = (false, false);
        for (user, number) in targets {
            let Some(peer) = self.peers.get_mut(&user) else {
                continue;
            };
            let Some(mid) = peer.tracks.get(&Role::View(number)).copied() else {
                continue;
            };
            let Some(slot) = peer.slots.get_mut(&number).filter(|_| peer.connected) else {
                continue;
            };
            if slot.serving != Some(stream) {
                if slot.wanted != Some(stream) {
                    continue;
                }
                if !keyframe {
                    waiting = true;
                    continue;
                }
                slot.serving = Some(stream);
                slot.sound = (!stream.webcam).then_some(stream.user);
                switched = true;
            } else if !data.contiguous && !keyframe {
                // Gap at the source: nobody can decode what follows.
                slot.serving = None;
                waiting = true;
                continue;
            }
            let mark = Mark(slot.mark);
            write(
                &mut peer.link,
                mid,
                mark,
                data,
                self.opener.settings.no_marks,
            );
            self.poll(user);
        }
        if switched {
            self.index_views();
        }
        if waiting {
            self.want_keyframe(stream);
        }
    }

    fn relay_sound(&mut self, source: u32, data: &MediaData) {
        let targets: Vec<(u32, Mid, u8)> = self
            .peers
            .iter()
            .flat_map(|(user, peer)| {
                peer.slots.iter().filter_map(|(number, slot)| {
                    let mid = peer.tracks.get(&Role::ViewAudio(*number))?;
                    (slot.sound == Some(source)).then_some((*user, *mid, slot.mark))
                })
            })
            .collect();
        for (user, mid, mark) in targets {
            if let Some(peer) = self.peers.get_mut(&user) {
                let no_marks = self.opener.settings.no_marks;
                write(&mut peer.link, mid, Mark(mark), data, no_marks);
            }
            self.poll(user);
        }
    }

    /// Sends the key frame requests that are due.
    fn request_keyframes(&mut self) {
        let now = Instant::now();
        let due: Vec<Stream> = self
            .limiters
            .iter()
            .filter(|(_, limiter)| limiter.is_due(now))
            .map(|(stream, _)| *stream)
            .collect();
        for stream in due {
            let role = match (stream.webcam, stream.light) {
                (false, false) => Role::ShareFull,
                (false, true) => Role::ShareLight,
                (true, false) => Role::WebcamFull,
                (true, true) => Role::WebcamLight,
            };
            let sent = self.peers.get_mut(&stream.user).is_some_and(|peer| {
                let Some(mid) = peer.tracks.get(&role).filter(|_| peer.connected) else {
                    return false;
                };
                peer.link.rtc.writer(*mid).is_some_and(|mut writer| {
                    writer
                        .request_keyframe(None, KeyframeRequestKind::Pli)
                        .is_ok()
                })
            });
            if let Some(limiter) = self.limiters.get_mut(&stream) {
                if sent {
                    limiter.sent(now);
                    self.meter.stats.requests += 1;
                } else {
                    limiter.cancel();
                }
            }
            if sent {
                self.poll(stream.user);
            }
        }
        self.process();
    }
}

fn picture(user: u32, webcam: bool, light: bool) -> Content {
    Content::Picture(Stream {
        user,
        webcam,
        light,
    })
}

fn write(link: &mut Link, mid: Mid, mark: Mark, data: &MediaData, no_marks: bool) {
    let Some(mut writer) = link.rtc.writer(mid) else {
        return;
    };
    let Some(pt) = writer.match_params(data.params) else {
        return;
    };
    if !no_marks {
        writer = writer.user_extension_value(mark);
    }
    let payload = Arc::clone(&data.data);
    let _ = writer.write(pt, data.network_time, data.time, payload);
}
