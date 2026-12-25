//! Task of a synthetic `screen` session: str0m, its socket, the departures
//! and the arrivals.

mod sending;

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

use anyhow::Context;
use disvoice_protocol::{
    MediaId, OfferedTrack, OfferedTracks, TrackRole, UserId, VideoKind, VideoSlot, VideoVersion,
    VideoView, ViewMark,
};
use str0m::bwe::BweKind;
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::media::{KeyframeRequestKind, MediaData, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, watch};

use super::link::{HEADERS, SlowLink};
use super::outgoing::{Outgoing, Sound};
use super::views::{Arrival, ViewTally};
use super::{Order, ScreenPlan, ScreenReport, config};
use crate::synthetic;

/// Size of the UDP receive buffer.
const DATAGRAM_BUFFER: usize = 2048;

/// Datagrams read in a row, before looking at the rest.
const READ_BATCH: usize = 64;

/// Deadlines already passed handled in a row: str0m asks for one turn per
/// packet to space them out.
const MAX_PAST_DEADLINES: usize = 256;

/// Maximum wait without a deadline.
const IDLE_WAKEUP: Duration = Duration::from_secs(1);

/// Offer and the role of each of its lines.
type RoledOffer = (String, OfferedTracks);

/// str0m session and its counts.
pub(super) struct Session {
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    pending: Option<SdpPendingOffer>,
    user: UserId,
    tracks: Vec<(Mid, TrackRole)>,
    outgoing: Vec<Outgoing>,
    sound: Sound,
    link: Option<SlowLink>,
    views: BTreeMap<VideoSlot, ViewTally>,
    connected: watch::Sender<bool>,
    /// Origin of the media times.
    opened: Instant,
    estimate_kbps: Option<u64>,
    probed_at: Instant,
    first_picture: Option<Instant>,
    report: ScreenReport,
}

impl Session {
    pub(super) async fn new(
        local_ip: IpAddr,
        plan: ScreenPlan,
        connected: watch::Sender<bool>,
    ) -> anyhow::Result<(Self, RoledOffer)> {
        let socket = UdpSocket::bind((local_ip, 0)).await?;
        let local = socket.local_addr()?;
        let opened = Instant::now();
        let mut rtc = config::session().build(opened);
        rtc.add_local_candidate(Candidate::host(local, "udp")?);
        let mut changes = rtc.sdp_api();
        let mut tracks = Vec::new();
        for role in roles(&plan) {
            let (kind, direction) = config::line(role);
            let mid = changes.add_media(kind, direction, None, None, None);
            tracks.push((mid, role));
        }
        let (offer, pending) = changes.apply().context("empty « screen » offer")?;
        let offer = (offer.to_sdp_string(), offered(&tracks)?);
        let session = Self {
            rtc,
            socket,
            local,
            pending: Some(pending),
            user: plan.user,
            tracks,
            outgoing: plan.sources.iter().flat_map(Outgoing::both).collect(),
            sound: Sound::new(),
            link: plan.slow_kbps.map(SlowLink::new),
            views: BTreeMap::new(),
            connected,
            opened,
            estimate_kbps: None,
            probed_at: opened,
            first_picture: None,
            report: ScreenReport::default(),
        };
        Ok((session, offer))
    }

    pub(super) async fn run(mut self, mut orders: mpsc::Receiver<Order>) -> ScreenReport {
        let mut buffer = vec![0u8; DATAGRAM_BUFFER];
        while self.rtc.is_alive() {
            let now = Instant::now();
            self.arrive_late(now);
            self.send_due(now);
            self.probe_if_due(now);
            let deadline = self.next_wakeup();
            tokio::select! {
                received = self.socket.recv_from(&mut buffer) => {
                    if let Ok((length, source)) = received {
                        self.on_datagram(source, &buffer[..length]);
                        self.read_waiting(&mut buffer);
                    }
                }
                order = orders.recv() => match order {
                    Some(order) => self.execute(order),
                    None => {
                        if self.rtc.close().is_err() {
                            self.rtc.disconnect();
                        }
                        self.poll();
                        break;
                    }
                },
                () = tokio::time::sleep_until(deadline.into()) => {
                    self.handle(Input::Timeout(Instant::now()));
                }
            }
        }
        let _ = self.connected.send(false);
        self.finish()
    }

