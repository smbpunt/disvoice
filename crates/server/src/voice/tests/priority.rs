//! Priority speakers through the messages of the voice task, without WebRTC
//! client (F440, F441): refused starts, announcements to those present
//! only, arrivals, and an end that never follows the user elsewhere.

use disvoice_protocol::{PriorityEvent, PriorityState};

use super::*;
use crate::voice::{MuteRevisions, PriorityOrder};

const START: PriorityState = PriorityState::Priority;
const STOP: PriorityState = PriorityState::Normal;

fn changed(id: u64, channel_id: u64, state: PriorityState) -> ServerMessage {
    ServerMessage::Priority(PriorityEvent::PrioritySpeakerChanged {
        user_id: user(id),
        channel_id: channel(channel_id),
        state,
    })
}

async fn join(voice: &VoiceHandle, id: u64, channel_id: u64) {
    voice
        .join(who(id), channel(channel_id), SelfVoice::Open)
        .await
        .unwrap();
}

async fn set(voice: &VoiceHandle, id: u64, state: PriorityState) -> Result<(), ErrorCode> {
    voice.priority(PriorityOrder::Set(who(id), state)).await
}

/// Everything `inbox` received up to now: the registry answered a request
/// made after the last announcement.
async fn received(
    hub: &hub::HubHandle,
    inbox: &mut mpsc::Receiver<ServerMessage>,
) -> Vec<ServerMessage> {
    hub.sessions().await.unwrap();
    std::iter::from_fn(|| inbox.try_recv().ok()).collect()
}

/// Only the priorities among these messages.
fn priorities(messages: Vec<ServerMessage>) -> Vec<ServerMessage> {
    messages
        .into_iter()
        .filter(|message| matches!(message, ServerMessage::Priority(_)))
        .collect()
}

/// F441: outside voice, muted by an admin, declared muted or deafened, or
/// from another session: refused, and nothing is announced. Giving back a
/// priority one does not have is accepted, even muted.
#[tokio::test]
async fn a_start_is_refused_outside_voice_and_when_muted() {
    let (voice, _task, mut inboxes, hub) = setup_with_hub(&[1, 2]).await;
    let refused = Err(ErrorCode::InvalidState);
    assert_eq!(set(&voice, 1, START).await, refused, "outside voice");
    join(&voice, 1, 5).await;
    join(&voice, 2, 5).await;
    let stale = Participant {
        user: user(1),
        serial: 9,
    };
    let order = PriorityOrder::Set(stale, START);
    assert_eq!(voice.priority(order).await, refused, "other session");
    for state in [SelfVoice::Muted, SelfVoice::Deafened] {
        voice.set_self_voice(who(1), state).await.unwrap();
        assert_eq!(set(&voice, 1, START).await, refused, "{state:?}");
        assert_eq!(set(&voice, 1, STOP).await, Ok(()));
    }
    voice.set_self_voice(who(1), SelfVoice::Open).await.unwrap();
    let revisions = MuteRevisions::default();
    let mute = |state| Moderation::Mute(user(1), state, revisions.next());
    voice.moderate(mute(ServerMute::Muted)).await.unwrap();
    assert_eq!(set(&voice, 1, START).await, refused, "muted by an admin");
    assert_eq!(set(&voice, 1, STOP).await, Ok(()));
    assert!(priorities(received(&hub, &mut inboxes[1]).await).is_empty());

    voice.moderate(mute(ServerMute::Unmuted)).await.unwrap();
    assert_eq!(set(&voice, 1, START).await, Ok(()));
    let heard = priorities(received(&hub, &mut inboxes[1]).await);
    assert_eq!(heard, [changed(1, 5, START)]);
}

