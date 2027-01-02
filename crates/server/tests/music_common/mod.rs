//! Tools for the tests of the music program: a fake one, that proves the key
//! declared in the configuration and answers when the test wants. None of it
//! reaches YouTube.

#![allow(dead_code, unused_imports)]

mod requests;
mod sound;

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::time::Duration;

use disvoice_protocol::companion::{
    CompanionAuth, CompanionFailure, CompanionHealth, CompanionRefusal, CompanionVersion,
    FromCompanion, SourceText, ToCompanion, companion_auth_payload,
};
use disvoice_protocol::{
    COMPANION_PATH, Challenge, PROTOCOL_VERSION, PlaybackDuration, PublicKey, RequestId, Signature,
};
use ed25519_dalek::{Signer, SigningKey};
use futures_util::{SinkExt, StreamExt};
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;

use crate::play_common::{Bench, CHANNELS};
use crate::raw_common::tls;

pub use requests::*;
pub use sound::*;

/// Public half of [`key`].
pub const KEY: &str = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";

/// Longest wait for a message of the server, on a loaded machine.
const PATIENCE: Duration = Duration::from_secs(15);

/// Longest wait between two signs of life, well before the silence that ends
/// a connection.
const SIGN: u64 = 10;

/// The key declared by [`declared`].
pub fn key() -> SigningKey {
    let mut secret = [0; 32];
    let first = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
    hex::decode_to_slice(first, &mut secret).unwrap();
    SigningKey::from_bytes(&secret)
}

/// Another one.
pub fn other_key() -> SigningKey {
    SigningKey::from_bytes(&[3; 32])
}

/// The channels of the tests of playback, and the key of a program.
pub fn declared() -> String {
    format!("{CHANNELS}[playback]\ncompanion_key = \"{KEY}\"\n")
}

/// A server and its music program, connected.
pub async fn connected() -> (Bench, Program) {
    let bench = Bench::with_channels(&declared()).await;
    let program = Program::connect(bench.server.local_addr(), &key()).await;
    (bench, program)
}

/// Lets this time pass, the program giving its signs of life.
pub async fn pass(bench: &mut Bench, program: &mut Program, seconds: u64) {
    let mut left = seconds;
    while left > 0 {
        let step = left.min(SIGN);
        bench.advance(step).await;
        program.alive().await;
        left -= step;
    }
}

pub fn version(text: &str) -> CompanionVersion {
    CompanionVersion::new(text).unwrap()
}

pub fn ready() -> CompanionHealth {
    CompanionHealth::Ready {
        yt_dlp: version("2026.12.22"),
    }
}

pub fn text(text: &str) -> SourceText {
    SourceText::new(text).unwrap()
}

/// This duration, in seconds.
pub fn lasts(seconds: u64) -> PlaybackDuration {
    PlaybackDuration::new(seconds * 1000).unwrap()
}

pub fn failed(request_id: RequestId, reason: CompanionFailure) -> FromCompanion {
    FromCompanion::Failed { request_id, reason }
}

/// A fake music program.
pub struct Program {
    ws: WebSocketStream<TlsStream<TcpStream>>,
    pub challenge: Challenge,
    /// Fingerprint of the certificate it saw.
    pub certificate: [u8; 32],
    /// Requests that came before what was waited for.
    early: VecDeque<String>,
    /// What was asked of the pieces that play, apart: it comes whenever one
    /// does, and only the tests of the sound read it.
    sounds: VecDeque<ToCompanion>,
}

impl Program {
    /// Opens the WebSocket on the path of the program and reads `hello`.
    pub async fn open(server: SocketAddr) -> Self {
        let tls = tls(server).await;
        let (_, session) = tls.get_ref();
        let shown = &session.peer_certificates().expect("a certificate")[0];
        let certificate = Sha256::digest(shown).into();
        let url = format!("wss://{server}{COMPANION_PATH}");
        let opened = tokio_tungstenite::client_async(url, tls).await;
        let mut program = Self {
            ws: opened.expect("WebSocket opening").0,
            challenge: Challenge::from_bytes([0; 32]),
            certificate,
            early: VecDeque::new(),
            sounds: VecDeque::new(),
        };
        let ToCompanion::Hello {
            protocol_version,
            challenge,
        } = program.next().await
        else {
            panic!("hello expected");
        };
        assert_eq!(protocol_version, PROTOCOL_VERSION);
        program.challenge = challenge;
        program
    }

    /// `auth` that proves this key.
    pub fn proof(&self, key: &SigningKey) -> CompanionAuth {
        self.proof_over(key, &self.certificate)
    }

    /// The same, by a program that saw this certificate.
    pub fn proof_over(&self, key: &SigningKey, certificate: &[u8; 32]) -> CompanionAuth {
        self.signed(key, certificate, PROTOCOL_VERSION)
    }

    /// The same, by a program that speaks this version of the protocol.
    pub fn proof_of(&self, key: &SigningKey, protocol_version: u32) -> CompanionAuth {
        self.signed(key, &self.certificate, protocol_version)
    }

