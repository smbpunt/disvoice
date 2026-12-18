//! TCP connection to a server, for the WebSocket and the file transfers:
//! small messages leave at once (`TCP_NODELAY`), instead of waiting for the
//! acknowledgement of the previous ones (Nagle's algorithm).

use std::io;

use tokio::net::TcpStream;

/// Connects to `host:port`, without Nagle's delay; failing to turn it off
/// is logged and does not prevent the connection.
pub(crate) async fn connect(host: &str, port: u16) -> io::Result<TcpStream> {
    let stream = TcpStream::connect((host, port)).await?;
    if let Err(error) = stream.set_nodelay(true) {
        tracing::warn!("TCP_NODELAY not set for {host}:{port}: {error}");
    }
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_connection_sends_without_delay() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let stream = connect("127.0.0.1", port).await.unwrap();
        assert!(stream.nodelay().unwrap());
    }
}
