//! Refusing direct messages (T124, T135, F334, F339, F378), against a real
//! server: two members write without prior agreement; "Refuser les MP"
//! closes new conversations and adds, and writing in a direct message
//! already open, which stays readable; the other member learns it live; an
//! admin passes; the refusing member writes first, the other cannot
//! answer; the profile says it to each.

mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod profile_common;
mod raw_common;
mod storage_common;

use blocking_common::{GENERAL, set_policy};
use common::{Client, config, config_with_admin};
use direct_common::{
    create_group, direct_with, group_with, listed, open_direct, received, updates,
};
use disvoice_protocol::{
    ClientMessage, ConversationChange, ConversationState, DirectAvailability, DirectEvent,
    DirectPolicy, ErrorCode, HistoryAnchor, MessageBody, ProfileEvent, ServerMessage,
};
use files_common::Session;
use profile_common::fetch_profile;
use storage_common::start_server;

const REFUSED: Result<(), ErrorCode> = Err(ErrorCode::DirectUnavailable);

/// F334: two members who never spoke write to each other without any
/// agreement: the first message opens the conversation for the other.
#[tokio::test]
async fn two_unrelated_members_write_without_prior_agreement() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    let sent = alice.send(place, Some("bonjour"), &[]).await.unwrap();
    let opened = bob
        .wait_for(|m| {
            matches!(
                m,
                ServerMessage::Direct(DirectEvent::ConversationOpened { .. })
            )
        })
        .await;
    assert!(matches!(opened, ServerMessage::Direct(_)));
    let got = bob
        .wait_for(|m| matches!(m, ServerMessage::MessageCreated { .. }))
        .await;
    assert_eq!(got, ServerMessage::MessageCreated { message: sent });
    assert!(bob.send(place, Some("salut"), &[]).await.is_ok());
    server.shutdown().await;
}

/// F339: a member who refuses can be reached by nobody but an admin:
/// neither a new direct message, nor a group, nor an add, nor a message in
/// a direct message already open, written to or not, even emptied, which
/// stays readable and can be opened again; the groups already shared stay
/// open; the refusing member still writes there.
#[tokio::test]
async fn a_refusal_closes_direct_messages_but_not_groups() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let mut dave = Session::open(address, &Client::new(), "dave").await;
    let erin = Session::open(address, &Client::new(), "erin").await;
    let empty = direct_with(&mut alice, bob.user_id).await;
    let emptied = direct_with(&mut carol, bob.user_id).await;
    let gone = carol
        .send(emptied, Some("bientôt effacé"), &[])
        .await
        .unwrap();
    let delete = ClientMessage::DeleteMessage {
        message_id: gone.id,
    };
    assert_eq!(carol.ask(delete).await.0, Ok(()));
    let written = carol
        .send(emptied, Some("reste lisible"), &[])
        .await
        .unwrap();
    let group = group_with(&mut dave, &[alice.user_id, erin.user_id]).await;
    let shared = group_with(&mut carol, &[bob.user_id, dave.user_id]).await;
    carol.send(shared, Some("groupe"), &[]).await.unwrap();
    assert_eq!(set_policy(&mut bob, DirectPolicy::Nobody).await, Ok(()));
    assert_eq!(
        alice.send(empty, Some("hé"), &[]).await.map(|_| ()),
        REFUSED
    );
    assert_eq!(
        open_direct(&mut dave, bob.user_id).await.map(|_| ()),
        REFUSED
    );
    let both = [bob.user_id, erin.user_id];
    assert_eq!(
        create_group(&mut dave, &both, None).await.map(|_| ()),
        REFUSED
    );
    assert_eq!(
        direct_common::add(&mut dave, group, bob.user_id).await,
        REFUSED
    );
    let again = open_direct(&mut carol, bob.user_id).await.unwrap();
    assert_eq!(again.parts().channel_id, emptied);
    assert_eq!(again.parts().state, ConversationState::Refused);
    assert_eq!(
        carol.send(emptied, Some("fermé"), &[]).await.map(|_| ()),
        REFUSED
    );
    let edit = ClientMessage::EditMessage {
        message_id: written.id,
        body: Some(MessageBody::new("modifié").unwrap()),
        remove_attachments: Default::default(),
    };
    assert_eq!(carol.ask(edit).await.0, REFUSED);
    let history = ClientMessage::FetchHistory {
        channel_id: emptied,
        anchor: HistoryAnchor::Latest,
    };
    assert_eq!(carol.ask(history).await.0, Ok(()));
    assert!(
        carol
            .send(shared, Some("le groupe reste"), &[])
            .await
            .is_ok()
    );
    assert!(bob.send(emptied, Some("moi, j'écris"), &[]).await.is_ok());
    server.shutdown().await;
}

