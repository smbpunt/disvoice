//! The classification of the texts of the banner, kind by kind.

use disvoice_protocol::{BanExpiry, CleanupCount, PlaybackFailure};

use super::NoticeKind::{Failure, Important, Information, Success};
use super::*;
use crate::app::TimeZoneChoice;
use crate::i18n::SavedFile;
use crate::input::InputError;

fn name() -> String {
    "Un".to_owned()
}

/// F134, F559: what an admin did, each text with its kind.
#[test]
fn each_action_of_an_admin_has_its_kind() {
    let (server, channel) = (name(), name());
    let banned = AlertText::Banned(name(), BanExpiry::Permanent, TimeZoneChoice::Fixed(0));
    for (text, kind) in [
        (AlertText::Kicked(name()), Important),
        (banned, Important),
        (AlertText::Removed(name()), Important),
        (AlertText::Muted(name()), Important),
        (AlertText::ShareStopped(name()), Important),
        (AlertText::Demoted(name()), Important),
        (AlertText::TaglineCleared, Important),
        (AlertText::LinkRemoved, Important),
        (AlertText::AvatarRemoved, Important),
        (AlertText::LinkPreviewRemoved, Important),
        (
            AlertText::Restricted {
                server: name(),
                channel: name(),
            },
            Important,
        ),
        (AlertText::Unmuted(name()), Success),
        (AlertText::Promoted(name()), Success),
        (AlertText::Moved { server, channel }, Information),
        (AlertText::NicknameChanged(name()), Information),
    ] {
        assert_eq!(Notice::new(|_| &text).kind, kind, "{text:?}");
    }
    assert_eq!(WebcamLabel::StoppedByAdmin.kind(), Important);
}

/// F559: the other texts named in the classification.
#[test]
fn the_other_texts_named_have_their_kind() {
    let queued = PlaybackText::Queued {
        place: 1,
        added: 1,
        requested: 1,
    };
    let removed = CleanupCount {
        messages: 1,
        files: 0,
        bytes: 0,
    };
    for (kind, expected) in [
        (ServersLabel::InviteCopied.kind(), Success),
        (queued.kind(), Success),
        (StorageText::Outcome(removed).kind(), Success),
        (ShareLabel::WindowClosed.kind(), Information),
        (ShareLabel::CaptureEnded.kind(), Information),
        (ShareLabel::JoinVoiceToShare.kind(), Information),
        (ShareLabel::JoinVoiceToWatch.kind(), Information),
        (
            PlaybackText::Refused(PlaybackRefusal::NotInVoice).kind(),
            Information,
        ),
        (PlaybackText::NothingFound(name()).kind(), Information),
        (SettingsText::ExportFailed(name()).kind(), Important),
        (SettingsText::ImportFailed(name()).kind(), Important),
        (SettingsText::PrefsReset(name()).kind(), Important),
        (
            SettingsText::SaveFailed(SavedFile::Audio, name()).kind(),
            Important,
        ),
        (
            SettingsText::InputProblem(InputError::Unavailable).kind(),
            Important,
        ),
        (VoiceText::AudioFailed(name()).kind(), Important),
        (ShareLabel::NoLongerAllowed.kind(), Important),
        (ShareLabel::SendingLinkLost.kind(), Important),
        (ShareLabel::WatchingLinkLost.kind(), Important),
        (ShareText::Interrupted(name()).kind(), Important),
        (WebcamLabel::NoLongerAllowed.kind(), Important),
        (WebcamLabel::CameraGone.kind(), Important),
        (WebcamLabel::LinkLost.kind(), Important),
        (WebcamText::Interrupted(name()).kind(), Important),
    ] {
        assert_eq!(kind, expected);
    }
}

/// F559: what is not named is a failure, even beside a text that is.
#[test]
fn a_text_not_named_is_a_failure() {
    for kind in [
        ServersLabel::InviteIgnored.kind(),
        PlaybackText::Failed(PlaybackFailure::NotFound).kind(),
        PlaybackText::Refused(PlaybackRefusal::NotAllowed).kind(),
        PlaybackText::ActionRefused(name()).kind(),
        SettingsText::TokenFailed(name()).kind(),
        ShareText::Refused(name()).kind(),
        ShareText::StopFailed(name()).kind(),
        VoiceText::JoinFailed(name()).kind(),
        WebcamText::StopFailed(name()).kind(),
        StorageText::Unknown { reason: name() }.kind(),
        ReactionText::Failed(name()).kind(),
        Both(&TransferText::NoFolder, FilesText::TooMany).kind(),
    ] {
        assert_eq!(kind, Failure);
    }
}