/// F440: the start and the end reach those present, the speaker included,
/// and neither the other channels nor those outside voice; a request that
/// changes nothing is accepted and not broadcast again.
#[tokio::test]
async fn changes_reach_those_present_once() {
    let (voice, _task, mut inboxes, hub) = setup_with_hub(&[1, 2, 3, 4]).await;
    join(&voice, 1, 5).await;
    join(&voice, 2, 5).await;
    join(&voice, 3, 6).await;
    for state in [STOP, START, START, STOP, STOP] {
        assert_eq!(set(&voice, 1, state).await, Ok(()));
    }
    let both = [changed(1, 5, START), changed(1, 5, STOP)];
    for present in [0, 1] {
        let heard = priorities(received(&hub, &mut inboxes[present]).await);
        assert_eq!(heard, both);
    }
    for absent in [2, 3] {
        let heard = received(&hub, &mut inboxes[absent]).await;
        assert!(heard.len() >= 3, "sees the arrivals: {heard:?}");
        assert!(priorities(heard).is_empty());
    }
}

/// F440: whoever arrives learns the ongoing priorities of that channel,
/// after their own `voice_joined`.
#[tokio::test]
async fn an_arrival_learns_the_ongoing_priorities_after_its_seat() {
    let (voice, _task, mut inboxes, hub) = setup_with_hub(&[1, 2, 3, 4]).await;
    for (id, channel_id) in [(1, 5), (2, 5), (3, 6)] {
        join(&voice, id, channel_id).await;
        set(&voice, id, START).await.unwrap();
    }
    received(&hub, &mut inboxes[3]).await;
    join(&voice, 4, 5).await;
    let heard = received(&hub, &mut inboxes[3]).await;
    assert!(
        matches!(heard[0], ServerMessage::VoiceJoined { user_id, .. } if user_id == user(4)),
        "{heard:?}"
    );
    assert_eq!(heard[1..], [changed(1, 5, START), changed(2, 5, START)]);
}

/// F441: moved, or joining again, even the same channel, a priority speaker
/// no longer is one; those who stay learn it before the departure.
#[tokio::test]
async fn a_priority_never_follows_its_speaker() {
    let (voice, _task, mut inboxes, hub) = setup_with_hub(&[1, 2, 3]).await;
    join(&voice, 1, 5).await;
    join(&voice, 2, 5).await;
    join(&voice, 3, 6).await;
    set(&voice, 1, START).await.unwrap();
    received(&hub, &mut inboxes[1]).await;
    let order = Moderation::Move {
        user: user(1),
        channel: channel(6),
        guest: false,
    };
    voice.moderate(order).await.unwrap();
    let heard = received(&hub, &mut inboxes[1]).await;
    assert_eq!(heard[0], changed(1, 5, STOP));
    assert!(matches!(heard[1], ServerMessage::VoiceLeft { .. }));
    assert!(priorities(received(&hub, &mut inboxes[2]).await).is_empty());

    // Not a priority speaker there: a new start is a change.
    set(&voice, 1, START).await.unwrap();
    join(&voice, 1, 6).await;
    let heard = priorities(received(&hub, &mut inboxes[2]).await);
    assert_eq!(heard, [changed(1, 6, START), changed(1, 6, STOP)]);
    join(&voice, 2, 6).await;
    assert!(priorities(received(&hub, &mut inboxes[1]).await).is_empty());
}

/// F74, F440: a user seated in a channel just hidden from them, before
/// leaving it, receives nothing of its priorities; invited, they do.
#[tokio::test]
async fn a_hidden_channel_tells_nothing_unless_invited() {
    let (voice, _task, mut inboxes, hub) = setup_with_hub(&[1, 2]).await;
    join(&voice, 1, 7).await;
    set(&voice, 1, START).await.unwrap();
    assert!(priorities(received(&hub, &mut inboxes[0]).await).is_empty());
    join(&voice, 2, 5).await;
    let order = Moderation::Move {
        user: user(2),
        channel: channel(7),
        guest: true,
    };
    voice.moderate(order).await.unwrap();
    let heard = priorities(received(&hub, &mut inboxes[1]).await);
    assert_eq!(heard, [changed(1, 7, START)]);
}
