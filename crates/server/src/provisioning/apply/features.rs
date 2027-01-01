//! Parts of the server switched on or off by a configuration: GIF library
//! (F252), parts of the profile (F312), direct messages, groups and their
//! retention (F367, F368), picture of the server (F366), link previews and
//! their domains (F398, F399), music and videos and the key of the music
//! program (F542, F545).

use super::{ApplyError, ConfigWriter};
use crate::config::Change;
use crate::playback::Switch;
use crate::provisioning::effects::Effects;

/// Writes a part switched on or off and notes it to be announced.
pub(super) fn execute_feature<S: ConfigWriter>(
    store: &mut S,
    change: &Change,
    effects: &mut Effects,
) -> Result<(), ApplyError> {
    match change {
        Change::SetGifLibrary { to, .. } => {
            store.set_gif_library(*to)?;
            effects.gif_library = Some(*to);
        }
        Change::SetProfileFeatures { to, .. } => {
            store.set_profile_features(*to)?;
            effects.profile_features = Some(*to);
        }
        Change::SetDirectFeatures { to, .. } => {
            store.set_direct_features(*to)?;
            effects.direct_features = Some(*to);
        }
        Change::SetDirectKeep { to, .. } => {
            store.set_direct_keep(*to)?;
            effects.direct_keep = Some(*to);
        }
        Change::SetServerPhoto { to, .. } => {
            store.set_server_photo_state(*to)?;
            effects.server_photo = Some(*to);
        }
        Change::SetLinkPreviews { to, .. } => {
            store.set_preview_state(*to)?;
            effects.link_previews = Some(*to);
        }
        Change::SetLinkPreviewDomains { to, .. } => {
            store.set_preview_domains(to)?;
            effects.preview_domains = true;
        }
        Change::SetPlayback { to, .. } => {
            store.set_playback_state(*to)?;
            effects.playback = Some(Switch::Moved);
        }
        Change::SetCompanionKey { to, .. } => {
            store.set_companion_key(*to)?;
            effects.playback.get_or_insert(Switch::Unmoved);
        }
        Change::Role(_)
        | Change::RenameServer { .. }
        | Change::SetMaxUsers { .. }
        | Change::SetDefaults { .. }
        | Change::SetVideoLimits { .. }
        | Change::SetPriorityAttenuation { .. }
        | Change::SetStorageLimits { .. }
        | Change::SetNetwork(_)
        | Change::AddAdmin(_)
        | Change::RemoveAdmin(_)
        | Change::Ban(_)
        | Change::Unban(_)
        | Change::CreateCategory { .. }
        | Change::UpdateCategory { .. }
        | Change::RenameCategory { .. }
        | Change::MoveCategory { .. }
        | Change::DeleteCategory { .. }
        | Change::CreateChannel { .. }
        | Change::RenameChannel { .. }
        | Change::MoveChannel { .. }
        | Change::UpdateChannel { .. }
        | Change::DeleteChannel { .. } => {}
    }
    Ok(())
}
