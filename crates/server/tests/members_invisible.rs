//! F584, F586: for an admin, nothing distinguishes a member who turned
//! invisible from one who left. The same story is played on two servers,
//! with the same identities and the same clock: in one the member is really
//! gone, in the other they are there, invisible, and busy. All the admin
//! receives is compared, in order: messages, answers, refusals, pages.

mod common;
mod files_common;
mod last_seen_common;
mod members_common;
mod profile_common;
mod raw_common;
mod storage_common;
mod support;

use std::time::{Duration, Instant};

use common::{Client, config_with_admin};
use disvoice_client_core::Role;
use disvoice_protocol::{ClientMessage, ErrorCode, ServerMessage, Status, UserId};
use files_common::Session;
use last_seen_common::{World, at};
use members_common::{
    Listed, ban, bans_page, changes, execute, heard, last_seen, offline_page, unban,
};
use profile_common::{
    WITH_VOICE, disconnected, fetch_profile, is_voice_joined, join_voice, rename, set_status, until,
};

/// Date of a member on the list, if they are on it.
type Seen = Option<Option<i64>>;

/// How bob leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Gone,
    Invisible,
}

/// One step, as the admin lives it.
#[derive(Debug, PartialEq)]
struct Step {
    what: &'static str,
    answer: Option<Result<(), ErrorCode>>,
    told: Vec<ServerMessage>,
    offline: Listed<disvoice_protocol::OfflineMember>,
    bans: Listed<disvoice_protocol::Ban>,
    status: Option<Status>,
}

/// A story on one server.
struct Story {
    world: World,
    way: Way,
    bob: Client,
    bob_id: UserId,
    /// Session of bob, once hidden.
    hidden: Option<Session>,
    steps: Vec<Step>,
}

impl Story {
    /// bob, seen by the admin, then gone in this way 10 s later; carol left
    /// before, dave stays.
    async fn start(way: Way, clients: &[Client; 4]) -> (Self, Session) {
        let [admin, bob, carol, dave] = clients.each_ref().map(Client::twin);
        let config = config_with_admin(&admin, WITH_VOICE);
        let mut world = World::open_with(config, admin, tempfile::tempdir().unwrap()).await;
        let carol = world.enter(&carol, "carol", Status::Online).await;
        world.clock.advance_seconds(5);
        world.close(carol).await;
        let mut session = world.enter(&bob, "bob", Status::Away).await;
        let dave = world.enter(&dave, "dave", Status::Online).await;
        heard(&mut world.admin).await;
        world.clock.advance_seconds(5);
        let bob_id = session.user_id;
        let hidden = match way {
            Way::Gone => {
                drop(session);
                None
            }
            Way::Invisible => {
                let turned = set_status(&mut session, Status::Invisible).await;
                assert_eq!(turned.0, Ok(()));
                Some(session)
            }
        };
        let mut story = Self {
            world,
            way,
            bob,
            bob_id,
            hidden,
            steps: Vec::new(),
        };
        story.note("departure", None, Vec::new()).await;
        (story, dave)
    }

    /// Notes what the admin heard since the last step, then what they read.
    async fn note(
        &mut self,
        what: &'static str,
        answer: Option<Result<(), ErrorCode>>,
        mut told: Vec<ServerMessage>,
    ) {
        let admin = &mut self.world.admin;
        told.extend(heard(admin).await);
        let step = Step {
            what,
            answer,
            told,
            offline: offline_page(admin, None, None).await.unwrap(),
            bans: bans_page(admin, None, None).await.unwrap(),
            status: fetch_profile(admin, self.bob_id).await.unwrap().status,
        };
        self.steps.push(step);
    }

    /// The admin asks for this.
    async fn ask(&mut self, what: &'static str, request: ClientMessage) {
        let (answer, told) = self.world.admin.ask(request).await;
        self.note(what, Some(answer), told).await;
    }

    /// Hidden, bob closes their session, and opens it again.
    async fn hidden_comes_and_goes(&mut self) {
        if self.way == Way::Invisible {
            if let Some(session) = self.hidden.take() {
                self.world.close_hidden(session).await;
            }
            self.note_hidden("hidden disconnection").await;
            self.world.clock.advance_seconds(1);
            self.enter_hidden().await;
        } else {
            self.note_hidden("hidden disconnection").await;
            self.world.clock.advance_seconds(1);
        }
        self.note_hidden("hidden connection").await;
    }

