//! The fake music program: it opens the same connection as the real one,
//! proves its key, then answers at once everything it is asked, with a playlist
//! that does not exist and sound made on the spot.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, bail};
use disvoice_client_core::ServerAddress;
use disvoice_protocol::companion::{
    CompanionAuth, CompanionFailure, CompanionHealth, CompanionVersion, FromCompanion, ListedVideo,
    ListedVideos, MusicFrameIndex, SourceText, StreamId, ToCompanion, companion_auth_payload,
};
use disvoice_protocol::{
    COMPANION_PATH, PLAYBACK_PAGE_SIZE, PROTOCOL_VERSION, PlaybackDuration, RequestId, Signature,
    VideoId,
};
use futures_util::{SinkExt, StreamExt};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;

use super::key::MusicKey;
use super::sound;

/// Between two signs of life, as the real one.
const SIGN: Duration = Duration::from_secs(10);

/// Entries of the playlist; the server takes 100 for each person.
const PLAYLIST: u32 = 200;

/// What begins the identifiers of the videos; their number follows.
const VIDEO: &str = "charge";

/// Frames of a second.
const FRAMES: u32 = 50;

/// The program, let in by the server.
pub(super) struct Program {
    ws: WebSocketStream<TlsStream<TcpStream>>,
    piece_seconds: u32,
    /// Number of the video of each open piece.
    open: HashMap<StreamId, u32>,
}

impl Program {
    /// Connects and proves the key; pieces of `piece_seconds`.
    pub(super) async fn connect(
        address: &ServerAddress,
        key: &MusicKey,
        piece_seconds: u32,
    ) -> anyhow::Result<Self> {
        let tls = tls(address).await?;
        let (_, session) = tls.get_ref();
        let shown = session.peer_certificates().and_then(<[_]>::first);
        let certificate = Sha256::digest(shown.context("no certificate")?).into();
        let url = format!("wss://{address}{COMPANION_PATH}");
        let (ws, _) = tokio_tungstenite::client_async(url, tls).await?;
        let mut program = Self {
            ws,
            piece_seconds,
            open: HashMap::new(),
        };
        program.enter(key, &certificate).await?;
        Ok(program)
    }

    async fn enter(&mut self, key: &MusicKey, certificate: &[u8; 32]) -> anyhow::Result<()> {
        let Some(ToCompanion::Hello { challenge, .. }) = self.next().await? else {
            bail!("hello expected");
        };
        let version = CompanionVersion::new(env!("CARGO_PKG_VERSION"))?;
        let payload = companion_auth_payload(&challenge, certificate, PROTOCOL_VERSION, &version);
        let auth = CompanionAuth {
            protocol_version: PROTOCOL_VERSION,
            public_key: key.public(),
            signature: Signature::from_bytes(key.sign(&payload).to_bytes()),
            version: version.clone(),
        };
        self.send(&FromCompanion::Auth(auth)).await?;
        match self.next().await? {
            Some(ToCompanion::Accepted) => {}
            other => bail!("not let in: {other:?}"),
        }
        let health = CompanionHealth::Ready { yt_dlp: version };
        self.send(&FromCompanion::Status(health)).await
    }

    /// Answers everything until the server leaves, which is an error.
    pub(super) async fn serve(mut self) -> anyhow::Result<()> {
        let mut signs = tokio::time::interval(SIGN);
        loop {
            tokio::select! {
                message = self.next() => {
                    let message = message?.context("the server closed the connection")?;
                    self.answer(message).await?;
                }
                _ = signs.tick() => self.ws.send(Message::Ping(Vec::new().into())).await?,
            }
        }
    }

