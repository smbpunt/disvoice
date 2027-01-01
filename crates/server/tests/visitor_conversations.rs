//! F603: who does not see the members reads what is written to them, in a
//! conversation of two or in a group, and takes back what they put there; every
//! path that writes, opens or manages is refused, until the right comes back.
//! Against a real server, where an admin writes to a visitor.

mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod gifs_common;
mod last_seen_common;
mod members_common;
mod preview_common;
mod profile_common;
mod raw_common;
mod role_common;
mod storage_common;
mod visitor_common;

use blocking_common::{fetch_blocked, unblock};
use common::roles::MEMBER;
use common::{Client, config_with_admin};
use direct_common::{direct_with, group_with, hide, list, listed, mark_read, places};
use disvoice_protocol::{
    ChannelId, ClientMessage, ConversationName, DirectRequest, ErrorCode, GifId, GroupInvitees,
    LinkPreviewRequest, MessageBody, MessageId, OutgoingContent, Status, UploadId, UploadIds,
    UserId,
};
use files_common::{Session, file};
use gifs_common::{gif_bytes, gif_named, import, send_gif};
use last_seen_common::World;
use role_common::revoke;
use visitor_common::{
    Watched, as_member, close_the_list, direct, does, react, reading, unreact, write,
};

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n";

type Answer = Result<(), ErrorCode>;
const REFUSED: Answer = Err(ErrorCode::Forbidden);

/// A place of alice, and what she put there before.
struct Place {
    id: ChannelId,
    /// Of alice, who reacted to it.
    own: MessageId,
    second: MessageId,
    /// Of the other, who pinned it.
    other: MessageId,
    upload: UploadId,
}

struct Scene {
    world: World,
    alice: Watched,
    bob: Session,
    carol: Session,
    gif: GifId,
}

impl Scene {
    /// Alice, bob and carol see the members; the newcomers do not.
    async fn open() -> Self {
        let admin = Client::new();
        let config = config_with_admin(&admin, GENERAL);
        let mut world = World::open_with(config, admin, tempfile::tempdir().unwrap()).await;
        close_the_list(&mut world.admin).await;
        let server = world.server.local_addr();
        import(&mut world.admin, server, "wow", &gif_bytes("wow"))
            .await
            .unwrap();
        let gif = gif_named(&mut world.admin, "wow").await;
        let mut sessions = Vec::new();
        for name in ["alice", "bob", "carol"] {
            let session = world.enter(&Client::new(), name, Status::Online).await;
            world.does(as_member(session.user_id)).await;
            sessions.push(session);
        }
        let [alice, bob, carol] = <[Session; 3]>::try_from(sessions).ok().unwrap();
        Self {
            alice: Watched::new(alice),
            world,
            bob,
            carol,
            gif,
        }
    }

    /// What everybody writes there while alice may.
    async fn live_in(&mut self, id: ChannelId) -> Place {
        let server = self.world.server.local_addr();
        let alice = &mut self.alice.session;
        let own = alice.send(id, Some("de moi"), &[]).await.unwrap().id;
        let second = alice.send(id, Some("encore"), &[]).await.unwrap().id;
        let upload = alice.upload(server, id, "a.txt", b"texte").await;
        let other = self.bob.send(id, Some("de bob"), &[]).await.unwrap().id;
        does(alice, react(own)).await;
        let pin = ClientMessage::PinMessage { message_id: other };
        does(&mut self.bob, pin).await;
        self.alice.listen().await;
        Place {
            id,
            own,
            second,
            other,
            upload,
        }
    }

    /// Alice no longer sees the members, or sees them again.
    async fn sees(&mut self, sees: bool) {
        let id = self.alice.id();
        let request = if sees {
            as_member(id)
        } else {
            revoke(id, MEMBER)
        };
        self.world.does(request).await;
        self.alice.listen().await;
    }

    /// Each path that writes or manages there, and what alice is answered.
    async fn paths(&mut self, place: &Place) -> Vec<(&'static str, Answer)> {
        let (id, people) = (place.id, [self.bob.user_id, self.world.admin.user_id]);
        let mut answers = Vec::new();
        for (name, request) in writing(place).into_iter().chain(managing(id, people)) {
            answers.push((name, self.alice.ask(request).await));
        }
        let alice = &mut self.alice.session;
        let begun = alice.begin(id, file("b.txt", 5)).await.map(|_| ());
        answers.push(("upload", begun));
        let sent = send_gif(alice, id, self.gif.clone(), None)
            .await
            .map(|_| ());
        answers.push(("gif", sent));
        answers
    }
}

