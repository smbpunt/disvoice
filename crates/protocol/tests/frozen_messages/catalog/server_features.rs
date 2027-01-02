//! Profiles and conversations.

use disvoice_protocol::{ServerMessage as M, *};

use super::Examples;
use super::chat::full;
use super::shared::*;
use super::state::{every_protection, features, standing, unread};

pub fn examples() -> Examples<M> {
    let mut all = profiles();
    all.extend(conversations());
    all.extend(updates());
    all.extend(people());
    all
}

fn profiles() -> Examples<M> {
    let profile = |profile| {
        ServerMessage::Profile(ProfileEvent::Profile {
            request_id: REQUEST,
            profile,
        })
    };
    let status = |status| {
        ServerMessage::Profile(ProfileEvent::StatusChanged {
            user_id: id(7),
            status,
        })
    };
    let moderated = |action| ServerMessage::Profile(ProfileEvent::ProfileModerated { action });
    let avatar = |avatar: Option<&str>| {
        ServerMessage::Profile(ProfileEvent::AvatarChanged {
            user_id: id(7),
            avatar: avatar.map(text),
        })
    };
    let bare = |direct| Profile {
        user_id: id(8),
        nickname: text("sacha"),
        standing: standing(&[3], &[]),
        status: None,
        tagline: None,
        links: ProfileLinks::new(Vec::new()).unwrap(),
        avatar: None,
        member_since: later(0),
        message_count: int(0),
        direct,
    };
    let links = vec![ProfileLink {
        site: LinkSite::Github,
        handle: text("camille.exemple"),
    }];
    let full = Profile {
        standing: every_protection(),
        status: Some(Status::DoNotDisturb),
        tagline: Some(text("de retour lundi")),
        links: ProfileLinks::new(links).unwrap(),
        avatar: Some(text("a7")),
        message_count: int(340),
        ..bare(DirectAvailability::Available)
    };
    vec![
        (
            "",
            ServerMessage::Profile(ProfileEvent::NicknameChanged {
                user_id: id(7),
                nickname: text("camille"),
            }),
        ),
        ("online", status(Status::Online)),
        ("away", status(Status::Away)),
        ("do not disturb", status(Status::DoNotDisturb)),
        ("invisible", status(Status::Invisible)),
        (
            "",
            ServerMessage::Profile(ProfileEvent::ProfileChanged { user_id: id(7) }),
        ),
        ("nickname", moderated(ProfileModeration::NicknameChanged)),
        ("tagline", moderated(ProfileModeration::TaglineCleared)),
        ("link", moderated(ProfileModeration::LinkRemoved)),
        ("avatar", moderated(ProfileModeration::AvatarRemoved)),
        ("chosen", avatar(Some("a7"))),
        ("removed", avatar(None)),
        ("full", profile(full)),
        ("bare", profile(bare(DirectAvailability::Refused))),
        ("banned", profile(bare(DirectAvailability::Banned))),
        (
            "",
            ServerMessage::Profile(ProfileEvent::ProfileFeaturesChanged {
                features: ProfileFeatures {
                    photos: FeatureState::Disabled,
                    links: FeatureState::Enabled,
                    taglines: FeatureState::Enabled,
                },
            }),
        ),
        (
            "",
            ServerMessage::Profile(ProfileEvent::MemberCountChanged { count: int(41) }),
        ),
    ]
}

fn participants() -> Participants {
    let participant = |number, nickname, avatar: Option<&str>, seen| Participant {
        user_id: id(number),
        nickname: text(nickname),
        avatar: avatar.map(text),
        joined_at: later(number as i64),
        seen,
    };
    list(vec![
        participant(7, "camille", Some("a7"), Some(id(90))),
        participant(8, "sacha", None, None),
    ])
}

fn group() -> Conversation {
    let last_message = ChatMessage {
        channel_id: id(50),
        ..full(90)
    };
    Conversation::new(ConversationParts {
        channel_id: id(50),
        kind: ConversationKind::Group,
        name: Some(text("Le raid")),
        manager: Some(id(7)),
        participants: participants(),
        state: ConversationState::Open,
        created_at: later(0),
        activity_at: later(9_000),
        last_message: Some(last_message),
        unread: unread(50),
    })
    .unwrap()
}

