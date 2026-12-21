//! Opening of a connection, behind a trait: TCP in production, a fake
//! network in tests. A connector only ever receives a [`VerifiedAddress`].

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;

use super::address::VerifiedAddress;

/// A byte stream to a site.
pub trait Socket: AsyncRead + AsyncWrite + Unpin + Send {}

impl<T: AsyncRead + AsyncWrite + Unpin + Send> Socket for T {}

/// Future of a connection.
pub type ConnectFuture<'a> = Pin<Box<dyn Future<Output = io::Result<Box<dyn Socket>>> + Send + 'a>>;

/// Opens a connection to an address already checked by F405.
pub trait Connect: Send + Sync {
    /// Connection to `address`.
    fn connect(&self, address: VerifiedAddress) -> ConnectFuture<'_>;
}

/// The production connector: a direct TCP connection, never a proxy.
#[derive(Debug, Clone, Copy, Default)]
pub struct TcpConnector;

impl Connect for TcpConnector {
    fn connect(&self, address: VerifiedAddress) -> ConnectFuture<'_> {
        Box::pin(async move {
            let stream = open_tcp(address.socket_addr()).await?;
            Ok(Box::new(stream) as Box<dyn Socket>)
        })
    }
}

/// Direct TCP connection to `address`: no environment, no proxy.
pub(super) async fn open_tcp(address: SocketAddr) -> io::Result<TcpStream> {
    let stream = TcpStream::connect(address).await?;
    stream.set_nodelay(true)?;
    Ok(stream)
}
