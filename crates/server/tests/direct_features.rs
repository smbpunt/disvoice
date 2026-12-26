//! Direct messages and groups switched off by the server (T124, F340,
//! F367), against a real server: `[direct_messages]` in the file, applied
//! live and seen by every session; each request refused, deleting one's
//! own message included, but an empty list and the blocks served; nothing
//! erased, everything back once on again.

mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod gifs_common;
mod raw_common;
mod storage_common;

use blocking_common::{GENERAL, apply_edited, block, fetch_blocked, set_policy, unblock};
use common::{Client, config, config_with_admin};
use direct_common::{ask_direct, create_group, direct_with, group_with, list, places};
use disvoice_protocol::{
    BeginUpload, ChangeAction, ChannelId, ChatMessage, ClientMessage, ConversationName,
    DirectEvent, DirectPolicy, DirectRequest, Emoji, ErrorCode, FeatureState, FileRequest, GifId,
    GroupInvitees, HistoryAnchor, HistoryState, MemberQuery, MessageBody, MessageId,
    OutgoingContent, SearchQuery, SearchScope, SendGif, ServerFeatures, ServerMessage, UploadIds,
    UploadTarget, UserId,
};
use files_common::{Session, get};
use gifs_common::{gif_bytes, gif_named, import};
use storage_common::{history, start_server};

/// The file with direct messages (`enabled`) or groups (`groups`) set to
/// `on`.
fn switched(toml: &str, key: &str, on: bool) -> String {
    let (from, to) = (format!("{key} = {}", !on), format!("{key} = {on}"));
    let start = toml.find("[direct_messages]").expect("section written");
    let (head, tail) = toml.split_at(start);
    format!("{head}{}", tail.replacen(&from, &to, 1))
}

/// `server_features_changed` with these switches.
fn features_changed(direct_messages: FeatureState, groups: FeatureState) -> ServerMessage {
    let features = ServerFeatures {
        playback: FeatureState::Disabled,
        music: FeatureState::Disabled,
        direct_messages,
        groups,
        server_photo: FeatureState::Enabled,
        link_previews: FeatureState::Enabled,
    };
    ServerMessage::Direct(DirectEvent::ServerFeaturesChanged { features })
}

const ON: FeatureState = FeatureState::Enabled;
const OFF: FeatureState = FeatureState::Disabled;

/// F340, F367: switched off live, seen by everyone; every request of a
/// conversation refused, deleting one's own message and the download of
/// its files included; an empty list; blocks and the policy still served;
/// switched on again, everything is there.
#[tokio::test]
async fn disabled_direct_messages_refuse_everything_and_erase_nothing() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob_client = Client::new();
    let mut bob = Session::open(address, &bob_client, "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    let upload = alice.upload(address, place, "privé.bin", &[7; 16]).await;
    let mine = alice.send(place, Some("privé"), &[upload]).await.unwrap();
    let group = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    import(&mut root, address, "danse", &gif_bytes("d"))
        .await
        .unwrap();
    let gif = gif_named(&mut alice, "danse").await;
    let actions = apply_edited(&mut root, |toml| switched(toml, "enabled", false)).await;
    assert_eq!(actions, [ChangeAction::Modify]);
    let off = features_changed(OFF, ON);
    alice.wait_for(|m| *m == off).await;
    bob.wait_for(|m| *m == off).await;
    let invitees = [bob.user_id, carol.user_id];
    drop(bob);
    let bob = Session::open(address, &bob_client, "bob").await;
    assert!(bob.server.unread.iter().all(|u| u.channel_id != place));
    refused_everywhere(&mut alice, (place, group), (&mine, gif), invitees).await;
    let file = format!("/files/{}", mine.content.attachments()[0].id);
    assert_eq!(get(address, Some(&alice.token), &file).await.status, 404);
    let listed = list(&mut alice).await;
    assert!(listed.conversations.is_empty());
    assert_eq!(listed.state, HistoryState::Complete);
    blocks_still_served(&mut alice, carol.user_id).await;
    let actions = apply_edited(&mut root, |toml| switched(toml, "enabled", true)).await;
    assert_eq!(actions, [ChangeAction::Modify]);
    alice.wait_for(|m| *m == features_changed(ON, ON)).await;
    assert_eq!(
        places(&list(&mut alice).await.conversations),
        [group, place]
    );
    assert_eq!(
        history(&mut alice, place).await,
        std::slice::from_ref(&mine)
    );
    assert_eq!(get(address, Some(&alice.token), &file).await.status, 200);
    server.shutdown().await;
}

/// Blocks and the policy are still served, direct messages switched off.
async fn blocks_still_served(session: &mut Session, other: UserId) {
    assert_eq!(block(session, other).await, Ok(()));
    assert_eq!(fetch_blocked(session).await.len(), 1);
    assert_eq!(unblock(session, other).await, Ok(()));
    assert_eq!(set_policy(session, DirectPolicy::Nobody).await, Ok(()));
}

/// Every request on the conversations or their messages, but the list
/// and the blocks.
fn conversation_requests(
    (place, group): (ChannelId, ChannelId),
    message: (MessageId, GifId),
    invitees: [UserId; 2],
) -> Vec<ClientMessage> {
    let mut requests = place_requests(place, message.1);
    requests.extend(message_requests(message.0));
    requests.push(ClientMessage::MarkRead {
        channel_id: place,
        message_id: message.0,
    });
    let direct = direct_requests((place, group), invitees);
    requests.extend(direct.into_iter().map(ClientMessage::Direct));
    requests
}

