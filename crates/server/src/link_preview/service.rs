//! The previews of the server, one task: it receives the demands of the
//! chat (`Previews::request`, never waited for: the chat is never slowed
//! down, F421), keeps the limits (member rate F420, failures F422) and the
//! queue (F421), and runs the preparations and the loads in tasks of its
//! own. Stopping it cuts the loads running; nothing waits for them.

use std::collections::HashMap;
use std::sync::Arc;

use disvoice_protocol::{MessageId, UserId};
use tokio::sync::{mpsc, oneshot};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::Instant;

use super::gate::{FromLoad, Gate, Granted, Resolved};
use super::limits::{Failures, LOADS_PER_MINUTE};
use super::log::{Cause, Logged, Obtained};
use super::pipeline::{Job, LoadFailure, Loader};
use super::prepare::{Prepared, prepare};
use super::publish::{announce, publish};
use super::queue::{Queue, Ticket};
use crate::member_rate::MemberRate;
use crate::net::Context;

/// Demands waiting to be read by the task; beyond, a demand is dropped.
const DEMANDS: usize = 256;

/// A message that may have a preview, and its author.
#[derive(Debug, Clone, Copy)]
struct Demand {
    message: MessageId,
    author: UserId,
}

/// Where the chat sends its demands. Cheap to clone.
#[derive(Debug, Clone)]
pub(crate) struct Previews {
    demands: mpsc::Sender<Demand>,
}

/// The receiving end of the demands, to give to `spawn`.
#[derive(Debug)]
pub(crate) struct Demands(mpsc::Receiver<Demand>);

impl Previews {
    /// A handle and the demands it sends.
    pub(crate) fn channel() -> (Self, Demands) {
        let (demands, received) = mpsc::channel(DEMANDS);
        (Self { demands }, Demands(received))
    }

    /// Asks the preview of `message` of `author`, without waiting: a
    /// demand that does not fit is dropped (F421).
    pub(crate) fn request(&self, message: MessageId, author: UserId) {
        if self.demands.try_send(Demand { message, author }).is_err() {
            let message = message.get();
            tracing::info!("link preview failed: message {message}, cause demands_full");
        }
    }
}

/// What the tasks of the service tell it.
enum Event {
    /// A demand was prepared.
    Prepared(UserId, Box<Prepared>),
    /// A load ended; how it failed, for the memory of failures.
    Done(Ticket, Result<(), LoadFailure>),
}

/// A demand in the queue.
struct Waiting {
    logged: Logged,
    job: Box<Job>,
}

/// The task.
struct Service {
    context: Arc<Context>,
    loader: Loader,
    rate: MemberRate,
    failures: Failures,
    queue: Queue,
    waiting: HashMap<Ticket, Waiting>,
    /// Loads running, by demand: the normalized address of their link.
    running: HashMap<Ticket, String>,
    parked: HashMap<Ticket, oneshot::Sender<Granted>>,
    tasks: JoinSet<()>,
    events: mpsc::Sender<Event>,
    resolved: mpsc::Sender<FromLoad>,
}

/// Starts the service over `loader`.
pub(crate) fn spawn(context: Arc<Context>, demands: Demands, loader: Loader) -> JoinHandle<()> {
    tokio::spawn(run(context, demands, loader))
}