    fn finish(self) -> ScreenReport {
        let receiving = self
            .first_picture
            .map_or(Duration::ZERO, |first| first.elapsed());
        let now = Instant::now();
        let views = self.views.into_values();
        ScreenReport {
            views: views.map(|view| view.finish(now)).collect(),
            receiving,
            ..self.report
        }
    }

    fn execute(&mut self, order: Order) {
        match order {
            Order::Answer(sdp) => self.accept_answer(&sdp),
            Order::Want(kind, versions) => self.want(kind, &versions, Instant::now()),
            Order::Watch(views, now) => self.watch(&views, now),
            Order::AskKeyframes => {
                for slot in self.views.keys().copied().collect::<Vec<_>>() {
                    self.ask_keyframe(slot);
                }
            }
        }
    }

    fn accept_answer(&mut self, sdp: &str) {
        let accepted = SdpAnswer::from_sdp_string(sdp).ok().and_then(|answer| {
            let pending = self.pending.take()?;
            self.rtc.sdp_api().accept_answer(pending, answer).ok()
        });
        if accepted.is_none() {
            // Unreadable answer: the session will not establish, which the
            // orchestrator will see (client never ready, no picture).
            self.rtc.disconnect();
        }
    }

    /// The slots keep their videos: only their versions change.
    fn watch(&mut self, views: &[VideoView], now: Instant) {
        for view in views {
            self.views
                .entry(view.slot)
                .and_modify(|tally| tally.change(*view, now))
                .or_insert_with(|| ViewTally::new(*view, now));
        }
    }

    fn read_waiting(&mut self, buffer: &mut [u8]) {
        for _ in 0..READ_BATCH {
            let Ok((length, source)) = self.socket.try_recv_from(buffer) else {
                return;
            };
            self.on_datagram(source, &buffer[..length]);
        }
    }

    fn on_datagram(&mut self, source: SocketAddr, data: &[u8]) {
        let now = Instant::now();
        match &mut self.link {
            Some(link) => link.push(now, source, data),
            None => self.receive(now, source, data),
        }
    }

    /// What reaches the end of the slow link.
    fn arrive_late(&mut self, now: Instant) {
        while let Some((source, data)) = self.link.as_mut().and_then(|link| link.pop(now)) {
            self.receive(now, source, &data);
        }
    }

    fn receive(&mut self, now: Instant, source: SocketAddr, data: &[u8]) {
        if self.first_picture.is_some() {
            self.report.received_bytes += (data.len() + HEADERS) as u64;
        }
        if let Ok(receive) = Receive::new(Protocol::Udp, source, self.local, data) {
            self.handle(Input::Receive(now, receive));
        }
    }

    fn handle(&mut self, input: Input) {
        if self.rtc.handle_input(input).is_err() {
            self.rtc.disconnect();
        }
    }

    /// Drains the session outputs; returns the instant of the next turn.
    fn next_wakeup(&mut self) -> Instant {
        let deadline = self.poll();
        let sends = *self.connected.borrow();
        let pictures = self.outgoing.iter().filter_map(Outgoing::deadline);
        let sending = pictures.chain(self.sound.deadline()).filter(|_| sends);
        // The slow link also carries what establishes the session.
        sending
            .chain(self.link.as_ref().and_then(SlowLink::deadline))
            .fold(deadline, Instant::min)
    }

