//! Lists of members, roles, and settings of the channels.

use disvoice_protocol::{ServerMessage as M, *};

use super::Examples;
use super::shared::*;
use super::state::{admin_access, every_protection, member_access, roles_view, standing};

pub fn examples() -> Examples<M> {
    let mut all = members();
    all.extend(roles());
    all.extend(settings());
    all.extend(explained());
    all
}

fn members() -> Examples<M> {
    let offline = |number, standing, avatar: Option<&str>, last_seen| OfflineMember {
        user_id: id(number),
        nickname: text("camille"),
        avatar: avatar.map(text),
        standing,
        last_seen,
    };
    let ban = |byte, member, expiry| Ban {
        public_key: PublicKey::from_bytes([byte; 32]),
        member,
        banned_at: later(i64::from(byte)),
        expiry,
    };
    let member = |avatar: Option<&str>| BannedMember {
        user_id: id(8),
        nickname: text("sacha"),
        avatar: avatar.map(text),
    };
    let until = BanExpiry::Until { at: later(9_000) };
    vec![
        (
            "",
            ServerMessage::Members(MemberEvent::OfflineMembers {
                request_id: REQUEST,
                members: list(vec![
                    offline(7, every_protection(), Some("a7"), Some(later(0))),
                    offline(8, standing(&[3], &[]), None, None),
                ]),
                total: int(41),
                state: HistoryState::More,
            }),
        ),
        (
            "",
            ServerMessage::Members(MemberEvent::Bans {
                request_id: REQUEST,
                bans: list(vec![
                    ban(0xa3, Some(member(Some("a8"))), until),
                    ban(0xa2, Some(member(None)), BanExpiry::Permanent),
                    ban(0xa1, None, BanExpiry::Permanent),
                ]),
                total: int(3),
                state: HistoryState::Complete,
            }),
        ),
        ("", ServerMessage::Members(MemberEvent::MembersChanged)),
    ]
}

fn roles() -> Examples<M> {
    let changed = |access| {
        ServerMessage::Roles(RoleEvent::RolesChanged {
            roles: roles_view(access),
        })
    };
    vec![
        ("to an admin", changed(admin_access())),
        ("to a member", changed(member_access())),
        (
            "",
            ServerMessage::Roles(RoleEvent::MemberRolesChanged {
                members: list(vec![MemberStanding {
                    user_id: id(7),
                    standing: every_protection(),
                }]),
            }),
        ),
    ]
}

fn own<T>(value: T, above: Option<Followed<T>>, exceptions: SettingExceptions) -> Setting<T> {
    Setting {
        state: SettingState::Own { value, above },
        exceptions,
    }
}

fn followed<T>(value: T, from: SettingsScope) -> Setting<T> {
    Setting {
        state: SettingState::Followed(Followed { value, from }),
        exceptions: SettingExceptions::None,
    }
}

fn settings() -> Examples<M> {
    let told = |scope, settings| {
        ServerMessage::Settings(SettingsEvent::Settings {
            scope,
            settings: Box::new(settings),
        })
    };
    let roles = |numbers: &[u64]| list(ids(numbers));
    let allowed = ACTIONS.map(|action| ActionSetting {
        action,
        roles: followed(roles(&[3]), SERVER),
    });
    let one = SettingExceptions::One { channel_id: id(4) };
    let several = SettingExceptions::Several { count: 5 };
    let bitrate = |kbps| Bitrate::from_kbps(kbps).unwrap();
    let above = Followed {
        value: HistoryMode::SinceJoin,
        from: in_category(3),
    };
    let server = ScopeSettings {
        allowed: list(vec![ActionSetting {
            action: ChannelAction::View,
            roles: own(roles(&[3, 4]), None, SettingExceptions::None),
        }]),
        history: own(HistoryMode::Full, None, one),
        formatting: own(ChannelFormatting::Enabled, None, several),
        keep_files: own(Retention::Days30, None, SettingExceptions::None),
        keep_messages: own(Retention::Forever, None, SettingExceptions::None),
        bitrate: Some(own(bitrate(64), None, SettingExceptions::None)),
    };
    let text_channel = ScopeSettings {
        allowed: list(allowed.to_vec()),
        history: own(HistoryMode::Full, Some(above), SettingExceptions::None),
        formatting: followed(ChannelFormatting::Disabled, in_category(3)),
        keep_files: followed(Retention::Days90, SERVER),
        keep_messages: followed(Retention::Days7, SERVER),
        bitrate: None,
    };
    vec![
        ("server", told(SERVER, server)),
        ("text channel", told(in_channel(4), text_channel)),
        ("", ServerMessage::Settings(SettingsEvent::SettingsChanged)),
    ]
}

fn explained() -> Examples<M> {
    let explained = |subject, answers: Vec<AccessAnswer>| {
        let actions = ACTIONS.into_iter().zip(answers);
        let actions = actions.map(|(action, answer)| ExplainedAction { action, answer });
        ServerMessage::Settings(SettingsEvent::AccessExplained {
            channel_id: id(4),
            subject,
            actions: list(actions.collect()),
        })
    };
    let roles = || list(ids(&[3, 4]));
    vec![
        (
            "a member",
            explained(
                AccessSubject::Member { user_id: id(8) },
                vec![
                    AccessAnswer::Yes(AccessGrant::Admin),
                    AccessAnswer::Yes(AccessGrant::Role {
                        role_id: id(4),
                        from: in_category(3),
                    }),
                    AccessAnswer::Yes(AccessGrant::Moved),
                ],
            ),
        ),
        (
            "a role",
            explained(
                AccessSubject::Role { role_id: id(4) },
                vec![
                    AccessAnswer::No(AccessLack::Roles {
                        roles: roles(),
                        from: SERVER,
                    }),
                    AccessAnswer::No(AccessLack::Hidden {
                        roles: roles(),
                        from: in_channel(4),
                    }),
                    AccessAnswer::No(AccessLack::SwitchedOff),
                ],
            ),
        ),
    ]
}
