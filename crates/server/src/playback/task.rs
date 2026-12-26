//! The playback task: a single owner of what every voice channel plays. It
//! learns the seats from the voice task, runs the requests of the sessions in
//! their order, and wakes up when an entry ends. It waits for the registry
//! only, which itself waits for no client; the notes are written apart.

use std::sync::{Arc, Weak};
use std::time::Duration;

use disvoice_protocol::{ErrorCode, PlaybackNote, QueuePlace, ServerMessage};

use super::channels::{AddRefusal, Playbacks, Untold};
use super::handle::{AddReply, Command, Inbox, Reply};
use super::notes::{self, NoteOrigin};
use crate::clock::Timer;
use crate::hub::{HubClosed, HubHandle, Scope};
use crate::net::Context;
use crate::voice::VoiceEvent;

/// Starts the task. It ends when nobody can talk to it any more; `context`
/// is only borrowed for the notes, which must not keep it alive.
pub(crate) fn spawn(context: &Arc<Context>, inbox: Inbox, timer: Arc<dyn Timer>) {
    let task = Task {
        playbacks: Playbacks::default(),
        hub: context.hub.clone(),
        context: Arc::downgrade(context),
    };
    tokio::spawn(run(task, inbox, timer));
}

struct Task {
    playbacks: Playbacks,
    hub: HubHandle,
    context: Weak<Context>,
}

async fn run(mut task: Task, mut inbox: Inbox, timer: Arc<dyn Timer>) {
    loop {
        let command = tokio::select! {
            command = inbox.0.recv() => {
                let Some(command) = command else { break };
                Some(command)
            }
            () = reach(&*timer, task.playbacks.deadline()) => None,
        };
        let now = timer.elapsed();
        // First what had to happen before this command.
        task.playbacks.expire(now);
        let answered = command.and_then(|command| task.execute(command, now));
        if task.tell(now).await.is_err() {
            tracing::warn!("session registry stopped: what plays is no longer told");
            break;
        }
        // The answer goes out after the messages it caused.
        if let Some(answer) = answered {
            answer.send();
        }
    }
}

/// Waits for this deadline; for ever if there is none.
async fn reach(timer: &dyn Timer, deadline: Option<Duration>) {
    match deadline {
        Some(at) => timer.reach(at).await,
        None => std::future::pending().await,
    }
}

/// Answer to give once what the command changed is told.
enum Answer {
    Done(Reply, Result<(), ErrorCode>),
    Added(AddReply, Result<QueuePlace, AddRefusal>),
}

impl Answer {
    /// Whoever asked may have given up.
    fn send(self) {
        match self {
            Answer::Done(reply, result) => drop(reply.send(result)),
            Answer::Added(reply, result) => drop(reply.send(result)),
        }
    }
}

impl Task {
    /// Runs a command; returns the answer to give once what it changed is
    /// told.
    fn execute(&mut self, command: Command, now: Duration) -> Option<Answer> {
        let playbacks = &mut self.playbacks;
        match command {
            Command::Voice(event) => self.on_voice(event, now),
            Command::Run {
                asker,
                order,
                reply,
            } => return Some(Answer::Done(reply, playbacks.run(asker, order, now))),
            Command::Remove { entries, reply } => {
                playbacks.remove(&entries, now);
                return Some(Answer::Done(reply, Ok(())));
            }
            Command::Add { entry, reply } => {
                return Some(Answer::Added(reply, playbacks.add(entry, now)));
            }
            // Whoever asked may have given up.
            Command::Launched { reply } => {
                let _ = reply.send(playbacks.launched().collect());
            }
            Command::Playing { reply } => {
                let _ = reply.send(playbacks.playing(now));
            }
            Command::TellAll { user, held } => playbacks.tell_all(user, held),
            Command::Rename { user, nickname } => playbacks.rename(user, &nickname),
        }
        None
    }

    /// Only the seats matter here: the videos of the members are not the
    /// business of the playback.
    fn on_voice(&mut self, event: VoiceEvent, now: Duration) {
        match event {
            VoiceEvent::Seated(who, channel) => self.playbacks.seated(who, channel, now),
            VoiceEvent::Left(user) => self.playbacks.left(user, now),
            VoiceEvent::ShareStarted(..)
            | VoiceEvent::ShareUpdated(..)
            | VoiceEvent::WebcamStarted(_)
            | VoiceEvent::VideoStopped(_)
            | VoiceEvent::Views(..) => {}
        }
    }

    /// Hands what changed to the registry, each clock read as it leaves
    /// (F534): the current entry to those who see the channel, the queue to
    /// those inside and to the admins (F543).
    async fn tell(&mut self, now: Duration) -> Result<(), HubClosed> {
        let Untold {
            current,
            queues,
            asked,
            all,
            notes,
        } = self.playbacks.take_untold();
        let playbacks = &self.playbacks;
        for channel in current {
            let message = ServerMessage::Playback(playbacks.current_event(channel, now));
            self.hub.broadcast(Scope::Channel(channel), message).await?;
        }
        for channel in queues {
            let message = ServerMessage::Playback(playbacks.queue_event(channel));
            let present = playbacks.present(channel);
            self.hub.broadcast_queue(channel, present, message).await?;
        }
        for (user, channel) in asked {
            let scope = Scope::Present { channel, user };
            for event in [
                playbacks.current_event(channel, now),
                playbacks.queue_event(channel),
            ] {
                let message = ServerMessage::Playback(event);
                self.hub.broadcast(scope, message).await?;
            }
        }
        for (user, channels) in all {
            for channel in channels {
                let message = ServerMessage::Playback(playbacks.current_event(channel, now));
                let scope = Scope::Present { channel, user };
                self.hub.broadcast(scope, message).await?;
            }
        }
        for (origin, note) in notes {
            self.leave_note(origin, note);
        }
        Ok(())
    }

    /// Leaves the note of an entry (F539) without waiting: it goes through the
    /// database.
    fn leave_note(&self, origin: NoteOrigin, note: PlaybackNote) {
        // Gone: the server is stopping.
        if let Some(context) = self.context.upgrade() {
            tokio::spawn(async move { notes::leave(&context, origin, note).await });
        }
    }
}