    /// Drains the session outputs; returns the next deadline of str0m.
    fn poll(&mut self) -> Instant {
        let mut catch_up = MAX_PAST_DEADLINES;
        while self.rtc.is_alive() {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(deadline)) => {
                    let now = Instant::now();
                    if deadline > now || catch_up == 0 {
                        return deadline;
                    }
                    catch_up -= 1;
                    self.handle(Input::Timeout(now));
                }
                Ok(Output::Transmit(transmit)) => {
                    // UDP: a datagram dropped for lack of room is acceptable.
                    let _ = self
                        .socket
                        .try_send_to(&transmit.contents, transmit.destination);
                }
                Ok(Output::Event(event)) => self.on_event(event),
                Err(_) => self.rtc.disconnect(),
            }
        }
        Instant::now() + IDLE_WAKEUP
    }

    fn on_event(&mut self, event: Event) {
        match event {
            Event::Connected => {
                let _ = self.connected.send(true);
            }
            Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                self.rtc.disconnect();
            }
            Event::KeyframeRequest(request) => {
                let role = self.role(request.mid);
                let sent =
                    |sent: &&mut Outgoing| Some(config::sending(sent.kind, sent.version)) == role;
                if let Some(outgoing) = self.outgoing.iter_mut().find(sent) {
                    outgoing.owe_keyframe();
                    self.report.sent.keyframe_requests += 1;
                }
            }
            Event::EgressBitrateEstimate(
                BweKind::Twcc { estimate, .. } | BweKind::Remb { estimate, .. },
            ) => self.estimate_kbps = Some(estimate.as_u64() / 1_000),
            Event::MediaData(data) => self.on_media(&data),
            _ => {}
        }
    }

    fn role(&self, mid: Mid) -> Option<TrackRole> {
        let mut tracks = self.tracks.iter();
        tracks.find(|(line, _)| *line == mid).map(|(_, role)| *role)
    }

    fn on_media(&mut self, data: &MediaData) {
        match self.role(data.mid) {
            Some(TrackRole::View { slot }) => self.on_picture(slot, data),
            Some(TrackRole::ViewAudio { .. }) => self.report.sounds += 1,
            _ => {}
        }
    }

    fn on_picture(&mut self, slot: VideoSlot, data: &MediaData) {
        let Some((picture, keyframe)) = synthetic::decode_video(&data.data) else {
            return;
        };
        let at = Instant::now();
        let arrival = Arrival {
            picture,
            keyframe,
            mark: data.ext_vals.user_values.get::<ViewMark>().copied(),
            at,
            at_us: synthetic::now_us(),
        };
        self.first_picture.get_or_insert(at);
        let Some(tally) = self.views.get_mut(&slot) else {
            return;
        };
        if tally.record(&arrival) {
            self.ask_keyframe(slot);
        }
    }

    fn ask_keyframe(&mut self, slot: VideoSlot) {
        let mid = self.line(TrackRole::View { slot });
        if let Some(mut writer) = mid.and_then(|mid| self.rtc.writer(mid)) {
            // Refused before the first packet: nothing to repair yet.
            let _ = writer.request_keyframe(None, KeyframeRequestKind::Pli);
        }
    }

    fn line(&self, role: TrackRole) -> Option<Mid> {
        let mut tracks = self.tracks.iter();
        tracks.find(|(_, line)| *line == role).map(|(mid, _)| *mid)
    }
}

/// Roles of the lines this client offers.
fn roles(plan: &ScreenPlan) -> Vec<TrackRole> {
    let mut roles = Vec::new();
    for source in &plan.sources {
        roles.push(config::sending(source.kind, VideoVersion::Full));
        roles.push(config::sending(source.kind, VideoVersion::Light));
        if source.kind == VideoKind::Share {
            roles.push(TrackRole::ShareAudio);
        }
    }
    for slot in plan.slots.iter().copied() {
        roles.push(TrackRole::View { slot });
        if slot.kind() == VideoKind::Share {
            roles.push(TrackRole::ViewAudio { slot });
        }
    }
    roles
}

/// These lines as the offer names them.
fn offered(tracks: &[(Mid, TrackRole)]) -> anyhow::Result<OfferedTracks> {
    let track = |(mid, role): &(Mid, TrackRole)| {
        let mid = MediaId::new(mid.to_string())?;
        anyhow::Ok(OfferedTrack { mid, role: *role })
    };
    let tracks = tracks.iter().map(track).collect::<anyhow::Result<_>>()?;
    Ok(OfferedTracks::new(tracks)?)
}
