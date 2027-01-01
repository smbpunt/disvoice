//! Tools for the file tests: a raw session that knows its file token, and a
//! hand-written HTTP/1.1 client on the same TLS port, to send what a real
//! client never would (no length, a head too long, a silent body).

#![allow(dead_code)]

use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;

use disvoice_protocol::{
    BeginUpload, BlockedIds, ChannelId, ChatMessage, ClientMessage, DirectPolicy, ErrorCode,
    FileId, FileIds, FileName, FileRequest, FileSize, FileToken, ImageFormat, Impact, MessageBody,
    MessageId, Nickname, OutgoingContent, PixelSize, ServerMessage, ServerSnapshot, Status,
    ThumbnailSize, UploadContent, UploadId, UploadIds, UploadSpec, UploadTarget, UserId, Welcome,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::common::Client;
use crate::common::settings::agreeing;
use crate::raw_common::{Raw, Received, tls};

/// Wait for a whole HTTP response; beyond the 30 s of a silent body.
const HTTP_TIMEOUT: Duration = Duration::from_secs(45);

/// Raw session, logged in, with its file token.
pub struct Session {
    pub raw: Raw,
    pub token: FileToken,
    pub user_id: UserId,
    /// Nickname given by `welcome` (F279).
    pub nickname: Nickname,
    pub server: ServerSnapshot,
    /// Policy of direct messages and members blocked, of `welcome` (F335,
    /// F339).
    pub direct_policy: DirectPolicy,
    pub blocked: BlockedIds,
    next_request: u32,
}

impl Session {
    /// Logs `client` in as `nickname` and keeps its `welcome`.
    pub async fn open(server: SocketAddr, client: &Client, nickname: &str) -> Self {
        Self::open_as(server, client, nickname, Status::Online).await
    }

    /// Same, the session opened with `status` (F287).
    pub async fn open_as(
        server: SocketAddr,
        client: &Client,
        nickname: &str,
        status: Status,
    ) -> Self {
        Self::open_framed(server, client, nickname, status).await.0
    }

    /// Same, with the `welcome` frame as the server sent it.
    pub async fn open_framed(
        server: SocketAddr,
        client: &Client,
        nickname: &str,
        status: Status,
    ) -> (Self, String) {
        let mut raw = Raw::open(server).await;
        raw.auth_as(&client.identity, nickname, status).await;
        let frame = raw
            .receive_frame()
            .await
            .expect("welcome, not a closed connection");
        let message: ServerMessage = serde_json::from_str(&frame).expect("server frame");
        let session = Self::welcomed(raw, message);
        (session, frame)
    }

    /// The session of `raw`, which just received `message`, its `welcome`.
    fn welcomed(raw: Raw, message: ServerMessage) -> Self {
        let ServerMessage::Welcome(Welcome {
            user_id,
            nickname,
            server,
            file_token,
            direct_policy,
            blocked,
            ..
        }) = message
        else {
            panic!("welcome expected, got {message:?}");
        };
        Self {
            raw,
            token: file_token,
            user_id,
            nickname,
            server,
            direct_policy,
            blocked,
            next_request: 10,
        }
    }

    /// Channel of this name in the `welcome`.
    pub fn channel(&self, name: &str) -> ChannelId {
        let mut channels = self.server.channels.iter();
        let found = channels.find(|channel| channel.name.as_str() == name);
        found.unwrap_or_else(|| panic!("channel {name} missing")).id
    }

    /// Sends a request and waits for its answer; also returns the messages
    /// received before it.
    pub async fn ask(
        &mut self,
        message: ClientMessage,
    ) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
        self.next_request += 1;
        let id = self.next_request;
        self.raw.send(id, message).await;
        let mut before = Vec::new();
        loop {
            let message = self.next().await;
            match message {
                ServerMessage::Ack { request_id } if request_id.0 == id => return (Ok(()), before),
                ServerMessage::Error {
                    request_id: Some(request_id),
                    error,
                } if request_id.0 == id => return (Err(error), before),
                other => before.push(other),
            }
        }
    }

    /// Asks for something that the server first says the effect of, then agrees
    /// to exactly that; what it was (F596, F609, F614).
    pub async fn agree(&mut self, request: ClientMessage) -> Impact {
        let asked = self.ask(request.clone()).await.0;
        let Err(ErrorCode::ConfirmationRequired { impact }) = asked else {
            panic!("{request:?}: {asked:?}");
        };
        let agreed = agreeing(request, impact.id);
        let answer = self.ask(agreed.clone()).await.0;
        assert_eq!(answer, Ok(()), "{agreed:?}");
        *impact
    }

    /// Next message of the server.
    pub async fn next(&mut self) -> ServerMessage {
        match self.raw.receive().await {
            Received::Message(message) => *message,
            Received::Closed => panic!("message expected, connection closed"),
        }
    }

    /// Next message that satisfies `wanted`, the others ignored.
    pub async fn wait_for<F: Fn(&ServerMessage) -> bool>(&mut self, wanted: F) -> ServerMessage {
        loop {
            let message = self.next().await;
            if wanted(&message) {
                return message;
            }
        }
    }

    /// `begin_upload` of a file; `upload_ready` follows the `ack`.
    pub async fn begin(
        &mut self,
        channel_id: ChannelId,
        file: UploadSpec,
    ) -> Result<UploadId, ErrorCode> {
        let target = UploadTarget::Channel { channel_id };
        let request = FileRequest::BeginUpload(BeginUpload::new(target, file).unwrap());
        let id = self.next_request + 1;
        self.ask(ClientMessage::Files(request)).await.0?;
        let ready = self
            .wait_for(|message| matches!(message, ServerMessage::UploadReady { .. }))
            .await;
        let ServerMessage::UploadReady {
            request_id,
            upload_id,
        } = ready
        else {
            unreachable!()
        };
        assert_eq!(request_id.0, id, "upload_ready answers its request");
        Ok(upload_id)
    }

    /// Reserves then sends a file whole; returns its upload.
    pub async fn upload(
        &mut self,
        server: SocketAddr,
        channel: ChannelId,
        name: &str,
        bytes: &[u8],
    ) -> UploadId {
        let upload = self
            .begin(channel, file(name, bytes.len() as u64))
            .await
            .unwrap();
        let path = format!("/uploads/{upload}");
        assert_eq!(
            put(server, Some(&self.token), &path, bytes).await.status,
            204
        );
        upload
    }

    /// `send_message` with files; the created message, or the refusal.
    pub async fn send(
        &mut self,
        channel_id: ChannelId,
        text: Option<&str>,
        uploads: &[UploadId],
    ) -> Result<ChatMessage, ErrorCode> {
        let body = text.map(|text| MessageBody::new(text).unwrap());
        let attachments = UploadIds::new(uploads.to_vec()).unwrap();
        let content = OutgoingContent::new(body, attachments).unwrap();
        let request = ClientMessage::SendMessage {
            channel_id,
            content,
            reply_to: None,
        };
        let (result, _) = self.ask(request).await;
        result?;
        let created = self
            .wait_for(|message| matches!(message, ServerMessage::MessageCreated { .. }))
            .await;
        let ServerMessage::MessageCreated { message } = created else {
            unreachable!()
        };
        Ok(message)
    }

    /// `edit_message`; the edited message, or the refusal.
    pub async fn edit(
        &mut self,
        message_id: MessageId,
        text: Option<&str>,
        remove: &[FileId],
    ) -> Result<ChatMessage, ErrorCode> {
        let request = ClientMessage::EditMessage {
            message_id,
            body: text.map(|text| MessageBody::new(text).unwrap()),
            remove_attachments: FileIds::new(remove.to_vec()).unwrap(),
        };
        self.ask(request).await.0?;
        let edited = self
            .wait_for(|message| matches!(message, ServerMessage::MessageEdited { .. }))
            .await;
        let ServerMessage::MessageEdited { message } = edited else {
            unreachable!()
        };
        Ok(message)
    }
}

