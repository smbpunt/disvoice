//! Every path that reads a message, « since arrival », by someone who lost the
//! access then found it again (F55, F56, F608). They come back as an admin:
//! no right stops them any more, only the date of their access does, and the
//! admin who never lost it succeeds everywhere.

mod access_scene;
mod common;
mod files_common;
mod preview_common;
mod raw_common;
mod reaction_common;
mod storage_common;
mod support;

use access_scene::{Scene, done};
use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, ErrorCode, FileIds, History, HistoryAnchor, MessageBody,
    MessageId, OutgoingContent, PlaybackMedia, PlaybackRequest, PlaybackTarget, Reply, SearchQuery,
    SearchScope, SelfVoice, ServerMessage, UnreadCount,
};
use files_common::{Session, get};
use preview_common::{preview_of, remove};
use reaction_common::{emoji, react, unreact};
use storage_common::{history, pin};

fn ids(messages: &[ChatMessage]) -> Vec<MessageId> {
    messages.iter().map(|message| message.id).collect()
}

async fn pins(
    session: &mut Session,
    channel_id: ChannelId,
    before: Option<MessageId>,
) -> Vec<MessageId> {
    let request = ClientMessage::FetchPins { channel_id, before };
    let is_page = |m: &ServerMessage| matches!(m, ServerMessage::Pins { .. });
    let ServerMessage::Pins { messages, .. } = session.page(request, is_page).await else {
        unreachable!()
    };
    ids(&messages)
}

async fn search(session: &mut Session, scope: SearchScope) -> Vec<MessageId> {
    let request = ClientMessage::SearchMessages {
        scope,
        query: SearchQuery::new("ancien").unwrap(),
        before: None,
    };
    let is_page = |m: &ServerMessage| matches!(m, ServerMessage::SearchResults { .. });
    let ServerMessage::SearchResults { messages, .. } = session.page(request, is_page).await else {
        unreachable!()
    };
    ids(&messages)
}

/// Pages from every anchor, with their pinned identifiers and reactions.
#[tokio::test]
async fn the_pages() {
    let mut scene = Scene::new().await;
    let (place, fresh) = (scene.place, scene.fresh);
    let message_id = scene.linked;
    let anchors = [
        HistoryAnchor::Latest,
        HistoryAnchor::Before { message_id: fresh },
        HistoryAnchor::After { message_id },
        HistoryAnchor::Around { message_id: fresh },
        HistoryAnchor::Around { message_id },
    ];
    let old = scene.old();
    for anchor in anchors {
        let request = ClientMessage::FetchHistory {
            channel_id: place,
            anchor,
        };
        let is_page = |m: &ServerMessage| matches!(m, ServerMessage::History(_));
        let page = scene.root.page(request.clone(), is_page).await;
        let ServerMessage::History(History { messages, pins, .. }) = page else {
            unreachable!()
        };
        assert!(
            ids(&messages).iter().any(|id| old.contains(id)),
            "{anchor:?}"
        );
        assert!(pins.as_slice().iter().any(|id| old.contains(id)));

        let (answer, before) = scene.bob.ask(request).await;
        if answer == Err(ErrorCode::NotFound) {
            assert_eq!(anchor, HistoryAnchor::Around { message_id });
            continue;
        }
        let page = match before.into_iter().find(is_page) {
            Some(page) => page,
            None => scene.bob.wait_for(is_page).await,
        };
        let ServerMessage::History(page) = page else {
            unreachable!()
        };
        assert!(
            !ids(&page.messages).iter().any(|id| old.contains(id)),
            "{anchor:?}"
        );
        assert!(!page.pins.as_slice().iter().any(|id| old.contains(id)));
        assert!(!page.reactions.iter().any(|r| old.contains(&r.message_id)));
    }
    assert_eq!(ids(&history(&mut scene.bob, place).await), [fresh]);
    scene.stop().await;
}

