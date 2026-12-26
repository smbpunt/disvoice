//! Multi-server manager on real servers: a client stays
//! connected to two servers at once and reads their chats without joining
//! voice (F06, validation criterion); a single active voice channel across all
//! servers combined (F07).

mod common;
mod manager_common;
mod voice_common;

use common::Client;
use disvoice_client_core::{ConnectionStatus, ServerEventKind, VoiceStatus};
use disvoice_protocol::{MessageBody, ServerMessage};
use manager_common::Managed;
use voice_common::{Member, Speaker, start, start_with_admin};

fn connected(managed: &Managed, server: disvoice_client_core::ServerId) -> bool {
    managed.manager.status(server) == Some(&ConnectionStatus::Connected)
        && managed.manager.state(server).is_some()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stays_connected_to_two_servers_and_reads_both_chats() {
    let first = start().await;
    let second = start().await;
    let mut managed = Managed::new();
    let a = managed.add(first.server.local_addr(), "alice");
    let b = managed.add(second.server.local_addr(), "alice");
    managed
        .wait("connected to both servers", |m| {
            connected(m, a) && connected(m, b)
        })
        .await;

    for (server, voice, id) in [(&first, "bob", a), (&second, "carole", b)] {
        let mut writer = Member::connect(server, voice).await;
        let body = MessageBody::new(format!("bonjour de {voice}")).unwrap();
        writer
            .connection
            .send_message(server.text, body.clone())
            .await
            .unwrap();
        managed
            .wait("message lu sans vocal", |m| {
                m.manager.state(id).is_some_and(|state| {
                    state
                        .messages(server.text)
                        .iter()
                        .any(|msg| msg.content.as_text().unwrap().body() == Some(&body))
                })
            })
            .await;
        assert!(managed.saw(id, |event| matches!(
            &event.kind,
            ServerEventKind::Message(message) if matches!(
                &**message,
                ServerMessage::MessageCreated { message } if message.content.as_text().unwrap().body() == Some(&body)
            )
        )));
    }
    // Still connected to both, without active voice channel.
    assert!(connected(&managed, a) && connected(&managed, b));
    assert_eq!(managed.manager.active_voice(), None);
    managed.manager.shutdown().await;
    first.server.shutdown().await;
    second.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn joining_voice_on_another_server_leaves_the_previous_one() {
    let first = start().await;
    let second = start().await;
    let mut managed = Managed::new();
    let a = managed.add(first.server.local_addr(), "alice");
    let b = managed.add(second.server.local_addr(), "alice");
    managed
        .wait("connected to both servers", |m| {
            connected(m, a) && connected(m, b)
        })
        .await;

    managed.manager.join_voice(a, first.lobby).unwrap();
    let lobby_a = first.lobby;
    managed
        .wait("voice established on A", |m| {
            m.saw(a, |e| {
                e.kind == ServerEventKind::Voice(VoiceStatus::Connected(lobby_a))
            })
        })
        .await;
    let me_a = managed.me(a);
    assert_eq!(
        managed.manager.state(a).unwrap().voice_channel_of(me_a),
        Some(first.lobby)
    );

    // Joining B leaves A (F07).
    managed.manager.join_voice(b, second.lobby).unwrap();
    assert_eq!(managed.manager.active_voice(), Some((b, second.lobby)));
    let lobby_b = second.lobby;
    managed
        .wait("A left, B established", |m| {
            let left_a = m.manager.state(a).unwrap().voice_channel_of(me_a).is_none();
            let joined_b = m.saw(b, |e| {
                e.kind == ServerEventKind::Voice(VoiceStatus::Connected(lobby_b))
            });
            left_a && joined_b
        })
        .await;
    assert!(managed.saw(a, |e| e.kind == ServerEventKind::Voice(VoiceStatus::Left)));

    // Audio passes on B, in both directions.
    let mut bob = Speaker::join(&second, "bob", second.lobby).await;
    managed.converse(b, &mut bob).await;
    // Still a single channel: A has nobody of ours.
    let state_a = managed.manager.state(a).unwrap();
    assert!(state_a.voice_participants(first.lobby).is_empty());

    // Leaving voice leaves it on B.
    managed.manager.leave_voice();
    assert_eq!(managed.manager.active_voice(), None);
    let me_b = managed.me(b);
    managed
        .wait("B left", |m| {
            m.manager.state(b).unwrap().voice_channel_of(me_b).is_none()
        })
        .await;
    bob.session.close().await;
    managed.manager.shutdown().await;
    first.server.shutdown().await;
    second.server.shutdown().await;
}

/// A voice channel deleted by an admin makes them leave voice; the client
/// does not try to come back (this is not a drop).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_deleted_voice_channel_is_left_for_good() {
    let admin = Client::new();
    let server = start_with_admin(&admin).await;
    let mut managed = Managed::new();
    let id = managed.add(server.server.local_addr(), "alice");
    managed.wait("connected", |m| connected(m, id)).await;
    let lobby = server.lobby;
    managed.manager.join_voice(id, lobby).unwrap();
    managed
        .wait("voice established", |m| {
            m.saw(id, |e| {
                e.kind == ServerEventKind::Voice(VoiceStatus::Connected(lobby))
            })
        })
        .await;

    let mut chief = Member::connect_as(&server, admin, "chef").await;
    chief.connection.delete_channel(lobby).await.unwrap();
    managed
        .wait("voice left", |m| {
            m.saw(id, |e| e.kind == ServerEventKind::Voice(VoiceStatus::Left))
        })
        .await;
    assert_eq!(managed.manager.active_voice(), None);
    let joins_before = joins(&managed);
    // Longer than the maximum wait: no new attempt.
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            let event = managed.manager.next_event().await.unwrap();
            managed.events.push(event);
        }
    })
    .await;
    assert_eq!(joins(&managed), joins_before);
    assert_eq!(
        managed.manager.status(id),
        Some(&ConnectionStatus::Connected)
    );
    managed.manager.shutdown().await;
    server.server.shutdown().await;
}

fn joins(managed: &Managed) -> usize {
    managed
        .events
        .iter()
        .filter(|e| matches!(e.kind, ServerEventKind::Voice(VoiceStatus::Joining(_))))
        .count()
}

/// F110: moved by an admin, the client reopens its session in the
/// new channel without leaving voice, and audio passes there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_moved_client_follows_into_its_new_channel() {
    let admin = Client::new();
    let server = start_with_admin(&admin).await;
    let mut managed = Managed::new();
    let id = managed.add(server.server.local_addr(), "alice");
    managed.wait("connected", |m| connected(m, id)).await;
    let (lobby, other) = (server.lobby, server.other);
    managed.manager.join_voice(id, lobby).unwrap();
    managed
        .wait("voice established", |m| {
            m.saw(id, |e| {
                e.kind == ServerEventKind::Voice(VoiceStatus::Connected(lobby))
            })
        })
        .await;

    let mut chief = Member::connect_as(&server, admin, "chef").await;
    let me = managed.me(id);
    chief.connection.move_voice(me, other).await.unwrap();
    managed
        .wait("voice restored in the other channel", |m| {
            m.saw(id, |e| {
                e.kind == ServerEventKind::Voice(VoiceStatus::Connected(other))
            })
        })
        .await;
    assert!(!managed.saw(id, |e| e.kind == ServerEventKind::Voice(VoiceStatus::Left)));
    assert_eq!(managed.manager.active_voice(), Some((id, other)));
    let mut bob = Speaker::join(&server, "bob", other).await;
    managed.converse(id, &mut bob).await;
    bob.session.close().await;
    managed.manager.shutdown().await;
    server.server.shutdown().await;
}