    async fn enter_hidden(&mut self) {
        let entering = self.world.enter(&self.bob, "bob", Status::Invisible);
        self.hidden = Some(entering.await);
    }

    async fn note_hidden(&mut self, what: &'static str) {
        self.note(what, None, Vec::new()).await;
        let last = self.steps.last().unwrap();
        assert!(last.told.is_empty(), "{:?}: {last:?}", self.way);
    }

    /// All an admin can do to bob, and what bob does meanwhile.
    async fn administer(&mut self) {
        let user_id = self.bob_id;
        self.hidden_comes_and_goes().await;
        let (answer, told) = rename(&mut self.world.admin, user_id, "robert").await;
        self.note("rename", Some(answer), told).await;
        for (what, role) in [("promotion", Role::Admin), ("demotion", Role::Member)] {
            self.ask(what, common::roles::set_role(user_id, role)).await;
            self.hidden_comes_and_goes().await;
        }
        let salon = self.world.admin.channel("salon");
        let to = ClientMessage::MoveVoice {
            user_id,
            channel_id: salon,
        };
        self.ask("kick", ClientMessage::Kick { user_id }).await;
        self.ask("move", to).await;
        self.ask("removal", ClientMessage::RemoveFromVoice { user_id })
            .await;
        self.world.clock.advance_seconds(1);
        self.ask("ban", ban(user_id)).await;
        self.ask("second ban", ban(user_id)).await;
        self.hidden = None;
        self.world.clock.advance_seconds(1);
        let key = self.bob.identity.public_key();
        self.ask("unban", unban(key)).await;
        self.ask("second unban", unban(key)).await;
        self.hidden_comes_and_goes().await;
    }
}

fn clients() -> [Client; 4] {
    std::array::from_fn(|_| Client::new())
}

/// The decisive test: the same steps, message for message, page for page.
#[tokio::test]
async fn an_invisible_member_is_told_like_one_who_left() {
    let clients = clients();
    let mut stories = Vec::new();
    for way in [Way::Gone, Way::Invisible] {
        let (mut story, dave) = Story::start(way, &clients).await;
        story.administer().await;
        drop(dave);
        stories.push(story);
    }
    let [gone, invisible] = <[Story; 2]>::try_from(stories).ok().unwrap();
    assert_eq!(gone.steps.len(), invisible.steps.len());
    for (gone, invisible) in gone.steps.iter().zip(&invisible.steps) {
        assert_eq!(gone, invisible, "{}", gone.what);
    }
    // The story says something: bob left, once, and the lists followed.
    let first = &gone.steps[0];
    assert_eq!(first.told.len(), 2, "{first:?}");
    assert_eq!(first.told[0], disconnected(gone.bob_id));
    assert_eq!(changes(&first.told), 1);
    assert_eq!((first.offline.total, first.status), (2, None));
    let changed = |what| {
        let step = gone.steps.iter().find(|step| step.what == what).unwrap();
        (step.answer.clone(), changes(&step.told), step.bans.total)
    };
    assert_eq!(changed("promotion"), (Some(Ok(())), 1, 0));
    assert_eq!(changed("kick"), (Some(Err(ErrorCode::NotFound)), 0, 0));
    assert_eq!(changed("ban"), (Some(Ok(())), 1, 1));
    assert_eq!(changed("unban"), (Some(Ok(())), 1, 0));
    gone.world.stop().await;
    invisible.world.stop().await;
}

/// How bob stops being seen in voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// Invisible, they leave voice; online, they then leave the server.
    Leave,
    /// Removed from voice by the admin; the same then.
    Removal,
    Drop,
    Kick,
    Ban,
}

