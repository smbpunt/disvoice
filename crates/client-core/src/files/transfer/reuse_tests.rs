//! The connections kept between two reads, against a scripted server that
//! answers several requests on each and counts them.

use std::sync::{Mutex, PoisonError};

use tokio::net::TcpStream;
use tokio_rustls::server::TlsStream;

use super::*;

/// What the server does with a request.
#[derive(Clone, Copy)]
enum Act {
    /// `200` with these bytes; the connection stays open.
    Answer(&'static [u8]),
    /// The same, then closes without having announced it.
    AnswerAndClose(&'static [u8]),
    /// `200` with the head and half of ten bytes, then nothing more.
    Half,
    /// This status, without a body; the connection stays open.
    Refuse(u16),
    /// Closes without an answer.
    Close,
}

/// Says what to do with request `.1` of connection `.0`, from 0.
type Script = fn(usize, usize) -> Act;

struct Scripted {
    address: SocketAddr,
    /// Requests read on each connection, in the order they opened.
    requests: Arc<Mutex<Vec<usize>>>,
}

impl Scripted {
    async fn start(data: &Path, script: Script) -> Self {
        let acceptor = acceptor(data);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let counted = Arc::clone(&requests);
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                let (acceptor, counted) = (acceptor.clone(), Arc::clone(&counted));
                tokio::spawn(async move {
                    // Another certificate expected: no connection to count.
                    if let Ok(tls) = acceptor.accept(tcp).await {
                        play(tls, script, &counted).await;
                    }
                });
            }
        });
        Self { address, requests }
    }

    fn requests(&self) -> Vec<usize> {
        let requests = self.requests.lock();
        requests.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

async fn play(mut tls: TlsStream<TcpStream>, script: Script, requests: &Mutex<Vec<usize>>) {
    let connection = {
        let mut requests = requests.lock().unwrap();
        requests.push(0);
        requests.len() - 1
    };
    for request in 0.. {
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let Ok(byte) = tls.read_u8().await else {
                return;
            };
            head.push(byte);
        }
        requests.lock().unwrap()[connection] += 1;
        let ok = |length: usize| format!("HTTP/1.1 200 OK\r\ncontent-length: {length}\r\n\r\n");
        let (head, body, close) = match script(connection, request) {
            Act::Answer(body) => (ok(body.len()), body, false),
            Act::AnswerAndClose(body) => (ok(body.len()), body, true),
            Act::Half => (ok(10), &b"pixel"[..], false),
            Act::Refuse(status) => (
                format!("HTTP/1.1 {status} No\r\ncontent-length: 0\r\n\r\n"),
                &b""[..],
                false,
            ),
            Act::Close => return,
        };
        tls.write_all(&[head.as_bytes(), body].concat())
            .await
            .unwrap();
        if close {
            return;
        }
    }
}

/// A transport, the scripted server and the access to it.
struct World {
    transport: HttpTransport,
    server: Scripted,
    at: FileAccess,
    hold: SessionHold,
    _data: tempfile::TempDir,
}

impl World {
    async fn new(script: Script) -> Self {
        let data = tempfile::tempdir().unwrap();
        // Only for its certificate.
        let (real, fingerprint) = pinned(data.path()).await;
        real.shutdown().await;
        let server = Scripted::start(data.path(), script).await;
        let hold = SessionHold::new();
        Self {
            transport: transport(),
            at: access(server.address, fingerprint, &hold),
            server,
            hold,
            _data: data,
        }
    }

    async fn ask(&self, at: &FileAccess) -> Result<Incoming, TransferError> {
        let file = Remote::File(FileId::new(1).unwrap());
        let asked = self.transport.thumbnail(at.clone(), file);
        tokio::time::timeout(WAIT, asked).await.unwrap()
    }

    /// Reads one picture whole.
    async fn read(&self) -> Result<Vec<u8>, TransferError> {
        whole(self.ask(&self.at).await?).await
    }

