//! Who reaches a direct message, against a real server (F330): for a third
//! member and for an admin who do not take part, every request on it or on
//! its messages answers like an unknown identifier, nothing is broadcast to
//! them and its files answer 404. Its `ChannelId` is not a channel: voice,
//! sharing, voice moderation and channel settings answer `not_found`, to
//! its participants as well.

mod common;
mod direct_common;
mod files_common;
mod gifs_common;
mod raw_common;

use common::settings::{Whom, allow, reset, set_in};
use common::{Client, config_with_admin, start_server};
use direct_common::{chat_events, direct_with, received};
use disvoice_protocol::{
    Bitrate, ChannelAction, ChannelFormatting, ChannelId, ChannelName, CleanupTarget,
    ClientMessage, Emoji, ErrorCode, FileRequest, GifId, HistoryAnchor, HistoryMode, MessageBody,
    MessageId, OutgoingContent, Retention, SearchQuery, SearchScope, SelfVoice, SettingKey,
    SettingValue, SettingsRequest, SettingsScope, UploadIds, UserId,
};
use files_common::{Session, file, get, image, put};
use gifs_common::{gif_bytes, gif_named, import};

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n\
[[channels]]\nname = \"salon\"\ntype = \"voice\"\n";

/// Every chat request on `place` and on `message`.
fn chat_requests(place: ChannelId, message: MessageId, gif: &GifId) -> Vec<ClientMessage> {
    let mut requests = place_requests(place, gif);
    requests.extend(message_requests(message));
    requests
}

/// Chat requests that name the place.
fn place_requests(place: ChannelId, gif: &GifId) -> Vec<ClientMessage> {
    let body = Some(MessageBody::new("intrus").unwrap());
    vec![
        ClientMessage::SendMessage {
            channel_id: place,
            content: OutgoingContent::new(body, UploadIds::default()).unwrap(),
            reply_to: None,
        },
        ClientMessage::FetchHistory {
            channel_id: place,
            anchor: HistoryAnchor::Latest,
        },
        ClientMessage::MarkRead {
            channel_id: place,
            message_id: MessageId::new(1).unwrap(),
        },
        ClientMessage::FetchPins {
            channel_id: place,
            before: None,
        },
        ClientMessage::SearchMessages {
            scope: SearchScope::Channel { channel_id: place },
            query: SearchQuery::new("secret").unwrap(),
            before: None,
        },
        ClientMessage::Files(FileRequest::SendGif(disvoice_protocol::SendGif {
            channel_id: place,
            gif_id: gif.clone(),
            reply_to: None,
        })),
    ]
}