fn direct(state: ConversationState) -> Conversation {
    Conversation::new(ConversationParts {
        channel_id: id(51),
        kind: ConversationKind::Direct,
        name: None,
        manager: None,
        participants: participants(),
        state,
        created_at: later(0),
        activity_at: later(8_000),
        last_message: None,
        unread: unread(51),
    })
    .unwrap()
}

fn conversations() -> Examples<M> {
    let conversation = |conversation| {
        ServerMessage::Direct(DirectEvent::Conversation {
            request_id: REQUEST,
            conversation,
        })
    };
    let opened =
        |conversation| ServerMessage::Direct(DirectEvent::ConversationOpened { conversation });
    vec![
        ("group", conversation(group())),
        ("open", conversation(direct(ConversationState::Open))),
        (
            "read only",
            conversation(direct(ConversationState::ReadOnly)),
        ),
        ("refused", conversation(direct(ConversationState::Refused))),
        (
            "",
            ServerMessage::Direct(DirectEvent::Conversations {
                request_id: REQUEST,
                conversations: list(vec![group(), direct(ConversationState::Open)]),
                state: HistoryState::More,
            }),
        ),
        ("group", opened(group())),
        ("direct", opened(direct(ConversationState::Open))),
        (
            "",
            ServerMessage::Direct(DirectEvent::ConversationClosed { channel_id: id(50) }),
        ),
        (
            "",
            ServerMessage::Direct(DirectEvent::Typing {
                channel_id: id(50),
                user_id: id(8),
            }),
        ),
        (
            "",
            ServerMessage::Direct(DirectEvent::ReadReceipt {
                channel_id: id(50),
                user_id: id(8),
                message_id: id(90),
            }),
        ),
    ]
}

fn updates() -> Examples<M> {
    let updated = |name: Option<&str>, manager, state, change| {
        let update = ConversationUpdate::new(ConversationUpdateParts {
            channel_id: id(50),
            name: name.map(text),
            manager,
            participants: participants(),
            state,
            change,
        });
        ServerMessage::Direct(DirectEvent::ConversationUpdated(update.unwrap()))
    };
    let group = |change| {
        let manager = Some(id(7));
        updated(Some("Le raid"), manager, ConversationState::Open, change)
    };
    let user_id = id(8);
    vec![
        ("joined", group(ConversationChange::Joined { user_id })),
        ("left", group(ConversationChange::Left { user_id })),
        ("removed", group(ConversationChange::Removed { user_id })),
        ("renamed", group(ConversationChange::Renamed)),
        ("manager changed", group(ConversationChange::ManagerChanged)),
        (
            "state changed",
            updated(
                None,
                None,
                ConversationState::ReadOnly,
                ConversationChange::StateChanged,
            ),
        ),
    ]
}

fn people() -> Examples<M> {
    let blocked = |number, avatar: Option<&str>| BlockedUser {
        user_id: id(number),
        nickname: text("sacha"),
        avatar: avatar.map(text),
    };
    let found = |number, avatar: Option<&str>, direct| MemberMatch {
        user_id: id(number),
        nickname: text("camille"),
        avatar: avatar.map(text),
        direct,
    };
    let photo = |photo: Option<&str>| {
        ServerMessage::Direct(DirectEvent::ServerPhotoChanged {
            photo: photo.map(text),
        })
    };
    vec![
        (
            "",
            ServerMessage::Direct(DirectEvent::BlockedUsers {
                request_id: REQUEST,
                users: list(vec![blocked(8, Some("a8")), blocked(9, None)]),
            }),
        ),
        (
            "",
            ServerMessage::Direct(DirectEvent::Members {
                request_id: REQUEST,
                members: list(vec![
                    found(7, Some("a7"), DirectAvailability::Available),
                    found(8, None, DirectAvailability::Refused),
                ]),
            }),
        ),
        ("chosen", photo(Some("s1"))),
        ("removed", photo(None)),
        (
            "",
            ServerMessage::Direct(DirectEvent::ServerFeaturesChanged {
                features: features(),
            }),
        ),
    ]
}