    async fn answer(&mut self, message: ToCompanion) -> anyhow::Result<()> {
        match message {
            ToCompanion::List { request_id, .. } => self.list(request_id).await,
            ToCompanion::Open { stream, video_id } => {
                let number = video_id.as_str().trim_start_matches(VIDEO).parse()?;
                self.open.insert(stream, number);
                let duration_ms = self.duration()?;
                self.send(&FromCompanion::Opened {
                    stream,
                    duration_ms,
                })
                .await
            }
            ToCompanion::Read {
                stream,
                from,
                count,
            } => {
                let from = u32::try_from(from.get())?;
                let to = from + u32::try_from(count.get())?;
                self.read(stream, (from, to)).await
            }
            ToCompanion::Close { stream } => {
                self.open.remove(&stream);
                Ok(())
            }
            ToCompanion::Describe { request_id, .. } | ToCompanion::Search { request_id, .. } => {
                let reason = CompanionFailure::NotFound;
                self.send(&FromCompanion::Failed { request_id, reason })
                    .await
            }
            ToCompanion::Hello { .. }
            | ToCompanion::Accepted
            | ToCompanion::Replaced
            | ToCompanion::Refused { .. } => bail!("unexpected: {message:?}"),
        }
    }

    /// The playlist, by pages.
    async fn list(&mut self, request_id: RequestId) -> anyhow::Result<()> {
        let page = u32::try_from(PLAYBACK_PAGE_SIZE)?;
        for first in (0..PLAYLIST).step_by(PLAYBACK_PAGE_SIZE) {
            let videos = (first..PLAYLIST.min(first + page)).map(|number| {
                Ok(ListedVideo {
                    video_id: VideoId::new(format!("{VIDEO}{number:05}"))?,
                    title: SourceText::new(format!("Morceau {number}"))?,
                    duration_ms: Some(self.duration()?),
                })
            });
            let videos = videos.collect::<anyhow::Result<Vec<_>>>()?;
            let part = FromCompanion::Listed {
                request_id,
                title: None,
                videos: ListedVideos::new(videos)?,
                total: PLAYLIST,
                last: first + page >= PLAYLIST,
            };
            self.send(&part).await?;
        }
        Ok(())
    }

    /// These frames, cut at the end of the piece.
    async fn read(&mut self, stream: StreamId, (from, to): (u32, u32)) -> anyhow::Result<()> {
        // Closed meanwhile.
        let Some(piece) = self.open.get(&stream).copied() else {
            return Ok(());
        };
        let length = self.piece_seconds * FRAMES;
        if from < length {
            let block = sound::block(stream, piece, (from, to.min(length)))?;
            self.ws.send(Message::binary(block)).await?;
        }
        if to >= length {
            let frames = MusicFrameIndex::new(length.into())?;
            self.send(&FromCompanion::End { stream, frames }).await?;
        }
        Ok(())
    }

    fn duration(&self) -> anyhow::Result<PlaybackDuration> {
        Ok(PlaybackDuration::new(u64::from(self.piece_seconds) * 1000)?)
    }

    async fn send(&mut self, message: &FromCompanion) -> anyhow::Result<()> {
        let text = serde_json::to_string(message)?;
        Ok(self.ws.send(Message::text(text)).await?)
    }

    /// Next message; `None`: connection closed. Can be abandoned without
    /// losing any.
    async fn next(&mut self) -> anyhow::Result<Option<ToCompanion>> {
        loop {
            match self.ws.next().await.transpose()? {
                Some(Message::Text(text)) => return Ok(Some(serde_json::from_str(&text)?)),
                Some(Message::Close(_)) | None => return Ok(None),
                Some(_) => {}
            }
        }
    }
}

/// TLS connection, whatever the certificate: the proof of the key covers the
/// one that is shown, and this program has nothing to hide.
async fn tls(address: &ServerAddress) -> anyhow::Result<TlsStream<TcpStream>> {
    let tcp = TcpStream::connect(address.to_string()).await?;
    tcp.set_nodelay(true)?;
    let name = ServerName::from(tcp.peer_addr()?.ip());
    let provider = rustls::crypto::ring::default_provider();
    let algorithms = provider.signature_verification_algorithms;
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AnyCertificate(algorithms)))
        .with_no_client_auth();
    let connector = TlsConnector::from(Arc::new(config));
    Ok(connector.connect(name, tcp).await?)
}

/// Accepts any certificate; the signatures of the handshake stay verified.
#[derive(Debug)]
struct AnyCertificate(WebPkiSupportedAlgorithms);

impl ServerCertVerifier for AnyCertificate {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, dss, &self.0)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.0)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.supported_schemes()
    }
}
