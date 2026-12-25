//! What the connected servers are asked of their themes (F509), as a pure
//! state: one request at a time, late answers dropped, and no way for a server
//! to make the client ask in a loop.

use std::time::Instant;

use disvoice_protocol::{ServerTheme, ThemeId, ThemeValues};

use super::samples::{given, plain_png, theme_id};
use super::server::disk::DiskChange;
use super::server::session::{Fetched, Reply, Served, Sessions, Step};
use super::server::{ServerCopies, ServerCopy};
use crate::address::ServerAddress;
use crate::app::backdrop::BackdropPicture;
use crate::app::interface_prefs::ServerThemes;
use crate::servers::{Jitter, ServerId};

const UN: ServerId = ServerId(1);

struct AtOnce;

impl Jitter for AtOnce {
    fn sample(&self) -> f64 {
        0.0
    }
}

/// One server on screen, connected.
struct World {
    sessions: Sessions,
    copies: ServerCopies,
    served: Served,
}

impl World {
    fn new(announced: Option<u8>) -> Self {
        Self {
            sessions: Sessions::default(),
            copies: ServerCopies::default(),
            served: Served {
                server: UN,
                address: ServerAddress::new("un.test", 7_000).unwrap(),
                announced: announced.map(theme_id),
                open: true,
                shown: true,
            },
        }
    }

    fn settle(&mut self) -> Vec<Step> {
        self.sessions.settle(
            &mut self.copies,
            std::slice::from_ref(&self.served),
            ServerThemes::Followed,
            (Instant::now(), &AtOnce),
        )
    }

    /// The server announces this theme; what is asked then.
    fn announce(&mut self, theme: Option<u8>) -> Vec<Step> {
        self.served.announced = theme.map(theme_id);
        self.settle()
    }

    /// The member leaves the server, then comes back to it.
    fn come_back(&mut self) -> Vec<Step> {
        self.served.shown = false;
        assert_eq!(self.settle(), []);
        self.served.shown = true;
        self.settle()
    }

    fn answer(&mut self, ticket: u64, theme: Option<ServerTheme>) -> Option<Step> {
        self.reply(ticket, Reply::Theme(theme))
    }

    fn reply(&mut self, ticket: u64, reply: Reply) -> Option<Step> {
        let of = (UN, &self.served.address);
        self.sessions
            .answered(&mut self.copies, of, (ticket, reply))
    }

    fn fetched(&mut self, theme: u8, outcome: Fetched) -> Option<Step> {
        let of = (UN, &self.served.address);
        self.sessions
            .fetched(&mut self.copies, of, (theme_id(theme), outcome))
    }

    fn kept(&self) -> Option<ThemeId> {
        self.copies.get(&self.served.address).map(ServerCopy::id)
    }
}

/// The ticket of the only request.
#[track_caller]
fn asked(steps: &[Step]) -> u64 {
    match steps {
        [Step::Ask(UN, ticket)] => *ticket,
        other => panic!("a request expected: {other:?}"),
    }
}

/// F509: an answer ahead of its announcement is kept, and nothing is asked
/// again when the announcement comes.
#[test]
fn an_answer_may_be_ahead_of_its_announcement() {
    let mut world = World::new(Some(1));
    let ticket = asked(&world.settle());
    let saved = world.answer(ticket, Some(given(2, None)));
    assert!(matches!(saved, Some(Step::Disk(DiskChange::Save(..)))));
    assert_eq!(world.kept(), Some(theme_id(2)));
    assert_eq!(world.settle(), []);
    assert_eq!(world.announce(Some(2)), []);
    assert_eq!(world.kept(), Some(theme_id(2)));

    // The same with a removal.
    let ticket = asked(&world.announce(Some(3)));
    assert!(world.answer(ticket, None).is_some());
    assert_eq!((world.kept(), world.settle()), (None, vec![]));
    assert_eq!(world.announce(None), []);
}