async fn run(context: Arc<Context>, Demands(mut demands): Demands, loader: Loader) {
    let (events, mut event_queue) = mpsc::channel(DEMANDS);
    let (resolved, mut resolutions) = mpsc::channel(DEMANDS);
    let mut service = Service {
        context,
        loader,
        rate: MemberRate::new(LOADS_PER_MINUTE),
        failures: Failures::default(),
        queue: Queue::default(),
        waiting: HashMap::new(),
        running: HashMap::new(),
        parked: HashMap::new(),
        tasks: JoinSet::new(),
        events,
        resolved,
    };
    loop {
        let expiry = service.queue.next_expiry();
        let wake = async move {
            match expiry {
                Some(at) => tokio::time::sleep_until(at).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            demand = demands.recv() => match demand {
                Some(demand) => service.prepare(demand),
                None => break,
            },
            Some(event) = event_queue.recv() => service.handle(event),
            Some(from) = resolutions.recv() => service.told(from),
            Some(_) = service.tasks.join_next(), if !service.tasks.is_empty() => {}
            () = wake => {}
        }
        service.turn();
    }
}

impl Service {
    /// Prepares `demand` on the database thread.
    fn prepare(&mut self, demand: Demand) {
        let (context, events) = (Arc::clone(&self.context), self.events.clone());
        self.tasks.spawn(async move {
            let now = context.clock.now();
            let id = demand.message;
            let prepared = context.database.call(move |db| prepare(db, id, now)).await;
            let prepared = match prepared {
                Ok(Ok(prepared)) => prepared,
                Ok(Err(_)) | Err(_) => {
                    let id = id.get();
                    tracing::warn!("link preview failed: message {id}, cause storage");
                    return;
                }
            };
            if let Prepared::Reused(logged, written) = prepared {
                match announce(&context, logged.message, written).await {
                    Ok(()) => logged.added(Obtained::Reused),
                    Err(cause) => logged.failed(cause),
                }
                return;
            }
            // The service stops only with the server.
            let _ = events
                .send(Event::Prepared(demand.author, Box::new(prepared)))
                .await;
        });
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Prepared(author, prepared) => self.admit(author, *prepared),
            Event::Done(ticket, outcome) => {
                self.queue.finish(ticket);
                self.parked.remove(&ticket);
                let Some(address) = self.running.remove(&ticket) else {
                    return;
                };
                match outcome {
                    // Gave up waiting for a busy address, or stopped before
                    // a closed domain: the link itself never failed.
                    Ok(()) | Err(LoadFailure::Waited | LoadFailure::DomainClosed) => {}
                    Err(_) => self.failures.link(&address, self.context.clock.now()),
                }
            }
        }
    }

    /// The limits then the queue, for a demand to load.
    fn admit(&mut self, author: UserId, prepared: Prepared) {
        let (logged, job) = match prepared {
            Prepared::Nothing | Prepared::Reused(..) => return,
            Prepared::Refused(logged, cause) => return logged.failed(cause),
            Prepared::Load(logged, job) => (logged, job),
        };
        let now = self.context.clock.now();
        let domain = job.domain();
        let cause = if self.failures.link_failed(job.link.address().as_str(), now) {
            Some(Cause::FailedRecently)
        } else if self.failures.domain_closed(&domain, now) {
            Some(Cause::DomainClosed)
        } else if !self.rate.allows(author, now) {
            Some(Cause::Rate)
        } else {
            None
        };
        if let Some(cause) = cause {
            return logged.failed(cause);
        }
        let Some(ticket) = self.queue.push(domain, Instant::now()) else {
            return logged.failed(Cause::QueueFull);
        };
        self.rate.take(author, now);
        self.waiting.insert(ticket, Waiting { logged, job });
    }

    /// What a load tells: a site struck, or a step about to connect.
    fn told(&mut self, from: FromLoad) {
        let now = self.context.clock.now();
        match from {
            FromLoad::Struck(domain) => self.failures.strike(&domain, now),
            FromLoad::Step(resolved) if self.failures.domain_closed(&resolved.domain, now) => {
                // The load may have reached its deadline meanwhile.
                let _ = resolved.go.send(Granted::Closed);
            }
            FromLoad::Step(resolved) => self.resolve(resolved),
        }
    }

    /// A step knows its domain and addresses: it connects, or waits for
    /// them.
    fn resolve(&mut self, resolved: Resolved) {
        let Resolved {
            ticket,
            domain,
            addresses,
            go,
        } = resolved;
        match self.queue.resolved(ticket, domain, addresses) {
            super::queue::Resolved::Go => {
                // The load may have reached its deadline meanwhile.
                let _ = go.send(Granted::Connect);
            }
            super::queue::Resolved::Parked => {
                self.parked.insert(ticket, go);
            }
        }
    }

    /// Drops the demands that waited too long, starts and resumes loads.
    fn turn(&mut self) {
        let turn = self.queue.turn(Instant::now());
        for ticket in turn.expired {
            if let Some(waiting) = self.waiting.remove(&ticket) {
                waiting.logged.failed(Cause::QueueTimeout);
            }
        }
        for ticket in turn.resumed {
            if let Some(go) = self.parked.remove(&ticket) {
                let _ = go.send(Granted::Connect);
            }
        }
        for ticket in turn.started {
            if let Some(waiting) = self.waiting.remove(&ticket) {
                self.start(ticket, waiting);
            }
        }
    }

    /// Runs the load of a demand in a task of its own.
    fn start(&mut self, ticket: Ticket, Waiting { logged, job }: Waiting) {
        let address = job.link.address().as_str().to_owned();
        self.running.insert(ticket, address);
        let context = Arc::clone(&self.context);
        let loader = self.loader.clone();
        let gate = Gate {
            ticket,
            queue: self.resolved.clone(),
        };
        let events = self.events.clone();
        self.tasks.spawn(async move {
            let outcome = match loader.load(&job, &gate).await {
                Ok(fetched) => {
                    let message = (logged.message, job.link.url().clone());
                    match publish(&context, message, &job.link, fetched).await {
                        Ok(()) => logged.added(Obtained::Loaded),
                        Err(cause) => logged.failed(cause),
                    }
                    Ok(())
                }
                Err(failure) => {
                    logged.failed(Cause::Load(failure));
                    Err(failure)
                }
            };
            let _ = events.send(Event::Done(ticket, outcome)).await;
        });
    }
}
