//! What is told of the theme while another announcement holds the turn and
//! the theme changes again.

use crate::rights::fixtures::{Rank, standing_of};
use disvoice_protocol::{Nickname, OnlineUser, Status, ThemeValues};
use tokio::sync::{Notify, mpsc};

use super::*;
use crate::MaxUsers;
use crate::hub::{self, OnlineSession};
use crate::rights::{HistoryFloor, table_of};
use crate::server_info::Layout;
use crate::server_theme::ServerThemeWriter;

/// A storage without theme, and one session that listens.
struct World {
    database: Database,
    hub: HubHandle,
    turn: Announcements,
    listener: mpsc::Receiver<ServerMessage>,
}

impl World {
    async fn new() -> Self {
        let hub = hub::spawn(std::sync::Arc::new(crate::SystemClock)).0;
        let member = [(listener_id().get(), Rank::Member)];
        hub.follow(table_of(1, &member, Layout::default())).await;
        let (outbox, listener) = mpsc::channel(8);
        let user = OnlineUser {
            user_id: listener_id(),
            nickname: Nickname::new("bob").unwrap(),
            standing: standing_of(Rank::Member),
            status: Status::Online,
            avatar: None,
        };
        let session = OnlineSession::new(user, HistoryFloor::default());
        let joined = hub.join(session, outbox, MaxUsers::new(2).unwrap()).await;
        assert!(joined.unwrap().is_ok());
        Self {
            database: Database::in_memory().unwrap(),
            hub,
            turn: Announcements::default(),
            listener,
        }
    }

    /// Runs `told` while the turn is held; nothing goes out until the theme
    /// is written once more and the turn given back. That last theme, and
    /// the only message heard.
    async fn told_late(
        &mut self,
        told: impl AsyncFnOnce(Teller<'_>) -> Result<(), ErrorCode>,
    ) -> (ThemeId, ServerMessage) {
        let (held, release) = (Notify::new(), Notify::new());
        let holding = async {
            held.notify_one();
            release.notified().await;
            Ok(())
        };
        let teller = Teller {
            database: &self.database,
            hub: &self.hub,
            turn: &self.turn,
        };
        let change = async {
            held.notified().await;
            for _ in 0..20 {
                // Every chance to read and to send without its turn.
                write(&self.database).await;
                self.hub.sessions().await.unwrap();
            }
            assert!(self.listener.try_recv().is_err(), "told out of turn");
            let last = write(&self.database).await;
            release.notify_one();
            last
        };
        let holder = self.turn.in_turn(holding, async |()| Ok(()));
        let (holder, told, last) = tokio::join!(holder, told(teller), change);
        assert_eq!((holder, told), (Ok(()), Ok(())));
        let message = self.listener.recv().await.unwrap();
        self.hub.sessions().await.unwrap();
        assert!(self.listener.try_recv().is_err());
        (last, message)
    }
}

fn listener_id() -> UserId {
    UserId::new(1).unwrap()
}

/// Gives the server a new theme.
async fn write(database: &Database) -> ThemeId {
    let values = ThemeValues::new("a").unwrap();
    let written = database.call(move |db| db.put_server_theme(&values, None));
    written.await.unwrap().unwrap()
}

fn changed(theme: Option<ThemeId>) -> ServerMessage {
    ServerMessage::Theme(ThemeEvent::ServerThemeChanged { theme })
}

/// F506: the announcement of a theme replaced meanwhile tells the new one.
#[tokio::test]
async fn an_announcement_tells_the_last_theme_written() {
    let mut world = World::new().await;
    let first = write(&world.database).await;
    let publish = async |teller: Teller<'_>| teller.publish(Some(first)).await;
    let (last, told) = world.told_late(publish).await;
    assert_ne!(first, last);
    assert_eq!(told, changed(Some(last)));
}

/// F506: so does the answer to a request.
#[tokio::test]
async fn an_answer_gives_the_last_theme_written() {
    let mut world = World::new().await;
    let request_id = RequestId(7);
    let answer = async |teller: Teller<'_>| teller.answer(listener_id(), request_id).await;
    let (last, told) = world.told_late(answer).await;
    let ServerMessage::Theme(ThemeEvent::ServerTheme {
        request_id: answered,
        theme,
    }) = told
    else {
        panic!("server_theme expected, got {told:?}")
    };
    assert_eq!(answered, request_id);
    assert_eq!(theme.map(|theme| theme.id), Some(last));
}

/// The theme is written, then the storage no longer answers: the sessions
/// hear of it all the same.
#[tokio::test]
async fn a_theme_that_cannot_be_read_again_is_told() {
    let mut world = World::new().await;
    let written = write(&world.database).await;
    world.database.close().await;
    let teller = Teller {
        database: &world.database,
        hub: &world.hub,
        turn: &world.turn,
    };
    assert_eq!(teller.publish(Some(written)).await, Ok(()));
    assert_eq!(world.listener.recv().await, Some(changed(Some(written))));
}