/// The list of the pinned messages, the search in the channel and on the whole
/// server, and how many are unread.
#[tokio::test]
async fn the_pins_the_search_and_the_unread_counts() {
    let mut scene = Scene::new().await;
    let (place, fresh) = (scene.place, scene.fresh);
    assert_eq!(pins(&mut scene.bob, place, None).await, [fresh]);
    assert!(pins(&mut scene.bob, place, Some(fresh)).await.is_empty());
    assert_eq!(pins(&mut scene.root, place, None).await.len(), 3);
    let channel = SearchScope::Channel { channel_id: place };
    for scope in [channel, SearchScope::Server] {
        assert_eq!(search(&mut scene.bob, scope).await, [fresh]);
        assert!(search(&mut scene.root, scope).await.len() > 2);
    }
    // An old message mentions nobody who does not read it.
    let told = scene
        .root
        .edit(scene.linked, Some("@bob ancien"), &[])
        .await;
    assert!(!told.unwrap().mentions.mentions(scene.bob.user_id));
    let server = scene.previews.server.local_addr();
    let back = Session::open(server, &scene.bob_client, "bob").await;
    let unread = UnreadCount {
        channel_id: place,
        count: 1,
        mentions: 0,
        everyone_mentions: 0,
        replies: 0,
    };
    assert_eq!(back.server.unread, [unread]);
    scene.stop().await;
}

/// The file, its thumbnail and the picture of the preview.
#[tokio::test]
async fn the_downloads() {
    let scene = Scene::new().await;
    let server = scene.previews.server.local_addr();
    let paths = [
        format!("/files/{}", scene.file),
        format!("/files/{}/thumbnail", scene.file),
        format!("/previews/{}", scene.picture),
    ];
    for path in paths {
        let kept = get(server, Some(&scene.root.token), &path).await;
        assert_eq!(kept.status, 200, "{path}");
        let lost = get(server, Some(&scene.bob.token), &path).await;
        assert_eq!(lost.status, 404, "{path}");
        assert!(lost.body.is_empty());
    }
    scene.stop().await;
}

/// The quote of an old message: in the page, in the pins, in the search, and as
/// it arrives.
#[tokio::test]
async fn the_quotes() {
    let mut scene = Scene::new().await;
    let place = scene.place;
    let content = OutgoingContent::text(MessageBody::new("ancien cité").unwrap());
    let request = ClientMessage::SendMessage {
        channel_id: place,
        content,
        reply_to: Some(scene.linked),
    };
    done(&mut scene.root, request).await;
    let is_reply = |m: &ServerMessage| matches!(m, ServerMessage::MessageCreated { message } if message.reply.is_some());
    let ServerMessage::MessageCreated { message } = scene.bob.wait_for(is_reply).await else {
        unreachable!()
    };
    assert_eq!(message.reply, Some(Reply::Unavailable));
    pin(&mut scene.root, message.id).await;
    let request = [
        ClientMessage::FetchPins {
            channel_id: place,
            before: None,
        },
        ClientMessage::SearchMessages {
            scope: SearchScope::Server,
            query: SearchQuery::new("cité").unwrap(),
            before: None,
        },
        ClientMessage::FetchHistory {
            channel_id: place,
            anchor: HistoryAnchor::Latest,
        },
    ];
    for request in request {
        let is_page = |m: &ServerMessage| quotes(m).is_some();
        let seen = scene.bob.page(request.clone(), is_page).await;
        assert_eq!(quotes(&seen), Some(vec![Reply::Unavailable]), "{request:?}");
        let seen = quotes(&scene.root.page(request, is_page).await).unwrap();
        assert!(matches!(seen[..], [Reply::Available { .. }]), "{seen:?}");
    }
    scene.stop().await;
}

/// Quotes of a page; `None` for anything else.
fn quotes(message: &ServerMessage) -> Option<Vec<Reply>> {
    let messages = match message {
        ServerMessage::History(History { messages, .. })
        | ServerMessage::Pins { messages, .. }
        | ServerMessage::SearchResults { messages, .. } => messages,
        _ => return None,
    };
    Some(messages.iter().filter_map(|m| m.reply.clone()).collect())
}

