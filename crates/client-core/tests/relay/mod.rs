//! A relay between a real client and a real server, which changes what they
//! say: to the client the server is then of another version, or its news are
//! late. It shows the certificate of the server, which the client signs for.

#![allow(dead_code)]

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use futures_util::{SinkExt, StreamExt};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;
use tokio_tungstenite::tungstenite::Message;

use crate::other_version::acceptor;
use crate::raw_common::tls;

/// What becomes of a frame; `None`: it is lost.
type Change = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// A frame that goes as it is.
pub fn same(frame: &str) -> Option<String> {
    Some(frame.to_owned())
}

/// The relay, for as long as the test lasts.
pub struct Relay {
    /// Where the client connects.
    pub port: u16,
    accepted: Arc<AtomicUsize>,
}

impl Relay {
    /// Relays to the server at `port`, whose data folder is `data`.
    pub async fn start(
        (data, port): (&Path, u16),
        to_client: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
        to_server: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        let certificate = CertificateDer::from_pem_file(data.join("cert.pem")).unwrap();
        let key = PrivateKeyDer::from_pem_file(data.join("key.pem")).unwrap();
        let acceptor = acceptor(certificate, key);
        let changes: (Change, Change) = (Arc::new(to_client), Arc::new(to_server));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let relay = Self {
            port: listener.local_addr().unwrap().port(),
            accepted: Arc::default(),
        };
        let accepted = Arc::clone(&relay.accepted);
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                accepted.fetch_add(1, Ordering::SeqCst);
                tokio::spawn(talk(acceptor.clone(), tcp, port, changes.clone()));
            }
        });
        relay
    }

    /// Connections the client opened so far: one, if it never reconnected.
    pub fn connections(&self) -> usize {
        self.accepted.load(Ordering::SeqCst)
    }
}

/// One connection of the client, until either side closes.
async fn talk(acceptor: TlsAcceptor, tcp: TcpStream, port: u16, changes: (Change, Change)) {
    let (to_client, to_server) = changes;
    let client = acceptor.accept(tcp).await.unwrap();
    let client = tokio_tungstenite::accept_async(client).await.unwrap();
    let server = tls(([127, 0, 0, 1], port).into()).await;
    let url = format!("wss://127.0.0.1:{port}/");
    let (server, _) = tokio_tungstenite::client_async(url, server).await.unwrap();
    let (mut client_out, mut client_in) = client.split();
    let (mut server_out, mut server_in) = server.split();
    loop {
        let sent = tokio::select! {
            Some(Ok(frame)) = client_in.next() => match changed(frame, &to_server) {
                Some(frame) => server_out.send(frame).await,
                None => Ok(()),
            },
            Some(Ok(frame)) = server_in.next() => match changed(frame, &to_client) {
                Some(frame) => client_out.send(frame).await,
                None => Ok(()),
            },
            else => return,
        };
        if sent.is_err() {
            return;
        }
    }
}

/// The frame to pass on: each side answers the pings it gets by itself.
fn changed(frame: Message, change: &Change) -> Option<Message> {
    match frame {
        Message::Text(text) => change(text.as_str()).map(Message::text),
        Message::Close(_) => Some(frame),
        _ => None,
    }
}