/// The chat requests on `place`.
fn place_requests(place: ChannelId, gif_id: GifId) -> Vec<ClientMessage> {
    let file = files_common::file("a.bin", 4);
    vec![
        ClientMessage::FetchHistory {
            channel_id: place,
            anchor: HistoryAnchor::Latest,
        },
        ClientMessage::FetchPins {
            channel_id: place,
            before: None,
        },
        ClientMessage::SearchMessages {
            scope: SearchScope::Channel { channel_id: place },
            query: SearchQuery::new("privé").unwrap(),
            before: None,
        },
        ClientMessage::SendMessage {
            channel_id: place,
            content: OutgoingContent::new(
                Some(MessageBody::new("encore").unwrap()),
                UploadIds::default(),
            )
            .unwrap(),
            reply_to: None,
        },
        ClientMessage::Files(FileRequest::BeginUpload(
            BeginUpload::new(UploadTarget::Channel { channel_id: place }, file).unwrap(),
        )),
        ClientMessage::Files(FileRequest::SendGif(SendGif {
            channel_id: place,
            gif_id,
            reply_to: None,
        })),
    ]
}

/// The chat requests on the message `message_id`.
fn message_requests(message_id: MessageId) -> Vec<ClientMessage> {
    let emoji = || Emoji::new("👍").unwrap();
    vec![
        ClientMessage::FetchReactors {
            message_id,
            emoji: emoji(),
        },
        ClientMessage::EditMessage {
            message_id,
            body: Some(MessageBody::new("changé").unwrap()),
            remove_attachments: Default::default(),
        },
        ClientMessage::DeleteMessage { message_id },
        ClientMessage::AddReaction {
            message_id,
            emoji: emoji(),
        },
        ClientMessage::RemoveReaction {
            message_id,
            emoji: emoji(),
        },
        ClientMessage::PinMessage { message_id },
        ClientMessage::UnpinMessage { message_id },
    ]
}

/// The requests of the conversations themselves.
fn direct_requests(
    (place, group): (ChannelId, ChannelId),
    invitees: [UserId; 2],
) -> Vec<DirectRequest> {
    vec![
        DirectRequest::OpenDirect {
            user_id: invitees[0],
        },
        DirectRequest::CreateGroup {
            user_ids: GroupInvitees::new(invitees.to_vec()).unwrap(),
            name: None,
        },
        DirectRequest::SearchMembers {
            query: MemberQuery::new("bo").unwrap(),
        },
        DirectRequest::HideConversation { channel_id: place },
        DirectRequest::Typing { channel_id: group },
        DirectRequest::AddParticipant {
            channel_id: group,
            user_id: invitees[0],
        },
        DirectRequest::RemoveParticipant {
            channel_id: group,
            user_id: invitees[1],
        },
        DirectRequest::RenameConversation {
            channel_id: group,
            name: Some(ConversationName::new("nouveau").unwrap()),
        },
        DirectRequest::LeaveConversation { channel_id: group },
    ]
}

/// Each request of a conversation, by `session`, is refused with
/// `direct_messages_disabled`.
async fn refused_everywhere(
    session: &mut Session,
    places: (ChannelId, ChannelId),
    (mine, gif): (&ChatMessage, GifId),
    invitees: [UserId; 2],
) {
    let disabled = Err(ErrorCode::DirectMessagesDisabled);
    for request in conversation_requests(places, (mine.id, gif), invitees) {
        assert_eq!(
            session.ask(request.clone()).await.0,
            disabled,
            "{request:?}"
        );
    }
}

/// F340: groups switched off refuse the groups only, and the list and the
/// unread show the direct messages alone.
#[tokio::test]
async fn disabled_groups_refuse_the_groups_only() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let bob_client = Client::new();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &bob_client, "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    alice.send(place, Some("salut"), &[]).await.unwrap();
    let group = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    alice.send(group, Some("à tous"), &[]).await.unwrap();
    let actions = apply_edited(&mut root, |toml| switched(toml, "groups", false)).await;
    assert_eq!(actions, [ChangeAction::Modify]);
    alice.wait_for(|m| *m == features_changed(ON, OFF)).await;
    drop(bob);
    let bob = Session::open(address, &bob_client, "bob").await;
    assert_eq!(bob.server.features.groups, OFF);
    let unread: Vec<_> = bob.server.unread.iter().map(|u| u.channel_id).collect();
    assert!(
        unread.contains(&place) && !unread.contains(&group),
        "{unread:?}"
    );
    assert_eq!(places(&list(&mut alice).await.conversations), [place]);
    let disabled = Err(ErrorCode::GroupsDisabled);
    let invitees = [bob.user_id, carol.user_id];
    let created = create_group(&mut alice, &invitees, None).await.map(|_| ());
    assert_eq!(created, disabled);
    let sent = alice.send(group, Some("encore"), &[]).await.map(|_| ());
    assert_eq!(sent, disabled);
    let leave = DirectRequest::LeaveConversation { channel_id: group };
    assert_eq!(ask_direct(&mut alice, leave).await, disabled);
    assert!(alice.send(place, Some("ça marche"), &[]).await.is_ok());
    server.shutdown().await;
}

/// F367: the switches of the file are read at the creation of the server,
/// and the `welcome` gives them.
#[tokio::test]
async fn the_file_switches_direct_messages_off() {
    let data = tempfile::tempdir().unwrap();
    let file = format!("{GENERAL}[direct_messages]\nenabled = false\ngroups = false\n");
    let (server, _clock) = start_server(config(&file), data.path()).await;
    let alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    assert_eq!(alice.server.features.direct_messages, OFF);
    assert_eq!(alice.server.features.groups, OFF);
    server.shutdown().await;
}
