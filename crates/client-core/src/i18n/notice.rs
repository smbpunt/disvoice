//! What the information banner says (F134, F559): each text that can go there
//! has its kind here, whatever place of the code says it. A text that is not
//! named here is a failure.

use super::{
    AdminText, AlertText, ChatText, ConnectionText, FilesText, GestureLabel, GifText, GroupLabel,
    Lang, MemberCardText, PinsLabel, PinsText, PlaybackText, ProfileText, ReactionText, ReplyLabel,
    ServerPhotoText, ServersLabel, ServersText, SettingsText, ShareLabel, ShareText, StorageText,
    TransferText, Translated, VoiceText, WebcamLabel, WebcamText,
};
use crate::app::PlaybackRefusal;

/// Kind of a text of the banner: its color, and how long it stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoticeKind {
    /// Something asked is done, or given to me.
    Success,
    /// Good to know, nothing failed.
    Information,
    /// An action failed.
    Failure,
    /// Must be read: it stays until it is closed.
    Important,
}

/// A text the banner can say.
pub(crate) trait NoticeText {
    /// Its kind: a failure, unless the text is classified otherwise.
    fn kind(&self) -> NoticeKind {
        NoticeKind::Failure
    }

    /// The text in this language.
    fn render(&self, lang: Lang) -> String;
}

impl<T: NoticeText> NoticeText for &T {
    fn kind(&self) -> NoticeKind {
        (*self).kind()
    }

    fn render(&self, lang: Lang) -> String {
        (*self).render(lang)
    }
}

/// Two texts said at once, with the kind of the first.
pub(crate) struct Both<A, B>(pub(crate) A, pub(crate) B);

impl<A: NoticeText, B: NoticeText> NoticeText for Both<A, B> {
    fn kind(&self) -> NoticeKind {
        self.0.kind()
    }

    fn render(&self, lang: Lang) -> String {
        format!("{} {}", self.0.render(lang), self.1.render(lang))
    }
}

/// A text said in the banner, with its kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Notice {
    pub(crate) kind: NoticeKind,
    pub(crate) text: Translated,
}

impl Notice {
    /// What `say` gives in each language; the kind is that of the text.
    pub(crate) fn new<T: NoticeText>(say: impl Fn(Lang) -> T) -> Self {
        Self {
            kind: say(Lang::Fr).kind(),
            text: Translated::new(|lang| say(lang).render(lang)),
        }
    }
}

impl NoticeText for AlertText {
    fn kind(&self) -> NoticeKind {
        match self {
            Self::Unmuted(_) | Self::Promoted(_) => NoticeKind::Success,
            Self::Moved { .. } | Self::NicknameChanged(_) | Self::ChannelClosed { .. } => {
                NoticeKind::Information
            }
            Self::Kicked(_)
            | Self::Banned(..)
            | Self::Removed(_)
            | Self::LeftVoice(_)
            | Self::Restricted { .. }
            | Self::Muted(_)
            | Self::ShareStopped(_)
            | Self::Demoted(_)
            | Self::TaglineCleared
            | Self::LinkRemoved
            | Self::ProfileChanged
            | Self::AvatarRemoved
            | Self::LinkPreviewRemoved => NoticeKind::Important,
        }
    }

    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for PlaybackText {
    fn kind(&self) -> NoticeKind {
        match self {
            Self::Queued { .. } => NoticeKind::Success,
            Self::NothingFound(_) | Self::Refused(PlaybackRefusal::NotInVoice) => {
                NoticeKind::Information
            }
            _ => NoticeKind::Failure,
        }
    }

    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for ServersLabel {
    fn kind(&self) -> NoticeKind {
        match self {
            Self::InviteCopied => NoticeKind::Success,
            _ => NoticeKind::Failure,
        }
    }

    fn render(&self, lang: Lang) -> String {
        self.text(lang).to_owned()
    }
}

impl NoticeText for SettingsText {
    fn kind(&self) -> NoticeKind {
        match self {
            Self::InputProblem(_)
            | Self::ExportFailed(_)
            | Self::ImportFailed(_)
            | Self::PrefsReset(_)
            | Self::SaveFailed(..) => NoticeKind::Important,
            _ => NoticeKind::Failure,
        }
    }

    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for ShareLabel {
    fn kind(&self) -> NoticeKind {
        match self {
            Self::JoinVoiceToShare
            | Self::JoinVoiceToWatch
            | Self::WindowClosed
            | Self::CaptureEnded => NoticeKind::Information,
            Self::NoLongerAllowed
            | Self::StoppedByServer
            | Self::SendingLinkLost
            | Self::WatchingLinkLost => NoticeKind::Important,
            _ => NoticeKind::Failure,
        }
    }

    fn render(&self, lang: Lang) -> String {
        self.text(lang).to_owned()
    }
}

impl NoticeText for ShareText {
    fn kind(&self) -> NoticeKind {
        match self {
            Self::Interrupted(_) => NoticeKind::Important,
            _ => NoticeKind::Failure,
        }
    }

    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for StorageText {
    fn kind(&self) -> NoticeKind {
        match self {
            Self::Outcome(_) => NoticeKind::Success,
            _ => NoticeKind::Failure,
        }
    }

    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for VoiceText {
    fn kind(&self) -> NoticeKind {
        match self {
            Self::AudioFailed(_) => NoticeKind::Important,
            _ => NoticeKind::Failure,
        }
    }

    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for WebcamLabel {
    fn kind(&self) -> NoticeKind {
        match self {
            Self::StoppedByAdmin
            | Self::StoppedByServer
            | Self::NoLongerAllowed
            | Self::CameraGone
            | Self::LinkLost => NoticeKind::Important,
            _ => NoticeKind::Failure,
        }
    }

    fn render(&self, lang: Lang) -> String {
        self.text(lang).to_owned()
    }
}

impl NoticeText for WebcamText {
    fn kind(&self) -> NoticeKind {
        match self {
            Self::Interrupted(_) => NoticeKind::Important,
            _ => NoticeKind::Failure,
        }
    }

    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for AdminText {
    fn kind(&self) -> NoticeKind {
        match self {
            Self::TabLost(_) => NoticeKind::Information,
            Self::Failed { .. } | Self::Title(_) | Self::BanWho(_) => NoticeKind::Failure,
        }
    }

    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for ChatText {
    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for ConnectionText {
    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for FilesText {
    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for GifText {
    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for MemberCardText {
    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for PinsText {
    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for ProfileText {
    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for ReactionText {
    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for ServerPhotoText {
    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for ServersText {
    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for TransferText {
    fn render(&self, lang: Lang) -> String {
        self.text(lang)
    }
}

impl NoticeText for GestureLabel {
    fn render(&self, lang: Lang) -> String {
        self.text(lang).to_owned()
    }
}

impl NoticeText for GroupLabel {
    fn render(&self, lang: Lang) -> String {
        self.text(lang).to_owned()
    }
}

impl NoticeText for PinsLabel {
    fn render(&self, lang: Lang) -> String {
        self.text(lang).to_owned()
    }
}

impl NoticeText for ReplyLabel {
    fn render(&self, lang: Lang) -> String {
        self.text(lang).to_owned()
    }
}

#[cfg(test)]
mod tests;
