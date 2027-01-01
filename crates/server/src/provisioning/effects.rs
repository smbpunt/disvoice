//! Announcement of an applied configuration: each session learns what
//! changed through the usual events, filtered by the registry according to
//! `rights` (name, limits…), and the connected banned identities
//! are disconnected. The new rights, layout and roles, were already published
//! by the write (`storage::publication`): only what follows them is done here.

use crate::server_info::DirectFeatures;
use disvoice_protocol::{
    DisconnectReason, ErrorCode, FeatureState, GifLibraryState, PriorityAttenuation, ProfileEvent,
    ProfileFeatures, PublicKey, ServerMessage, ServerName, StorageLimits, UserId, VideoLimits,
};

use crate::agreement::opened_by;
use crate::auth::login::UserLookup;
use crate::hub::{MembersNews, Scope};
use crate::moderation::BanRecord;
use crate::net::{Context, internal};
use crate::playback::Switch;
use crate::view::{Change, Effect};

/// What an application changed and that the sessions must learn.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Effects {
    /// Rights before and after, if the roles, the channels or their settings
    /// changed.
    pub(crate) rights: Option<Change>,
    /// New server name.
    pub(crate) server_name: Option<ServerName>,
    /// New maximum number of users.
    pub(crate) max_users: Option<crate::config::MaxUsers>,
    /// New limits of the videos (F125, F470, F472, F473).
    pub(crate) video_limits: Option<VideoLimits>,
    /// New attenuation of the priority speaker (F438).
    pub(crate) priority_attenuation: Option<PriorityAttenuation>,
    /// New maximum size of a file and quotas (F259).
    pub(crate) storage_limits: Option<StorageLimits>,
    /// New state of the GIF library (F252).
    pub(crate) gif_library: Option<GifLibraryState>,
    /// New parts of the profile enabled (F312).
    pub(crate) profile_features: Option<ProfileFeatures>,
    /// Direct messages and groups newly enabled or disabled (F367).
    pub(crate) direct_features: Option<DirectFeatures>,
    /// New retention of the direct messages (F368): applied right away.
    pub(crate) direct_keep: Option<disvoice_protocol::Retention>,
    /// Picture of the server newly enabled or disabled (F366).
    pub(crate) server_photo: Option<FeatureState>,
    /// Link previews newly enabled or disabled (F399).
    pub(crate) link_previews: Option<FeatureState>,
    /// New lists of domains for the link previews (F398).
    pub(crate) preview_domains: bool,
    /// Music and videos switched on or off, or new key of the music program
    /// (F542, F545).
    pub(crate) playback: Option<Switch>,
    /// Keys entered into or left from the admins.
    pub(crate) admins: Vec<PublicKey>,
    /// Bans set or extended.
    pub(crate) bans: Vec<BanRecord>,
    /// Bans lifted.
    pub(crate) unbans: Vec<PublicKey>,
}

/// Broadcasts the effects of an application. A ban set or
/// lifted ends with `members_changed` to the admins, even if the rest
/// failed: it is written (F584). So is a role, announced by its own change
/// unless a failure came before it.
pub(crate) async fn publish(context: &Context, effects: Effects) -> Result<(), ErrorCode> {
    let bans_moved = !(effects.bans.is_empty() && effects.unbans.is_empty());
    let roles_moved = !effects.admins.is_empty();
    let told = tell(context, effects).await;
    if bans_moved || (roles_moved && told.is_err()) {
        crate::members::changed(context, MembersNews::Any).await?;
    }
    told
}

async fn tell(context: &Context, effects: Effects) -> Result<(), ErrorCode> {
    let Effects {
        rights,
        server_name,
        max_users,
        video_limits,
        priority_attenuation,
        storage_limits,
        gif_library,
        profile_features,
        direct_features,
        direct_keep,
        server_photo,
        link_previews,
        preview_domains,
        playback,
        admins,
        bans,
        unbans,
    } = effects;
    if let Some(name) = server_name {
        broadcast(context, ServerMessage::ServerRenamed { name }).await?;
    }
    publish_in_turn(context, video_limits, priority_attenuation).await?;
    if let Some(max_users) = max_users {
        // Re-read from the database at each connection: nobody is disconnected.
        tracing::info!("maximum users set to {}", max_users.value());
    }
    if let Some(limits) = storage_limits {
        publish_limits(context, limits).await?;
    }
    publish_features(context, (gif_library, profile_features)).await?;
    apply_direct_and_photo(context, (direct_features, direct_keep), server_photo).await?;
    let moved = users_of(context, admins).await?;
    if let Some(change) = rights {
        note_openings(&change)?;
        if change.before.roles.list() == change.after.roles.list() {
            crate::view::follow_layout(context, change, &moved).await?;
        } else {
            crate::view::follow_roles(context, change, &moved).await?;
        }
    }
    for user in moved {
        crate::view::follow_role(context, user, Effect::Changed).await?;
    }
    let previews = (link_previews.is_some(), preview_domains);
    publish_admin_settings(context, previews, playback).await?;
    disconnect_banned(context, bans).await?;
    reopen_unbanned(context, unbans).await
}

