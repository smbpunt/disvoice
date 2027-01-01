//! A channel reserved, closed to the shares or deleted while members write,
//! enter and share.

use disvoice_protocol::{
    ChannelAction, ClientMessage, FileIds, FileName, FileRequest, FileSize, OutgoingContent,
    RoleIds, SelfVoice, SettingValue, SettingsScope, ShareAudio, ShareSource, ShareStopReason,
    UploadContent, UploadSpec, UploadTarget, VoiceLeaveReason,
};

use super::*;
use crate::layout::{self, LayoutEdit};

/// Writes this change as an admin's request does.
pub(super) fn written(edit: LayoutEdit) -> impl FnOnce(&mut SqliteStore) + Send + 'static {
    move |db| {
        layout::write(db, edit);
    }
}

/// Changes a channel, without any race.
pub(super) async fn edit(world: &World, edit: LayoutEdit) {
    world.server.database.call(written(edit)).await.unwrap();
}

pub(super) fn enter_voice() -> ClientMessage {
    ClientMessage::JoinVoice {
        channel_id: channel(VOICE),
        self_voice: SelfVoice::Open,
    }
}

/// `session` enters the voice while the database thread is held: seated at
/// once, as `witness` hears; its own messages wait for the database.
pub(super) async fn seat_behind(session: &mut Connection, witness: &mut Connection) {
    session.send(enter_voice()).await.unwrap();
    let user = me(session);
    let mine = |m: &ServerMessage| matches!(m, ServerMessage::VoiceJoined { user_id, .. } if *user_id == user);
    hear(witness, mine).await;
}

pub(super) fn share() -> ClientMessage {
    ClientMessage::StartShare {
        source: ShareSource::Screen,
        audio: ShareAudio::Silent,
    }
}

/// Leaves this action to the admins, in this channel.
pub(super) fn close(id: u64, action: ChannelAction) -> LayoutEdit {
    LayoutEdit::SetSetting {
        scope: SettingsScope::Channel {
            channel_id: channel(id),
        },
        value: SettingValue::Allowed {
            action,
            roles: RoleIds::default(),
        },
    }
}

pub(super) fn reserve(id: u64) -> LayoutEdit {
    close(id, ChannelAction::View)
}

fn delete(id: u64) -> LayoutEdit {
    LayoutEdit::DeleteChannel {
        channel_id: channel(id),
    }
}

/// T265: right to the channel lost, or channel deleted, while a member sends,
/// another edits, a third reacts, a fourth announces a file: all refused as
/// for a channel that does not exist, and nothing is written.
#[tokio::test]
async fn nothing_is_written_in_a_channel_just_lost() {
    for change in [reserve(CHAT), delete(CHAT)] {
        let root = Person::new("root");
        let world = World::new(&[&root]).await;
        let mut admin = root.enter(&world.server).await;
        let mut writers = Vec::new();
        for name in ["alice", "bob", "carol", "dave"] {
            writers.push(Person::new(name).enter(&world.server).await);
        }
        let message_id = say(&mut writers[1], "avant").await;
        let requests = writes(message_id);

        let reserved = matches!(change, LayoutEdit::SetSetting { .. });
        let held = world.hold(written(change)).await;
        let mut asked = Vec::new();
        for (writer, request) in writers.iter_mut().zip(requests) {
            asked.push(writer.send(request).await.unwrap());
        }
        held.release_after(asked.len() as u64).await;
        for (writer, request) in writers.iter_mut().zip(asked) {
            let refused = answer(writer, request).await;
            assert_eq!(refused, Err(ErrorCode::NotFound), "{request:?}");
        }
        if reserved {
            let page = admin.fetch_history(channel(CHAT), None).await.unwrap();
            let [message] = &page.messages[..] else {
                panic!("one message expected, got {:?}", page.messages);
            };
            let body = message.content.as_text().unwrap().body();
            assert_eq!(body, Some(&MessageBody::new("avant").unwrap()));
            assert_eq!(message.edited_at, None);
        }
        world.server.shutdown().await;
    }
}

/// A sending, an editing, a reaction, a file, each for one member.
pub(super) fn writes(message_id: MessageId) -> [ClientMessage; 4] {
    let body = || MessageBody::new("trop tard").unwrap();
    let file = UploadSpec {
        name: FileName::new("a.txt").unwrap(),
        size: FileSize::new(10).unwrap(),
        content: UploadContent::File,
    };
    let target = UploadTarget::Channel {
        channel_id: channel(CHAT),
    };
    let upload = disvoice_protocol::BeginUpload::new(target, file).unwrap();
    [
        ClientMessage::SendMessage {
            channel_id: channel(CHAT),
            content: OutgoingContent::text(body()),
            reply_to: None,
        },
        ClientMessage::EditMessage {
            message_id,
            body: Some(body()),
            remove_attachments: FileIds::default(),
        },
        ClientMessage::AddReaction {
            message_id,
            emoji: disvoice_protocol::Emoji::new("👍").unwrap(),
        },
        ClientMessage::Files(FileRequest::BeginUpload(upload)),
    ]
}

/// T265: right lost, or channel deleted, while a member enters: they leave it
/// with the reason, and it is empty for whoever arrives.
#[tokio::test]
async fn an_entry_in_a_channel_just_lost_ends() {
    let reasons = [VoiceLeaveReason::Restricted, VoiceLeaveReason::Deleted];
    for (change, reason) in [reserve(VOICE), delete(VOICE)].into_iter().zip(reasons) {
        let root = Person::new("root");
        let world = World::new(&[&root]).await;
        let mut alice = Person::new("alice").enter(&world.server).await;
        let mut witness = root.enter(&world.server).await;
        let held = world.hold(written(change)).await;
        seat_behind(&mut alice, &mut witness).await;
        held.release_after(0).await;
        let left = hear(&mut alice, |m| matches!(m, ServerMessage::VoiceLeft { .. })).await;
        let expected = ServerMessage::VoiceLeft {
            user_id: me(&alice),
            channel_id: channel(VOICE),
            reason,
        };
        assert_eq!(left, expected);
        let again = ask(&mut alice, enter_voice()).await;
        assert_eq!(again, Err(ErrorCode::NotFound));
        let admin = root.enter(&world.server).await;
        assert_eq!(admin.welcome().server.voice_states, []);
        world.server.shutdown().await;
    }
}

/// T265, F119: right to share lost while a member starts: the share stops, the
/// member stays seated, and another start is refused.
#[tokio::test]
async fn a_share_in_a_channel_just_closed_to_them_stops() {
    let root = Person::new("root");
    let world = World::new(&[&root]).await;
    let mut alice = Person::new("alice").enter(&world.server).await;
    assert_eq!(ask(&mut alice, enter_voice()).await, Ok(()));
    let close = close(VOICE, ChannelAction::Share);
    let held = world.hold(written(close)).await;
    assert_eq!(ask(&mut alice, share()).await, Ok(()));
    held.release_after(0).await;
    let stops = |m: &ServerMessage| matches!(m, ServerMessage::ShareStopped { .. });
    let stopped = hear(&mut alice, stops).await;
    let expected = ServerMessage::ShareStopped {
        user_id: me(&alice),
        channel_id: channel(VOICE),
        reason: ShareStopReason::NotAllowed,
    };
    assert_eq!(stopped, expected);
    assert_eq!(ask(&mut alice, share()).await, Err(ErrorCode::Forbidden));
    let admin = root.enter(&world.server).await;
    let server = &admin.welcome().server;
    assert_eq!((server.voice_states.len(), server.shares.len()), (1, 0));
    world.server.shutdown().await;
}