/// The paths that write in a conversation.
fn writing(place: &Place) -> Vec<(&'static str, ClientMessage)> {
    let (id, message_id) = (place.id, place.other);
    let reply = ClientMessage::SendMessage {
        channel_id: id,
        content: OutgoingContent::text(MessageBody::new("réponse").unwrap()),
        reply_to: Some(message_id),
    };
    let attached = ClientMessage::SendMessage {
        channel_id: id,
        content: OutgoingContent::new(None, UploadIds::new(vec![place.upload]).unwrap()).unwrap(),
        reply_to: None,
    };
    let edit = ClientMessage::EditMessage {
        message_id: place.own,
        body: Some(MessageBody::new("autre").unwrap()),
        remove_attachments: Default::default(),
    };
    vec![
        ("message", write(id, "bonjour")),
        ("reply", reply),
        ("file", attached),
        ("editing", edit),
        ("reaction", react(message_id)),
        (
            "pin",
            ClientMessage::PinMessage {
                message_id: place.own,
            },
        ),
        ("unpin", ClientMessage::UnpinMessage { message_id }),
        ("typing", direct(DirectRequest::Typing { channel_id: id })),
    ]
}

/// The paths that open and manage conversations.
fn managing(
    channel_id: ChannelId,
    [bob, user_id]: [UserId; 2],
) -> Vec<(&'static str, ClientMessage)> {
    let group = DirectRequest::CreateGroup {
        user_ids: GroupInvitees::new(vec![bob, user_id]).unwrap(),
        name: None,
    };
    let name = Some(ConversationName::new("nous").unwrap());
    let requests = [
        ("open", DirectRequest::OpenDirect { user_id: bob }),
        ("create", group),
        (
            "rename",
            DirectRequest::RenameConversation { channel_id, name },
        ),
        (
            "add",
            DirectRequest::AddParticipant {
                channel_id,
                user_id,
            },
        ),
        (
            "remove",
            DirectRequest::RemoveParticipant {
                channel_id,
                user_id: bob,
            },
        ),
    ];
    let requests = requests.into_iter();
    requests
        .map(|(name, request)| (name, direct(request)))
        .collect()
}

/// Alice loses the right: nothing that she writes or manages passes in `place`,
/// nobody hears of it (`managed` is what a managing is answered), and she still reads, and takes back what she put there.
async fn only_reads(scene: &mut Scene, (place, managed): (&Place, Answer)) {
    scene.sees(false).await;
    members_common::heard(&mut scene.bob).await;
    for (path, answer) in scene.paths(place).await {
        let expected = match path {
            // « Écrit… » is never refused aloud, and reaches nobody.
            "typing" => Ok(()),
            "rename" | "add" | "remove" => managed.clone(),
            _ => REFUSED,
        };
        assert_eq!(answer, expected, "{path}");
    }
    assert_eq!(members_common::heard(&mut scene.bob).await, []);
    for request in reading(place.id, "bob") {
        assert_eq!(scene.alice.ask(request).await, Ok(()));
    }
    let last = scene.bob.send(place.id, Some("tu lis ?"), &[]).await;
    let last = last.unwrap().id;
    let told = scene.alice.listen().await;
    assert!(visitor_common::kinds(&told).contains("message_created"));
    let alice = &mut scene.alice.session;
    mark_read(alice, place.id, last).await.unwrap();
    does(alice, unreact(place.own)).await;
    let message_id = place.second;
    does(alice, ClientMessage::DeleteMessage { message_id }).await;
    let preview = LinkPreviewRequest::RemoveLinkPreview {
        message_id: place.other,
    };
    let of_another = alice.ask(ClientMessage::LinkPreview(preview)).await.0;
    assert_eq!(of_another, REFUSED);
}

