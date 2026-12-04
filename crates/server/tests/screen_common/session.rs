//! Session str0m du client de test et sa boucle : réception, envoi des
//! images et du son factices, renégociation.
//!
//! Pendant une renégociation, le client doit pouvoir recevoir sur les
//! pistes qu'il offre dès que son offre est appliquée (JSEP) : le serveur
//! y relaie dès qu'il a répondu, avant que la réponse ne parvienne au
//! client. str0m ne connaît ces pistes qu'à la réponse et jetterait ce qui
//! arrive entre-temps (l'image clé demandée pour le nouveau spectateur) :
//! les datagrammes sont retenus jusqu'à la réponse, puis passés à str0m.

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid, Pt};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};

use super::{
    AUDIO_BYTES, H264_PAYLOAD_TYPE, H264_PROFILE_LEVEL_ID, H264_RTX_PAYLOAD_TYPE, Part, Received,
    Stats, read_video, video_frame,
};

/// Datagrammes retenus au plus pendant une renégociation (au-delà, le
/// test a un autre problème).
const MAX_HELD: usize = 4096;

/// Pistes à ajouter par renégociation ; l'offre revient par `reply`.
pub(super) struct Renegotiation {
    pub(super) media: Vec<(MediaKind, Direction)>,
    pub(super) reply: oneshot::Sender<String>,
}

/// Session str0m du client et sa socket.
pub(super) struct Session {
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    pending: Option<SdpPendingOffer>,
    part: Part,
    video: Mid,
    audio: Option<Mid>,
    /// Pistes de réception ajoutées par renégociation.
    received: Vec<Mid>,
    /// Datagrammes arrivés pendant une renégociation, passés à str0m après
    /// la réponse : source et contenu.
    held: Vec<(SocketAddr, Vec<u8>)>,
    connected: bool,
    wants_keyframe: bool,
    sequence: u64,
    audio_sequence: u64,
    pub(super) stats: Arc<Mutex<Stats>>,
}

impl Session {
    pub(super) async fn new(
        local_ip: IpAddr,
        media: &[(MediaKind, Direction)],
        part: Part,
    ) -> (Self, String) {
        let socket = UdpSocket::bind((local_ip, 0)).await.unwrap();
        let local = socket.local_addr().unwrap();
        let mut config = Rtc::builder().clear_codecs();
        config.codec_config().add_h264(
            Pt::from(H264_PAYLOAD_TYPE),
            Some(Pt::from(H264_RTX_PAYLOAD_TYPE)),
            true,
            H264_PROFILE_LEVEL_ID,
        );
        let mut rtc = config.enable_opus(true, false).build(Instant::now());
        rtc.add_local_candidate(Candidate::host(local, "udp").unwrap());
        let mut changes = rtc.sdp_api();
        let mids: Vec<Mid> = media
            .iter()
            .map(|(kind, direction)| changes.add_media(*kind, *direction, None, None, None))
            .collect();
        let (offer, pending) = changes.apply().unwrap();
        let session = Self {
            rtc,
            socket,
            local,
            pending: Some(pending),
            part,
            video: mids[0],
            audio: mids.get(1).copied(),
            received: Vec::new(),
            held: Vec::new(),
            connected: false,
            wants_keyframe: true,
            sequence: 0,
            audio_sequence: 0,
            stats: Arc::default(),
        };
        (session, offer.to_sdp_string())
    }

    pub(super) async fn run(
        mut self,
        mut answers: mpsc::Receiver<String>,
        mut renegotiations: mpsc::Receiver<Renegotiation>,
    ) {
        let mut buffer = vec![0u8; 2048];
        let mut video_tick = tokio::time::interval(Duration::from_micros(1_000_000 / 30));
        let mut audio_tick = tokio::time::interval(Duration::from_millis(20));
        let (sharer, sends_audio) = match self.part {
            Part::Sharer { audio, .. } => (true, audio),
            Part::Viewer => (false, false),
        };
        loop {
            let deadline = self.poll();
            if !self.rtc.is_alive() {
                self.stats.lock().unwrap().closed = true;
                return;
            }
            tokio::select! {
                received = self.socket.recv_from(&mut buffer) => {
                    let (length, source) = received.unwrap();
                    self.receive(source, &buffer[..length]);
                }
                answer = answers.recv() => match answer {
                    Some(sdp) => self.accept_answer(&sdp),
                    None => return,
                },
                Some(request) = renegotiations.recv() => self.renegotiate(request),
                _ = video_tick.tick(), if sharer => self.send_video(),
                _ = audio_tick.tick(), if sends_audio => self.send_audio(),
                () = tokio::time::sleep_until(deadline.into()) => {
                    let _ = self.rtc.handle_input(Input::Timeout(Instant::now()));
                }
            }
        }
    }

