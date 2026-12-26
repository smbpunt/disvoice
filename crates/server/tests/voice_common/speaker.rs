//! Voice participant that emits fake frames and checks those it hears.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use disvoice_client_core::{IncomingFrame, OutgoingFrame, ServerState, VoiceSession};
use disvoice_protocol::{ChannelId, ClientMessage, ServerMessage, UserId};

use super::payload::{payload_sender, payload_sequence, synthetic_payload};
use super::{ENOUGH, FRAME_BYTES, Member, RUN_TIMEOUT, VoiceServer};
use crate::common::Client;

/// Voice participant: sends a frame every 20 ms and counts what it
/// receives, per speaker.
pub struct Speaker {
    pub member: Member,
    pub session: VoiceSession,
    pub state: ServerState,
    pub received: HashMap<UserId, usize>,
    /// Holes in what was received of the others.
    pub missed: usize,
    /// Size of each voice offer received from the server, in bytes.
    pub offers: Vec<usize>,
    /// Clock of the last frame heard on a track, whoever spoke (RTP time).
    pub clock: Option<u64>,
    /// Next frame expected from each.
    expected: HashMap<UserId, u64>,
    sequence: u64,
}

impl Speaker {
    /// Connects a client and makes it enter `channel`.
    pub async fn join(server: &VoiceServer, nickname: &str, channel: ChannelId) -> Self {
        Self::join_as(server, Client::new(), nickname, channel).await
    }

    /// Connects this client (an admin, a returning identity) and makes it
    /// enter `channel`.
    pub async fn join_as(
        server: &VoiceServer,
        client: Client,
        nickname: &str,
        channel: ChannelId,
    ) -> Self {
        let mut member = Member::connect_as(server, client, nickname).await;
        let state = ServerState::from_welcome(member.connection.welcome());
        let session = VoiceSession::join(&mut member.connection, channel)
            .await
            .unwrap();
        Self {
            member,
            session,
            state,
            received: HashMap::new(),
            missed: 0,
            offers: Vec::new(),
            clock: None,
            expected: HashMap::new(),
            sequence: 0,
        }
    }

    /// Leaves the channel; the server closes its WebRTC session.
    pub async fn leave(&mut self) {
        self.member
            .request(ClientMessage::LeaveVoice)
            .await
            .unwrap();
    }

    /// Keeps the session alive until it is established (ICE and DTLS),
    /// so that later requests do not lose its signaling.
    pub async fn settle(&mut self) {
        let state = self.session.connection_state();
        self.run_until(RUN_TIMEOUT, |_| *state.borrow()).await;
        assert!(*state.borrow(), "voice session not established");
    }

    /// After `voice_moved` (F110): reopens a WebRTC session in the
    /// new channel, by an offer alone, without `join_voice`.
    pub async fn reopen(&mut self) {
        let local_ip = self.member.connection.local_addr().unwrap().ip();
        let (session, offer) = VoiceSession::start(local_ip).await.unwrap();
        self.member.connection.send(offer).await.unwrap();
        std::mem::replace(&mut self.session, session).close().await;
    }

    /// Rejoins `channel` with a new WebRTC session.
    pub async fn rejoin(&mut self, channel: ChannelId) {
        let session = VoiceSession::join(&mut self.member.connection, channel)
            .await
            .unwrap();
        std::mem::replace(&mut self.session, session).close().await;
    }

    /// Keeps the session alive (signaling, sending, receiving) until
    /// `done` is true or the delay expires.
    pub async fn run_until(&mut self, timeout: Duration, done: impl Fn(&Self) -> bool) {
        let deadline = tokio::time::Instant::now() + timeout;
        let mut ticker = tokio::time::interval(Duration::from_millis(20));
        while !done(self) && tokio::time::Instant::now() < deadline {
            tokio::select! {
                _ = ticker.tick() => self.send_next(),
                message = self.member.connection.next_message() => {
                    self.on_message(message.unwrap()).await;
                }
                frame = self.session.next_frame() => {
                    self.on_frame(frame.expect("voice session closed"));
                }
                () = tokio::time::sleep_until(deadline) => {}
            }
        }
    }

    /// Only hears for this long: what the server says on the WebSocket stays
    /// unread, as on a stalled TCP connection.
    pub async fn hear_without_reading(&mut self, duration: Duration) {
        let _ = tokio::time::timeout(duration, async {
            while let Some(frame) = self.session.next_frame().await {
                self.on_frame(frame);
            }
        })
        .await;
    }

    async fn on_message(&mut self, message: ServerMessage) {
        self.state.apply(&message);
        if let ServerMessage::SdpOffer { sdp, .. } = &message {
            self.offers.push(sdp.as_str().len());
        }
        let reply = self.session.handle_server_message(&message).await.unwrap();
        if let Some(reply) = reply {
            self.member.connection.send(reply).await.unwrap();
        }
    }

    /// Counts a frame, whose content must agree with its announced speaker.
    fn on_frame(&mut self, frame: IncomingFrame) {
        assert_eq!(
            payload_sender(&frame.payload),
            Some(frame.user_id.get()),
            "frame attributed to the wrong speaker"
        );
        assert_eq!(frame.payload.len(), FRAME_BYTES);
        *self.received.entry(frame.user_id).or_default() += 1;
        self.clock = Some(frame.rtp_time);
        self.follow(frame.user_id, &frame.payload);
    }

    /// Waits for the end of the WebRTC session on the client side (closed by the
    /// server) while dropping the frames still on their way; `false` if it
    /// is still open after `timeout`.
    pub async fn wait_closed(&mut self, timeout: Duration) -> bool {
        tokio::time::timeout(timeout, async {
            while self.session.next_frame().await.is_some() {}
        })
        .await
        .is_ok()
    }

    /// Counts what is missing before this frame of `speaker`.
    fn follow(&mut self, speaker: UserId, payload: &[u8]) {
        let sequence = payload_sequence(payload).unwrap();
        let expected = self.expected.insert(speaker, sequence + 1);
        self.missed += usize::from(expected.is_some_and(|expected| expected != sequence));
    }

    fn send_next(&mut self) {
        let payload = synthetic_payload(self.member.user_id, self.sequence);
        let frame = OutgoingFrame {
            sequence: self.sequence,
            payload,
        };
        // Queue full: frame lost, as in live, before it was ever sent.
        if self.session.send_frame(frame).is_ok() {
            self.sequence += 1;
        }
    }
}

/// Alice talks with bob until having heard them enough.
pub async fn converse(alice: &mut Speaker, bob: &mut Speaker) {
    let bob_id = bob.member.user_id;
    let heard = AtomicBool::new(false);
    tokio::join!(
        alice.run_until(RUN_TIMEOUT, |speaker| {
            let enough = speaker.received.get(&bob_id).copied().unwrap_or(0) >= ENOUGH;
            heard.store(enough, Ordering::SeqCst);
            enough
        }),
        bob.run_until(RUN_TIMEOUT, |_| heard.load(Ordering::SeqCst)),
    );
    assert!(
        heard.load(Ordering::SeqCst),
        "alice does not hear bob: {:?}",
        alice.received
    );
}
