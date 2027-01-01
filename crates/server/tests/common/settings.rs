//! Settings of the channels in the tests (F604, F611): a server open to
//! everyone, where whoever has no role does all that a member does, then what
//! each test sets otherwise.

use disvoice_protocol::{
    ChannelAction, ChannelId, ChannelInfo, ClientMessage, HistoryMode, ImpactId, RoleIds,
    RoleRequest, SettingKey, SettingValue, SettingsRequest, SettingsScope,
};

use disvoice_server::RunningServer;

use super::Client;
use super::roles::{EVERYONE, MEMBER, role_id};

/// `[defaults]` section of a server open to everyone: what the tests that are
/// not about the lists have.
pub const OPEN_DEFAULTS: &str = include_str!("../open_defaults.toml");

/// That of a new server.
pub const STARTING_DEFAULTS: &str = include_str!("../starting_defaults.toml");

/// Whom a list names, besides the admins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whom {
    /// Everybody.
    Everyone,
    /// The role that exists at the start.
    Members,
    /// Nobody else.
    Admins,
}

impl Whom {
    /// The list, as the file writes it.
    pub fn in_file(self) -> &'static str {
        match self {
            Self::Everyone => "[\"Tout le monde\"]",
            Self::Members => "[\"Membre\"]",
            Self::Admins => "[]",
        }
    }
}

/// The list of these roles for an action.
pub fn allow_roles(action: ChannelAction, roles: &[u64]) -> SettingValue {
    let roles = roles.iter().copied().map(role_id).collect();
    let roles = RoleIds::new(roles).unwrap();
    SettingValue::Allowed { action, roles }
}

/// The list of an action.
pub fn allow(action: ChannelAction, whom: Whom) -> SettingValue {
    match whom {
        Whom::Everyone => allow_roles(action, &[EVERYONE]),
        Whom::Members => allow_roles(action, &[MEMBER]),
        Whom::Admins => allow_roles(action, &[]),
    }
}

/// Request that gives a scope this value of its own.
pub fn set(scope: SettingsScope, value: SettingValue) -> ClientMessage {
    ClientMessage::Settings(SettingsRequest::SetSetting {
        scope,
        value,
        confirmed: None,
    })
}

/// The same, for a channel.
pub fn set_in(channel_id: ChannelId, value: SettingValue) -> ClientMessage {
    set(SettingsScope::Channel { channel_id }, value)
}

/// Request that makes a scope follow what is above again.
pub fn reset(scope: SettingsScope, key: SettingKey) -> ClientMessage {
    ClientMessage::Settings(SettingsRequest::ResetSetting {
        scope,
        key,
        confirmed: None,
    })
}

/// Request that makes a scope follow what is above again, for everything.
pub fn reset_all(scope: SettingsScope) -> ClientMessage {
    ClientMessage::Settings(SettingsRequest::ResetSettings {
        scope,
        confirmed: None,
    })
}

/// The same request, which agrees to this impact (F596, F609, F614).
pub fn agreeing(mut request: ClientMessage, impact: ImpactId) -> ClientMessage {
    match &mut request {
        ClientMessage::MoveChannel { confirmed, .. }
        | ClientMessage::DeleteCategory { confirmed, .. }
        | ClientMessage::Settings(
            SettingsRequest::SetSetting { confirmed, .. }
            | SettingsRequest::ResetSetting { confirmed, .. }
            | SettingsRequest::ResetSettings { confirmed, .. },
        )
        | ClientMessage::Roles(
            RoleRequest::SetRoleParent { confirmed, .. }
            | RoleRequest::DeleteRole { confirmed, .. },
        ) => *confirmed = Some(impact),
        other => panic!("nothing to agree to in {other:?}"),
    }
    request
}

/// May whoever is told these channels do this in the one of this name?
pub fn may(channels: &[ChannelInfo], name: &str, action: ChannelAction) -> bool {
    let mut channels = channels.iter();
    let channel = channels.find(|channel| channel.name.as_str() == name);
    channel.unwrap().can.contains(action)
}

/// Opens to everyone, in full and to write in it, a channel of a migrated
/// database, whose channels all follow the server, for the members (X193): an
/// admin of the token does it. Since arrival, nobody would read what precedes
/// (F608).
pub async fn open_migrated(server: &RunningServer, channel_id: ChannelId) {
    let chief = Client::new();
    let connecting = chief.connect(server.local_addr(), "migrateur", None);
    let mut chief = connecting.await.unwrap();
    let token = server.admin_token().unwrap();
    chief.redeem_admin_token(token).await.unwrap();
    for action in [ChannelAction::View, ChannelAction::Write] {
        let everyone = allow(action, Whom::Everyone);
        let opened = chief.set_channel_setting(channel_id, everyone).await;
        opened.unwrap();
    }
    let history = SettingValue::History {
        history: HistoryMode::Full,
    };
    let full = chief.set_channel_setting(channel_id, history).await;
    full.unwrap();
    chief.close().await.unwrap();
}
