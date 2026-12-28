//! Requests to the music program that wait for their answer, pure: what was
//! asked and nothing else is accepted (F547), within a bounded number and a
//! bounded time.

use std::collections::HashMap;
use std::time::Duration;

use disvoice_protocol::companion::{CompanionFailure, ToCompanion};
use disvoice_protocol::{
    PlaybackCount, PlaybackResults, PlaybackSearch, PlaylistId, RequestId, VideoId,
};
use tokio::sync::oneshot;

use super::answer::{self, Answer, Description};
use super::handle::MusicError;
use super::listing::{ASKED, Gathered, Listing, Progress};

/// Requests in progress: the program itself takes no more.
pub(super) const MOST_PENDING: usize = 64;

/// How long an answer is waited for: the program gives up after 60 s.
pub(super) const ANSWER_LIMIT: Duration = Duration::from_secs(65);

/// Where an answer goes.
pub(super) type Reply<T> = oneshot::Sender<Result<T, MusicError>>;

/// Something to ask the program.
pub(super) enum Ask {
    /// Title and duration of a video.
    Describe(VideoId, Reply<Description>),
    /// Results of a search (F517).
    Search(PlaybackSearch, Reply<PlaybackResults>),
    /// First videos of a playlist (F519).
    List(PlaylistId, Reply<Listing>),
}

/// The answer a request waits for.
enum Expected {
    Description(VideoId, Reply<Description>),
    Results(Reply<PlaybackResults>),
    /// With the parts that came already.
    Listing(Gathered, Reply<Listing>),
}

impl Expected {
    /// Hands the answer over, or keeps what came of it until the rest does:
    /// what is returned still waits. One that is not of the kind asked for, or
    /// that makes no sense, counts as a failure of the program.
    fn settle(self, answer: Answer) -> Option<Self> {
        let broken = MusicError::Failed(CompanionFailure::Internal);
        // Whoever asked may have given up.
        match (self, answer) {
            (expected, Answer::Failed(reason)) => expected.fail(MusicError::Failed(reason)),
            (Expected::Description(video, reply), Answer::Described { title, duration }) => {
                let description = answer::description(&video, &title, duration);
                let _ = reply.send(description.ok_or(broken));
            }
            (Expected::Results(reply), Answer::Found(found)) => {
                let _ = reply.send(answer::results(found).ok_or(broken));
            }
            (Expected::Listing(gathered, reply), Answer::Listed(part)) => {
                let listing = match gathered.add(part) {
                    Some(Progress::More(gathered)) => {
                        return Some(Expected::Listing(gathered, reply));
                    }
                    Some(Progress::Whole(listing)) => Ok(listing),
                    None => Err(broken),
                };
                let _ = reply.send(listing);
            }
            (expected, Answer::Described { .. } | Answer::Found(_) | Answer::Listed(_)) => {
                expected.fail(broken)
            }
        }
        None
    }

    /// Did whoever asked give up?
    fn is_abandoned(&self) -> bool {
        match self {
            Expected::Description(_, reply) => reply.is_closed(),
            Expected::Results(reply) => reply.is_closed(),
            Expected::Listing(_, reply) => reply.is_closed(),
        }
    }

    fn fail(self, error: MusicError) {
        // Whoever asked may have given up.
        match self {
            Expected::Description(_, reply) => drop(reply.send(Err(error))),
            Expected::Results(reply) => drop(reply.send(Err(error))),
            Expected::Listing(_, reply) => drop(reply.send(Err(error))),
        }
    }
}

struct Waiting {
    expected: Expected,
    deadline: Duration,
}

/// Requests of one connection. Dropped with it, they all end.
#[derive(Default)]
pub(super) struct Pending {
    waiting: HashMap<RequestId, Waiting>,
    /// Number of the last request.
    last: u32,
}

impl Pending {
    /// Numbers a request made at `now`, and returns the message that asks it;
    /// `None` if too many are in progress, which whoever asked is told, or if
    /// they already gave up. The requests given up meanwhile are forgotten.
    pub(super) fn ask(&mut self, ask: Ask, now: Duration) -> Option<ToCompanion> {
        // Given back only after 2^32 requests: none of that time still waits.
        let request_id = RequestId(self.last.wrapping_add(1));
        let (message, expected) = match ask {
            Ask::Describe(video, reply) => (
                ToCompanion::Describe {
                    request_id,
                    video_id: video.clone(),
                },
                Expected::Description(video, reply),
            ),
            Ask::Search(text, reply) => (
                ToCompanion::Search { request_id, text },
                Expected::Results(reply),
            ),
            Ask::List(playlist_id, reply) => (
                ToCompanion::List {
                    request_id,
                    playlist_id,
                    limit: asked(),
                },
                Expected::Listing(Gathered::default(), reply),
            ),
        };
        self.waiting.retain(|_, one| !one.expected.is_abandoned());
        if expected.is_abandoned() {
            return None;
        }
        if self.waiting.len() >= MOST_PENDING {
            expected.fail(MusicError::Busy);
            return None;
        }
        self.last = request_id.0;
        let deadline = now + ANSWER_LIMIT;
        self.waiting
            .insert(request_id, Waiting { expected, deadline });
        Some(message)
    }