/// « Watch together » on the message with a link.
fn launch(scene: &Scene) -> ClientMessage {
    let message_id = scene.linked;
    ClientMessage::Playback(PlaybackRequest::StartPlayback {
        text_channel_id: scene.place,
        media: PlaybackMedia::Video,
        target: PlaybackTarget::Message { message_id },
    })
}

/// Every request that names an old message.
fn naming_an_old_message(scene: &Scene) -> Vec<ClientMessage> {
    let place = scene.place;
    let message_id = scene.linked;
    let emoji = emoji("👍");
    let body = MessageBody::new("réponse").unwrap();
    let reply = ClientMessage::SendMessage {
        channel_id: place,
        content: OutgoingContent::text(body.clone()),
        reply_to: Some(message_id),
    };
    let edit = ClientMessage::EditMessage {
        message_id: scene.own,
        body: Some(body),
        remove_attachments: FileIds::new(Vec::new()).unwrap(),
    };
    vec![
        reply,
        edit,
        launch(scene),
        react(message_id, "🎉"),
        unreact(message_id, "👍"),
        ClientMessage::FetchReactors { message_id, emoji },
        ClientMessage::MarkRead {
            channel_id: place,
            message_id,
        },
        ClientMessage::PinMessage {
            message_id: scene.filed,
        },
        ClientMessage::UnpinMessage { message_id },
        ClientMessage::ClearReaction { message_id, emoji },
        ClientMessage::DeleteMessage { message_id },
        ClientMessage::DeleteMessage {
            message_id: scene.own,
        },
    ]
}

/// Each request that names a message answers as for an unknown one.
#[tokio::test]
async fn the_requests_that_name_a_message() {
    let mut scene = Scene::new().await;
    let salon = scene.root.channel("salon");
    for session in [&mut scene.root, &mut scene.bob] {
        let join = ClientMessage::JoinVoice {
            channel_id: salon,
            self_voice: SelfVoice::Open,
        };
        done(session, join).await;
    }
    let message_id = scene.linked;
    for request in naming_an_old_message(&scene) {
        let answer = scene.bob.ask(request.clone()).await.0;
        assert_eq!(answer, Err(ErrorCode::NotFound), "{request:?}");
    }
    let answer = remove(&mut scene.bob, message_id).await;
    assert_eq!(answer, Err(ErrorCode::NotFound));
    // Whoever reads it is told that it shows no video, and does the rest.
    let answer = scene.root.ask(launch(&scene)).await.0;
    assert_eq!(answer, Err(ErrorCode::InvalidState));
    assert_eq!(remove(&mut scene.root, message_id).await, Ok(()));
    done(&mut scene.root, ClientMessage::DeleteMessage { message_id }).await;
    scene.stop().await;
}

/// Nothing that happens to an old message reaches them: the next thing they
/// hear is the next message.
#[tokio::test]
async fn the_live_events() {
    let mut scene = Scene::new().await;
    let message_id = scene.linked;
    let root = &mut scene.root;
    done(root, react(message_id, "🎉")).await;
    done(root, unreact(message_id, "🎉")).await;
    done(
        root,
        ClientMessage::ClearReaction {
            message_id,
            emoji: emoji("👍"),
        },
    )
    .await;
    done(root, ClientMessage::UnpinMessage { message_id }).await;
    done(root, ClientMessage::PinMessage { message_id }).await;
    root.edit(message_id, Some("http://news.example/suivant ancien"), &[])
        .await
        .unwrap();
    preview_of(root, message_id).await;
    assert_eq!(remove(root, message_id).await, Ok(()));
    done(root, ClientMessage::DeleteMessage { message_id }).await;
    let next = root.send(scene.place, Some("suite"), &[]).await.unwrap();
    let heard = scene.bob.next().await;
    assert_eq!(heard, ServerMessage::MessageCreated { message: next });
    scene.stop().await;
}