    fn kept(&self) -> usize {
        self.transport.reserve.len()
    }
}

async fn whole(mut incoming: Incoming) -> Result<Vec<u8>, TransferError> {
    let mut bytes = Vec::new();
    while let Some(piece) = incoming.pieces.next().await {
        bytes.extend_from_slice(&piece?);
    }
    Ok(bytes)
}

/// Lets the tasks that keep the reserve run.
async fn settle() {
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
}

#[tokio::test]
async fn reads_that_follow_each_other_share_one_connection() {
    let world = World::new(|_, request| {
        Act::Answer(match request {
            0 => b"first",
            _ => b"another",
        })
    })
    .await;
    assert_eq!(world.read().await.unwrap(), b"first");
    for _ in 0..4 {
        assert_eq!(world.read().await.unwrap(), b"another");
    }
    assert_eq!((world.server.requests(), world.kept()), (vec![5], 1));
}

/// As many connections as reads at once, never more than four kept.
#[tokio::test]
async fn at_most_four_connections_are_kept() {
    let world = World::new(|_, _| Act::Answer(b"pixels")).await;
    for _ in 0..2 {
        let four = tokio::join!(world.read(), world.read(), world.read(), world.read());
        for read in [four.0, four.1, four.2, four.3] {
            assert_eq!(read.unwrap(), b"pixels");
        }
        assert_eq!((world.server.requests().len(), world.kept()), (4, 4));
    }
    let mut six = Vec::new();
    for _ in 0..6 {
        six.push(world.ask(&world.at).await.unwrap());
    }
    for incoming in six {
        whole(incoming).await.unwrap();
    }
    assert_eq!((world.server.requests().len(), world.kept()), (6, 4));
}

/// Taken out of the reserve while it is read: a connection comes back only
/// with its last byte.
#[tokio::test]
async fn a_connection_comes_back_once_its_answer_is_read_whole() {
    let world = World::new(|_, _| Act::Answer(b"pixels")).await;
    let mut incoming = world.ask(&world.at).await.unwrap();
    assert_eq!(incoming.pieces.next().await.unwrap().unwrap(), "pixels");
    assert_eq!(world.kept(), 0);
    assert!(incoming.pieces.next().await.is_none());
    assert_eq!(world.kept(), 1);
}

#[tokio::test]
async fn a_read_cancelled_failed_or_refused_drops_its_connection() {
    // Cancelled in the middle.
    let world = World::new(|_, _| Act::Half).await;
    let mut incoming = world.ask(&world.at).await.unwrap();
    incoming.pieces.next().await.unwrap().unwrap();
    drop(incoming);
    assert_eq!(world.kept(), 0);
    // Stalled in the middle.
    assert!(world.read().await.is_err());
    assert_eq!(world.kept(), 0);
    // Refused, on a connection the server would keep.
    let world = World::new(|_, _| Act::Refuse(404)).await;
    let refused = world.read().await.unwrap_err();
    assert!(matches!(refused, TransferError::Refused(status) if status == StatusCode::NOT_FOUND));
    assert_eq!((world.server.requests(), world.kept()), (vec![1], 0));
}

/// The server closed the connection meanwhile, before the next read or
/// while it was asked: it goes to a new one, whose answer counts.
#[tokio::test]
async fn a_connection_found_closed_is_replaced_once() {
    let world = World::new(|_, _| Act::AnswerAndClose(b"pixels")).await;
    for _ in 0..3 {
        assert_eq!(world.read().await.unwrap(), b"pixels");
    }
    assert_eq!(world.server.requests(), [1, 1, 1]);
    let world = World::new(|connection, request| match (connection, request) {
        (0, 1) => Act::Close,
        _ => Act::Answer(b"pixels"),
    })
    .await;
    for _ in 0..3 {
        assert_eq!(world.read().await.unwrap(), b"pixels");
    }
    assert_eq!(world.server.requests(), [2, 2]);
}