    /// The program answers `request_id`, or gives a part of its answer, which
    /// leaves the request in progress and does not give it more time; `false`
    /// if it was not asked, or no longer waits.
    pub(super) fn settle(&mut self, request_id: RequestId, answer: Answer) -> bool {
        let Some(Waiting { expected, deadline }) = self.waiting.remove(&request_id) else {
            return false;
        };
        if let Some(expected) = expected.settle(answer) {
            let waiting = Waiting { expected, deadline };
            self.waiting.insert(request_id, waiting);
        }
        true
    }

    /// When the oldest request has waited too long.
    pub(super) fn deadline(&self) -> Option<Duration> {
        self.waiting.values().map(|waiting| waiting.deadline).min()
    }

    /// Ends the requests that have waited too long at `now`.
    pub(super) fn expire(&mut self, now: Duration) {
        let late = self.waiting.extract_if(|_, one| one.deadline <= now);
        late.for_each(|(_, one)| one.expected.fail(MusicError::Late));
    }
}

/// How many videos of a playlist are asked for.
fn asked() -> PlaybackCount {
    PlaybackCount::new(ASKED as u64).expect("within the bound of a queue")
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::PlaybackDuration;
    use disvoice_protocol::companion::{FoundVideos, ListedVideo, ListedVideos, SourceText};
    use tokio::sync::oneshot::error::TryRecvError;

    use super::super::listing::Part;
    use super::*;

    type Answered<T> = oneshot::Receiver<Result<T, MusicError>>;

    const BROKEN: MusicError = MusicError::Failed(CompanionFailure::Internal);

    fn s(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn video() -> VideoId {
        VideoId::new("aaaaaaaaaaa").unwrap()
    }

    /// Asks for a description at `now`; its number, if it was sent.
    fn describe(pending: &mut Pending, now: u64) -> (Option<RequestId>, Answered<Description>) {
        let (reply, answered) = oneshot::channel();
        let sent = pending.ask(Ask::Describe(video(), reply), s(now));
        let id = sent.map(|message| match message {
            ToCompanion::Describe { request_id, .. } => request_id,
            other => panic!("{other:?}"),
        });
        (id, answered)
    }

    fn described() -> Answer {
        Answer::Described {
            title: SourceText::new("Un titre").unwrap(),
            duration: PlaybackDuration::new(1_000).unwrap(),
        }
    }

    /// F547: one answer for each request, by its number; one never asked, or
    /// said twice, changes nothing for the others.
    #[test]
    fn only_what_was_asked_is_answered() {
        let mut pending = Pending::default();
        let (first, mut of_first) = describe(&mut pending, 0);
        let (second, mut of_second) = describe(&mut pending, 0);
        for unasked in [0, 3, u32::MAX] {
            assert!(!pending.settle(RequestId(unasked), described()));
        }
        assert_eq!(of_first.try_recv(), Err(TryRecvError::Empty));
        assert!(pending.settle(second.unwrap(), described()));
        assert_eq!(
            of_second.try_recv().unwrap().unwrap().title.as_str(),
            "Un titre"
        );
        assert!(!pending.settle(second.unwrap(), described()));
        let failed = Answer::Failed(CompanionFailure::Live);
        assert!(pending.settle(first.unwrap(), failed));
        let live = MusicError::Failed(CompanionFailure::Live);
        assert_eq!(of_first.try_recv(), Ok(Err(live)));
        assert_eq!(pending.deadline(), None);
    }

    /// F547: the answer to another question is none, and ends the request.
    #[test]
    fn an_answer_of_another_kind_is_a_failure() {
        let mut pending = Pending::default();
        for answer in [
            Answer::Found(FoundVideos::default()),
            Answer::Listed(Part {
                title: None,
                videos: ListedVideos::default(),
                total: 0,
                last: true,
            }),
        ] {
            let (id, mut answered) = describe(&mut pending, 0);
            assert!(pending.settle(id.unwrap(), answer));
            assert_eq!(answered.try_recv(), Ok(Err(BROKEN)));
        }
    }

    /// Asks for a playlist at `now`: its number, and where its answer comes.
    fn list(pending: &mut Pending, now: u64) -> (RequestId, Answered<Listing>) {
        let (reply, answered) = oneshot::channel();
        let list = Ask::List(PlaylistId::new("PLa").unwrap(), reply);
        let Some(ToCompanion::List {
            request_id, limit, ..
        }) = pending.ask(list, s(now))
        else {
            panic!("list expected");
        };
        assert_eq!(limit.get(), 200);
        (request_id, answered)
    }

    fn part(count: usize, total: u32, last: bool) -> Answer {
        let one = ListedVideo {
            video_id: video(),
            title: SourceText::new("Un titre").unwrap(),
            duration_ms: None,
        };
        Answer::Listed(Part {
            title: None,
            videos: ListedVideos::new(vec![one; count]).unwrap(),
            total,
            last,
        })
    }

    /// F519, F547: the parts of a playlist make one request, answered with the
    /// last one; what comes after it was not asked for.
    #[test]
    fn a_playlist_in_parts_is_one_request() {
        let mut pending = Pending::default();
        let (id, mut answered) = list(&mut pending, 0);
        for _ in 0..3 {
            assert!(pending.settle(id, part(50, 180, false)));
            assert_eq!(answered.try_recv(), Err(TryRecvError::Empty));
            assert_eq!(pending.waiting.len(), 1);
        }
        assert!(pending.settle(id, part(30, 180, true)));
        assert_eq!(answered.try_recv().unwrap().unwrap().videos.len(), 180);
        assert!(!pending.settle(id, part(30, 180, true)));

        // One that makes no sense, or that says it failed on the way, ends it.
        let live = CompanionFailure::Live;
        for (wrong, error) in [
            (part(50, 99, true), BROKEN),
            (described(), BROKEN),
            (Answer::Failed(live), MusicError::Failed(live)),
        ] {
            let (id, mut answered) = list(&mut pending, 0);
            assert!(pending.settle(id, part(50, 99, false)));
            assert!(pending.settle(id, wrong));
            assert_eq!(answered.try_recv(), Ok(Err(error)));
            assert!(!pending.settle(id, part(49, 99, true)), "already over");
        }
    }

    /// A part does not buy more time; an answer given up on the way is
    /// forgotten.
    #[test]
    fn a_playlist_never_finished_is_given_up() {
        let mut pending = Pending::default();
        let (id, mut answered) = list(&mut pending, 10);
        assert!(pending.settle(id, part(50, 180, false)));
        assert_eq!(pending.deadline(), Some(s(75)));
        pending.expire(s(75));
        assert_eq!(answered.try_recv(), Ok(Err(MusicError::Late)));
        let (id, answered) = list(&mut pending, 80);
        assert!(pending.settle(id, part(50, 180, false)));
        drop(answered);
        let (_, _other) = list(&mut pending, 81);
        assert!(!pending.settle(id, part(50, 180, false)));
    }

    #[test]
    fn a_silent_program_is_given_up_after_its_own_limit() {
        let mut pending = Pending::default();
        let (first, mut of_first) = describe(&mut pending, 10);
        let (_, mut of_second) = describe(&mut pending, 20);
        assert_eq!(pending.deadline(), Some(s(75)));
        pending.expire(s(74));
        assert_eq!(of_first.try_recv(), Err(TryRecvError::Empty));
        pending.expire(s(75));
        assert_eq!(of_first.try_recv(), Ok(Err(MusicError::Late)));
        assert_eq!(of_second.try_recv(), Err(TryRecvError::Empty));
        assert!(!pending.settle(first.unwrap(), described()), "too late");
        // The connection is lost.
        drop(pending);
        assert_eq!(of_second.try_recv(), Err(TryRecvError::Closed));
    }

    #[test]
    fn requests_in_progress_are_bounded() {
        let mut pending = Pending::default();
        let mut kept = Vec::new();
        for _ in 0..MOST_PENDING {
            let (id, answered) = describe(&mut pending, 0);
            kept.push((id.unwrap(), answered));
        }
        let (id, mut refused) = describe(&mut pending, 0);
        assert_eq!(id, None);
        assert_eq!(refused.try_recv(), Ok(Err(MusicError::Busy)));
        assert!(pending.settle(kept[0].0, described()));
        let (last, _given_up) = describe(&mut pending, 0);
        assert!(last.is_some());
        assert_eq!(describe(&mut pending, 0).0, None);
        // Given up, they hold nobody back.
        kept.truncate(10);
        assert!(describe(&mut pending, 0).0.is_some());
    }

    #[test]
    fn what_is_given_up_is_not_asked() {
        let mut pending = Pending::default();
        let (reply, _) = oneshot::channel();
        assert_eq!(pending.ask(Ask::Describe(video(), reply), s(0)), None);
        assert_eq!(pending.deadline(), None);
    }
}