/// Chat requests that name a message.
fn message_requests(message_id: MessageId) -> Vec<ClientMessage> {
    let emoji = || Emoji::new("👍").unwrap();
    vec![
        ClientMessage::EditMessage {
            message_id,
            body: Some(MessageBody::new("intrus").unwrap()),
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
        ClientMessage::ClearReaction {
            message_id,
            emoji: emoji(),
        },
        ClientMessage::FetchReactors {
            message_id,
            emoji: emoji(),
        },
        ClientMessage::PinMessage { message_id },
        ClientMessage::UnpinMessage { message_id },
    ]
}

/// Requests that name a channel of the layout.
fn channel_requests(place: ChannelId, user: UserId) -> Vec<ClientMessage> {
    vec![
        ClientMessage::JoinVoice {
            channel_id: place,
            self_voice: SelfVoice::Open,
        },
        ClientMessage::MoveVoice {
            user_id: user,
            channel_id: place,
        },
        ClientMessage::RenameChannel {
            channel_id: place,
            name: ChannelName::new("piraté").unwrap(),
        },
        ClientMessage::DeleteChannel { channel_id: place },
        set_in(
            place,
            SettingValue::History {
                history: HistoryMode::Full,
            },
        ),
        set_in(
            place,
            SettingValue::KeepFiles {
                keep_files: Retention::Forever,
            },
        ),
        set_in(
            place,
            SettingValue::KeepMessages {
                keep_messages: Retention::Forever,
            },
        ),
        ClientMessage::Files(FileRequest::PlanCleanup {
            target: CleanupTarget::ChannelMessages { channel_id: place },
        }),
        set_in(place, allow(ChannelAction::View, Whom::Everyone)),
        set_in(place, allow(ChannelAction::Share, Whom::Everyone)),
        set_in(
            place,
            SettingValue::Formatting {
                formatting: ChannelFormatting::Enabled,
            },
        ),
        set_in(
            place,
            SettingValue::Bitrate {
                bitrate: Bitrate::from_kbps(64).unwrap(),
            },
        ),
        reset(
            SettingsScope::Channel { channel_id: place },
            SettingKey::Bitrate,
        ),
        ClientMessage::Settings(SettingsRequest::ResetSettings {
            scope: SettingsScope::Channel { channel_id: place },
        }),
        ClientMessage::Settings(SettingsRequest::FetchSettings {
            scope: SettingsScope::Channel { channel_id: place },
        }),
    ]
}

async fn answers(
    session: &mut Session,
    requests: Vec<ClientMessage>,
) -> Vec<Result<(), ErrorCode>> {
    let mut answers = Vec::new();
    for request in requests {
        answers.push(session.ask(request).await.0);
    }
    answers
}

/// Posts an image with its thumbnail in `place`; returns its file.
async fn post_image(
    session: &mut Session,
    server: std::net::SocketAddr,
    place: ChannelId,
) -> disvoice_protocol::FileId {
    let upload = session
        .begin(place, image("secret.png", 6, 3))
        .await
        .unwrap();
    for (part, bytes) in [("", b"pixels".as_slice()), ("/thumbnail", b"min")] {
        let path = format!("/uploads/{upload}{part}");
        let status = put(server, Some(&session.token), &path, bytes).await.status;
        assert_eq!(status, 204);
    }
    let message = session.send(place, None, &[upload]).await.unwrap();
    message.content.attachments()[0].id
}

/// F330: a third member and an admin get the answers of an unknown place
/// and message, receive nothing of the conversation, and its files are 404.
#[tokio::test]
async fn strangers_and_admins_find_nothing() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let mut root = Session::open(address, &admin, "root").await;
    import(&mut root, address, "danse", &gif_bytes("d"))
        .await
        .unwrap();
    let gif = gif_named(&mut root, "danse").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    let file_id = post_image(&mut alice, address, place).await;
    let message = alice.send(place, Some("secret"), &[]).await.unwrap();
    let unknown = (
        ChannelId::new(9_999).unwrap(),
        MessageId::new(9_999).unwrap(),
    );
    for stranger in [&mut carol, &mut root] {
        let expected = answers(stranger, chat_requests(unknown.0, unknown.1, &gif)).await;
        assert!(
            expected.iter().all(|a| *a == Err(ErrorCode::NotFound)),
            "{expected:?}"
        );
        let got = answers(stranger, chat_requests(place, message.id, &gif)).await;
        assert_eq!(got, expected);
        let upload = stranger.begin(place, file("x", 1)).await;
        assert_eq!(upload, stranger.begin(unknown.0, file("x", 1)).await);
        for part in ["", "/thumbnail"] {
            let path = format!("/files/{file_id}{part}");
            assert_eq!(get(address, Some(&stranger.token), &path).await.status, 404);
        }
    }
    let cleanup = FileRequest::PlanCleanup {
        target: CleanupTarget::File { file_id },
    };
    let planned = root.ask(ClientMessage::Files(cleanup)).await.0;
    assert_eq!(planned, Err(ErrorCode::NotFound), "no cleanup of its files");
    // Something happens in the conversation: only its participants hear it.
    alice
        .edit(message.id, Some("toujours secret"), &[])
        .await
        .unwrap();
    for stranger in [&mut carol, &mut root] {
        let seen = received(stranger).await;
        assert!(chat_events(&seen).is_empty(), "{seen:?}");
    }
    for part in ["", "/thumbnail"] {
        let path = format!("/files/{file_id}{part}");
        assert_eq!(get(address, Some(&bob.token), &path).await.status, 200);
    }
    assert!(!chat_events(&received(&mut bob).await).is_empty());
    server.shutdown().await;
}

/// F330: the place of a conversation is not a channel, for its
/// participants too, admin included.
#[tokio::test]
async fn a_conversation_is_no_channel() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let place = direct_with(&mut root, alice.user_id).await;
    root.send(place, Some("coucou"), &[]).await.unwrap();
    let unknown = ChannelId::new(9_999).unwrap();
    // The admin passes every role check: only the place can refuse.
    let expected = answers(&mut root, channel_requests(unknown, alice.user_id)).await;
    let got = answers(&mut root, channel_requests(place, alice.user_id)).await;
    assert_eq!(got, expected);
    assert!(
        got.iter().all(|a| *a == Err(ErrorCode::NotFound)),
        "{got:?}"
    );
    // A member may join a voice channel: only the place refuses there too.
    let join = ClientMessage::JoinVoice {
        channel_id: place,
        self_voice: SelfVoice::Open,
    };
    assert_eq!(alice.ask(join).await.0, Err(ErrorCode::NotFound));
    server.shutdown().await;
}