/// A second connection that closes too is the answer: no third one. Nor is
/// a read asked twice that began on a new connection.
#[tokio::test]
async fn a_read_is_asked_again_once_at_most() {
    let world = World::new(|connection, request| match (connection, request) {
        (0, 0) => Act::Answer(b"pixels"),
        _ => Act::Close,
    })
    .await;
    world.read().await.unwrap();
    assert!(matches!(world.read().await, Err(TransferError::Network(_))));
    assert_eq!(world.server.requests(), [2, 1]);
    assert!(world.read().await.is_err());
    assert_eq!(world.server.requests(), [2, 1, 1]);
}

/// No free place on the server for a read that left at once on a kept
/// connection: asked again on a new one, once.
#[tokio::test]
async fn a_read_without_a_place_takes_a_new_connection() {
    let world = World::new(|connection, request| match (connection, request) {
        (0, 1) | (1, 1) | (2, _) => Act::Refuse(503),
        _ => Act::Answer(b"pixels"),
    })
    .await;
    for _ in 0..2 {
        assert_eq!(world.read().await.unwrap(), b"pixels");
    }
    assert_eq!(world.server.requests(), [2, 1]);
    let refused = world.read().await.unwrap_err();
    assert!(matches!(refused, TransferError::Refused(status) if status.as_u16() == 503));
    assert_eq!(world.server.requests(), [2, 2, 1]);
}

/// An upload opens its own connection, is never sent twice, and leaves
/// nothing in the reserve.
#[tokio::test]
async fn an_upload_has_its_own_connection_and_a_single_try() {
    let world = World::new(|connection, _| match connection {
        0 => Act::Answer(b"pixels"),
        _ => Act::Close,
    })
    .await;
    world.read().await.unwrap();
    let part = UploadPart::File(UploadId::new(1).unwrap());
    let content = Content::Memory(vec![1; 10].into());
    let sent = world
        .transport
        .upload(world.at.clone(), part, content, Progress::default())
        .await;
    assert!(matches!(sent, Err(TransferError::Network(_))), "{sent:?}");
    assert_eq!((world.server.requests(), world.kept()), (vec![1, 1], 1));
}

/// The same address under another certificate: its reads never go through a
/// connection of the first one, whose own goes on.
#[tokio::test]
async fn two_fingerprints_never_share_a_connection() {
    let world = World::new(|_, _| Act::Answer(b"pixels")).await;
    world.read().await.unwrap();
    let other = FileAccess {
        fingerprint: Fingerprint::of_certificate(b"another server"),
        ..world.at.clone()
    };
    let refused = world.ask(&other).await.err().unwrap();
    assert!(matches!(refused, TransferError::Network(_)), "{refused}");
    assert_eq!((world.server.requests(), world.kept()), (vec![1], 1));
    world.read().await.unwrap();
    assert_eq!(world.server.requests(), [2]);
}

/// The server closes a connection after 10 s without a request.
#[tokio::test]
async fn a_connection_leaves_after_eight_seconds() {
    let world = World::new(|_, _| Act::Answer(b"pixels")).await;
    world.read().await.unwrap();
    settle().await;
    tokio::time::pause();
    tokio::time::advance(Duration::from_millis(7_900)).await;
    settle().await;
    assert_eq!(world.kept(), 1);
    tokio::time::advance(Duration::from_millis(200)).await;
    settle().await;
    assert_eq!(world.kept(), 0);
}

/// Server removed, disconnected or lost: its session ends, and the
/// connections kept for it close.
#[tokio::test]
async fn the_connections_of_a_session_leave_with_it() {
    let world = World::new(|_, _| Act::Answer(b"pixels")).await;
    world.read().await.unwrap();
    settle().await;
    assert_eq!(world.kept(), 1);
    drop(world.hold);
    settle().await;
    assert_eq!(world.transport.reserve.len(), 0);
}
