//! The launches and the searches that wait for YouTube or for the music
//! program, one task: it counts them (F519), runs each in a task of its own,
//! and adds the entries to a queue in the order they were asked for, whatever
//! the order of the answers, unless one is too long to come. The music and the
//! videos of a channel do not wait for each other (F521). Neither the playback
//! task nor the turn of the announcements ever waits for a call.

use std::collections::HashMap;
use std::sync::{Arc, Weak};
use std::time::Duration;

use disvoice_protocol::{
    ErrorCode, PlaybackEvent, PlaybackFailure, PlaybackSearch, RequestId, ServerMessage,
};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

use super::find::{Finder, Wanted};
use super::handle::Deck;
use super::launch::{Launch, Place, launch};
use super::youtube::Youtube;
use crate::clock::Timer;
use crate::member_rate::MemberRate;
use crate::net::{Context, internal};
use crate::rights::SessionKey;

/// Launches of a member in a minute, all their sessions together (F519).
const LAUNCHES_PER_MINUTE: usize = 10;

/// Searches of a member in a minute, likewise (F519).
const SEARCHES_PER_MINUTE: usize = 10;

/// How long a launch already found waits for those asked for before it in the
/// queue: a music program that is stuck does not hold the others back.
const TURN_LIMIT: Duration = Duration::from_secs(15);

/// Demands waiting to be read by the task, which only hands them out.
const DEMANDS: usize = 64;

/// What to launch or to search, whose request is accepted.
#[derive(Debug)]
pub(super) struct Demand {
    /// Session that asked, the only one to be answered.
    pub(super) session: SessionKey,
    pub(super) request_id: RequestId,
    pub(super) what: What,
}

#[derive(Debug)]
pub(super) enum What {
    /// Finds this and launches it there.
    Launch(Place, Wanted),
    /// The first results for this title (F517).
    Search(PlaybackSearch),
}

/// Where the requests send their launches. Cheap to clone.
#[derive(Debug, Clone)]
pub(crate) struct Launches {
    demands: mpsc::Sender<Demand>,
}

/// The receiving end of the launches, to give to [`spawn`].
#[derive(Debug)]
pub(crate) struct Demands(mpsc::Receiver<Demand>);

impl Launches {
    /// A handle and the demands it sends.
    pub(crate) fn channel() -> (Self, Demands) {
        let (demands, received) = mpsc::channel(DEMANDS);
        (Self { demands }, Demands(received))
    }

    /// Launches or searches this; the answer goes to the session.
    pub(super) async fn send(&self, demand: Demand) -> Result<(), ErrorCode> {
        self.demands.send(demand).await.map_err(internal)
    }
}

/// Starts the task. It holds nothing of the server alive, and ends with it,
/// its calls cut.
pub(crate) fn spawn(
    context: &Arc<Context>,
    Demands(mut demands): Demands,
    (youtube, timer): (Youtube, Arc<dyn Timer>),
) {
    let music = context.music.clone();
    let mut service = Service {
        context: Arc::downgrade(context),
        finder: Finder { youtube, music },
        timer,
        launches: MemberRate::new(LAUNCHES_PER_MINUTE),
        searches: MemberRate::new(SEARCHES_PER_MINUTE),
        last: HashMap::new(),
        calls: JoinSet::new(),
    };
    tokio::spawn(async move {
        loop {
            tokio::select! {
                demand = demands.recv() => match demand {
                    Some(demand) => service.start(demand).await,
                    None => break,
                },
                Some(ended) = service.calls.join_next() => if let Err(error) = ended {
                    tracing::error!("launch or search stopped: {error}");
                },
            }
        }
    });
}

/// Turn of a launch in its queue: over once the sender is dropped.
type Turn = oneshot::Receiver<()>;

struct Service {
    context: Weak<Context>,
    finder: Finder,
    timer: Arc<dyn Timer>,
    launches: MemberRate,
    searches: MemberRate,
    /// Turn of the last launch of each queue.
    last: HashMap<Deck, Turn>,
    calls: JoinSet<()>,
}