/// The settings announced in the turn of the announcements, their value read
/// again: limits of the videos, given to the relay too (F474), attenuation
/// of the priority speaker (F438).
async fn publish_in_turn(
    context: &Context,
    video_limits: Option<VideoLimits>,
    priority_attenuation: Option<PriorityAttenuation>,
) -> Result<(), ErrorCode> {
    if let Some(limits) = video_limits {
        crate::video_limits::publish(context, limits).await?;
    }
    if let Some(percent) = priority_attenuation {
        crate::attenuation::publish(context, percent).await?;
    }
    Ok(())
}

/// The settings followed by the admins, once the roles have changed for the
/// new admins to hear them, and their switch to everyone if it moved: link
/// previews (F398, F399), music and videos (F542, F546).
async fn publish_admin_settings(
    context: &Context,
    (previews_moved, domains_changed): (bool, bool),
    playback: Option<Switch>,
) -> Result<(), ErrorCode> {
    if previews_moved || domains_changed {
        crate::link_preview::publish_settings(context, previews_moved).await?;
    }
    if let Some(switch) = playback {
        crate::playback::publish(context, switch).await?;
    }
    Ok(())
}

/// Those of the keys entered into or left from the admins who have already
/// connected.
async fn users_of(context: &Context, admins: Vec<PublicKey>) -> Result<Vec<UserId>, ErrorCode> {
    let mut users = Vec::new();
    for key in admins {
        users.extend(user_of(context, key).await?);
    }
    Ok(users)
}

/// The conversations of the identities whose ban was lifted open again
/// (F332).
async fn reopen_unbanned(context: &Context, unbans: Vec<PublicKey>) -> Result<(), ErrorCode> {
    for key in unbans {
        if let Some(user) = user_of(context, key).await? {
            crate::direct::unbanned(context, user).await;
        }
    }
    Ok(())
}

/// Parts of the server switched on or off, to everyone: GIF library
/// (F252), parts of the profile (F312).
async fn publish_features(
    context: &Context,
    (gif_library, profile_features): (Option<GifLibraryState>, Option<ProfileFeatures>),
) -> Result<(), ErrorCode> {
    if let Some(state) = gif_library {
        broadcast(context, ServerMessage::GifLibraryChanged { state }).await?;
    }
    if let Some(features) = profile_features {
        let changed = ProfileEvent::ProfileFeaturesChanged { features };
        broadcast(context, ServerMessage::Profile(changed)).await?;
    }
    Ok(())
}

/// Direct messages, groups (F367) or the picture of the server (F366)
/// switched on or off: `server_features_changed` to everyone, with the
/// picture now shown (`server_photo_changed`) when its state changed. A
/// new retention of the direct messages applies right away (F368).
async fn apply_direct_and_photo(
    context: &Context,
    (direct, keep): (Option<DirectFeatures>, Option<disvoice_protocol::Retention>),
    server_photo: Option<FeatureState>,
) -> Result<(), ErrorCode> {
    if keep.is_some() {
        context.retention.request();
    }
    if direct.is_none() && server_photo.is_none() {
        return Ok(());
    }
    crate::direct::publish_features(context).await?;
    if server_photo.is_some() {
        crate::server_photo::publish_shown(context).await?;
    }
    Ok(())
}

/// New maximum size to everyone; the alert follows the new total quota.
async fn publish_limits(context: &Context, limits: StorageLimits) -> Result<(), ErrorCode> {
    let limits = disvoice_protocol::FileLimits {
        max_file_bytes: limits.max_file_bytes,
    };
    broadcast(context, ServerMessage::FileLimitsChanged { limits }).await?;
    crate::files::refresh_alert(context).await;
    Ok(())
}

/// The log notes each channel that a configuration shows to more roles: nobody
/// was asked about it (X212).
fn note_openings(change: &Change) -> Result<(), ErrorCode> {
    let opened = opened_by(&change.before, &change.after).map_err(internal)?;
    let opens = |id| opened.iter().any(|change| change.channel_id == id);
    for (channel, _) in change.after.channels.iter() {
        if opens(channel.id) {
            tracing::warn!("#{} now opens to more roles", channel.name);
        }
    }
    Ok(())
}

async fn broadcast(context: &Context, message: ServerMessage) -> Result<(), ErrorCode> {
    context
        .hub
        .broadcast(Scope::Everyone, message)
        .await
        .map_err(internal)
}

/// Banned and connected identities receive `disconnected`; the
/// others will be refused at their next connection. Their conversations
/// learn it (F332). Those whose ban ended since it was written too: it took
/// their access to the channels away until they come back (F608).
async fn disconnect_banned(context: &Context, bans: Vec<BanRecord>) -> Result<(), ErrorCode> {
    for ban in bans {
        if !ban.takes_effect() {
            continue;
        }
        if let Some(user) = user_of(context, ban.public_key).await? {
            let reason = DisconnectReason::Banned { expiry: ban.expiry };
            crate::moderation::expel(context, user, reason).await?;
            crate::direct::banned(context, user).await;
        }
    }
    Ok(())
}

/// User of this key, if they have already connected.
async fn user_of(context: &Context, key: PublicKey) -> Result<Option<UserId>, ErrorCode> {
    let record = context
        .database
        .call(move |store| store.user_by_key(&key))
        .await
        .map_err(internal)?
        .map_err(internal)?;
    Ok(record.map(|record| record.id))
}
