//! A fake music program, that opens the same connection as the real one and
//! plays tones: nothing reaches YouTube.

use std::collections::HashMap;
use std::sync::Arc;

use disvoice_protocol::companion::{
    CompanionAuth, CompanionHealth, CompanionVersion, FromCompanion, MusicBlock, MusicFrame,
    MusicFrameIndex, SourceText, StreamId, ToCompanion, companion_auth_payload,
};
use disvoice_protocol::{COMPANION_PATH, PROTOCOL_VERSION, PlaybackDuration, PublicKey, Signature};
use ed25519_dalek::{Signer, SigningKey};
use futures_util::{SinkExt, StreamExt};
use rustls::pki_types::ServerName;
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;

use super::LOUD;
use crate::audio::codec::{STEREO_FRAME_SAMPLES, ShareAudioEncoder};
use crate::audio::{FRAME_SAMPLES, SAMPLE_RATE};

/// Length of every piece, in seconds.
const PIECE_SECONDS: u32 = 300;

/// Key of the program.
fn key() -> SigningKey {
    SigningKey::from_bytes(&[7; 32])
}

/// The one to declare to the server.
pub(super) fn public_key() -> PublicKey {
    PublicKey::from_bytes(key().verifying_key().to_bytes())
}

/// A piece being read: its tone, and the encoder that goes on from one block
/// to the next.
struct Piece {
    hertz: f32,
    encoder: ShareAudioEncoder,
}

impl Piece {
    fn frame(&mut self, rank: u64) -> MusicFrame {
        let mut stereo = [0.0; STEREO_FRAME_SAMPLES];
        let pairs = stereo.as_chunks_mut::<2>().0.iter_mut();
        for (sample, pair) in (rank * FRAME_SAMPLES as u64..).zip(pairs) {
            let turns = f64::from(self.hertz) * sample as f64 / f64::from(SAMPLE_RATE);
            pair.fill(LOUD * (std::f64::consts::TAU * turns.fract()).sin() as f32);
        }
        let packet = self.encoder.encode(&stereo).expect("Opus");
        MusicFrame::new(packet.to_vec()).expect("frame of 20 ms")
    }
}

/// The program, let in by the server.
pub(super) struct Program {
    ws: WebSocketStream<TlsStream<TcpStream>>,
    pieces: HashMap<StreamId, Piece>,
}

impl Program {
    /// Connects and proves the key.
    pub(super) async fn connect(port: u16) -> Self {
        let tcp = TcpStream::connect(("127.0.0.1", port)).await.expect("TCP");
        tcp.set_nodelay(true).expect("TCP");
        let (config, _) = crate::tls::client_config(None).expect("TLS");
        let name = ServerName::try_from("127.0.0.1").expect("name");
        let connector = TlsConnector::from(Arc::new(config));
        let tls = connector.connect(name, tcp).await.expect("TLS");
        let shown = tls.get_ref().1.peer_certificates().expect("certificate");
        let certificate = Sha256::digest(&shown[0]).into();
        let url = format!("wss://127.0.0.1:{port}{COMPANION_PATH}");
        let opened = tokio_tungstenite::client_async(url, tls).await;
        let mut program = Self {
            ws: opened.expect("WebSocket").0,
            pieces: HashMap::new(),
        };
        program.enter(&certificate).await;
        program
    }

    async fn enter(&mut self, certificate: &[u8; 32]) {
        let Some(ToCompanion::Hello { challenge, .. }) = self.next().await else {
            panic!("hello expected");
        };
        let version = CompanionVersion::new("0.14.0").expect("version");
        let payload = companion_auth_payload(&challenge, certificate, PROTOCOL_VERSION, &version);
        let auth = CompanionAuth {
            protocol_version: PROTOCOL_VERSION,
            public_key: public_key(),
            signature: Signature::from_bytes(key().sign(&payload).to_bytes()),
            version: version.clone(),
        };
        self.send(&FromCompanion::Auth(auth)).await;
        assert_eq!(self.next().await, Some(ToCompanion::Accepted));
        let health = CompanionHealth::Ready { yt_dlp: version };
        self.send(&FromCompanion::Status(health)).await;
    }

    /// Answers everything until the server leaves. The end of the identifier
    /// of a video is its tone, in hertz.
    pub(super) async fn serve(mut self) {
        let seconds = u64::from(PIECE_SECONDS);
        let duration_ms = PlaybackDuration::new(seconds * 1_000).expect("duration");
        while let Some(message) = self.next().await {
            match message {
                ToCompanion::Describe {
                    request_id,
                    video_id,
                } => {
                    let described = FromCompanion::Described {
                        request_id,
                        title: SourceText::new(video_id.as_str()).expect("title"),
                        duration_ms,
                    };
                    self.send(&described).await;
                }
                ToCompanion::Open { stream, video_id } => {
                    let (_, hertz) = video_id.as_str().split_at(7);
                    let piece = Piece {
                        hertz: hertz.parse().expect("tone"),
                        encoder: ShareAudioEncoder::new().expect("Opus"),
                    };
                    self.pieces.insert(stream, piece);
                    let opened = FromCompanion::Opened {
                        stream,
                        duration_ms,
                    };
                    self.send(&opened).await;
                }
                ToCompanion::Read {
                    stream,
                    from,
                    count,
                } => {
                    if let Some(piece) = self.pieces.get_mut(&stream) {
                        let ranks = from.get()..from.get() + count.get();
                        let frames = ranks.map(|rank| piece.frame(rank)).collect();
                        self.send_block(stream, from, frames).await;
                    }
                }
                ToCompanion::Close { stream } => {
                    self.pieces.remove(&stream);
                }
                other => panic!("{other:?}"),
            }
        }
    }

    async fn send_block(
        &mut self,
        stream: StreamId,
        from: MusicFrameIndex,
        frames: Vec<MusicFrame>,
    ) {
        let block = MusicBlock::new(stream, from, frames).expect("block");
        let message = Message::binary(block.encode());
        self.ws.send(message).await.expect("block sent");
    }

    async fn send(&mut self, message: &FromCompanion) {
        let text = serde_json::to_string(message).expect("JSON");
        let sent = self.ws.send(Message::text(text)).await;
        sent.expect("message sent");
    }

    /// Next message; `None`: the server left.
    async fn next(&mut self) -> Option<ToCompanion> {
        loop {
            match self.ws.next().await? {
                Ok(Message::Text(text)) => {
                    return Some(serde_json::from_str(&text).expect("message of the server"));
                }
                Ok(Message::Close(_)) | Err(_) => return None,
                Ok(_) => {}
            }
        }
    }
}
