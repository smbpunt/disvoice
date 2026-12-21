//! The log of the previews (F425): one line per preview added or not, its
//! cause taken from a closed list, never the text of a library error; the
//! message, and for a channel only the host of the link. Never a path, a
//! parameter, a title nor a byte of the page or the picture; for a
//! conversation, neither the address nor the host (F330).

use disvoice_protocol::{MessageId, PreviewHost};

use super::picture::PictureError;
use super::pipeline::LoadFailure;
use super::store::Discarded;
use crate::outbound::OutboundError;

/// Where the message of a preview lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// A channel of the layout: its host may be logged.
    Channel,
    /// A conversation: nothing of the link is logged.
    Conversation,
}

/// How a preview was obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Obtained {
    /// Loaded from the site.
    Loaded,
    /// Reused from a recent message with the same link (F392).
    Reused,
}

/// Why a message has no preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cause {
    /// The link is not one a preview is made of (credentials, scheme).
    Unusable,
    /// Its host is outside the allowed domains (F398).
    NotAllowed,
    /// Its host is in a blocked domain (F398).
    Blocked,
    /// The member started 5 loads in the last minute (F420).
    Rate,
    /// The link failed less than 5 minutes ago (F422).
    FailedRecently,
    /// Its domain is closed after repeated failures (F422).
    DomainClosed,
    /// 32 demands already wait (F421).
    QueueFull,
    /// It waited 30 seconds in the queue (F421).
    QueueTimeout,
    /// The load failed.
    Load(LoadFailure),
    /// The preview obtained was not written.
    Discarded(Discarded),
    /// Its pictures could not be stored.
    Disk,
    /// The database failed.
    Storage,
}

fn outbound_name(error: OutboundError) -> &'static str {
    match error {
        OutboundError::RefusedTarget(_) => "refused_link",
        OutboundError::RefusedAddress => "refused_address",
        OutboundError::BlockedDomain => "blocked_domain",
        OutboundError::Resolution => "resolution",
        OutboundError::Connection => "connection",
        OutboundError::Tls => "tls",
        OutboundError::Deadline => "deadline",
        OutboundError::Status(_) => "status",
        OutboundError::Redirects => "redirects",
        OutboundError::TooLarge => "too_large",
        OutboundError::Encoding => "encoding",
        OutboundError::Protocol => "protocol",
    }
}

fn picture_name(error: PictureError) -> &'static str {
    match error {
        PictureError::NotAPicture => "picture_kind",
        PictureError::Dimensions { .. } | PictureError::Memory(_) | PictureError::TooLarge => {
            "picture_size"
        }
        PictureError::Unreadable => "picture_unreadable",
        PictureError::Unencodable => "picture_unencodable",
        PictureError::Crashed => "picture_crashed",
        PictureError::File(_) => "picture_file",
    }
}

fn discarded_name(discarded: Discarded) -> &'static str {
    match discarded {
        Discarded::Disabled => "disabled_meanwhile",
        Discarded::Deleted => "message_deleted",
        Discarded::LinkChanged => "link_changed",
        Discarded::AlreadyDecided => "already_decided",
        Discarded::Quota => "total_quota",
        Discarded::TooHeavy => "frame_too_heavy",
    }
}

impl Cause {
    /// Its name in the log.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Unusable => "unusable_link",
            Self::NotAllowed => "not_allowed",
            Self::Blocked => "blocked",
            Self::Rate => "member_rate",
            Self::FailedRecently => "failed_recently",
            Self::DomainClosed => "domain_closed",
            Self::QueueFull => "queue_full",
            Self::QueueTimeout => "queue_timeout",
            Self::Load(LoadFailure::Outbound(error)) => outbound_name(error),
            Self::Load(LoadFailure::Waited) => "address_busy",
            Self::Load(LoadFailure::DomainClosed) => "domain_closed",
            Self::Load(LoadFailure::NoCard) => "no_card",
            Self::Load(LoadFailure::Picture(error)) => picture_name(error),
            Self::Load(LoadFailure::Disk) | Self::Disk => "disk",
            Self::Discarded(discarded) => discarded_name(discarded),
            Self::Storage => "storage",
        }
    }
}

/// The message of a preview, as the log may tell it.
#[derive(Debug, Clone)]
pub(crate) struct Logged {
    /// The message.
    pub(crate) message: MessageId,
    /// Its place.
    pub(crate) place: Place,
    /// The host of its link.
    pub(crate) host: Option<PreviewHost>,
}

impl Logged {
    /// The log of message `message` in `place`, before its host is known.
    pub(crate) fn new(message: MessageId, place: Place) -> Self {
        Self {
            message,
            place,
            host: None,
        }
    }

    /// The host, for a channel only.
    fn host(&self) -> &str {
        match (self.place, &self.host) {
            (Place::Channel, Some(host)) => host.as_str(),
            (Place::Channel, None) | (Place::Conversation, _) => "-",
        }
    }

    /// A preview was added to the message.
    pub(crate) fn added(&self, obtained: Obtained) {
        let how = match obtained {
            Obtained::Loaded => "loaded",
            Obtained::Reused => "reused",
        };
        let (message, host) = (self.message.get(), self.host());
        tracing::info!("link preview added: message {message}, host {host}, {how}");
    }

    /// The message has no preview, for `cause`.
    pub(crate) fn failed(&self, cause: Cause) {
        let (message, host, cause) = (self.message.get(), self.host(), cause.name());
        tracing::info!("link preview failed: message {message}, host {host}, cause {cause}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn logged(place: Place) -> Logged {
        Logged {
            message: MessageId::new(7).unwrap(),
            place,
            host: Some(PreviewHost::new("secret.example").unwrap()),
        }
    }

    #[test]
    fn the_host_is_told_for_a_channel_only() {
        assert_eq!(logged(Place::Channel).host(), "secret.example");
        assert_eq!(logged(Place::Conversation).host(), "-");
    }

    #[test]
    fn a_cause_never_carries_a_text_of_its_own() {
        let causes = [
            Cause::Load(LoadFailure::Outbound(OutboundError::Status(503))),
            Cause::Load(LoadFailure::Picture(PictureError::Dimensions {
                width: 99_999,
                height: 1,
            })),
            Cause::Load(LoadFailure::Picture(PictureError::File(
                std::io::ErrorKind::NotFound,
            ))),
        ];
        let names: Vec<&str> = causes.iter().map(|cause| cause.name()).collect();
        assert_eq!(names, ["status", "picture_size", "picture_file"]);
    }
}
