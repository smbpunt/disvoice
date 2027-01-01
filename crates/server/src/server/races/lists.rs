//! A list of a channel closed to the members while they write, react, send a
//! file, speak, share or show their webcam there (F605, F607): each is refused,
//! or ends at once, and nothing is told after the loss.

use disvoice_protocol::{
    ChannelAction, PriorityEvent, PriorityRequest, PriorityState, ShareStopReason, SpeakingState,
    SpeechRight, VideoEvent, VideoRequest,
};

use super::closed::{close, enter_voice, share, writes, written};
use super::*;
use crate::moderation::AdminKeys;

/// A sending, an editing, a reaction and a file, behind the list that closes:
/// those that it covers are refused, the others done.
#[tokio::test]
async fn nothing_is_written_behind_a_list_just_closed() {
    let forbidden = || Err(ErrorCode::Forbidden);
    for (action, expected) in [
        (
            ChannelAction::Write,
            [forbidden(), forbidden(), Ok(()), forbidden()],
        ),
        (ChannelAction::React, [Ok(()), Ok(()), forbidden(), Ok(())]),
        (
            ChannelAction::SendFiles,
            [Ok(()), Ok(()), Ok(()), Err(ErrorCode::FilesNotAllowed)],
        ),
    ] {
        let root = Person::new("root");
        let world = World::new(&[&root]).await;
        let mut witness = root.enter(&world.server).await;
        let mut writers = Vec::new();
        for name in ["alice", "bob", "carol", "dave"] {
            writers.push(Person::new(name).enter(&world.server).await);
        }
        let message_id = say(&mut writers[1], "avant").await;
        let held = world.hold(written(close(CHAT, action))).await;
        let mut asked = Vec::new();
        for (writer, request) in writers.iter_mut().zip(writes(message_id)) {
            asked.push(writer.send(request).await.unwrap());
        }
        held.release_after(asked.len() as u64).await;
        for ((writer, request), expected) in writers.iter_mut().zip(asked).zip(&expected) {
            let got = answer(writer, request).await;
            assert_eq!(got, *expected, "{action:?}, {request:?}");
        }
        let page = witness.fetch_history(channel(CHAT), None).await.unwrap();
        assert_eq!(page.messages.len(), 1 + usize::from(expected[0].is_ok()));
        let edited = page.messages.iter().any(|one| one.edited_at.is_some());
        assert_eq!(edited, expected[1].is_ok(), "{action:?}");
        world.server.shutdown().await;
    }
}

fn speaks() -> ClientMessage {
    let state = SpeakingState::Speaking;
    ClientMessage::SetSpeaking { state }
}

/// Everything `session` hears until the end of this request.
async fn heard_until_answered(
    session: &mut Connection,
    message: ClientMessage,
) -> (Vec<ServerMessage>, ServerMessage) {
    let request = session.send(message).await.unwrap();
    let mut heard = Vec::new();
    loop {
        let message = hear(session, |_| true).await;
        match message {
            ServerMessage::Ack { request_id } if request_id == request => {
                return (heard, message);
            }
            other => heard.push(other),
        }
    }
}

/// What tells that this ended in the voice channel for want of the right.
type Ended = fn(UserId, ChannelId) -> ServerMessage;

const SPEAKING_ENDED: Ended = |user_id, channel_id| ServerMessage::SpeechRightChanged {
    user_id,
    channel_id,
    state: SpeechRight::ListenOnly,
};
const SHARE_ENDED: Ended = |user_id, channel_id| ServerMessage::ShareStopped {
    user_id,
    channel_id,
    reason: ShareStopReason::NotAllowed,
};
const WEBCAM_ENDED: Ended = |user_id, channel_id| {
    ServerMessage::Video(VideoEvent::WebcamStopped {
        user_id,
        channel_id,
        reason: ShareStopReason::NotAllowed,
    })
};

/// What the voice task accepted while the list was being closed ends with it:
/// speaking, sharing, showing a webcam. Asked again, each is refused, and
/// nobody hears of it.
#[tokio::test]
async fn nothing_goes_on_in_a_voice_just_closed_to_it() {
    let webcam = ClientMessage::Video(VideoRequest::StartWebcam);
    for (action, request, ended) in [
        (ChannelAction::Speak, speaks(), SPEAKING_ENDED),
        (ChannelAction::Share, share(), SHARE_ENDED),
        (ChannelAction::Webcam, webcam, WEBCAM_ENDED),
    ] {
        let root = Person::new("root");
        let world = World::new(&[&root]).await;
        let mut witness = root.enter(&world.server).await;
        let mut alice = Person::new("alice").enter(&world.server).await;
        for session in [&mut witness, &mut alice] {
            assert_eq!(ask(session, enter_voice()).await, Ok(()));
        }
        let held = world.hold(written(close(VOICE, action))).await;
        assert_eq!(ask(&mut alice, request.clone()).await, Ok(()));
        held.release_after(0).await;
        let user_id = me(&alice);
        let ended = ended(user_id, channel(VOICE));
        for session in [&mut alice, &mut witness] {
            hear(session, |message| *message == ended).await;
        }
        let again = ask(&mut alice, request).await;
        assert_eq!(again, Err(ErrorCode::Forbidden), "{action:?}");
        // Answered by the same task, after the refusal.
        let (told, _) = heard_until_answered(&mut witness, speaks()).await;
        let of_alice = |message: &&ServerMessage| {
            let json = serde_json::to_value(message).unwrap();
            json["user_id"] == serde_json::to_value(user_id).unwrap()
        };
        assert_eq!(told.iter().find(of_alice), None, "{action:?}");
        world.server.shutdown().await;
    }
}

/// F429: the priority taken while the right is being lost ends with it.
#[tokio::test]
async fn a_priority_taken_during_a_demotion_ends() {
    let (root, chief) = (Person::new("root"), Person::new("chief"));
    let world = World::new(&[&root, &chief]).await;
    let mut session = chief.enter(&world.server).await;
    assert_eq!(ask(&mut session, enter_voice()).await, Ok(()));
    let take = || {
        let state = PriorityState::Priority;
        ClientMessage::Priority(PriorityRequest::SetPrioritySpeaker { state })
    };
    let key = chief.key();
    let held = world.hold(move |db| db.remove_admin_key(&key).unwrap());
    let held = held.await;
    assert_eq!(ask(&mut session, take()).await, Ok(()));
    held.release_after(0).await;
    let over = ServerMessage::Priority(PriorityEvent::PrioritySpeakerChanged {
        user_id: me(&session),
        channel_id: channel(VOICE),
        state: PriorityState::Normal,
    });
    hear(&mut session, |message| *message == over).await;
    assert_eq!(ask(&mut session, take()).await, Err(ErrorCode::Forbidden));
    world.server.shutdown().await;
}