/// An ordinary file of `size` bytes.
pub fn file(name: &str, size: u64) -> UploadSpec {
    UploadSpec {
        name: FileName::new(name).unwrap(),
        size: FileSize::new(size).unwrap(),
        content: UploadContent::File,
    }
}

/// An image of `size` bytes with a thumbnail of `thumbnail` bytes.
pub fn image(name: &str, size: u64, thumbnail: u64) -> UploadSpec {
    UploadSpec {
        name: FileName::new(name).unwrap(),
        size: FileSize::new(size).unwrap(),
        content: UploadContent::Image {
            format: ImageFormat::Png,
            width: PixelSize::new(640).unwrap(),
            height: PixelSize::new(480).unwrap(),
            thumbnail_size: ThumbnailSize::new(thumbnail).unwrap(),
        },
    }
}

/// HTTP response, read until the server closes.
#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub head: String,
    pub body: Vec<u8>,
}

impl Response {
    /// Value of a header, case ignored.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case(name).then(|| value.trim())
        })
    }
}

/// Sends `request` as is on a new TLS connection and reads the answer until
/// the server closes; status 0 if it closed without answering.
pub async fn exchange(server: SocketAddr, request: &[u8]) -> Response {
    send_then_read(server, request, false).await
}

/// Same, the client closing its side right after the request.
pub async fn exchange_closed(server: SocketAddr, request: &[u8]) -> Response {
    send_then_read(server, request, true).await
}

