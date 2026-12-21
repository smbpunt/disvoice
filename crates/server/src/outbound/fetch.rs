//! One HTTP/1.1 request on `hyper`: one connection per request, opened on a
//! checked address, never kept for another request (F406, F407).

use http_body_util::Empty;
use hyper::body::{Bytes, Incoming};
use hyper::header::{ACCEPT, ACCEPT_ENCODING, HOST, USER_AGENT};
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use rustls::pki_types::ServerName;
use tokio::task::JoinHandle;

use super::Outbound;
use super::address::VerifiedAddress;
use super::connect::Socket;
use super::error::OutboundError;
use super::target::{Scheme, Target, TargetHost};

/// Bound of the headers of a response (F409), and of `hyper`'s buffer.
const HEAD_LIMIT: usize = 16 * 1024;

/// `User-Agent` of every request (F406).
const AGENT: &str = concat!("Disvoice/", env!("CARGO_PKG_VERSION"));

/// `Accept` of every request: pages, images and the JSON of an oEmbed.
const ACCEPTED: &str = "text/html,application/xhtml+xml,application/json,\
                        image/png,image/jpeg,image/webp,image/gif;q=0.9,*/*;q=0.5";

/// The task that drives a connection; dropping it closes the connection.
pub(super) struct ConnectionTask(JoinHandle<()>);

impl Drop for ConnectionTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Head of a response, its body still unread, and its connection.
pub(super) struct Reply {
    pub(super) response: Response<Incoming>,
    pub(super) connection: ConnectionTask,
    pub(super) address: VerifiedAddress,
}

/// Sends the request of `target` to the first of `addresses` that accepts
/// a connection. The deadline is the caller's.
pub(super) async fn request(
    outbound: &Outbound,
    target: &Target,
    addresses: &[VerifiedAddress],
) -> Result<Reply, OutboundError> {
    let (socket, address) = connect_first(outbound, addresses).await?;
    let socket = match target.scheme() {
        Scheme::Https => {
            let name = server_name(target.host())?;
            let stream = outbound
                .tls
                .connect(name, socket)
                .await
                .map_err(|_| OutboundError::Tls)?;
            Box::new(stream) as Box<dyn Socket>
        }
        Scheme::Http => socket,
    };
    let (mut sender, driver) = hyper::client::conn::http1::Builder::new()
        .max_buf_size(HEAD_LIMIT)
        .handshake::<_, Empty<Bytes>>(TokioIo::new(socket))
        .await
        .map_err(|_| OutboundError::Protocol)?;
    let connection = ConnectionTask(tokio::spawn(async move {
        // Its error comes back through the response or the body.
        let _ = driver.await;
    }));
    let request = Request::get(target.path_and_query())
        .header(HOST, target.host_header())
        .header(USER_AGENT, AGENT)
        .header(ACCEPT, ACCEPTED)
        .header(ACCEPT_ENCODING, "gzip")
        .body(Empty::new())
        .map_err(|_| OutboundError::Protocol)?;
    let response = sender
        .send_request(request)
        .await
        .map_err(|_| OutboundError::Protocol)?;
    Ok(Reply {
        response,
        connection,
        address,
    })
}

async fn connect_first(
    outbound: &Outbound,
    addresses: &[VerifiedAddress],
) -> Result<(Box<dyn Socket>, VerifiedAddress), OutboundError> {
    for &address in addresses {
        if let Ok(socket) = outbound.connector.connect(address).await {
            return Ok((socket, address));
        }
    }
    Err(OutboundError::Connection)
}

/// Name checked by the certificate: the host name, or the address of a
/// link written with one.
fn server_name(host: &TargetHost) -> Result<ServerName<'static>, OutboundError> {
    match host {
        TargetHost::Name(name) => {
            ServerName::try_from(name.clone()).map_err(|_| OutboundError::Tls)
        }
        TargetHost::Address(address) => Ok(ServerName::IpAddress((*address).into())),
    }
}