impl Service {
    /// Counts this demand, then runs it apart.
    async fn start(&mut self, demand: Demand) {
        // Gone: the server is stopping.
        let Some(context) = self.context.upgrade() else {
            return;
        };
        let Demand {
            session,
            request_id,
            what,
        } = demand;
        let rate = match &what {
            What::Launch(..) => &mut self.launches,
            What::Search(_) => &mut self.searches,
        };
        if !rate.take(session.user, context.clock.now()) {
            let reason = PlaybackFailure::RateLimited;
            let refused = PlaybackEvent::PlaybackFailed { request_id, reason };
            return answer(&context, session, refused).await;
        }
        let work = Work {
            context: self.context.clone(),
            finder: self.finder.clone(),
            timer: Arc::clone(&self.timer),
            session,
            request_id,
        };
        match what {
            What::Launch(place, wanted) => {
                let deck = Deck {
                    channel: place.voice_channel,
                    media: wanted.media(),
                };
                let (before, done) = self.turn(deck);
                self.calls.spawn(async move {
                    work.launch(place, wanted, before).await;
                    drop(done);
                });
            }
            What::Search(text) => {
                self.calls.spawn(async move { work.search(text).await });
            }
        }
    }

    /// The turn before this one in the queue, and the end of this one.
    fn turn(&mut self, deck: Deck) -> (Option<Turn>, oneshot::Sender<()>) {
        let over = |turn: &mut Turn| turn.try_recv() != Err(oneshot::error::TryRecvError::Empty);
        self.last.retain(|_, turn| !over(turn));
        let (done, turn) = oneshot::channel();
        (self.last.insert(deck, turn), done)
    }
}

/// A demand being run. It does not keep the server alive while it waits.
struct Work {
    context: Weak<Context>,
    finder: Finder,
    timer: Arc<dyn Timer>,
    session: SessionKey,
    request_id: RequestId,
}

impl Work {
    /// Finds what is wanted, then launches it once the launch `before` is
    /// over, or has lasted too long; a failure is told at once, but still holds the turn of those that
    /// follow.
    async fn launch(self, place: Place, wanted: Wanted, before: Option<Turn>) {
        let media = wanted.media();
        let found = self.finder.find(wanted).await;
        if let Err(reason) = found {
            self.fail(reason).await;
        }
        if let Some(before) = before {
            let limit = self.timer.elapsed() + TURN_LIMIT;
            tokio::select! {
                // Dropped once over, never sent.
                _ = before => {}
                () = self.timer.reach(limit) => {}
            }
        }
        let (Ok(found), Some(context)) = (found, self.context.upgrade()) else {
            return;
        };
        let entries = Launch {
            requester: self.session.user,
            place,
            media,
            items: found.items,
            playlist: found.playlist,
        };
        match launch(&context, entries).await {
            Ok(added) => {
                let queued = PlaybackEvent::PlaybackQueued {
                    request_id: self.request_id,
                    position: added.position,
                    added: added.count,
                    requested: found.requested,
                };
                answer(&context, self.session, queued).await;
            }
            Err(error) => self.fail(error.into()).await,
        }
    }

    async fn search(self, text: PlaybackSearch) {
        match self.finder.search(text).await {
            Ok(results) => {
                let request_id = self.request_id;
                self.tell(PlaybackEvent::PlaybackSearchResults {
                    request_id,
                    results,
                })
                .await;
            }
            Err(reason) => self.fail(reason).await,
        }
    }

    async fn fail(&self, reason: PlaybackFailure) {
        let request_id = self.request_id;
        self.tell(PlaybackEvent::PlaybackFailed { request_id, reason })
            .await;
    }

    async fn tell(&self, event: PlaybackEvent) {
        if let Some(context) = self.context.upgrade() {
            answer(&context, self.session, event).await;
        }
    }
}

async fn answer(context: &Context, session: SessionKey, event: PlaybackEvent) {
    let message = ServerMessage::Playback(event);
    // Registry gone: the server is stopping.
    let _ = context.hub.answer(session, message).await;
}
