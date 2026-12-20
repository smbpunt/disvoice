//! What the tab sent for the nickname, the tagline and the links, until
//! the server answers (F376): one request at a time per part. The
//! answer is matched to the value sent, not to what is typed since; what
//! is saved again meanwhile is sent once the answer is in.

use disvoice_protocol::{Nickname, Profile, ProfileLinks, ProfileRequest, Tagline, UserId};

use super::{MyProfile, ProfilePart};

/// What the tab does at the answer of a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Next {
    /// « Enregistré ✓ ».
    Saved,
    /// The field shows another value, not saved yet: nothing to say.
    Idle,
    /// Saved again meanwhile: what the tab shows is sent now.
    Again,
    /// Accepted and nothing to change, or refused: said as it is.
    Keep,
}

/// A value of a part, as sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Value {
    /// `set_nickname`.
    Nickname(Nickname),
    /// `set_tagline`; `None` removes it.
    Tagline(Option<Tagline>),
    /// `set_links`.
    Links(ProfileLinks),
}

impl Value {
    /// The part this value saves.
    pub(crate) fn part(&self) -> ProfilePart {
        match self {
            Self::Nickname(_) => ProfilePart::Nickname,
            Self::Tagline(_) => ProfilePart::Tagline,
            Self::Links(_) => ProfilePart::Links,
        }
    }

    /// The request that saves it.
    pub(crate) fn request(&self, me: UserId) -> ProfileRequest {
        match self {
            Self::Nickname(nickname) => ProfileRequest::SetNickname {
                user_id: me,
                nickname: nickname.clone(),
            },
            Self::Tagline(tagline) => ProfileRequest::SetTagline {
                tagline: tagline.clone(),
            },
            Self::Links(links) => ProfileRequest::SetLinks {
                links: links.clone(),
            },
        }
    }

    /// Accepted: my profile holds it now.
    pub(crate) fn apply(self, profile: &mut Profile) {
        match self {
            Self::Nickname(nickname) => profile.nickname = nickname,
            Self::Tagline(tagline) => profile.tagline = tagline,
            Self::Links(links) => profile.links = links,
        }
    }

    /// Is it what the tab shows, once trimmed?
    pub(crate) fn shown_in(&self, mine: &MyProfile) -> bool {
        match self {
            Self::Nickname(nickname) => mine.nickname.text().trim() == nickname.as_str(),
            Self::Tagline(tagline) => {
                mine.tagline.text().trim() == tagline.as_ref().map_or("", Tagline::as_str)
            }
            Self::Links(links) => mine.links.as_slice() == links.as_slice(),
        }
    }
}

/// A value on its way, its answer awaited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sent {
    pub(crate) value: Value,
    /// Saved again meanwhile (field left, Enter, a link added or
    /// removed): what the tab shows then is sent at the answer.
    pub(crate) again: bool,
}

/// The values on their way, one per part at most.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct InFlight {
    nickname: Option<Sent>,
    tagline: Option<Sent>,
    links: Option<Sent>,
}

impl InFlight {
    fn slot(&mut self, part: ProfilePart) -> Option<&mut Option<Sent>> {
        match part {
            ProfilePart::Nickname => Some(&mut self.nickname),
            ProfilePart::Tagline => Some(&mut self.tagline),
            ProfilePart::Links => Some(&mut self.links),
            ProfilePart::Photo | ProfilePart::RemovePhoto => None,
        }
    }

    /// The value of `part` on its way, if any.
    pub(crate) fn get(&self, part: ProfilePart) -> Option<&Value> {
        let sent = match part {
            ProfilePart::Nickname => &self.nickname,
            ProfilePart::Tagline => &self.tagline,
            ProfilePart::Links => &self.links,
            ProfilePart::Photo | ProfilePart::RemovePhoto => return None,
        };
        sent.as_ref().map(|sent| &sent.value)
    }

    /// `value` sent.
    pub(crate) fn send(&mut self, value: Value) {
        if let Some(slot) = self.slot(value.part()) {
            *slot = Some(Sent {
                value,
                again: false,
            });
        }
    }

    /// Saved again while `part` is on its way: `false` if it is not.
    pub(crate) fn again(&mut self, part: ProfilePart) -> bool {
        match self.slot(part).and_then(Option::as_mut) {
            Some(sent) => {
                sent.again = true;
                true
            }
            None => false,
        }
    }

    /// The answer of `part` arrived: what was sent.
    pub(crate) fn answered(&mut self, part: ProfilePart) -> Option<Sent> {
        self.slot(part).and_then(Option::take)
    }
}
