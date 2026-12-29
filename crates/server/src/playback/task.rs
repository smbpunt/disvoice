//! The playback task: a single owner of what every voice channel plays. It
//! learns the seats from the voice task, orders it the music to play and hears
//! back from it, runs the requests of the sessions in their order, and wakes up
//! when an entry ends. It waits for the registry and the voice task only, which
//! wait neither for it nor for a client; the notes are written apart.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{ChannelId, ErrorCode, PlaybackCount};

use super::channels::{AddRefusal, Playbacks, Untold, change_messages, stopped_message};
use super::handle::{AddReply, Added, Command, Inbox, Reply};
use super::notes::writing::{self, Notes};
use crate::clock::Timer;
use crate::hub::{HubClosed, HubHandle, Scope};
use crate::net::Context;
use crate::voice::{VoiceEvent, VoiceHandle};

/// Starts the task. It ends when nobody can talk to it any more; `context`
/// is only borrowed for the notes, which must not keep it alive.
pub(crate) fn spawn(context: &Arc<Context>, inbox: Inbox, timer: Arc<dyn Timer>) {
    let task = Task {
        playbacks: Playbacks::default(),
        hub: context.hub.clone(),
        voice: context.voice.clone(),
        notes: writing::spawn(Arc::downgrade(context)),
    };
    tokio::spawn(run(task, inbox, timer));
}

struct Task {
    playbacks: Playbacks,
    hub: HubHandle,
    voice: VoiceHandle,
    notes: Notes,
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
        // Before anyone is told: a pause is heard as soon as it is seen.
        task.order_music().await;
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
    Added(AddReply, Result<Added, AddRefusal>),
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
            Command::Sounded(report) => playbacks.sounded(report),
            Command::Supplied(supply) => playbacks.supplied(supply, now),
            Command::Run {
                asker,
                order,
                reply,
            } => return Some(Answer::Done(reply, playbacks.run(asker, order, now))),
            Command::Remove { entries, reply } => {
                playbacks.remove(&entries, now);
                return Some(Answer::Done(reply, Ok(())));
            }
            Command::Add { addition, reply } => {
                return Some(Answer::Added(reply, playbacks.add_all(addition, now)));
            }
            Command::Noted { launch, message } => playbacks.noted(launch, message),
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

    /// Orders the voice task what changed in the music.
    async fn order_music(&mut self) {
        for (channel, cue) in self.playbacks.take_cues() {
            // It stops with the server.
            let _ = self.voice.play_music(channel, cue).await;
        }
    }

    /// Hands what changed to the registry, each clock read as it leaves
    /// (F534): the current entries to those who see the channel, what changed
    /// in the queues to those inside and to the admins (F543), what was given
    /// up to those inside (F549). Whoever is to be told a whole state gets it
    /// after these changes, that it already holds, and in one block, that no
    /// other can cut in two.
    async fn tell(&mut self, now: Duration) -> Result<(), HubClosed> {
        let Untold {
            current,
            queues,
            stopped,
            asked,
            all,
            notes,
        } = self.playbacks.take_untold();
        let playbacks = &self.playbacks;
        for deck in current {
            let message = playbacks.current_message(deck, now);
            let scope = Scope::Channel(deck.channel);
            self.hub.broadcast(scope, message).await?;
        }
        for (deck, changes) in queues {
            let channel = deck.channel;
            let messages = change_messages(deck, changes.told());
            let present = playbacks.present(channel);
            self.hub.broadcast_queue(channel, present, messages).await?;
        }
        self.tell_stopped(stopped).await?;
        for (user, channel) in asked {
            let messages = playbacks.whole(channel, now);
            self.hub.tell_playback(user, channel, messages).await?;
        }
        for (user, decks) in all {
            for deck in decks {
                let messages = vec![playbacks.current_message(deck, now)];
                self.hub.tell_playback(user, deck.channel, messages).await?;
            }
        }
        for (deck, order) in notes {
            self.notes.order(deck, order);
        }
        Ok(())
    }

    /// Tells those inside that their music was given up (F549).
    async fn tell_stopped(
        &self,
        stopped: Vec<(ChannelId, PlaybackCount)>,
    ) -> Result<(), HubClosed> {
        for (channel, removed) in stopped {
            for user in self.playbacks.present(channel) {
                let messages = vec![stopped_message(channel, removed)];
                self.hub.tell_playback(user, channel, messages).await?;
            }
        }
        Ok(())
    }
}