/// F339: an admin passes the refusal, in a new direct message and in one
/// already open, by their role at the request; the refusing member writes
/// first to anyone, who cannot answer.
#[tokio::test]
async fn an_admin_passes_and_the_refusing_member_writes_first() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let opened = direct_with(&mut root, bob.user_id).await;
    root.send(opened, Some("avant"), &[]).await.unwrap();
    assert_eq!(set_policy(&mut bob, DirectPolicy::Nobody).await, Ok(()));
    assert!(root.send(opened, Some("toujours là"), &[]).await.is_ok());
    let first = direct_with(&mut bob, carol.user_id).await;
    assert!(bob.send(first, Some("je commence"), &[]).await.is_ok());
    assert_eq!(
        carol.send(first, Some("je réponds"), &[]).await.map(|_| ()),
        REFUSED
    );
    assert!(bob.send(first, Some("j'écris encore"), &[]).await.is_ok());
    server.shutdown().await;
}

/// F339: the other member of a direct message learns live that it is
/// refused, then open again: `conversation_updated` (`state_changed`),
/// `refused` for a member, `open` for an admin; their list says the same;
/// unchecked, writing comes back without reconnecting.
#[tokio::test]
async fn the_other_member_learns_the_refusal_live() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let with_carol = direct_with(&mut bob, carol.user_id).await;
    bob.send(with_carol, Some("salut"), &[]).await.unwrap();
    let with_root = direct_with(&mut bob, root.user_id).await;
    bob.send(with_root, Some("salut"), &[]).await.unwrap();
    received(&mut carol).await;
    received(&mut root).await;
    assert_eq!(set_policy(&mut bob, DirectPolicy::Nobody).await, Ok(()));
    let states = |messages: &[ServerMessage]| -> Vec<_> {
        updates(messages)
            .into_iter()
            .map(|parts| (parts.channel_id, parts.change, parts.state))
            .collect()
    };
    let changed = ConversationChange::StateChanged;
    assert_eq!(
        states(&received(&mut carol).await),
        [(with_carol, changed, ConversationState::Refused)]
    );
    assert_eq!(
        states(&received(&mut root).await),
        [(with_root, changed, ConversationState::Open)]
    );
    assert!(states(&received(&mut bob).await).is_empty(), "not to them");
    let shown = listed(&mut carol, with_carol).await.unwrap();
    assert_eq!(shown.parts().state, ConversationState::Refused);
    assert_eq!(set_policy(&mut bob, DirectPolicy::Everyone).await, Ok(()));
    assert_eq!(
        states(&received(&mut carol).await),
        [(with_carol, changed, ConversationState::Open)]
    );
    assert!(carol.send(with_carol, Some("enfin"), &[]).await.is_ok());
    server.shutdown().await;
}

/// F339, F378: the profile of a refusing member says `refused` to any
/// member, even one who already wrote with them, `available` to an admin
/// and to themselves; a change of policy is `profile_changed` to everyone,
/// the same policy an `ack` alone; the policy comes back in `welcome`.
#[tokio::test]
async fn the_profile_says_who_can_write() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let bob_client = Client::new();
    let mut bob = Session::open(address, &bob_client, "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let bob_id = bob.user_id;
    assert_eq!(bob.direct_policy, DirectPolicy::Everyone);
    assert_eq!(set_policy(&mut bob, DirectPolicy::Nobody).await, Ok(()));
    let changed = ServerMessage::Profile(ProfileEvent::ProfileChanged { user_id: bob_id });
    assert!(received(&mut carol).await.contains(&changed));
    assert_eq!(set_policy(&mut bob, DirectPolicy::Nobody).await, Ok(()));
    assert!(!received(&mut carol).await.contains(&changed));
    let direct = |result: Result<disvoice_protocol::Profile, ErrorCode>| result.unwrap().direct;
    assert_eq!(
        direct(fetch_profile(&mut carol, bob_id).await),
        DirectAvailability::Refused
    );
    assert_eq!(
        direct(fetch_profile(&mut root, bob_id).await),
        DirectAvailability::Available
    );
    assert_eq!(
        direct(fetch_profile(&mut bob, bob_id).await),
        DirectAvailability::Available
    );
    let place = direct_with(&mut bob, carol.user_id).await;
    bob.send(place, Some("salut"), &[]).await.unwrap();
    assert_eq!(
        direct(fetch_profile(&mut carol, bob_id).await),
        DirectAvailability::Refused,
        "written to or not"
    );
    drop(bob);
    let bob = Session::open(address, &bob_client, "bob").await;
    assert_eq!(bob.direct_policy, DirectPolicy::Nobody);
    server.shutdown().await;
}
