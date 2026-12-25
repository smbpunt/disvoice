//! Where a server stands with the theme an admin gives it, as pure values.

use std::sync::Arc;

use disvoice_protocol::{ThemeId, ThemeValues, UploadId};

use super::super::super::intent::SendId;
use super::super::super::themes::import::{ImportRefusal, PreparedTheme};
use crate::i18n::TransferWhy;

/// Upload of a background image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Upload {
    pub(crate) send: SendId,
    /// Granted by the server.
    pub(super) id: Option<UploadId>,
}

/// Why the theme of the server has not changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Failure {
    /// It is certain, and here is why.
    NotDone(TransferWhy),
    /// The connection was cut before the answer: it may have changed.
    Unanswered,
}

/// A theme checked, that the server can be given.
#[derive(Debug, Clone)]
pub(crate) struct Offer {
    pub(crate) theme: Arc<PreparedTheme>,
    pub(super) values: ThemeValues,
    /// Its image: being sent, or received by the server, which keeps it for
    /// another try.
    pub(super) upload: Option<Upload>,
    /// How the last try ended.
    pub(crate) failure: Option<Failure>,
}

/// What is in progress at a server, one thing at a time.
#[derive(Debug, Clone, Default)]
pub(crate) enum Step {
    #[default]
    Idle,
    /// The file is read and prepared under this ticket.
    Preparing(u64),
    /// The file is refused; nothing was sent.
    Refused(ImportRefusal),
    /// "Give this theme to the server?"
    Offered(Offer),
    /// Its image is on the way.
    Uploading(Offer),
    /// The server has been asked to take it, under this ticket.
    Setting(Offer, u64, Since),
    /// The server took it.
    Given,
    /// "Remove this theme of the server?" A theme shown waits: it is by
    /// removing that one makes room for it.
    AskRemoval(ThemeId, Option<Offer>),
    /// Asked under this ticket.
    Removing(u64, Option<Offer>),
    NotRemoved(Failure, Option<Offer>),
}

impl Step {
    /// Waits for the disk or for the server.
    pub(crate) fn busy(&self) -> bool {
        matches!(
            self,
            Self::Preparing(_) | Self::Uploading(_) | Self::Setting(..) | Self::Removing(..)
        )
    }

    /// The theme shown, or being given.
    pub(crate) fn offer(&self) -> Option<&Offer> {
        match self {
            Self::Offered(offer) | Self::Uploading(offer) | Self::Setting(offer, ..) => Some(offer),
            Self::AskRemoval(_, offer) | Self::Removing(_, offer) | Self::NotRemoved(_, offer) => {
                offer.as_ref()
            }
            Self::Idle | Self::Preparing(_) | Self::Refused(_) | Self::Given => None,
        }
    }

    pub(super) fn into_offer(self) -> Option<Offer> {
        match self {
            Self::Offered(offer) | Self::Uploading(offer) | Self::Setting(offer, ..) => Some(offer),
            Self::AskRemoval(_, offer) | Self::Removing(_, offer) | Self::NotRemoved(_, offer) => {
                offer
            }
            Self::Idle | Self::Preparing(_) | Self::Refused(_) | Self::Given => None,
        }
    }

    /// The connection is lost: the server keeps no upload past it. That of an
    /// offer being sent ends by itself.
    pub(super) fn disconnected(&mut self) {
        if let Self::Offered(offer)
        | Self::AskRemoval(_, Some(offer))
        | Self::Removing(_, Some(offer))
        | Self::NotRemoved(_, Some(offer)) = self
        {
            offer.upload = None;
        }
    }

    /// Back to the theme shown, if there is one.
    pub(super) fn resumed(offer: Option<Offer>) -> Self {
        offer.map_or(Self::Idle, Self::Offered)
    }

    /// The question is given up, the report closed.
    pub(super) fn dismissed(self) -> Self {
        match self {
            Self::AskRemoval(_, offer) | Self::NotRemoved(_, offer) => Self::resumed(offer),
            busy if busy.busy() => busy,
            _ => Self::Idle,
        }
    }
}

/// What the server has announced since it was asked to take a theme. It does
/// not say which announcement answers the request: only a lone one can.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Since {
    /// Nothing; what it announced until then.
    Nothing(Option<ThemeId>),
    One(Option<ThemeId>),
    /// Another admin changed the theme too.
    More,
}

impl Since {
    pub(super) fn follow(&mut self, announced: Option<ThemeId>) {
        *self = match *self {
            Self::Nothing(before) if before != announced => Self::One(announced),
            Self::One(first) if first != announced => Self::More,
            same => same,
        };
    }
}