#[tokio::test]
async fn in_a_conversation_of_two_a_visitor_only_reads() {
    let mut scene = Scene::open().await;
    let id = direct_with(&mut scene.alice.session, scene.bob.user_id).await;
    let place = scene.live_in(id).await;
    // There is nothing to manage between two, for anybody.
    only_reads(&mut scene, (&place, Err(ErrorCode::NotFound))).await;

    // The right comes back, and everything with it.
    scene.sees(true).await;
    for (path, answer) in scene.paths(&place).await {
        let expected = match path {
            "rename" | "add" | "remove" => Err(ErrorCode::NotFound),
            _ => Ok(()),
        };
        assert_eq!(answer, expected, "{path}");
    }

    // Blocking and hiding stay possible without it.
    scene.sees(false).await;
    let bob = scene.bob.user_id;
    let alice = &mut scene.alice.session;
    blocking_common::block(alice, bob).await.unwrap();
    let blocked = fetch_blocked(alice).await;
    assert_eq!(blocked.len(), 1);
    assert_eq!(blocked[0].nickname.as_str(), "bob");
    unblock(alice, bob).await.unwrap();
    hide(alice, id).await.unwrap();
    assert!(!places(&list(alice).await.conversations).contains(&id));
    scene.bob.send(id, Some("et là ?"), &[]).await.unwrap();
    assert!(
        listed(alice, id).await.is_some(),
        "a message brings it back"
    );
    scene.world.stop().await;
}

#[tokio::test]
async fn in_a_group_a_visitor_only_reads_and_leaves() {
    let mut scene = Scene::open().await;
    let people = [scene.bob.user_id, scene.carol.user_id];
    // Alice manages it: she only reads all the same.
    let id = group_with(&mut scene.alice.session, &people).await;
    let place = scene.live_in(id).await;
    only_reads(&mut scene, (&place, REFUSED)).await;

    scene.sees(true).await;
    for (path, answer) in scene.paths(&place).await {
        assert_eq!(answer, Ok(()), "{path}");
    }

    scene.sees(false).await;
    let alice = &mut scene.alice.session;
    direct_common::leave(alice, id).await.unwrap();
    assert!(listed(alice, id).await.is_none());
    let left = listed(&mut scene.carol, id).await.unwrap();
    assert!(!direct_common::members(&left).contains(&alice.user_id));
    scene.world.stop().await;
}

/// An admin writes to a newcomer, alone and in a group: they read it, know who
/// takes part, and cannot answer.
#[tokio::test]
async fn an_admin_writes_to_a_visitor_who_cannot_answer() {
    let mut scene = Scene::open().await;
    let client = Client::new();
    let visitor = scene.world.enter(&client, "nouveau", Status::Online).await;
    let mut visitor = Watched::new(visitor);
    let admin = &mut scene.world.admin;
    let two = direct_with(admin, visitor.id()).await;
    admin.send(two, Some("bienvenue"), &[]).await.unwrap();
    let group = group_with(admin, &[visitor.id(), scene.bob.user_id]).await;
    let told = visitor.listen().await;
    let heard = visitor_common::kinds(&told);
    assert!(heard.contains("conversation_opened"), "{heard:?}");
    for place in [two, group] {
        let shown = listed(&mut visitor.session, place).await.unwrap();
        assert!(shown.parts().last_message.is_some());
        assert_eq!(visitor.ask(write(place, "merci")).await, REFUSED);
        for request in reading(place, "bienvenue") {
            assert_eq!(visitor.ask(request).await, Ok(()));
        }
    }
    let admin = scene.world.admin.user_id;
    let (bob, carol) = (scene.bob.user_id, scene.carol.user_id);
    let open = direct(DirectRequest::OpenDirect { user_id: admin });
    assert_eq!(visitor.ask(open).await, REFUSED);
    let learnt = visitor.learnt();
    assert!(learnt.contains_key(&bob));
    assert!(!learnt.contains_key(&carol));
    scene.world.stop().await;
}

/// Refused the same, whoever is named: nobody, a stranger, a partner.
#[tokio::test]
async fn a_refusal_says_nothing_of_who_is_named() {
    let scene = Scene::open().await;
    let client = Client::new();
    let visitor = scene.world.enter(&client, "nouveau", Status::Online).await;
    let mut visitor = Watched::new(visitor);
    let nobody = UserId::new(999_999).unwrap();
    let bob = scene.bob.user_id;
    let unknown = Err(ErrorCode::NotFound);
    let carol = scene.carol.user_id;
    for user_id in [nobody, bob] {
        let open = direct(DirectRequest::OpenDirect { user_id });
        assert_eq!(visitor.ask(open).await, REFUSED);
        let invited = GroupInvitees::new(vec![user_id, carol]).unwrap();
        let create = DirectRequest::CreateGroup {
            user_ids: invited,
            name: None,
        };
        assert_eq!(visitor.ask(direct(create)).await, REFUSED);
        let block = direct(DirectRequest::BlockUser { user_id });
        assert_eq!(visitor.ask(block).await, unknown);
        assert_eq!(visitor.ask(visitor_common::card(user_id)).await, unknown);
    }
    scene.world.stop().await;
}
