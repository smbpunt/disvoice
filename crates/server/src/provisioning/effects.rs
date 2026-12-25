//! Announcement of an applied configuration: each session learns what
//! changed through the usual events, filtered by the registry according to
//! `rights` (layout, name, default bitrates, roles), the videos that
//! are no longer allowed stop and the connected banned identities are
//! disconnected.

use crate::server_info::{DirectFeatures, SettingsStore, video_limits};
use disvoice_protocol::{
    Bitrate, DisconnectReason, ErrorCode, FeatureState, GifLibraryState, PriorityAttenuation,
    ProfileEvent, ProfileFeatures, PublicKey, Role, ServerMessage, ServerName, StorageLimits,
    UserId, VideoBitrate, VideoEvent,
};

use crate::auth::login::UserLookup;
use crate::config::BanEntry;
use crate::hub::{LayoutRevision, Scope};
use crate::layout::Applied;
use crate::net::{Context, internal};

/// What an application changed and that the sessions must learn.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Effects {
    /// Layout before and after, if it changed.
    pub(crate) layout: Option<Applied>,
    /// New server name.
    pub(crate) server_name: Option<ServerName>,
    /// New maximum number of users.
    pub(crate) max_users: Option<crate::config::MaxUsers>,
    /// New default bitrate.
    pub(crate) default_bitrate: Option<Bitrate>,
    /// New bitrate ceiling of a screen share (F125).
    pub(crate) share_max_bitrate: Option<VideoBitrate>,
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
    /// Keys entered into or left from the admins, and their new role.
    pub(crate) roles: Vec<(PublicKey, Role)>,
    /// Bans set or extended.
    pub(crate) bans: Vec<BanEntry>,
    /// Bans lifted.
    pub(crate) unbans: Vec<PublicKey>,
}

/// Broadcasts the effects of an application. `revision` numbers the new
/// layout, taken in the database thread right after the write.
pub(crate) async fn publish(
    context: &Context,
    effects: Effects,
    revision: LayoutRevision,
) -> Result<(), ErrorCode> {
    let Effects {
        layout,
        server_name,
        max_users,
        default_bitrate,
        share_max_bitrate,
        priority_attenuation,
        storage_limits,
        gif_library,
        profile_features,
        direct_features,
        direct_keep,
        server_photo,
        link_previews,
        preview_domains,
        roles,
        bans,
        unbans,
    } = effects;
    if let Some(name) = server_name {
        broadcast(context, ServerMessage::ServerRenamed { name }).await?;
    }
    publish_bitrates(context, default_bitrate, share_max_bitrate).await?;
    if let Some(percent) = priority_attenuation {
        crate::attenuation::publish(context, percent).await?;
    }
    if let Some(max_users) = max_users {
        // Re-read from the database at each connection: nobody is disconnected.
        tracing::info!("maximum users set to {}", max_users.value());
    }
    if let Some(limits) = storage_limits {
        publish_limits(context, limits).await?;
    }
    publish_features(context, (gif_library, profile_features)).await?;
    let direct = (direct_features, direct_keep);
    apply_direct_and_photo(context, direct, server_photo).await?;
    publish_previews(context, link_previews.is_some(), preview_domains).await?;
    if let Some(applied) = layout {
        publish_layout(context, applied, revision).await?;
    }
    change_roles(context, roles).await?;
    disconnect_banned(context, bans).await?;
    reopen_unbanned(context, unbans).await
}

/// Everyone hears the new bitrates; the relay applies the new ceiling of a
/// share live (F125).
async fn publish_bitrates(
    context: &Context,
    default_bitrate: Option<Bitrate>,
    share_max_bitrate: Option<VideoBitrate>,
) -> Result<(), ErrorCode> {
    if let Some(bitrate) = default_bitrate {
        broadcast(context, ServerMessage::DefaultBitrateChanged { bitrate }).await?;
    }
    if let Some(max_bitrate) = share_max_bitrate {
        let limits = video_limits(max_bitrate);
        context.voice.set_video_limits(limits).await?;
        let changed = VideoEvent::VideoLimitsChanged { limits };
        broadcast(context, ServerMessage::Video(changed)).await?;
    }
    Ok(())
}

/// The settings of the link previews to the admins after a change, the
/// state to everyone if it changed (F398, F399).
async fn publish_previews(
    context: &Context,
    state_changed: bool,
    domains_changed: bool,
) -> Result<(), ErrorCode> {
    if state_changed || domains_changed {
        crate::link_preview::publish_settings(context, state_changed).await?;
    }
    Ok(())
}

/// Keys entered into or left from the admins get their new role.
async fn change_roles(context: &Context, roles: Vec<(PublicKey, Role)>) -> Result<(), ErrorCode> {
    for (key, role) in roles {
        if let Some(user) = user_of(context, key).await? {
            crate::view::change_role(context, user, role).await?;
        }
    }
    Ok(())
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
    let settings = context
        .database
        .call(|db| db.server_settings())
        .await
        .map_err(internal)?
        .map_err(internal)?;
    crate::direct::publish_features(context, settings.features()).await?;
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

/// Also empties the voice of channels deleted or that became invisible, and
/// stops the videos that the right of their channel no longer allows. A
/// changed retention applies right away (F258).
async fn publish_layout(
    context: &Context,
    applied: Applied,
    revision: LayoutRevision,
) -> Result<(), ErrorCode> {
    let retention_changed = applied.before.channels.iter().any(|before| {
        let after = applied.after.channels.iter().find(|c| c.id == before.id);
        after.is_some_and(|after| {
            (after.keep_files, after.keep_messages) != (before.keep_files, before.keep_messages)
        })
    });
    crate::view::publish_layout(context, applied, revision).await?;
    if retention_changed {
        context.retention.request();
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
/// learn it (F332).
async fn disconnect_banned(context: &Context, bans: Vec<BanEntry>) -> Result<(), ErrorCode> {
    let now = context.clock.now();
    for ban in bans {
        if !ban.expiry.is_active_at(now) {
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
