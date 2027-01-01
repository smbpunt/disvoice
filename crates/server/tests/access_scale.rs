//! How long « who sees and joins » of the whole server takes to change when it
//! gives, then takes back, every channel to everyone (F608): the date of each
//! access is written in the same transaction, which holds the database.

mod common;
mod files_common;
mod last_seen_common;
mod members_common;
mod profile_common;
mod raw_common;
mod storage_common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::settings::{Whom, agreeing, allow, set};
use common::{Client, config_with_admin};
use disvoice_protocol::{ChannelAction, ClientMessage, ErrorCode, SettingsScope};
use files_common::Session;
use last_seen_common::World;
use members_common::seed_members;
use storage_common::seed_messages;

const IDENTITIES: u32 = 1_000;
const CHANNELS: u32 = 100;
/// Target of `docs/v1.16/requirements.md`, base on disk.
const LIMIT: Duration = Duration::from_millis(500);

fn channels() -> String {
    let mut blocks = String::new();
    for n in 0..CHANNELS {
        write!(blocks, "[[channels]]\nname = \"c{n}\"\ntype = \"text\"\n").unwrap();
    }
    blocks
}

/// Rows of `channel_access`, read beside the server.
fn rows(world: &World) -> u32 {
    let base = rusqlite::Connection::open(world.data.path().join("disvoice.sqlite")).unwrap();
    let count = "SELECT COUNT(*) FROM channel_access";
    base.query_row(count, [], |row| row.get(0)).unwrap()
}

/// Asks for this and agrees to what it does; the longest of its two requests.
async fn timed(admin: &mut Session, request: ClientMessage) -> Duration {
    let start = Instant::now();
    let answer = admin.ask(request.clone()).await.0;
    let asked = start.elapsed();
    let Err(ErrorCode::ConfirmationRequired { impact }) = answer else {
        assert_eq!(answer, Ok(()));
        return asked;
    };
    let request = agreeing(request, impact.id);
    let start = Instant::now();
    assert_eq!(admin.ask(request).await.0, Ok(()));
    asked.max(start.elapsed())
}

/// 1 000 identities, 100 channels, 100 000 messages. To be run in release:
/// `cargo test --release -p disvoice-server --test access_scale -- --ignored --nocapture`.
/// The time of a request, answer included, is more than that of its transaction.
#[tokio::test]
#[ignore = "measure"]
async fn the_dates_of_everyone_change_in_time() {
    let admin = Client::new();
    let config = || config_with_admin(&admin, &channels());
    let data = tempfile::tempdir().unwrap();
    let world = World::open_with(config(), admin.twin(), data).await;
    let (place, author) = (world.admin.channel("c0"), world.admin.user_id);
    let data = world.stop().await;
    seed_members(data.path(), IDENTITIES - 1, |_| None);
    seed_messages(data.path(), place, author, 100_000);
    let mut world = World::open_with(config(), admin.twin(), data).await;
    assert_eq!(rows(&world), IDENTITIES * CHANNELS);
    let mut slowest = Duration::ZERO;
    for (whom, expected) in [
        (Whom::Admins, CHANNELS),
        (Whom::Everyone, IDENTITIES * CHANNELS),
    ]
    .repeat(10)
    {
        let request = set(SettingsScope::Server, allow(ChannelAction::View, whom));
        let taken = timed(&mut world.admin, request).await;
        println!("{} accesses left: {taken:?}", expected);
        assert_eq!(rows(&world), expected);
        slowest = slowest.max(taken);
    }
    assert!(slowest < LIMIT, "{slowest:?}");
    world.server.shutdown().await;
}
