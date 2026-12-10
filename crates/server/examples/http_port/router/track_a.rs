//! T76 PROTOTYPE, track A: `hyper` 1.x serves HTTP/1.1 on the TLS stream; a
//! WebSocket upgrade is answered `101` by us and the upgraded stream handed to
//! `tokio-tungstenite` through `hyper::upgrade`. Keep-alive on.

use std::sync::{Arc, Mutex};

use futures_util::stream;
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt, Empty, StreamBody};
use hyper::body::{Bytes, Frame, Incoming};
use hyper::header::{self, HeaderValue};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::upgrade::OnUpgrade;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::io::AsyncReadExt;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::Role;

use super::files::{OpenError, Upload, open_file};
use super::{
    Admission, BadToken, BoxedIo, CHUNK, Grant, MAX_HEAD_BYTES, Refusal, Routed, Settings, Target,
    authorize, target,
};

type Body = UnsyncBoxBody<Bytes, std::io::Error>;

/// Routes one connection.
pub(super) async fn route(
    io: BoxedIo,
    settings: Arc<Settings>,
    admission: Admission,
    on_bad_token: BadToken,
) -> Routed {
    let slot: Arc<Mutex<Option<OnUpgrade>>> = Arc::default();
    let service = {
        let (settings, slot) = (Arc::clone(&settings), Arc::clone(&slot));
        service_fn(move |request| {
            let (settings, slot, on_bad_token) = (
                Arc::clone(&settings),
                Arc::clone(&slot),
                Arc::clone(&on_bad_token),
            );
            async move { handle(request, settings, slot, admission, on_bad_token).await }
        })
    };
    let connection = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(settings.header_timeout)
        // The read buffer bounds the head; hyper answers 431 beyond.
        // `DISVOICE_PROTO_MAX_BUF` (bytes) is for the throughput experiment.
        .max_buf_size(
            std::env::var("DISVOICE_PROTO_MAX_BUF")
                .ok()
                .and_then(|value| value.parse().ok())
                .unwrap_or(MAX_HEAD_BYTES),
        )
        .max_headers(32)
        .serve_connection(TokioIo::new(io), service)
        .with_upgrades();
    if let Err(error) = connection.await {
        tracing::debug!("t76: http connection ended: {error}");
    }
    let pending = slot.lock().ok().and_then(|mut slot| slot.take());
    let Some(pending) = pending else {
        return Routed::Http;
    };
    let Ok(Ok(upgraded)) = tokio::time::timeout(settings.header_timeout, pending).await else {
        return Routed::Http;
    };
    let io: BoxedIo = Box::new(TokioIo::new(upgraded));
    let ws = WebSocketStream::from_raw_socket(io, Role::Server, Some(settings.ws_config)).await;
    Routed::WebSocket(ws)
}

fn empty(status: StatusCode) -> Response<Body> {
    let mut response = Response::new(Empty::new().map_err(|never| match never {}).boxed_unsync());
    *response.status_mut() = status;
    response
}

fn refused(refusal: Refusal) -> Response<Body> {
    let status = StatusCode::from_u16(refusal.status()).unwrap_or(StatusCode::BAD_REQUEST);
    let mut response = empty(status);
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from_static("0"));
    // A refused request may be followed by its unread body: close.
    headers.insert(header::CONNECTION, HeaderValue::from_static("close"));
    response
}

fn header_has(request: &Request<Incoming>, name: header::HeaderName, token: &str) -> bool {
    request.headers().get_all(name).iter().any(|value| {
        value
            .as_bytes()
            .split(|b| *b == b',')
            .any(|part| part.trim_ascii().eq_ignore_ascii_case(token.as_bytes()))
    })
}

