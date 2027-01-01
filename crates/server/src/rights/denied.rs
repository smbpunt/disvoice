//! A refusal, and what the client is told of it.

use disvoice_protocol::{ChannelAction, ErrorCode};

use super::{Action, Decision, Gesture, Why, WhyNot};

/// What was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    /// An action, against nobody.
    Action(Action),
    /// Something against someone.
    Gesture(Gesture),
}

/// Something refused to someone, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{asked:?} refused: {why:?}")]
pub(crate) struct Denied {
    /// The reason, that of the decision.
    pub(crate) why: WhyNot,
    asked: Asked,
}

impl Denied {
    /// Refusal of an action.
    pub(crate) fn action(action: Action, why: WhyNot) -> Self {
        Self {
            why,
            asked: Asked::Action(action),
        }
    }

    /// Refusal of something against someone.
    pub(crate) fn gesture(gesture: Gesture, why: WhyNot) -> Self {
        Self {
            why,
            asked: Asked::Gesture(gesture),
        }
    }
}

impl Decision {
    /// The reason of what is allowed, or the refusal that `refused` builds.
    pub(super) fn or_refuse(self, refused: impl FnOnce(WhyNot) -> Denied) -> Result<Why, Denied> {
        match self {
            Self::Allowed(why) => Ok(why),
            Self::Denied(why) => Err(refused(why)),
        }
    }
}

impl From<Denied> for ErrorCode {
    /// An invisible channel does not exist for the caller: `not_found`, not
    /// `forbidden` (F74). A video that one does not see answers like one that
    /// is not on (F600).
    fn from(denied: Denied) -> Self {
        match (denied.asked, denied.why) {
            (Asked::Action(Action::In(ChannelAction::View, _)), _) => Self::NotFound,
            (Asked::Action(Action::In(ChannelAction::SendFiles, _)), _) => Self::FilesNotAllowed,
            (Asked::Gesture(Gesture::StopVideo), WhyNot::NotInVoice) => Self::NotFound,
            (Asked::Action(_) | Asked::Gesture(_), why) => why.into(),
        }
    }
}

impl From<WhyNot> for ErrorCode {
    fn from(why: WhyNot) -> Self {
        match why {
            WhyNot::UnknownIdentity
            | WhyNot::Right(_)
            | WhyNot::Either(..)
            | WhyNot::NotListed { .. }
            | WhyNot::AdminsOnly
            | WhyNot::Nobody
            | WhyNot::Oneself
            | WhyNot::Guest
            | WhyNot::NotOwn
            | WhyNot::Protected(_)
            | WhyNot::Stronger(_) => Self::Forbidden,
            WhyNot::UnknownTarget | WhyNot::UnknownRole => Self::NotFound,
            WhyNot::LosingOneself
            | WhyNot::NotInVoice
            | WhyNot::NeverGiven
            | WhyNot::SwitchedOff => Self::InvalidState,
        }
    }
}