async fn send_then_read(server: SocketAddr, request: &[u8], close: bool) -> Response {
    let mut stream = tls(server).await;
    // The server may close before reading everything: its answer counts.
    let _ = stream.write_all(request).await;
    // TLS may keep the last bytes until flushed.
    let _ = stream.flush().await;
    if close {
        let _ = stream.shutdown().await;
    }
    let mut received = Vec::new();
    let reading = stream.read_to_end(&mut received);
    let _ = tokio::time::timeout(HTTP_TIMEOUT, reading)
        .await
        .expect("connection closed within the delay");
    parse(&received)
}

fn parse(received: &[u8]) -> Response {
    let Some(end) = received.windows(4).position(|window| window == b"\r\n\r\n") else {
        return Response {
            status: 0,
            head: String::new(),
            body: Vec::new(),
        };
    };
    let head = String::from_utf8_lossy(&received[..end]).into_owned();
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    Response {
        status,
        head,
        body: received[end + 4..].to_vec(),
    }
}

/// `Authorization` line of a token.
pub fn bearer(token: Option<&FileToken>) -> String {
    token.map_or(String::new(), |token| {
        format!("Authorization: Bearer {}\r\n", token.encode())
    })
}

/// `PUT` of `body` with its exact length.
pub async fn put(
    server: SocketAddr,
    token: Option<&FileToken>,
    path: &str,
    body: &[u8],
) -> Response {
    let head = format!(
        "PUT {path} HTTP/1.1\r\nHost: test\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n",
        bearer(token),
        body.len()
    );
    let mut request = head.into_bytes();
    request.extend_from_slice(body);
    exchange(server, &request).await
}

/// `GET` of a path.
pub async fn get(server: SocketAddr, token: Option<&FileToken>, path: &str) -> Response {
    let head = format!(
        "GET {path} HTTP/1.1\r\nHost: test\r\n{}Connection: close\r\n\r\n",
        bearer(token)
    );
    exchange(server, head.as_bytes()).await
}

/// Number of contents stored in the data folder (temporary ones excluded).
pub fn stored_files(data: &Path) -> usize {
    let Ok(shards) = std::fs::read_dir(data.join("files")) else {
        return 0;
    };
    shards
        .flatten()
        .filter(|shard| shard.file_name().len() == 2)
        .map(|shard| std::fs::read_dir(shard.path()).map_or(0, |files| files.count()))
        .sum()
}
