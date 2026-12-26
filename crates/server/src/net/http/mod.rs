//! One TLS port for everything (F229): the first request of a connection is
//! read by `hyper`; a WebSocket upgrade opens the session, any other request
//! is a file request. The bytes of the files never go through the WebSocket.

mod access;
mod download;
mod response;
mod target;
mod upload;

use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use disvoice_protocol::COMPANION_PATH;
use hyper::body::Incoming;
use hyper::header::{self, HeaderValue};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::upgrade::OnUpgrade;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::Notify;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::Role;

use self::response::{Body, empty, refused};
use self::target::{Refusal, Target, target};
use super::Context;
use super::transport::{Ws, websocket_config};

/// Delay to read a request head; an idle connection closes after it too.
const HEAD_TIMEOUT: Duration = Duration::from_secs(10);
/// Largest request head: `431` beyond.
const MAX_HEAD_BYTES: usize = 8 * 1024;
/// Most headers in a request.
const MAX_HEADERS: usize = 32;

/// May the address make requests now?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Admission {
    /// Normal connection.
    Open,
    /// Address blocked by the per-IP limit: a WebSocket still opens, to
    /// receive `too_many_attempts`; a file request is answered `429`.
    Blocked,
}

/// What a connection became.
pub(crate) enum Routed {
    /// Upgraded to WebSocket: the session takes over.
    WebSocket(Box<Ws>, Endpoint),
    /// File requests served; the connection is closed.
    Http,
}

/// Who a WebSocket is for, from its path alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Endpoint {
    /// A member: any path but the next one.
    Member,
    /// The music program, on [`COMPANION_PATH`] (F545).
    Music,
}

/// Connection of one client, and what the requests need.
struct Connection {
    context: Arc<Context>,
    ip: IpAddr,
    admission: Admission,
    /// Upgrade accepted by the `101`, taken once the connection ends.
    upgrade: Mutex<Option<(OnUpgrade, Endpoint)>>,
    /// Closes the connection at once: a download stuck or orphaned.
    cut: Arc<Notify>,
}

/// Serves the requests of a connection after TLS until it closes or
/// upgrades to WebSocket.
pub(crate) async fn route<I>(
    io: I,
    context: Arc<Context>,
    ip: IpAddr,
    admission: Admission,
) -> Routed
where
    I: AsyncRead + AsyncWrite + Send + Unpin + 'static,
{
    let connection = Arc::new(Connection {
        context,
        ip,
        admission,
        upgrade: Mutex::new(None),
        cut: Arc::new(Notify::new()),
    });
    let service = {
        let connection = Arc::clone(&connection);
        service_fn(move |request| {
            let connection = Arc::clone(&connection);
            async move { handle(&connection, request).await }
        })
    };
    let served = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(HEAD_TIMEOUT)
        .max_buf_size(MAX_HEAD_BYTES)
        .max_headers(MAX_HEADERS)
        .serve_connection(TokioIo::new(io), service)
        .with_upgrades();
    tokio::select! {
        result = served => {
            if let Err(error) = result {
                tracing::debug!("connection of {ip} ended: {error}");
            }
        }
        // Dropping the connection drops the request being served with it.
        () = connection.cut.notified() => {
            tracing::debug!("connection of {ip} cut");
            return Routed::Http;
        }
    }
    upgraded(&connection).await
}

/// The WebSocket of the connection, if a `101` accepted an upgrade.
async fn upgraded(connection: &Connection) -> Routed {
    let pending = connection
        .upgrade
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    let Some((pending, endpoint)) = pending else {
        return Routed::Http;
    };
    let Ok(Ok(upgraded)) = tokio::time::timeout(HEAD_TIMEOUT, pending).await else {
        return Routed::Http;
    };
    let io = TokioIo::new(upgraded);
    let ws = WebSocketStream::from_raw_socket(io, Role::Server, Some(websocket_config())).await;
    Routed::WebSocket(Box::new(ws), endpoint)
}

/// Does header `name` list `token` (case ignored)?
fn lists(request: &Request<Incoming>, name: header::HeaderName, token: &str) -> bool {
    request.headers().get_all(name).iter().any(|value| {
        value
            .as_bytes()
            .split(|byte| *byte == b',')
            .any(|part| part.trim_ascii().eq_ignore_ascii_case(token.as_bytes()))
    })
}

/// Answers `101` and keeps the upgrade for when the connection ends.
fn upgrade(connection: &Connection, mut request: Request<Incoming>) -> Response<Body> {
    let key = request.headers().get(header::SEC_WEBSOCKET_KEY).cloned();
    let version = request.headers().get(header::SEC_WEBSOCKET_VERSION);
    let valid = version.is_some_and(|version| version == "13") && request.method() == Method::GET;
    let (Some(key), true) = (key, valid) else {
        return refused(Refusal::BadRequest);
    };
    let endpoint = match request.uri().path() {
        COMPANION_PATH => Endpoint::Music,
        _ => Endpoint::Member,
    };
    let pending = hyper::upgrade::on(&mut request);
    *connection
        .upgrade
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some((pending, endpoint));
    let mut response = empty(StatusCode::SWITCHING_PROTOCOLS);
    let headers = response.headers_mut();
    headers.remove(header::CONTENT_LENGTH);
    headers.insert(header::CONNECTION, HeaderValue::from_static("Upgrade"));
    headers.insert(header::UPGRADE, HeaderValue::from_static("websocket"));
    if let Ok(accept) = HeaderValue::from_str(&derive_accept_key(key.as_bytes())) {
        headers.insert(header::SEC_WEBSOCKET_ACCEPT, accept);
    }
    response
}

/// Handles one request.
async fn handle(
    connection: &Connection,
    request: Request<Incoming>,
) -> Result<Response<Body>, std::io::Error> {
    if lists(&request, header::UPGRADE, "websocket")
        && lists(&request, header::CONNECTION, "upgrade")
    {
        return Ok(upgrade(connection, request));
    }
    if connection.admission == Admission::Blocked {
        return Ok(refused(Refusal::TooManyRequests));
    }
    let route = match target(request.method().as_str(), request.uri().path()) {
        Ok(route) => route,
        Err(refusal) => return Ok(refused(refusal)),
    };
    let context = &connection.context;
    let grant = match access::authorize(context, request.headers(), connection.ip).await {
        Ok(grant) => grant,
        // A picture of a preview answers as an unknown one, token or not
        // (F428).
        Err(Refusal::Unauthorized) if matches!(route, Target::Preview(_)) => {
            return Ok(refused(Refusal::NotFound));
        }
        Err(refusal) => return Ok(refused(refusal)),
    };
    match route {
        Target::Upload(id, part) => upload::upload(context, request, grant, (id, part)).await,
        Target::File(id, part) => {
            let cut = Arc::clone(&connection.cut);
            download::download(context, grant, (id, part), cut).await
        }
        Target::Gif(id, part) => {
            let cut = Arc::clone(&connection.cut);
            download::gif(context, grant, (id, part), cut).await
        }
        Target::Avatar(id) => {
            let cut = Arc::clone(&connection.cut);
            download::avatar(context, grant, id, cut).await
        }
        Target::Preview(id) => {
            let cut = Arc::clone(&connection.cut);
            download::preview(context, grant, id, cut).await
        }
        Target::Theme(id) => {
            let cut = Arc::clone(&connection.cut);
            download::theme(context, grant, id, cut).await
        }
    }
}
