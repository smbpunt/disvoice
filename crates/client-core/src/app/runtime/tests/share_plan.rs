//! What the plan decides is what is asked of a real server, then received
//! (F461, F463, F467, F468).

use disvoice_protocol::{ClientMessage, UserId, VideoRequest, ViewAudio, ViewVersion};

use super::share::{frame_tagged, participant, share, share_offered, sharing_client, watch};
use super::share_faults::until;
use super::voice::join_salon;
use super::{Client, channel};
use crate::app::intent::{Intent, VideoIntent};
use crate::media::VideoId;
use crate::media::fake::read_pattern;

const FULL: ViewVersion = ViewVersion::Full;
const LIGHT: ViewVersion = ViewVersion::Light;
const ON: ViewAudio = ViewAudio::On;
const OFF: ViewAudio = ViewAudio::Off;

type Asked = Vec<(UserId, ViewVersion, ViewAudio)>;

/// Waits for the next lists of views `client` sends, up to this one, which
/// must be the last.
async fn asks(client: &Client, expected: Asked) {
    let lists = std::cell::RefCell::new(Vec::new());
    until("the list expected", || {
        let sent = client.app.sent().take_messages().into_iter();
        lists.borrow_mut().extend(sent.filter_map(list));
        lists.borrow().last() == Some(&expected)
    })
    .await;
}

fn list(message: ClientMessage) -> Option<Asked> {
    let ClientMessage::Video(VideoRequest::SetVideoViews { views }) = message else {
        return None;
    };
    let views = views.as_slice().iter();
    Some(
        views
            .map(|view| (view.user_id, view.version, view.audio))
            .collect(),
    )
}

/// Number of the last picture published of this share.
fn last(client: &Client, sharer: UserId) -> Option<u32> {
    let videos = client.app.videos();
    let videos = videos.borrow();
    let mut watched = videos.iter();
    let watched = watched.find(|watched| watched.video == VideoId::share(sharer))?;
    let picture = watched.pictures.borrow().clone();
    picture.map(|picture| read_pattern(picture.frame()).1)
}

/// Alone in full, then two in the grid, one large, a chat opened and closed,
/// one taken away: each time, the list the server receives is the one the rule
/// gives, and the pictures of both go on arriving. Behind the chat, none is
/// prepared; back, they are there again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_the_plan_decides_is_what_the_server_is_asked() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = super::server(data.path()).await;
    let (mut alice, _) = sharing_client(1).await;
    let (mut carole, _) = sharing_client(3).await;
    let (mut bob, _) = sharing_client(2).await;
    for (client, name) in [
        (&mut alice, "alice"),
        (&mut carole, "carole"),
        (&mut bob, "bob"),
    ] {
        client.add_server(&server, name).await;
        join_salon(client).await;
    }
    let alice_id = participant(&mut bob, "alice").await;
    let carole_id = participant(&mut bob, "carole").await;
    share(&mut alice).await;
    share_offered(&mut bob, alice_id).await;
    share(&mut carole).await;
    share_offered(&mut bob, carole_id).await;

    bob.app.sent().take_messages();
    watch(&mut bob, alice_id, 1).await;
    asks(&bob, vec![(alice_id, FULL, ON)]).await;
    bob.send(Intent::Video(VideoIntent::WatchAll));
    asks(&bob, vec![(alice_id, LIGHT, ON), (carole_id, LIGHT, OFF)]).await;
    frame_tagged(&bob, carole_id, 3).await;
    let large = VideoIntent::ToggleLarge(VideoId::share(carole_id));
    bob.send(Intent::Video(large));
    asks(&bob, vec![(alice_id, LIGHT, ON), (carole_id, FULL, OFF)]).await;

    let chat = channel(&bob.views.borrow(), "accueil").expect("accueil").id;
    bob.send(Intent::SelectChannel(chat));
    asks(&bob, vec![(alice_id, LIGHT, ON), (carole_id, LIGHT, OFF)]).await;
    let kept = [alice_id, carole_id].map(|sharer| last(&bob, sharer));
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let still = [alice_id, carole_id].map(|sharer| last(&bob, sharer));
    assert_eq!(still, kept, "nothing is prepared behind a chat");
    assert!(kept.iter().all(Option::is_some), "the last picture stays");
    bob.send(Intent::OpenCall);
    asks(&bob, vec![(alice_id, LIGHT, ON), (carole_id, FULL, OFF)]).await;
    for (sharer, before) in [(alice_id, kept[0]), (carole_id, kept[1])] {
        until("new pictures", || last(&bob, sharer) > before).await;
    }

    let stop = VideoIntent::StopWatching(VideoId::share(carole_id));
    bob.send(Intent::Video(stop));
    asks(&bob, vec![(alice_id, FULL, ON)]).await;
    until("one video left", || bob.app.videos().borrow().len() == 1).await;
    frame_tagged(&bob, alice_id, 1).await;

    for client in [alice, bob, carole] {
        client.shutdown().await;
    }
    server.shutdown().await;
}
