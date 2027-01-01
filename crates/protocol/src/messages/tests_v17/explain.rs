//! « See as » (F610): its request, its answer, and each reason.

use super::settings::{assert_settings_request, role_ids};
use super::*;

#[test]
fn a_role_or_a_member_is_explained_in_a_channel() {
    let channel_id = ChannelId::new(2).unwrap();
    for (subject, written) in [
        (
            AccessSubject::Role { role_id: role(4) },
            json!({"kind": "role", "role_id": 4}),
        ),
        (
            AccessSubject::Member { user_id: user(7) },
            json!({"kind": "member", "user_id": 7}),
        ),
    ] {
        assert_settings_request(
            SettingsRequest::ExplainAccess {
                channel_id,
                subject,
            },
            json!({"type": "explain_access", "channel_id": 2, "subject": written}),
        );
    }
}

#[test]
fn each_answer_says_why() {
    let from = SettingsScope::Category {
        category_id: CategoryId::new(2).unwrap(),
    };
    let role_id = role(7);
    let roles = || role_ids(&[7, 4]);
    let place = json!({"kind": "category", "category_id": 2});
    let answers = [
        (
            AccessAnswer::Yes(AccessGrant::Admin),
            "yes",
            json!({"kind": "admin"}),
        ),
        (
            AccessAnswer::Yes(AccessGrant::Role { role_id, from }),
            "yes",
            json!({"kind": "role", "role_id": 7, "from": place}),
        ),
        (
            AccessAnswer::Yes(AccessGrant::Moved),
            "yes",
            json!({"kind": "moved"}),
        ),
        (
            AccessAnswer::No(AccessLack::Roles {
                roles: roles(),
                from,
            }),
            "no",
            json!({"kind": "roles", "roles": [7, 4], "from": place}),
        ),
        (
            AccessAnswer::No(AccessLack::Hidden {
                roles: roles(),
                from,
            }),
            "no",
            json!({"kind": "hidden", "roles": [7, 4], "from": place}),
        ),
        (
            AccessAnswer::No(AccessLack::SwitchedOff),
            "no",
            json!({"kind": "switched_off"}),
        ),
    ];
    for (answer, said, why) in answers {
        let explained = ExplainedAction {
            action: ChannelAction::Launch,
            answer,
        };
        let event = SettingsEvent::AccessExplained {
            channel_id: ChannelId::new(5).unwrap(),
            subject: AccessSubject::Role { role_id: role(4) },
            actions: ExplainedActions::new(vec![explained]).unwrap(),
        };
        let expected = json!({"type": "access_explained", "channel_id": 5,
            "subject": {"kind": "role", "role_id": 4},
            "actions": [{"action": "launch", "answer": said, "why": why}]});
        assert_json(ServerMessage::Settings(event), expected);
    }
}
