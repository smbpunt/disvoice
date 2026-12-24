//! Voice task: `voice/relay.rs` of the server reduced to its media path. The
//! client offers one receiving track per other member of its channel.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::MediaSession;
use str0m::Event;
use str0m::media::{MediaData, Mid};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;

use super::demux::{Datagram, RouteKey};
use super::link::{Link, Opener};
use super::meter::Meter;
use super::outbox::Outbox;
use super::{AnswerReply, DATAGRAM_BATCH, IDLE, StatsReply, user_id};
use crate::generator::Role;
use crate::signal::TaskStats;

pub(super) enum Command {
    Offer {
        user: u32,
        sdp: String,
        roles: Vec<(String, Role)>,
        reply: AnswerReply,
    },
    Stats(StatsReply<TaskStats>),
}

struct Peer {
    link: Link,
    /// Track on which each other member is heard.
    hears: HashMap<u32, Mid>,
}

struct Voice {
    socket: Arc<UdpSocket>,
    opener: Opener,
    peers: HashMap<u32, Peer>,
    queue: VecDeque<(u32, MediaData)>,
    meter: Meter,
    outbox: Outbox,
}

pub(super) async fn run(
    socket: Arc<UdpSocket>,
    opener: Opener,
    mut datagrams: mpsc::Receiver<Datagram>,
    mut commands: mpsc::UnboundedReceiver<Command>,
) {
    let mut voice = Voice {
        outbox: Outbox::new(opener.settings.outbox),
        socket,
        opener,
        peers: HashMap::new(),
        queue: VecDeque::new(),
        meter: Meter::default(),
    };
    loop {
        let deadline = voice.peers.values().map(|peer| peer.link.deadline).min();
        let deadline = deadline.unwrap_or_else(|| Instant::now() + IDLE);
        tokio::select! {
            datagram = datagrams.recv() => {
                let Some(datagram) = datagram else { break };
                let turn = voice.meter.start();
                voice.receive(&datagram);
                for _ in 0..DATAGRAM_BATCH {
                    let Ok(datagram) = datagrams.try_recv() else { break };
                    voice.receive(&datagram);
                }
                voice.meter.end(turn);
            }
            _ = voice.socket.writable(), if !voice.outbox.is_empty() => {
                let turn = voice.meter.start();
                voice.outbox.drain(&voice.socket, &mut voice.meter);
                voice.meter.end(turn);
            }
            command = commands.recv() => match command {
                Some(Command::Offer { user, sdp, roles, reply }) => {
                    let _ = reply.send(voice.offer(user, &sdp, &roles));
                }
                Some(Command::Stats(reply)) => {
                    let _ = reply.send(voice.meter.take());
                }
                None => break,
            },
            () = tokio::time::sleep_until(deadline.into()) => {
                let turn = voice.meter.start();
                voice.tick(Instant::now());
                voice.meter.end(turn);
            }
        }
    }
}

impl Voice {
    fn offer(&mut self, user: u32, sdp: &str, roles: &[(String, Role)]) -> Result<String, String> {
        let key = RouteKey {
            user: user_id(user).ok_or("user 0")?,
            session: MediaSession::Voice,
        };
        let mut link = self.opener.open(key, false, Instant::now())?;
        let answer = link.accept_offer(sdp)?;
        let hears = roles
            .iter()
            .filter_map(|(mid, role)| match role {
                Role::Hear(source) => Some((*source, Mid::from(mid.as_str()))),
                _ => None,
            })
            .collect();
        self.peers.insert(user, Peer { link, hears });
        self.poll(user);
        Ok(answer)
    }

    fn receive(&mut self, datagram: &Datagram) {
        self.meter.waited(datagram.at.elapsed());
        let user = datagram.user.get() as u32;
        if let Some(peer) = self.peers.get_mut(&user) {
            peer.link
                .receive(datagram.at, datagram.source, &datagram.data);
            self.poll(user);
            self.relay();
        }
    }

    fn tick(&mut self, now: Instant) {
        let due: Vec<u32> = self
            .peers
            .iter()
            .filter(|(_, peer)| peer.link.deadline <= now)
            .map(|(user, _)| *user)
            .collect();
        for user in due {
            if let Some(peer) = self.peers.get_mut(&user) {
                peer.link.timeout(now);
            }
            self.poll(user);
        }
        self.relay();
        self.peers.retain(|_, peer| peer.link.rtc.is_alive());
    }

    fn poll(&mut self, user: u32) {
        if let Some(peer) = self.peers.get_mut(&user) {
            let queue = &mut self.queue;
            peer.link
                .poll(&self.socket, &mut self.outbox, &mut self.meter, |event| {
                    if let Event::MediaData(data) = event {
                        queue.push_back((user, data));
                    }
                });
        }
    }

    fn relay(&mut self) {
        while let Some((source, frame)) = self.queue.pop_front() {
            let listeners: Vec<u32> = self
                .peers
                .iter()
                .filter(|(_, peer)| peer.hears.contains_key(&source))
                .map(|(user, _)| *user)
                .collect();
            for listener in listeners {
                if let Some(peer) = self.peers.get_mut(&listener)
                    && let Some(writer) = peer.link.rtc.writer(peer.hears[&source])
                    && let Some(pt) = writer.match_params(frame.params)
                {
                    let data = Arc::clone(&frame.data);
                    let _ = writer.write(pt, frame.network_time, frame.time, data);
                }
                self.poll(listener);
            }
        }
    }
}
