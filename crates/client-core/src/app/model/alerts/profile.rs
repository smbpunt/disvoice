//! An admin touched my profile (F134, F135, F283): banner and the sound
//! "Profile changed by an admin", to the target only (the server sends
//! `profile_moderated` to nobody else).

use disvoice_protocol::{ProfileEvent, ProfileModeration};

use super::{Alert, Known};
use crate::audio::CueKind;
use crate::i18n::AlertText;

/// Sound and banner of a profile event. The banner gives my nickname as
/// the state holds it: `profile_moderated` does not carry it, and may
/// come without its `nickname_changed` when a newer rename overtook it.
/// Tagline, link and picture removed: T110 and T111.
pub(super) fn alert(event: &ProfileEvent, known: &Known) -> Alert {
    match event {
        ProfileEvent::ProfileModerated { action } => match action {
            ProfileModeration::NicknameChanged => Alert::target(
                CueKind::ProfileModerated,
                AlertText::NicknameChanged(known.state.nickname().to_string()),
            ),
            ProfileModeration::TaglineCleared
            | ProfileModeration::LinkRemoved
            | ProfileModeration::AvatarRemoved => Alert::default(),
        },
        ProfileEvent::NicknameChanged { .. }
        | ProfileEvent::StatusChanged { .. }
        | ProfileEvent::ProfileChanged { .. }
        | ProfileEvent::AvatarChanged { .. }
        | ProfileEvent::Profile { .. }
        | ProfileEvent::ProfileFeaturesChanged { .. }
        | ProfileEvent::MemberCountChanged { .. } => Alert::default(),
    }
}
