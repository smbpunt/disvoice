//! Members, roles, and settings of the channels.

use disvoice_protocol::{ClientMessage as M, *};

use super::Examples;
use super::shared::*;

pub fn examples() -> Examples<M> {
    let mut all = members();
    all.extend(roles());
    all.extend(role_rights());
    all.extend(settings());
    all.extend(resets());
    all
}

fn members() -> Examples<M> {
    let offline = |query: Option<&str>, filter, after| {
        ClientMessage::Members(MemberRequest::FetchOfflineMembers {
            query: query.map(text),
            filter,
            after,
        })
    };
    let after = |last_seen| {
        Some(OfflineCursor {
            last_seen,
            user_id: id(8),
        })
    };
    let bans = |query: Option<&str>, after| {
        ClientMessage::Members(MemberRequest::FetchBans {
            query: query.map(text),
            after,
        })
    };
    vec![
        ("first page", offline(None, MemberFilter::Everyone, None)),
        (
            "visitors searched, next page",
            offline(Some("cam"), MemberFilter::Visitors, after(Some(later(0)))),
        ),
        (
            "a role, after someone of unknown date",
            offline(None, MemberFilter::Role { role_id: id(4) }, after(None)),
        ),
        ("first page", bans(None, None)),
        (
            "searched, next page",
            bans(
                Some("cam"),
                Some(BanCursor {
                    banned_at: later(0),
                    public_key: PublicKey::from_bytes([0xa1; 32]),
                }),
            ),
        ),
    ]
}

/// One label for each color, in the order of [`COLORS`].
const COLOR_LABELS: [&str; 9] = [
    "white",
    "blue",
    "green",
    "purple",
    "pink",
    "orange",
    "turquoise",
    "yellow",
    "gray",
];

fn roles() -> Examples<M> {
    let (role_id, parent_id) = (id(6), id(3));
    let confirmed = Some(ImpactId::from_bytes([0xd4; 32]));
    let parent = |confirmed| {
        ClientMessage::Roles(RoleRequest::SetRoleParent {
            role_id,
            parent_id,
            confirmed,
        })
    };
    let delete = |confirmed| ClientMessage::Roles(RoleRequest::DeleteRole { role_id, confirmed });
    let colors = COLOR_LABELS.into_iter().zip(COLORS).map(|(label, color)| {
        let request = RoleRequest::SetRoleColor { role_id, color };
        (label, ClientMessage::Roles(request))
    });
    let mut all: Examples<M> = colors.collect();
    all.extend([
        (
            "",
            ClientMessage::Roles(RoleRequest::CreateRole {
                name: text("Modo"),
                color: RoleColor::Green,
                parent_id,
            }),
        ),
        (
            "",
            ClientMessage::Roles(RoleRequest::RenameRole {
                role_id,
                name: text("Habitués"),
            }),
        ),
        (
            "",
            ClientMessage::Roles(RoleRequest::MoveRole {
                role_id,
                position: Position(1),
            }),
        ),
        ("asked", parent(None)),
        ("confirmed", parent(confirmed)),
        ("asked", delete(None)),
        ("confirmed", delete(confirmed)),
    ]);
    all
}

/// One label for each right, in the order of [`RIGHTS`].
const RIGHT_LABELS: [&str; 7] = [
    "manage channels",
    "moderate messages",
    "moderate voice",
    "manage members",
    "give roles",
    "manage gifs",
    "see members",
];

fn role_rights() -> Examples<M> {
    let (user_id, role_id) = (id(8), id(6));
    let set = |right, state| {
        ClientMessage::Roles(RoleRequest::SetRoleRight {
            role_id,
            right,
            state,
        })
    };
    let given = RIGHT_LABELS.into_iter().zip(RIGHTS);
    let given = given.map(|(label, right)| (label, set(right, RightState::Given)));
    let mut all: Examples<M> = given.collect();
    all.extend([
        (
            "taken back",
            set(ServerRight::SeeMembers, RightState::NotGiven),
        ),
        (
            "",
            ClientMessage::Roles(RoleRequest::GrantRole { user_id, role_id }),
        ),
        (
            "",
            ClientMessage::Roles(RoleRequest::RevokeRole { user_id, role_id }),
        ),
    ]);
    all
}