    /// Passe un datagramme à str0m, ou le retient si une renégociation de
    /// la session établie attend sa réponse.
    fn receive(&mut self, source: SocketAddr, datagram: &[u8]) {
        if self.connected && self.pending.is_some() {
            assert!(self.held.len() < MAX_HELD, "renégociation sans réponse");
            self.held.push((source, datagram.to_vec()));
            return;
        }
        if let Ok(receive) = Receive::new(Protocol::Udp, source, self.local, datagram) {
            let _ = self
                .rtc
                .handle_input(Input::Receive(Instant::now(), receive));
        }
    }

    /// Applique la réponse du serveur, puis passe à str0m ce qui a été
    /// retenu pendant la renégociation, dans l'ordre d'arrivée.
    fn accept_answer(&mut self, sdp: &str) {
        let answer = SdpAnswer::from_sdp_string(sdp).unwrap();
        let pending = self.pending.take().unwrap();
        self.rtc.sdp_api().accept_answer(pending, answer).unwrap();
        for (source, datagram) in std::mem::take(&mut self.held) {
            self.receive(source, &datagram);
        }
    }

    fn renegotiate(&mut self, request: Renegotiation) {
        let mut changes = self.rtc.sdp_api();
        for (kind, direction) in request.media {
            let mid = changes.add_media(kind, direction, None, None, None);
            if direction == Direction::RecvOnly {
                self.received.push(mid);
            }
        }
        let (offer, pending) = changes.apply().unwrap();
        self.pending = Some(pending);
        let _ = request.reply.send(offer.to_sdp_string());
    }

    fn poll(&mut self) -> Instant {
        while self.rtc.is_alive() {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(deadline)) => return deadline,
                Ok(Output::Transmit(transmit)) => {
                    let _ = self
                        .socket
                        .try_send_to(&transmit.contents, transmit.destination);
                }
                Ok(Output::Event(event)) => self.on_event(event),
                Err(_) => self.rtc.disconnect(),
            }
        }
        Instant::now() + Duration::from_millis(100)
    }

    fn on_event(&mut self, event: Event) {
        let mut stats = self.stats.lock().unwrap();
        match event {
            Event::Connected => {
                self.connected = true;
                stats.connected = true;
            }
            Event::KeyframeRequest(request) if request.mid == self.video => {
                self.wants_keyframe = true;
                stats.keyframe_requests += 1;
            }
            Event::MediaData(data)
                if data.mid == self.video || self.received.contains(&data.mid) =>
            {
                if let Some((sharer, sequence, keyframe)) = read_video(&data.data) {
                    stats.frames.push(Received {
                        sharer,
                        sequence,
                        keyframe,
                        bytes: data.data.len(),
                        at: Instant::now(),
                    });
                }
            }
            Event::MediaData(data) if Some(data.mid) == self.audio => {
                let sharer = data.data.get(..8).and_then(|bytes| bytes.try_into().ok());
                if let Some(sharer) = sharer {
                    stats.audio.push(u64::from_be_bytes(sharer));
                }
            }
            _ => {}
        }
    }

    fn send_video(&mut self) {
        let Part::Sharer { user, kbps, .. } = self.part else {
            return;
        };
        if !self.connected {
            return;
        }
        let keyframe = std::mem::take(&mut self.wants_keyframe);
        let size = usize::try_from(kbps * 1000 / 8 / 30).unwrap() * if keyframe { 3 } else { 1 };
        let payload = video_frame(user, self.sequence, keyframe, size);
        let time = MediaTime::new(self.sequence * 3000, Frequency::NINETY_KHZ);
        self.sequence += 1;
        if write(&mut self.rtc, self.video, time, payload) {
            let mut stats = self.stats.lock().unwrap();
            stats.sent.push((Instant::now(), size));
            stats.keyframes_sent += u64::from(keyframe);
        }
    }

    fn send_audio(&mut self) {
        let (Part::Sharer { user, .. }, Some(mid), true) = (self.part, self.audio, self.connected)
        else {
            return;
        };
        let mut payload = user.to_be_bytes().to_vec();
        payload.resize(AUDIO_BYTES, 0xA5);
        let time = MediaTime::new(self.audio_sequence * 960, Frequency::FORTY_EIGHT_KHZ);
        self.audio_sequence += 1;
        write(&mut self.rtc, mid, time, payload);
    }
}

fn write(rtc: &mut Rtc, mid: Mid, time: MediaTime, payload: Vec<u8>) -> bool {
    let Some(writer) = rtc.writer(mid) else {
        return false;
    };
    let Some(pt) = writer.payload_params().next().map(|params| params.pt()) else {
        return false;
    };
    writer.write(pt, Instant::now(), time, payload).is_ok()
}