/// F509: an answer older than the last announcement is dropped and the theme
/// asked again; one request at a time meanwhile.
#[test]
fn an_answer_older_than_the_last_announcement_is_dropped() {
    let mut world = World::new(Some(1));
    let ticket = asked(&world.settle());
    assert_eq!(world.announce(Some(2)), []);
    assert_eq!(world.announce(Some(3)), []);
    assert_eq!(world.answer(ticket, Some(given(2, None))), None);
    assert_eq!(world.kept(), None);
    let again = asked(&world.settle());
    assert_ne!(again, ticket);
    assert_eq!(
        world.answer(ticket, Some(given(3, None))),
        None,
        "old ticket"
    );
    assert_eq!(world.kept(), None);
    assert!(world.answer(again, Some(given(3, None))).is_some());
    assert_eq!(world.kept(), Some(theme_id(3)));

    // Changed while it was asked, but the answer is already the last one.
    let ticket = asked(&world.announce(Some(4)));
    assert_eq!(world.announce(Some(5)), []);
    assert!(world.answer(ticket, Some(given(5, None))).is_some());
    assert_eq!((world.kept(), world.settle()), (Some(theme_id(5)), vec![]));

    // Removed since.
    let ticket = asked(&world.announce(Some(6)));
    assert!(matches!(
        world.announce(None).as_slice(),
        [Step::Disk(DiskChange::Forget(_))]
    ));
    assert_eq!(world.answer(ticket, Some(given(6, None))), None);
    assert_eq!(world.kept(), None);
}

/// F507, F509: whatever a server answers, or does not, it is asked once for
/// each theme it announces.
#[test]
fn a_server_is_never_asked_in_a_loop() {
    let unreadable = ServerTheme {
        values: ThemeValues::new("rien").unwrap(),
        ..given(1, None)
    };
    for reply in [
        Reply::Failed,
        Reply::Theme(None),
        Reply::Theme(Some(unreadable)),
        Reply::Theme(Some(given(9, None))),
    ] {
        let mut world = World::new(Some(1));
        let ticket = asked(&world.settle());
        world.reply(ticket, reply.clone());
        assert_eq!(world.settle(), [], "{reply:?}");
        let again = asked(&world.announce(Some(2)));
        assert!(again > ticket, "the next theme is asked");
    }
}

/// F507, F509: an image refused is never asked again, one that failed is in the
/// next session; an outcome that is not awaited is dropped.
#[test]
fn an_image_is_asked_once() {
    let bytes = plain_png(64, 36, [1, 2, 3]);
    let picture = Fetched::Whole(BackdropPicture::new(bytes.clone().into()));
    for (outcome, after_reconnection) in [
        (picture.clone(), 0),
        (Fetched::Refused, 0),
        (Fetched::Failed, 1),
    ] {
        let mut world = World::new(Some(1));
        let ticket = asked(&world.settle());
        world.answer(ticket, Some(given(1, Some(&bytes))));
        assert!(matches!(world.settle().as_slice(), [Step::Fetch(_)]));
        assert_eq!(world.settle(), []);
        assert_eq!(world.fetched(2, picture.clone()), None, "another theme");
        let written = world.fetched(1, outcome.clone());
        assert_eq!(written.is_some(), outcome != Fetched::Failed);
        assert_eq!(world.settle(), [], "{outcome:?}");
        assert_eq!(world.fetched(1, picture.clone()), None, "not awaited");

        // The server is gone, then back.
        let now = (Instant::now(), &AtOnce as &dyn Jitter);
        let gone = world
            .sessions
            .settle(&mut world.copies, &[], ServerThemes::Followed, now);
        assert_eq!(gone, []);
        assert_eq!(world.settle().len(), after_reconnection, "{outcome:?}");
    }
}

/// F509: what failed is asked again when the member comes back to the server,
/// once each time; what was refused is not.
#[test]
fn what_failed_is_asked_again_on_the_return_to_the_server() {
    let bytes = plain_png(64, 36, [1, 2, 3]);
    let mut world = World::new(Some(1));
    let ticket = asked(&world.settle());
    world.reply(ticket, Reply::Failed);
    let ticket = asked(&world.come_back());
    world.answer(ticket, Some(given(1, Some(&bytes))));
    for (outcome, asked_again) in [(Fetched::Failed, 1), (Fetched::Refused, 0)] {
        assert!(matches!(world.settle().as_slice(), [Step::Fetch(_)] | []));
        world.fetched(1, outcome.clone());
        assert_eq!(world.settle(), [], "{outcome:?}, still on screen");
        assert_eq!(world.come_back().len(), asked_again, "{outcome:?}");
    }

    let mut world = World::new(Some(1));
    let ticket = asked(&world.settle());
    world.answer(ticket, None);
    assert_eq!(world.come_back(), [], "answered");
}
