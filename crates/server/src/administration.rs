//! Server settings changed by admins: name and password.
//! Open sessions stay connected; new ones see the
//! new name in `hello` and must provide the new password.

use disvoice_protocol::{
    Bitrate, ErrorCode, GifLibraryState, PriorityAttenuation, ServerMessage, ServerName,
    ServerPassword, StorageLimits, VideoLimits,
};

use crate::auth::password::{self, PasswordDigest};
use crate::config::MaxUsers;
use crate::hub::Scope;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Action, Denied, Powers, authorize};
use crate::storage::StoreError;

/// Writing of the server settings.
pub(crate) trait SettingsWriter {
    /// Stores the server name.
    fn set_server_name(&mut self, name: &ServerName) -> Result<(), StoreError>;
    /// Stores the hashed password; `None` makes the server public.
    fn set_server_password(&mut self, digest: Option<&PasswordDigest>) -> Result<(), StoreError>;
}

/// Writing of the settings that can be changed live: they are re-read from the database on
/// each connection (maximum users) and on each voice channel
/// creation (default bitrate).
pub(crate) trait LimitsWriter {
    /// Stores the maximum number of connected users.
    fn set_max_users(&mut self, max_users: MaxUsers) -> Result<(), StoreError>;
    /// Stores the bitrate of new voice channels.
    fn set_default_bitrate(&mut self, bitrate: Bitrate) -> Result<(), StoreError>;
    /// Stores the limits of the videos (F125, F470, F472, F473).
    fn set_video_limits(&mut self, limits: VideoLimits) -> Result<(), StoreError>;
    /// Stores the attenuation of the priority speaker (F437).
    fn set_priority_attenuation(
        &mut self,
        attenuation: PriorityAttenuation,
    ) -> Result<(), StoreError>;
    /// Stores the maximum size of a file and the quotas (F259).
    fn set_storage_limits(&mut self, limits: StorageLimits) -> Result<(), StoreError>;
    /// Enables or disables the GIF library (F252).
    fn set_gif_library(&mut self, state: GifLibraryState) -> Result<(), StoreError>;
}

/// Right to change the settings of the server.
fn manages(powers: Powers) -> Result<(), Denied> {
    authorize(powers, Action::ManageServer)
}

/// `set_server_name`: stores then broadcasts `server_renamed`.
pub(crate) async fn set_server_name(
    context: &Context,
    caller: Caller,
    name: ServerName,
) -> Result<(), ErrorCode> {
    let stored = name.clone();
    context
        .run_if(caller.user_id, manages, move |db| {
            db.set_server_name(&stored)
        })
        .await?;
    let message = ServerMessage::ServerRenamed { name };
    context
        .hub
        .broadcast(Scope::Everyone, message)
        .await
        .map_err(internal)
}

/// `set_server_password`: hashes (Argon2, outside Tokio tasks), stores
/// then broadcasts `server_access_changed`.
pub(crate) async fn set_server_password(
    context: &Context,
    caller: Caller,
    password: Option<ServerPassword>,
) -> Result<(), ErrorCode> {
    // Before the hash, which is slow; the write judges again.
    context.judge(caller.user_id, manages).await?;
    let digest = match password {
        Some(password) => Some(
            tokio::task::spawn_blocking(move || password::hash(&password))
                .await
                .map_err(internal)?
                .map_err(internal)?,
        ),
        None => None,
    };
    let access = password::access(digest.as_ref());
    context
        .run_if(caller.user_id, manages, move |db| {
            db.set_server_password(digest.as_ref())
        })
        .await?;
    let message = ServerMessage::ServerAccessChanged { access };
    context
        .hub
        .broadcast(Scope::Everyone, message)
        .await
        .map_err(internal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bootstrap::{BootstrapStore, InitialLayout, InitialSettings};
    use crate::server_info::SettingsStore;
    use crate::storage::SqliteStore;
    use crate::storage::memory::MemoryStore;
    use disvoice_protocol::{
        AdminToken, FrameRate, ShareDefinition, Timestamp, VideoBitrate, VideoDefinition,
        WebcamBitrate, WebcamDefinition, WebcamsPerChannel,
    };

    fn scenario<S: SettingsWriter + LimitsWriter + SettingsStore + BootstrapStore>(mut store: S) {
        let initial = InitialSettings {
            name: ServerName::new("Avant").unwrap(),
            password: None,
            admin_token: AdminToken::from_bytes([1; 16]),
            now: Timestamp(0),
        };
        store
            .initialize(&initial, &InitialLayout::default())
            .unwrap();
        let name = ServerName::new("Après").unwrap();
        store.set_server_name(&name).unwrap();
        let digest = password::hash(&ServerPassword::new("secret").unwrap()).unwrap();
        store.set_server_password(Some(&digest)).unwrap();
        let settings = store.server_settings().unwrap();
        assert_eq!(settings.name, name);
        assert_eq!(settings.password, Some(digest));
        store.set_server_password(None).unwrap();
        assert_eq!(store.server_settings().unwrap().password, None);
        let (max_users, bitrate) = (MaxUsers::new(3).unwrap(), Bitrate::from_kbps(96).unwrap());
        store.set_max_users(max_users).unwrap();
        store.set_default_bitrate(bitrate).unwrap();
        assert_eq!(
            store.server_settings().unwrap().video,
            VideoLimits::default()
        );
        let video = VideoLimits {
            share_definition: ShareDefinition::new(VideoDefinition::P720).unwrap(),
            share_frame_rate: FrameRate::Fps30,
            share_bitrate: VideoBitrate::from_kbps(6000).unwrap(),
            webcam_definition: WebcamDefinition::new(VideoDefinition::P480).unwrap(),
            webcam_bitrate: WebcamBitrate::new(500).unwrap(),
            webcams_per_channel: WebcamsPerChannel::new(16).unwrap(),
        };
        store.set_video_limits(video).unwrap();
        let settings = store.server_settings().unwrap();
        assert_eq!(settings.max_users, max_users);
        assert_eq!(settings.default_bitrate, bitrate);
        assert_eq!(settings.video, video);
        assert_eq!(settings.priority_attenuation, PriorityAttenuation::DEFAULT);
        let attenuation = PriorityAttenuation::from_percent(100).unwrap();
        store.set_priority_attenuation(attenuation).unwrap();
        let settings = store.server_settings().unwrap();
        assert_eq!(settings.priority_attenuation, attenuation);
        assert_eq!(settings.limits, crate::files::default_limits());
        let limits = StorageLimits {
            max_file_bytes: disvoice_protocol::MaxFileSize::new(1 << 20).unwrap(),
            total_quota_bytes: disvoice_protocol::QuotaBytes::new(7).ok(),
            member_quota_bytes: None,
            alert_percent: disvoice_protocol::AlertPercent::new(55).unwrap(),
        };
        store.set_storage_limits(limits).unwrap();
        assert_eq!(store.server_settings().unwrap().limits, limits);
    }

    #[test]
    fn settings_are_written_in_memory() {
        scenario(MemoryStore::default());
    }

    #[test]
    fn settings_are_written_in_sqlite() {
        scenario(SqliteStore::open_in_memory().unwrap());
    }
}
