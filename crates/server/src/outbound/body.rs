//! Body of a `200` response, read under the deadline and a size limit
//! counted on the bytes received, never on `Content-Length` (F409). A
//! `gzip` body is limited after decompression, step by step, so that a
//! bomb never fills memory; any other content encoding fails the load.

use std::io::Write;
use std::mem;

use flate2::write::GzDecoder;
use http_body_util::BodyExt;
use hyper::body::{Bytes, Incoming};
use hyper::header::{CONTENT_ENCODING, CONTENT_TYPE, HeaderMap};
use url::Url;

use super::address::VerifiedAddress;
use super::deadline::Deadline;
use super::error::OutboundError;
use super::fetch::{ConnectionTask, Reply};

/// Compressed bytes given to the decoder at a time: `deflate` expands at
/// most about 1 032 times, so one step yields at most about 264 KiB.
const GZIP_STEP: usize = 256;

/// The final response of a load, its body not yet read. Dropping it closes
/// the connection.
pub struct Response {
    content_type: Option<String>,
    final_url: Url,
    address: VerifiedAddress,
    reader: Reader,
    peeked: Vec<u8>,
}

impl Response {
    pub(super) fn new(
        reply: Reply,
        final_url: Url,
        deadline: Deadline,
    ) -> Result<Self, OutboundError> {
        let Reply {
            response,
            connection,
            address,
        } = reply;
        let decoder = decoder(response.headers())?;
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        Ok(Self {
            content_type,
            final_url,
            address,
            reader: Reader {
                incoming: response.into_body(),
                decoder,
                pending: Bytes::new(),
                received: 0,
                deadline,
                _connection: connection,
            },
            peeked: Vec::new(),
        })
    }

    /// `Content-Type` announced by the site, never trusted to decide.
    pub fn content_type(&self) -> Option<&str> {
        self.content_type.as_deref()
    }

    /// Address of the last request, after the redirects (to resolve a
    /// relative link of the page).
    pub fn final_url(&self) -> &Url {
        &self.final_url
    }

    /// Address the last request was sent to.
    pub fn address(&self) -> VerifiedAddress {
        self.address
    }

    /// The first `len` bytes of the (decoded) body, or fewer if it is
    /// shorter, to choose how to read the rest; they stay in the body.
    pub async fn peek(&mut self, len: usize) -> Result<&[u8], OutboundError> {
        while self.peeked.len() < len {
            match self.reader.next_piece(usize::MAX).await? {
                Some(piece) => self.peeked.extend_from_slice(&piece),
                None => break,
            }
        }
        Ok(&self.peeked[..len.min(self.peeked.len())])
    }

    /// The whole body, in memory; more than `limit` bytes fails.
    pub async fn read_to_end(self, limit: usize) -> Result<Vec<u8>, OutboundError> {
        let mut chunks = self.into_chunks(limit);
        let mut body = Vec::new();
        while let Some(chunk) = chunks.next_chunk().await? {
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }

    /// The body in chunks (to write it to a file); more than `limit` bytes
    /// in all fails, before the chunk that passes it is given.
    pub fn into_chunks(self, limit: usize) -> Chunks {
        Chunks {
            reader: self.reader,
            first: self.peeked,
            limit,
            total: 0,
        }
    }
}

/// The body of a [`Response`], chunk by chunk, within a limit.
pub struct Chunks {
    reader: Reader,
    first: Vec<u8>,
    limit: usize,
    total: usize,
}

impl Chunks {
    /// Next chunk, `None` at the end of the body.
    pub async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        let chunk = if self.first.is_empty() {
            match self.reader.next_piece(self.limit).await? {
                Some(chunk) => chunk,
                None => return Ok(None),
            }
        } else {
            mem::take(&mut self.first)
        };
        self.total = self.total.saturating_add(chunk.len());
        if self.total > self.limit {
            return Err(OutboundError::TooLarge);
        }
        Ok(Some(chunk))
    }
}

enum Decoder {
    Identity,
    Gzip(Box<GzDecoder<Vec<u8>>>),
    Finished,
}

/// Decoder of the announced encoding: none, or `gzip` alone (the only one
/// asked for; even `identity` was not).
fn decoder(headers: &HeaderMap) -> Result<Decoder, OutboundError> {
    let mut values = headers.get_all(CONTENT_ENCODING).iter();
    let (Some(value), None) = (values.next(), values.next()) else {
        return if headers.contains_key(CONTENT_ENCODING) {
            Err(OutboundError::Encoding)
        } else {
            Ok(Decoder::Identity)
        };
    };
    let value = value.to_str().map_err(|_| OutboundError::Encoding)?;
    match value.trim().to_ascii_lowercase().as_str() {
        "gzip" => Ok(Decoder::Gzip(Box::new(GzDecoder::new(Vec::new())))),
        _ => Err(OutboundError::Encoding),
    }
}

/// Reads the body under the deadline, decodes it in bounded steps.
struct Reader {
    incoming: Incoming,
    decoder: Decoder,
    /// Received bytes not given to the decoder yet.
    pending: Bytes,
    /// Bytes received on the connection for the body.
    received: usize,
    deadline: Deadline,
    _connection: ConnectionTask,
}

impl Reader {
    /// Next decoded piece; more than `limit` bytes received fails.
    async fn next_piece(&mut self, limit: usize) -> Result<Option<Vec<u8>>, OutboundError> {
        loop {
            if matches!(self.decoder, Decoder::Finished) {
                return Ok(None);
            }
            if self.pending.is_empty() {
                match self.next_frame().await? {
                    Some(data) if data.is_empty() => continue,
                    Some(data) => {
                        self.received = self.received.saturating_add(data.len());
                        if self.received > limit {
                            return Err(OutboundError::TooLarge);
                        }
                        self.pending = data;
                    }
                    None => return self.finish(),
                }
            }
            match &mut self.decoder {
                Decoder::Identity => return Ok(Some(mem::take(&mut self.pending).to_vec())),
                Decoder::Gzip(gzip) => {
                    let step = self.pending.split_to(GZIP_STEP.min(self.pending.len()));
                    gzip.write_all(&step).map_err(|_| OutboundError::Encoding)?;
                    let out = mem::take(gzip.get_mut());
                    if !out.is_empty() {
                        return Ok(Some(out));
                    }
                }
                Decoder::Finished => return Ok(None),
            }
        }
    }

    /// Next data frame; trailers are skipped (bounded by `hyper`).
    async fn next_frame(&mut self) -> Result<Option<Bytes>, OutboundError> {
        let incoming = &mut self.incoming;
        self.deadline
            .run(async move {
                while let Some(frame) = incoming.frame().await {
                    let frame = frame.map_err(|_| OutboundError::Protocol)?;
                    if let Ok(data) = frame.into_data() {
                        return Ok(Some(data));
                    }
                }
                Ok(None)
            })
            .await
    }

    /// End of the body: a `gzip` stream must be complete.
    fn finish(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        match mem::replace(&mut self.decoder, Decoder::Finished) {
            Decoder::Gzip(mut gzip) => {
                gzip.try_finish().map_err(|_| OutboundError::Encoding)?;
                let out = mem::take(gzip.get_mut());
                Ok((!out.is_empty()).then_some(out))
            }
            Decoder::Identity | Decoder::Finished => Ok(None),
        }
    }
}