/// Answers `101` and keeps the pending upgrade for after the connection.
fn upgrade(mut request: Request<Incoming>, slot: &Mutex<Option<OnUpgrade>>) -> Response<Body> {
    let key = request.headers().get(header::SEC_WEBSOCKET_KEY).cloned();
    let version_ok = request
        .headers()
        .get(header::SEC_WEBSOCKET_VERSION)
        .is_some_and(|value| value == "13");
    let (Some(key), true, true) = (key, version_ok, request.method() == hyper::Method::GET) else {
        return refused(Refusal::BadRequest);
    };
    let pending = hyper::upgrade::on(&mut request);
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(pending);
    }
    let mut response = empty(StatusCode::SWITCHING_PROTOCOLS);
    let headers = response.headers_mut();
    headers.insert(header::CONNECTION, HeaderValue::from_static("Upgrade"));
    headers.insert(header::UPGRADE, HeaderValue::from_static("websocket"));
    if let Ok(accept) = HeaderValue::from_str(&derive_accept_key(key.as_bytes())) {
        headers.insert(header::SEC_WEBSOCKET_ACCEPT, accept);
    }
    response
}

async fn handle(
    request: Request<Incoming>,
    settings: Arc<Settings>,
    slot: Arc<Mutex<Option<OnUpgrade>>>,
    admission: Admission,
    on_bad_token: BadToken,
) -> Result<Response<Body>, std::io::Error> {
    if header_has(&request, header::UPGRADE, "websocket")
        && header_has(&request, header::CONNECTION, "upgrade")
    {
        return Ok(upgrade(request, &slot));
    }
    if admission == Admission::Blocked {
        return Ok(refused(Refusal::TooManyRequests));
    }
    let route = match target(request.method().as_str(), request.uri().path()) {
        Ok(route) => route,
        Err(refusal) => return Ok(refused(refusal)),
    };
    let authorization = request
        .headers()
        .get(header::AUTHORIZATION)
        .map(HeaderValue::as_bytes);
    let grant = match authorize(&settings, authorization, &on_bad_token) {
        Ok(grant) => grant,
        Err(refusal) => return Ok(refused(refusal)),
    };
    match route {
        Target::Upload(id) => upload(request, &settings, grant, id).await,
        Target::File(id) => Ok(download(&settings, grant, id).await),
    }
}

/// `Err`: hyper closes the connection without an answer.
async fn upload(
    request: Request<Incoming>,
    settings: &Settings,
    mut grant: Grant,
    id: u64,
) -> Result<Response<Body>, std::io::Error> {
    // hyper has already refused a repeated or unreadable Content-Length (400)
    // and removed it when Transfer-Encoding is present.
    let length = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok()?.parse::<u64>().ok());
    let Some(length) = length else {
        return Ok(refused(Refusal::LengthRequired));
    };
    let Some(expected) = settings.announced(id).await else {
        return Ok(refused(Refusal::NotFound));
    };
    if length != expected {
        return Ok(refused(Refusal::PayloadTooLarge));
    }
    let mut upload = match Upload::create(settings, id, expected).await {
        Ok(upload) => upload,
        Err(OpenError::Exists) => return Ok(refused(Refusal::Conflict)),
        Err(OpenError::Io(error)) => return Err(error),
    };
    let mut body = request.into_body();
    loop {
        let frame = tokio::select! {
            frame = tokio::time::timeout(settings.body_timeout, body.frame()) => frame,
            _ = grant.closed.changed() => return Err(std::io::Error::other("session closed")),
        };
        match frame {
            Err(_) => return Err(std::io::Error::other("body silent")),
            Ok(None) => break,
            Ok(Some(Err(error))) => return Err(std::io::Error::other(error)),
            Ok(Some(Ok(frame))) => {
                if let Ok(data) = frame.into_data() {
                    upload.write(&data).await?;
                }
            }
        }
    }
    upload.finish().await?;
    Ok(empty(StatusCode::NO_CONTENT))
}

async fn download(settings: &Settings, grant: Grant, id: u64) -> Response<Body> {
    let Some((file, length)) = open_file(settings, id).await else {
        return refused(Refusal::NotFound);
    };
    let chunks = stream::unfold((file, grant), |(mut file, grant)| async move {
        if grant.closed.has_changed().is_err() {
            return Some((Err(std::io::Error::other("session closed")), (file, grant)));
        }
        let mut buffer = vec![0; CHUNK];
        match file.read(&mut buffer).await {
            Ok(0) => None,
            Ok(read) => {
                buffer.truncate(read);
                Some((Ok(Frame::data(Bytes::from(buffer))), (file, grant)))
            }
            Err(error) => Some((Err(error), (file, grant))),
        }
    });
    let mut response = Response::new(StreamBody::new(chunks).boxed_unsync());
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(length));
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}
