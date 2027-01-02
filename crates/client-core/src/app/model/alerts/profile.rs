//! An admin touched my profile (F134, F135, F283): banner and the sound
//! "Profile changed by a moderator", to the target only (the server sends
//! `profile_moderated` to nobody else).

use disvoice_protocol::{ProfileEvent, ProfileModeration};

use super::{Alert, Known};
use crate::audio::CueKind;
use crate::i18n::AlertText;

/// Sound and banner of a profile event. The banner gives my nickname as
/// the state holds it: `profile_moderated` does not carry it, and may
/// come without its `nickname_changed` when a newer rename overtook it.
/// Tagline, link and picture removed have their own banner, with the same
/// sound (F296, F302).
pub(super) fn alert(event: &ProfileEvent, known: &Known) -> Alert {
    match event {
        ProfileEvent::ProfileModerated { action } => {
            let banner = match action {
                ProfileModeration::NicknameChanged => {
                    AlertText::NicknameChanged(known.state.nickname().to_string())
                }
                ProfileModeration::TaglineCleared => AlertText::TaglineCleared,
                ProfileModeration::LinkRemoved => AlertText::LinkRemoved,
                ProfileModeration::AvatarRemoved => AlertText::AvatarRemoved,
                ProfileModeration::Unknown => AlertText::ProfileChanged,
            };
            Alert::target(CueKind::ProfileModerated, banner)
        }
        ProfileEvent::NicknameChanged { .. }
        | ProfileEvent::StatusChanged { .. }
        | ProfileEvent::ProfileChanged { .. }
        | ProfileEvent::AvatarChanged { .. }
        | ProfileEvent::Profile { .. }
        | ProfileEvent::ProfileFeaturesChanged { .. }
        | ProfileEvent::MemberCountChanged { .. } => Alert::default(),
    }
}
