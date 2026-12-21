//! Causes of a failed load: a closed list (F425), never the text of a
//! library error, which may name the host.

use thiserror::Error;

use super::target::TargetRefusal;

/// Why a load failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum OutboundError {
    /// The link or a redirect is not an `http`/`https` link on its default
    /// port without credentials (F402).
    #[error("refused link: {0}")]
    RefusedTarget(TargetRefusal),
    /// An address of the host is refused (F405): nothing is contacted.
    #[error("refused address")]
    RefusedAddress,
    /// The host of the link or of a redirect is a blocked domain (F398).
    #[error("blocked domain")]
    BlockedDomain,
    /// The name did not resolve, or to no address.
    #[error("name resolution failed")]
    Resolution,
    /// No checked address accepted the connection.
    #[error("connection failed")]
    Connection,
    /// TLS handshake or certificate refused (F426).
    #[error("TLS failed")]
    Tls,
    /// The single deadline of the load passed (F408).
    #[error("deadline passed")]
    Deadline,
    /// The site answered something else than `200` or a redirect.
    #[error("unexpected status {0}")]
    Status(u16),
    /// More than [`super::MAX_REDIRECTS`] redirects (F404).
    #[error("too many redirects")]
    Redirects,
    /// The body exceeds the limit of the caller (F409).
    #[error("body too large")]
    TooLarge,
    /// A content encoding other than `gzip`, or a broken `gzip` (F409).
    #[error("content encoding refused")]
    Encoding,
    /// A malformed or oversized HTTP response (headers, chunks, trailers).
    #[error("HTTP protocol error")]
    Protocol,
}