    fn signed(
        &self,
        key: &SigningKey,
        certificate: &[u8; 32],
        protocol_version: u32,
    ) -> CompanionAuth {
        let version = version("0.14.0");
        let payload =
            companion_auth_payload(&self.challenge, certificate, protocol_version, &version);
        CompanionAuth {
            protocol_version,
            public_key: PublicKey::from_bytes(key.verifying_key().to_bytes()),
            signature: Signature::from_bytes(key.sign(&payload).to_bytes()),
            version,
        }
    }

    /// Connects with this key, accepted, its state told: once it returns, the
    /// server knows it.
    pub async fn connect(server: SocketAddr, key: &SigningKey) -> Self {
        let mut program = Self::open(server).await;
        let proof = program.proof(key);
        program.send(&FromCompanion::Auth(proof)).await;
        assert_eq!(program.next().await, ToCompanion::Accepted);
        program.send(&FromCompanion::Status(ready())).await;
        program.alive().await;
        program
    }

    /// Shows this `auth` to the server, on a new connection, and gives the
    /// reason of the refusal, after which the connection is closed.
    pub async fn refused(
        server: SocketAddr,
        proof: impl FnOnce(&Self) -> CompanionAuth,
    ) -> CompanionRefusal {
        let mut program = Self::open(server).await;
        let proof = proof(&program);
        program.send(&FromCompanion::Auth(proof)).await;
        program.refusal().await
    }

    /// `refused`, then the end of the connection.
    pub async fn refusal(&mut self) -> CompanionRefusal {
        let ToCompanion::Refused { reason } = self.next().await else {
            panic!("refusal expected");
        };
        self.closed().await;
        reason
    }

    pub async fn send(&mut self, message: &FromCompanion) {
        let text = serde_json::to_string(message).unwrap();
        self.send_raw(Message::text(text)).await;
    }

    pub async fn send_raw(&mut self, message: Message) {
        self.ws.send(message).await.expect("frame sending");
    }

    /// Next message of the server, but for the pieces that play.
    pub async fn next(&mut self) -> ToCompanion {
        let text = self.next_text().await;
        serde_json::from_str(&text.expect("connection closed")).expect("message of the server")
    }

    /// The same, as it was sent; `None`: connection closed.
    pub async fn next_text(&mut self) -> Option<String> {
        if let Some(text) = self.early.pop_front() {
            return Some(text);
        }
        loop {
            match self.frame().await? {
                Message::Text(text) => match self.set_aside(text.as_str()) {
                    Some(text) => return Some(text),
                    None => continue,
                },
                _ => continue,
            }
        }
    }

    /// Next message of the server on the pieces that play: `open`, `read` or
    /// `close`.
    pub async fn next_sound(&mut self) -> ToCompanion {
        loop {
            if let Some(sound) = self.sounds.pop_front() {
                return sound;
            }
            if let Message::Text(text) = self.frame().await.expect("connection closed") {
                let text = self.set_aside(text.as_str());
                self.early.extend(text);
            }
        }
    }

    /// Everything asked so far on the pieces that play.
    pub async fn sounds(&mut self) -> Vec<ToCompanion> {
        self.alive().await;
        self.sounds.drain(..).collect()
    }

    /// Keeps a message on the pieces that play for [`Program::next_sound`];
    /// gives back any other.
    fn set_aside(&mut self, text: &str) -> Option<String> {
        let sound = match serde_json::from_str(text) {
            Ok(
                sound @ (ToCompanion::Open { .. }
                | ToCompanion::Read { .. }
                | ToCompanion::Close { .. }),
            ) => sound,
            _ => return Some(text.to_owned()),
        };
        self.sounds.push_back(sound);
        None
    }

    /// Next message of the server, whatever it is about; `None`: connection
    /// closed.
    async fn any(&mut self) -> Option<ToCompanion> {
        if let Some(sound) = self.sounds.pop_front() {
            return Some(sound);
        }
        loop {
            // No limit: it lasts as long as the server.
            match self.ws.next().await? {
                Ok(Message::Text(text)) => return serde_json::from_str(text.as_str()).ok(),
                Ok(Message::Close(_)) | Err(_) => return None,
                Ok(_) => {}
            }
        }
    }

    /// The server closes the connection, without another word.
    pub async fn closed(&mut self) {
        assert_eq!(self.next_text().await, None);
    }

    /// Gives a sign of life. Once it returns, the server took everything that
    /// was sent before.
    pub async fn alive(&mut self) {
        self.send_raw(Message::Ping("here".into())).await;
        loop {
            match self.frame().await.expect("connection closed") {
                Message::Text(text) => {
                    let text = self.set_aside(text.as_str());
                    self.early.extend(text);
                }
                Message::Pong(_) => return,
                _ => {}
            }
        }
    }

    /// Is there no request of the server left to read, but for the pieces
    /// that play?
    pub async fn idle(&mut self) -> bool {
        self.alive().await;
        self.early.is_empty()
    }

    async fn frame(&mut self) -> Option<Message> {
        let frame = tokio::time::timeout(PATIENCE, self.ws.next()).await;
        match frame.expect("frame expected within the delay") {
            None | Some(Err(_) | Ok(Message::Close(_))) => None,
            Some(Ok(message)) => Some(message),
        }
    }
}