/// One label for each action, in the order of [`ACTIONS`].
const ACTION_LABELS: [&str; 10] = [
    "view",
    "write",
    "react",
    "send files",
    "mention everyone",
    "speak",
    "share",
    "webcam",
    "launch",
    "control",
];

fn settings() -> Examples<M> {
    let set = |scope, value, confirmed| {
        ClientMessage::Settings(SettingsRequest::SetSetting {
            scope,
            value,
            confirmed,
        })
    };
    let actions = ACTION_LABELS.into_iter().zip(ACTIONS);
    let mut all: Examples<M> = actions
        .map(|(label, action)| {
            let roles = list(ids(&[3, 4]));
            (
                label,
                set(in_channel(4), SettingValue::Allowed { action, roles }, None),
            )
        })
        .collect();
    let history = |history| SettingValue::History { history };
    let formatting = |formatting| SettingValue::Formatting { formatting };
    let kept = [
        "files: forever",
        "files: 7",
        "files: 30",
        "files: 90",
        "files: 365",
    ];
    all.extend(kept.into_iter().zip(RETENTIONS).map(|(label, keep_files)| {
        let value = SettingValue::KeepFiles { keep_files };
        (label, set(in_category(3), value, None))
    }));
    all.extend([
        (
            "nobody, confirmed",
            set(
                SERVER,
                SettingValue::Allowed {
                    action: ChannelAction::View,
                    roles: list(Vec::new()),
                },
                Some(ImpactId::from_bytes([0xd4; 32])),
            ),
        ),
        (
            "whole history",
            set(SERVER, history(HistoryMode::Full), None),
        ),
        (
            "history since the arrival",
            set(SERVER, history(HistoryMode::SinceJoin), None),
        ),
        (
            "formatting enabled",
            set(SERVER, formatting(ChannelFormatting::Enabled), None),
        ),
        (
            "formatting disabled",
            set(SERVER, formatting(ChannelFormatting::Disabled), None),
        ),
        (
            "messages",
            set(
                SERVER,
                SettingValue::KeepMessages {
                    keep_messages: Retention::Days90,
                },
                None,
            ),
        ),
        (
            "bitrate",
            set(
                SERVER,
                SettingValue::Bitrate {
                    bitrate: Bitrate::from_kbps(96).unwrap(),
                },
                None,
            ),
        ),
    ]);
    all
}

fn resets() -> Examples<M> {
    let scope = in_channel(4);
    let confirmed = Some(ImpactId::from_bytes([0xd4; 32]));
    let reset = |key, confirmed| {
        ClientMessage::Settings(SettingsRequest::ResetSetting {
            scope,
            key,
            confirmed,
        })
    };
    let every =
        |confirmed| ClientMessage::Settings(SettingsRequest::ResetSettings { scope, confirmed });
    let explain = |subject| {
        ClientMessage::Settings(SettingsRequest::ExplainAccess {
            channel_id: id(4),
            subject,
        })
    };
    let action = ChannelAction::Speak;
    vec![
        (
            "",
            ClientMessage::Settings(SettingsRequest::FetchSettings { scope }),
        ),
        (
            "an action, confirmed",
            reset(SettingKey::Allowed { action }, confirmed),
        ),
        ("history", reset(SettingKey::History, None)),
        ("formatting", reset(SettingKey::Formatting, None)),
        ("files", reset(SettingKey::KeepFiles, None)),
        ("messages", reset(SettingKey::KeepMessages, None)),
        ("bitrate", reset(SettingKey::Bitrate, None)),
        ("asked", every(None)),
        ("confirmed", every(confirmed)),
        ("a role", explain(AccessSubject::Role { role_id: id(4) })),
        (
            "a member",
            explain(AccessSubject::Member { user_id: id(8) }),
        ),
    ]
}
