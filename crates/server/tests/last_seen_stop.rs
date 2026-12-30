//! The stop of the server dates the departure of those still shown (F586),
//! before the database is closed.

mod common;
mod files_common;
mod last_seen_common;
mod profile_common;
mod raw_common;
mod storage_common;
mod support;

use std::time::Duration;

use common::Client;
use disvoice_protocol::Status;
use last_seen_common::{World, at, date_in};
use profile_common::{disconnected, set_status};
use storage_common::DAY;

/// The stop is the departure of those still shown, written once `shutdown`
/// returns; not of an invisible member, nor of who had already left.
#[tokio::test]
async fn the_stop_of_the_server_is_a_departure() {
    let mut world = World::open().await;
    let gone = world.enter(&Client::new(), "gone", Status::Online).await;
    let gone_id = gone.user_id;
    world.clock.advance_seconds(10);
    world.close(gone).await;
    let shown = world.enter(&Client::new(), "shown", Status::Online).await;
    let busy = world
        .enter(&Client::new(), "busy", Status::DoNotDisturb)
        .await;
    let hidden = world
        .enter(&Client::new(), "hidden", Status::Invisible)
        .await;
    let mut turned = world.enter(&Client::new(), "turned", Status::Online).await;
    world.clock.advance_seconds(10);
    set_status(&mut turned, Status::Invisible).await.0.unwrap();
    world.dated(turned.user_id, at(20)).await;
    world.clock.advance_seconds(3 * DAY);
    let admin_id = world.admin.user_id;
    let data = world.stop().await;
    let stopped = at(20 + 3 * DAY);
    for (user, expected) in [
        (admin_id, stopped),
        (shown.user_id, stopped),
        (busy.user_id, stopped),
        (gone_id, at(10)),
        (hidden.user_id, at(10)),
        (turned.user_id, at(20)),
    ] {
        assert_eq!(date_in(data.path(), user), expected, "{user}");
    }
}

/// The stop waits for its dates, even when the database is still held up by
/// an earlier one.
#[tokio::test]
async fn the_stop_waits_for_its_dates() {
    let mut world = World::open().await;
    let mut bob = world.enter(&Client::new(), "bob", Status::Online).await;
    let (bob_id, admin_id) = (bob.user_id, world.admin.user_id);
    world.dated(bob_id, at(0)).await;
    let held = rusqlite::Connection::open(world.data.path().join("disvoice.sqlite")).unwrap();
    held.execute_batch("BEGIN IMMEDIATE").unwrap();
    world.clock.advance_seconds(10);
    set_status(&mut bob, Status::Invisible).await.0.unwrap();
    world.admin.wait_for(|m| *m == disconnected(bob_id)).await;
    world.clock.advance_seconds(10);
    let release = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        held.execute_batch("ROLLBACK").unwrap();
    };
    let (data, ()) = tokio::join!(world.stop(), release);
    assert_eq!(date_in(data.path(), bob_id), at(10));
    assert_eq!(date_in(data.path(), admin_id), at(20));
}
