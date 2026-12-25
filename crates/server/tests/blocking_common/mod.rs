//! Tools for the tests of T124: block, refuse direct messages, search a
//! member, ban, and switch direct messages off through the configuration,
//! on raw sessions.

#![allow(dead_code)]

use disvoice_protocol::{
    BanDuration, BlockedUser, ChangeAction, ClientMessage, ConfigEvent, ConfigRequest, ConfigText,
    DeletionPolicy, DirectEvent, DirectPolicy, DirectRequest, ErrorCode, MemberMatch, MemberQuery,
    PublicKey, ServerMessage, UserId,
};

use crate::direct_common::ask_direct;
use crate::files_common::Session;

/// One text channel open to everyone.
pub const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n";

/// `block_user`.
pub async fn block(session: &mut Session, user_id: UserId) -> Result<(), ErrorCode> {
    ask_direct(session, DirectRequest::BlockUser { user_id }).await
}

/// `unblock_user`.
pub async fn unblock(session: &mut Session, user_id: UserId) -> Result<(), ErrorCode> {
    ask_direct(session, DirectRequest::UnblockUser { user_id }).await
}

/// `set_direct_policy`.
pub async fn set_policy(session: &mut Session, policy: DirectPolicy) -> Result<(), ErrorCode> {
    ask_direct(session, DirectRequest::SetDirectPolicy { policy }).await
}

/// The answer of `request`, received before or after its `ack`.
async fn answer<T>(
    session: &mut Session,
    request: ClientMessage,
    wanted: impl Fn(&ServerMessage) -> Option<T>,
) -> Result<T, ErrorCode> {
    let (result, before) = session.ask(request).await;
    result?;
    if let Some(found) = before.iter().find_map(&wanted) {
        return Ok(found);
    }
    let message = session.wait_for(|m| wanted(m).is_some()).await;
    Ok(wanted(&message).expect("answer"))
}

/// `fetch_blocked`: the `blocked_users`.
pub async fn fetch_blocked(session: &mut Session) -> Vec<BlockedUser> {
    let request = ClientMessage::Direct(DirectRequest::FetchBlocked);
    answer(session, request, |m| match m {
        ServerMessage::Direct(DirectEvent::BlockedUsers { users, .. }) => {
            Some(users.as_slice().to_vec())
        }
        _ => None,
    })
    .await
    .unwrap()
}

/// `search_members`: the `members`, or the refusal.
pub async fn search(session: &mut Session, query: &str) -> Result<Vec<MemberMatch>, ErrorCode> {
    let query = MemberQuery::new(query).unwrap();
    let request = ClientMessage::Direct(DirectRequest::SearchMembers { query });
    answer(session, request, |m| match m {
        ServerMessage::Direct(DirectEvent::Members { members, .. }) => {
            Some(members.as_slice().to_vec())
        }
        _ => None,
    })
    .await
}

/// Nicknames of the members found, in order.
pub fn nicknames(found: &[MemberMatch]) -> Vec<String> {
    found
        .iter()
        .map(|m| m.nickname.as_str().to_owned())
        .collect()
}

/// `ban`, permanent, as `admin`.
pub async fn ban(admin: &mut Session, user_id: UserId) {
    let request = ClientMessage::Ban {
        user_id,
        duration: BanDuration::Permanent,
    };
    assert_eq!(admin.ask(request).await.0, Ok(()));
}

/// `unban`, as `admin`.
pub async fn unban(admin: &mut Session, public_key: PublicKey) {
    let request = ClientMessage::Unban { public_key };
    assert_eq!(admin.ask(request).await.0, Ok(()));
}

/// `kick`, as `admin`.
pub async fn kick(admin: &mut Session, user_id: UserId) {
    let request = ClientMessage::Kick { user_id };
    assert_eq!(admin.ask(request).await.0, Ok(()));
}

/// Applies the current configuration, edited by `edit`, as `admin`: the
/// actions of the changes applied. Deletions are refused.
pub async fn apply_edited(admin: &mut Session, edit: impl Fn(&str) -> String) -> Vec<ChangeAction> {
    apply_edited_with(admin, DeletionPolicy::Refuse, edit).await
}

/// Same, deletions handled by `deletions`.
pub async fn apply_edited_with(
    admin: &mut Session,
    deletions: DeletionPolicy,
    edit: impl Fn(&str) -> String,
) -> Vec<ChangeAction> {
    let request = ClientMessage::Config(ConfigRequest::GetConfig);
    let (toml, revision) = answer(admin, request, |m| match m {
        ServerMessage::Config(ConfigEvent::Config { toml, revision }) => {
            Some((toml.clone(), *revision))
        }
        _ => None,
    })
    .await
    .unwrap();
    let edited = edit(toml.as_str());
    assert_ne!(edited, toml.as_str(), "the edit changes nothing");
    let apply = ClientMessage::Config(ConfigRequest::ApplyConfig {
        toml: ConfigText::new(edited).unwrap(),
        base_revision: revision,
        deletions,
    });
    answer(admin, apply, |m| match m {
        ServerMessage::Config(ConfigEvent::ConfigApplied { changes, .. }) => {
            Some(changes.iter().map(|change| change.action).collect())
        }
        _ => None,
    })
    .await
    .unwrap()
}