/// bob, back online or still invisible, enters voice, then is no longer
/// seen, by this `end`: all the admin hears, and the date they read.
async fn voice_told(way: Way, end: End, clients: &[Client; 4]) -> (Vec<ServerMessage>, Seen) {
    let (mut story, _dave) = Story::start(way, clients).await;
    story.world.clock.advance_seconds(60);
    let mut bob = match story.hidden.take() {
        Some(session) => session,
        None => story.world.enter(&story.bob, "bob", Status::Online).await,
    };
    bob.ask(join_voice(&bob, "salon")).await.0.unwrap();
    let user_id = story.bob_id;
    let admin = &mut story.world.admin;
    let mut told = until(admin, |m| is_voice_joined(m, user_id)).await;
    told.extend(heard(admin).await);
    assert_eq!(last_seen(admin, user_id).await, None, "seen in voice");
    story.world.clock.advance_seconds(60);
    let request = match end {
        End::Kick => Some(ClientMessage::Kick { user_id }),
        End::Removal => Some(ClientMessage::RemoveFromVoice { user_id }),
        End::Ban => Some(ban(user_id)),
        End::Leave | End::Drop => None,
    };
    if let Some(request) = request {
        let (answer, before) = admin.ask(request).await;
        assert_eq!(answer, Ok(()));
        told.extend(before);
    }
    if end == End::Leave {
        bob.ask(ClientMessage::LeaveVoice).await.0.unwrap();
    }
    let only_left_voice = matches!(end, End::Leave | End::Removal);
    if only_left_voice {
        told.extend(heard(admin).await);
    }
    let kept = (only_left_voice && way == Way::Invisible).then_some(bob);
    told.extend(heard(admin).await);
    let date = last_seen(admin, user_id).await;
    drop(kept);
    story.world.stop().await;
    (told, date)
}

/// In voice everyone sees the invisible member, online; when they leave it,
/// however it ends, the admin hears the very messages of an online member
/// who leaves the server. Only the date differs: the one of the passage to
/// invisible, never the one of the voice exit (X176).
#[tokio::test]
async fn leaving_voice_invisible_is_told_like_leaving_the_server() {
    for end in [End::Leave, End::Removal, End::Drop, End::Kick, End::Ban] {
        let clients = clients();
        let (gone, left) = voice_told(Way::Gone, end, &clients).await;
        let (invisible, hidden) = voice_told(Way::Invisible, end, &clients).await;
        assert_eq!(gone, invisible, "{end:?}");
        let banned = end == End::Ban;
        assert_eq!(changes(&gone), 1 + usize::from(banned), "{end:?}: {gone:?}");
        assert_eq!(left, (!banned).then_some(at(130)), "{end:?}");
        assert_eq!(hidden, (!banned).then_some(at(10)), "{end:?}");
    }
}

/// Measure: the time of each answer to the admin, in turn for a member gone
/// and for an invisible one, on one server with a long history from before
/// both. Ignored: it depends on the load of the machine.
#[tokio::test]
#[ignore = "measure"]
async fn answers_take_the_same_time() {
    let mut world = World::open().await;
    let history = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 100000)
         INSERT INTO messages (channel_id, author_id, body, created_at) SELECT 1, 1, 'x', i FROM n";
    execute(world.data.path(), history);
    let carol = world.enter(&Client::new(), "carol", Status::Online).await;
    let gone = carol.user_id;
    world.close(carol).await;
    let hidden = world.enter(&Client::new(), "bob", Status::Invisible).await;
    let requests = |user_id| {
        let role = |role| common::roles::set_role(user_id, role);
        let kick = ClientMessage::Kick { user_id };
        [role(Role::Admin), role(Role::Member), kick]
    };
    let mut times = [const { [const { Vec::new() }; 2] }; 3];
    for _ in 0..80 {
        let pairs = requests(gone).into_iter().zip(requests(hidden.user_id));
        for ((gone, invisible), times) in pairs.zip(&mut times) {
            for (request, times) in [gone, invisible].into_iter().zip(times) {
                let start = Instant::now();
                let _ = world.admin.ask(request).await;
                times.push(start.elapsed());
                // Under the pace of a session, to measure the answer alone.
                tokio::time::sleep(Duration::from_millis(120)).await;
            }
        }
    }
    for (what, times) in ["promotion", "demotion", "kick"].iter().zip(&mut times) {
        for (way, times) in ["gone", "invisible"].iter().zip(times) {
            times.sort();
            let (low, median, high) = (times[20], times[40], times[60]);
            println!("{what}, {way}: {median:?} ({low:?} to {high:?})");
        }
    }
    world.stop().await;
}
