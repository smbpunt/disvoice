//! The launches that wait for YouTube, one task: it counts them (F519), runs
//! each call in a task of its own, and adds the entries to a channel in the
//! order they were asked for, whatever the order of the answers. Neither the
//! playback task nor the turn of the announcements ever waits for a call.

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use disvoice_protocol::{
    ChannelId, ErrorCode, PlaybackCount, PlaybackEvent, PlaybackFailure, PlaybackMedia, QueuePlace,
    RequestId, ServerMessage, VideoId,
};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

use super::launch::{Launch, launch};
use super::youtube::Youtube;
use crate::member_rate::MemberRate;
use crate::net::{Context, internal};
use crate::rights::SessionKey;

/// Launches of a member in a minute, all their sessions together (F519).
const LAUNCHES_PER_MINUTE: usize = 10;

/// Demands waiting to be read by the task, which only hands them out.
const DEMANDS: usize = 64;

/// A video to launch, whose request is accepted.
#[derive(Debug)]
pub(super) struct Demand {
    /// Session that asked, the only one to be answered.
    pub(super) session: SessionKey,
    pub(super) request_id: RequestId,
    /// Voice channel where it was.
    pub(super) voice_channel: ChannelId,
    /// Text channel of the note (F539).
    pub(super) text_channel: ChannelId,
    pub(super) video_id: VideoId,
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

    /// Launches this video; its answer goes to the session.
    pub(super) async fn send(&self, demand: Demand) -> Result<(), ErrorCode> {
        self.demands.send(demand).await.map_err(internal)
    }
}

/// Starts the task. It holds nothing of the server alive, and ends with it,
/// its calls cut.
pub(crate) fn spawn(context: &Arc<Context>, Demands(mut demands): Demands, youtube: Youtube) {
    let mut service = Service {
        context: Arc::downgrade(context),
        youtube,
        rate: MemberRate::new(LAUNCHES_PER_MINUTE),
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
                    tracing::error!("launch of a video stopped: {error}");
                },
            }
        }
    });
}

/// Turn of a launch in its channel: over once the sender is dropped.
type Turn = oneshot::Receiver<()>;

struct Service {
    context: Weak<Context>,
    youtube: Youtube,
    rate: MemberRate,
    /// Turn of the last launch of each channel.
    last: HashMap<ChannelId, Turn>,
    calls: JoinSet<()>,
}

impl Service {
    /// Counts this launch, then runs it apart.
    async fn start(&mut self, demand: Demand) {
        // Gone: the server is stopping.
        let Some(context) = self.context.upgrade() else {
            return;
        };
        let user = demand.session.user;
        if !self.rate.take(user, context.clock.now()) {
            let refused = Err(PlaybackFailure::RateLimited);
            return answer(&context, &demand, refused).await;
        }
        let over = |turn: &mut Turn| turn.try_recv() != Err(oneshot::error::TryRecvError::Empty);
        self.last.retain(|_, turn| !over(turn));
        let (done, turn) = oneshot::channel();
        let before = self.last.insert(demand.voice_channel, turn);
        let (weak, youtube) = (self.context.clone(), self.youtube.clone());
        self.calls.spawn(async move {
            run(weak, youtube, demand, before).await;
            drop::<oneshot::Sender<()>>(done);
        });
    }
}

/// Asks for the title, then launches once the launch `before` is over; a
/// failure is told at once, but still holds the turn of those that follow.
async fn run(context: Weak<Context>, youtube: Youtube, demand: Demand, before: Option<Turn>) {
    let title = youtube.title(&demand.video_id).await;
    if let (Err(failure), Some(context)) = (&title, context.upgrade()) {
        answer(&context, &demand, Err(*failure)).await;
    }
    if let Some(before) = before {
        // Dropped once over, never sent.
        let _ = before.await;
    }
    if let (Ok(title), Some(context)) = (title, context.upgrade()) {
        let entry = Launch {
            requester: demand.session.user,
            voice_channel: demand.voice_channel,
            text_channel: demand.text_channel,
            media: PlaybackMedia::Video,
            video_id: demand.video_id.clone(),
            title,
            duration: None,
        };
        let launched = launch(&context, entry).await;
        answer(&context, &demand, launched.map_err(Into::into)).await;
    }
}

async fn answer(context: &Context, demand: &Demand, launched: Result<QueuePlace, PlaybackFailure>) {
    let request_id = demand.request_id;
    let event = match launched {
        Ok(position) => PlaybackEvent::PlaybackQueued {
            request_id,
            position,
            added: PlaybackCount::ONE,
            requested: 1,
        },
        Err(reason) => PlaybackEvent::PlaybackFailed { request_id, reason },
    };
    let message = ServerMessage::Playback(event);
    // Registry gone: the server is stopping.
    let _ = context.hub.answer(demand.session, message).await;
}
