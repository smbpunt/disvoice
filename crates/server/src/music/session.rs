//! Connection of the music program, once upgraded to WebSocket: its entry,
//! then the requests of the server and the answers, and the sound of the pieces
//! that play, until either leaves.

use std::net::IpAddr;
use std::time::Instant;

use disvoice_protocol::companion::{
    CompanionHealth, CompanionRefusal, FromCompanion, MusicBlock, StreamId, ToCompanion,
};
use tokio::sync::{mpsc, oneshot};

use super::answer::Answer;
use super::entry::{Entered, Turned, enter};
use super::handle::{Arrival, Dismissal, Serial};
use super::link::{Heard, Link, Lost};
use super::listing::Part;
use super::pending::{Ask, Pending};
use super::sound::{SoundAsk, SoundEvent};
use super::streams::{Said, Streams, Unasked, Worth};
use crate::net::Context;
use crate::net::transport::Ws;
use crate::playback::{ProgramChange, publish_program};
use crate::throttle::{Throttle, ThrottlePolicy};

/// Why the connection of an accepted program ends.
#[derive(Debug, Clone, Copy, thiserror::Error)]
enum End {
    #[error(transparent)]
    Lost(#[from] Lost),
    /// What it sent cannot be read, or is out of bounds.
    #[error("unreadable message of the music program")]
    Unreadable,
    /// It sent sound that nobody wants (F547).
    #[error(transparent)]
    Unasked(#[from] Unasked),
    /// It is told, unless the server stops.
    #[error("{0:?}")]
    Dismissed(Dismissal),
}

/// Serves the connection of a program from `hello` to its end.
pub(crate) async fn run(context: &Context, ws: &mut Ws, ip: IpAddr) {
    let mut link = Link::new(ws, context.music.timer());
    match enter(context, &mut link, ip).await {
        Ok(entered) => serve(context, &mut link, entered).await,
        Err(turned) => {
            // The attempts are bounded, not those who leave, nor what comes
            // after too many attempts: they do not fill the log.
            match turned {
                Turned::Away(CompanionRefusal::UnsupportedVersion)
                    if context.music.turned_outdated() =>
                {
                    tracing::warn!("music program too old for this server, update the program");
                }
                Turned::Away(CompanionRefusal::UnsupportedVersion) => {
                    tracing::debug!("music program not let in: {turned}");
                }
                Turned::Away(CompanionRefusal::TooManyAttempts)
                | Turned::Gone
                | Turned::Stranger
                | Turned::Stopping
                | Turned::Internal => tracing::debug!("music program not let in: {turned}"),
                Turned::Away(_) => tracing::warn!("music program not let in: {turned}"),
            }
            if let Turned::Away(reason) = turned {
                let _ = link.send(&ToCompanion::Refused { reason }).await;
            }
        }
    }
    link.close().await;
}

/// Serves an accepted program, and tells the others when it comes and goes.
async fn serve(context: &Context, link: &mut Link<'_>, entered: Entered) {
    let Entered {
        serial,
        arrival,
        asks,
        sounds,
        dismissal,
    } = entered;
    tracing::info!("music program connected");
    tell(
        context,
        match arrival {
            Arrival::First => ProgramChange::Presence,
            Arrival::Replaces => ProgramChange::State,
        },
    )
    .await;
    let session = Session {
        context,
        link: &mut *link,
        serial,
        pending: Pending::default(),
        streams: Streams::default(),
        throttle: Throttle::new(ThrottlePolicy::SIGNALING, Instant::now()),
    };
    // The requests in progress end with the session, before anyone is told.
    let end = session.run(asks, sounds, dismissal).await;
    tracing::info!("music program disconnected: {end}");
    if context.music.left(serial) {
        tell(context, ProgramChange::Presence).await;
    }
    let last = match end {
        End::Dismissed(Dismissal::Replaced) => ToCompanion::Replaced,
        End::Dismissed(Dismissal::KeyWithdrawn) => ToCompanion::Refused {
            reason: CompanionRefusal::UnknownKey,
        },
        End::Dismissed(Dismissal::Stopping) | End::Lost(_) | End::Unreadable | End::Unasked(_) => {
            return;
        }
    };
    let _ = link.send(&last).await;
}

/// The error, already logged, touches only what the clients show.
async fn tell(context: &Context, change: ProgramChange) {
    let _ = publish_program(context, change).await;
}

/// An accepted program.
struct Session<'a, 'b> {
    context: &'a Context,
    link: &'a mut Link<'b>,
    serial: Serial,
    pending: Pending,
    streams: Streams,
    throttle: Throttle,
}

impl Session<'_, '_> {
    /// Asks and listens until the end.
    async fn run(
        mut self,
        mut asks: mpsc::Receiver<Ask>,
        mut sounds: mpsc::UnboundedReceiver<SoundAsk>,
        mut dismissal: oneshot::Receiver<Dismissal>,
    ) -> End {
        loop {
            let done = tokio::select! {
                dismissed = &mut dismissal => {
                    // The place is only emptied by a dismissal, or by this
                    // very session.
                    return End::Dismissed(dismissed.unwrap_or(Dismissal::Stopping));
                }
                Some(ask) = asks.recv() => self.ask(ask).await,
                Some(ask) = sounds.recv() => {
                    let message = self.streams.ask(ask);
                    self.link.send(&message).await.map_err(End::from)
                }
                heard = self.link.receive() => match heard {
                    Ok(heard) => self.hear(heard).await,
                    Err(lost) => Err(lost.into()),
                },
                () = overdue(self.context, &self.pending) => {
                    self.pending.expire(self.context.music.timer().elapsed());
                    Ok(())
                }
            };
            if let Err(end) = done {
                return end;
            }
        }
    }

    async fn ask(&mut self, ask: Ask) -> Result<(), End> {
        let now = self.context.music.timer().elapsed();
        if let Some(message) = self.pending.ask(ask, now) {
            self.link.send(&message).await?;
        }
        Ok(())
    }

    /// Takes a message into account.
    async fn hear(&mut self, heard: Heard) -> Result<(), End> {
        match heard {
            Heard::Text(text) => {
                let message = serde_json::from_str(text.as_str());
                self.read(message.map_err(|_| End::Unreadable)?).await
            }
            Heard::Binary(block) => {
                let block = MusicBlock::decode(&block).map_err(|_| End::Unreadable)?;
                self.sound(block.stream(), Said::Block(block)).await
            }
            Heard::Sign => {
                self.pace().await;
                Ok(())
            }
        }
    }

    /// Everything but the sound asked for goes at the pace of a session of a
    /// member at most: a program gone mad is slowed down.
    async fn pace(&mut self) {
        let wait = self.throttle.admit(Instant::now());
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
    }

    /// Passes the sound asked for on to the voice task, at once: ten pieces
    /// may start together. It brings the frames that were asked for, no more.
    async fn sound(&mut self, stream: StreamId, said: Said) -> Result<(), End> {
        match self.streams.hear(stream, said)? {
            Worth::News(event) => {
                // The voice task ends with the server.
                let outlet = self.context.music.outlet();
                let _ = outlet.send(SoundEvent::Stream(stream, event));
            }
            Worth::Known => {}
            Worth::Late => self.pace().await,
        }
        Ok(())
    }

    async fn status(&mut self, health: CompanionHealth) -> Result<(), End> {
        self.pace().await;
        if self.context.music.set_health(self.serial, health) {
            tell(self.context, ProgramChange::State).await;
        }
        Ok(())
    }

    async fn read(&mut self, message: FromCompanion) -> Result<(), End> {
        let (request_id, answer) = match message {
            FromCompanion::Opened { stream, .. } => return self.sound(stream, Said::Opened).await,
            FromCompanion::End { stream, frames } => {
                return self.sound(stream, Said::End(frames)).await;
            }
            FromCompanion::StreamFailed { stream, reason } => {
                self.context.music.failed(self.serial, reason);
                return self.sound(stream, Said::Failed(reason)).await;
            }
            FromCompanion::Status(health) => return self.status(health).await,
            FromCompanion::Described {
                request_id,
                title,
                duration_ms: duration,
            } => (request_id, Answer::Described { title, duration }),
            FromCompanion::Found {
                request_id,
                results,
            } => (request_id, Answer::Found(results)),
            FromCompanion::Listed {
                request_id,
                title,
                videos,
                total,
                last,
            } => {
                let part = Part {
                    title,
                    videos,
                    total,
                    last,
                };
                (request_id, Answer::Listed(part))
            }
            FromCompanion::Failed { request_id, reason } => {
                self.context.music.failed(self.serial, reason);
                (request_id, Answer::Failed(reason))
            }
            // Already in: once is enough.
            FromCompanion::Auth(_) => return Err(End::Unreadable),
        };
        self.pace().await;
        if !self.pending.settle(request_id, answer) {
            tracing::debug!("answer of the music program to nothing, ignored");
        }
        Ok(())
    }
}

/// Waits until a request has waited too long; for ever without one.
async fn overdue(context: &Context, pending: &Pending) {
    match pending.deadline() {
        Some(at) => context.music.timer().reach(at).await,
        None => std::future::pending().await,
    }
}
