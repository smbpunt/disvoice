//! Shares and webcams of my voice channel (F135, F136, F483).

use disvoice_protocol::{ChannelId, ShareInfo, ShareStopReason, UserId, VideoEvent};

use super::{Alert, Known};
use crate::audio::CueKind;
use crate::i18n::AlertText;

/// Webcam turned on in my channel, by someone else (F483). Turned off, whoever
/// does it, it makes no sound; mine turned off by an admin is said by the
/// model, with the camera it releases.
pub(super) fn alert(event: &VideoEvent, known: &Known) -> Alert {
    match event {
        VideoEvent::WebcamStarted {
            user_id,
            channel_id,
        } if known.witnessed(*user_id, Some(*channel_id)) => Alert::cue(CueKind::WebcamStarted),
        VideoEvent::WebcamStarted { .. }
        | VideoEvent::WebcamStopped { .. }
        | VideoEvent::ShareUpdated { .. }
        | VideoEvent::VideoVersionsWanted { .. }
        | VideoEvent::VideoViewsServed { .. }
        | VideoEvent::ShareWatchers { .. }
        | VideoEvent::VideoLimitsChanged { .. } => Alert::default(),
    }
}

/// Share started in my channel (F136).
pub(super) fn share_started(share: &ShareInfo, known: &Known) -> Alert {
    Alert {
        cue: known
            .witnessed(share.user_id, Some(share.channel_id))
            .then_some(CueKind::ShareStarted),
        banner: None,
    }
}

/// Share stopped: only what its sharer did not want rings, the stop by an admin
/// (F135, F136) and its window that closed (F555). The sharer already reads why
/// in the second case, said by the model as soon as the capture ends.
pub(super) fn share_stopped(
    user: UserId,
    channel: ChannelId,
    reason: ShareStopReason,
    known: &Known,
) -> Alert {
    match reason {
        ShareStopReason::StoppedByAdmin if user == known.me() => Alert::target(
            CueKind::ShareInterrupted,
            AlertText::ShareStopped(known.server()),
        ),
        ShareStopReason::StoppedByAdmin if known.witnessed(user, Some(channel)) => {
            Alert::cue(CueKind::ShareInterrupted)
        }
        ShareStopReason::SourceClosed
            if user == known.me() || known.witnessed(user, Some(channel)) =>
        {
            Alert::cue(CueKind::ShareInterrupted)
        }
        ShareStopReason::StoppedByAdmin
        | ShareStopReason::SourceClosed
        | ShareStopReason::Stopped
        | ShareStopReason::LeftVoice
        | ShareStopReason::NotAllowed
        | ShareStopReason::Unknown => Alert::default(),
    }
}
