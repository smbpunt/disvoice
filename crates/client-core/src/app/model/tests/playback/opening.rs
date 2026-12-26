//! When a player opens and closes (F530, F531), what YouTube refuses (F536).

use super::windows::{apart, go, page, place};
use super::*;
use crate::app::model::share_viewer::{ViewerMove, ViewerOrigin, ViewerPlace};
use crate::player::PlayerFault;

/// F531: without the agreement, "Watch" asks and opens nothing; declined, it
/// is asked again; given, it is kept and the video opens.
#[test]
fn nothing_is_opened_without_the_agreement() {
    let mut rig = Rig::new(Role::Member);
    rig.play(7);
    rig.run(5);
    assert_eq!((rig.host.opened(), rig.status()), (0, None));

    rig.act(PlaybackIntent::Watch);
    assert_eq!(rig.status(), Some(PlayerStatus::AwaitsAgreement));
    rig.run(5);
    rig.act(PlaybackIntent::Decline);
    assert_eq!((rig.host.opened(), rig.status()), (0, None));
    // Agreeing to nothing asked opens nothing.
    rig.act(PlaybackIntent::Agree);
    assert_eq!(rig.host.opened(), 0);
    assert_eq!(
        rig.harness.model.interface.youtube,
        YoutubeAgreement::NotGiven
    );

    rig.act(PlaybackIntent::Watch);
    let agreed = Intent::Playback(PlaybackIntent::Agree);
    let commands = rig.harness.intent(agreed);
    let kept = commands.iter().find_map(|command| match command {
        Command::SaveInterface(prefs) => Some(prefs.youtube),
        _ => None,
    });
    assert_eq!(kept, Some(YoutubeAgreement::Given));
    rig.carry_out(commands);
    assert_eq!(rig.host.open_now(), 1);
    assert_eq!(rig.sent, [], "nothing said before the player shows it");
}

/// F531: taken back in the settings, the player closes and it is asked again.
#[test]
fn the_agreement_taken_back_closes_the_player() {
    let mut rig = Rig::watching(Role::Member);
    rig.act(PlaybackIntent::WithdrawAgreement);
    assert_eq!((rig.host.open_now(), rig.status()), (0, None));
    rig.act(PlaybackIntent::Watch);
    assert_eq!(rig.status(), Some(PlayerStatus::AwaitsAgreement));
    assert_eq!(rig.host.opened(), 1);
}

/// F531: neither the separate window nor fullscreen goes round the agreement:
/// never asked, the question open, declined, or taken back in each window,
/// nothing opens, there or in the call, and nothing is said to the server.
#[test]
fn no_window_goes_round_the_agreement() {
    type Reach = fn() -> Rig;
    let cases: [(&str, Reach); 5] = [
        ("never asked", || with_a_video(&[])),
        ("question open", || {
            let rig = with_a_video(&[PlaybackIntent::Watch]);
            assert_eq!(rig.status(), Some(PlayerStatus::AwaitsAgreement));
            rig
        }),
        ("declined", || {
            with_a_video(&[PlaybackIntent::Watch, PlaybackIntent::Decline])
        }),
        ("taken back apart", || {
            let mut rig = apart(Role::Member);
            rig.act(PlaybackIntent::WithdrawAgreement);
            rig
        }),
        ("taken back in fullscreen", || {
            let mut rig = apart(Role::Member);
            go(&mut rig, ViewerMove::ToggleFullscreen);
            assert_eq!(place(&rig), ViewerPlace::Fullscreen(ViewerOrigin::Window));
            rig.act(PlaybackIntent::WithdrawAgreement);
            rig
        }),
    ];
    for (name, reach) in cases {
        for action in [
            ViewerMove::OpenWindow,
            ViewerMove::ToggleFullscreen,
            ViewerMove::ExitFullscreen,
            ViewerMove::BringBack,
        ] {
            let mut rig = reach();
            let opened = rig.host.opened();
            rig.sent.clear();
            rig.act(PlaybackIntent::Move(action));
            for window in [
                PlayerWindow::Separate,
                PlayerWindow::Fullscreen,
                PlayerWindow::Main,
            ] {
                rig.act(PlaybackIntent::Room(window, PlayerRoom::Enough));
            }
            rig.play(8);
            rig.run(3);
            assert_eq!(page(&rig), None, "{name} {action:?}");
            let host = (rig.host.opened(), rig.host.open_now());
            assert_eq!(host, (opened, 0), "{name} {action:?}");
            assert_eq!(rig.sent, [], "{name} {action:?}");
        }
    }
}

/// Bob's video plays, the agreement never given, after these clicks.
fn with_a_video(clicks: &[PlaybackIntent]) -> Rig {
    let mut rig = Rig::new(Role::Member);
    rig.play(7);
    for click in clicks {
        rig.act(*click);
    }
    assert_eq!((rig.host.opened(), rig.sent.len()), (0, 0));
    rig
}

/// F530: with the agreement, still nothing without the click; music never
/// opens a player.
#[test]
fn nothing_is_opened_without_the_click() {
    let mut rig = Rig::new(Role::Member);
    rig.harness.model.interface.youtube = YoutubeAgreement::Given;
    rig.act(PlaybackIntent::Watch);
    rig.play(7);
    rig.play(8);
    rig.run(5);
    assert_eq!(rig.host.opened(), 0);
    let music = item(9, PlaybackMedia::Music, BOB);
    rig.changed(Some(current(music, PlaybackState::Playing, 0)));
    rig.act(PlaybackIntent::Watch);
    assert_eq!((rig.host.opened(), rig.status()), (0, None));
    assert_eq!(rig.sent, []);
}

/// F530: the choice holds for the next videos, one component at a time, past
/// a piece of music, until the end of the queue.
#[test]
fn the_next_videos_open_alone_until_the_queue_ends() {
    let mut rig = Rig::watching(Role::Member);
    rig.play(8);
    assert_eq!((rig.host.opened(), rig.host.open_now()), (2, 1));
    rig.ready();
    let entry_id = entry_id(8);
    assert_eq!(rig.sent, [PlaybackRequest::WatchPlayback { entry_id }]);
    let music = item(9, PlaybackMedia::Music, BOB);
    rig.changed(Some(current(music, PlaybackState::Playing, 0)));
    assert_eq!((rig.host.open_now(), rig.status()), (0, None));
    rig.play(10);
    assert_eq!((rig.host.opened(), rig.host.open_now()), (3, 1));
    assert_eq!(rig.host.most_at_once(), 1);

    rig.changed(None);
    assert_eq!((rig.host.open_now(), rig.status()), (0, None));
    // The queue is over: the next one waits for a click.
    rig.play(11);
    assert_eq!(rig.host.open_now(), 0);
}

/// F530: "Stop watching" and leaving the channel close it, for the next
/// videos too.
#[test]
fn stopping_or_leaving_closes_the_player() {
    let mut rig = Rig::watching(Role::Member);
    rig.act(PlaybackIntent::Stop);
    let entry_id = entry_id(7);
    assert_eq!(rig.sent, [PlaybackRequest::UnwatchPlayback { entry_id }]);
    rig.play(8);
    assert_eq!((rig.host.open_now(), rig.status()), (0, None));

    let mut rig = Rig::watching(Role::Member);
    rig.intent(Intent::LeaveVoice);
    rig.play(8);
    assert_eq!((rig.host.open_now(), rig.status()), (0, None));
}

/// F536: refused by YouTube, the server is told, and I go on counting among
/// those who watch; not tried again by itself, but the next one opens.
#[test]
fn a_refused_video_is_told_and_the_next_one_opens() {
    let mut rig = Rig::new(Role::Member);
    rig.harness.model.interface.youtube = YoutubeAgreement::Given;
    rig.play(7);
    rig.act(PlaybackIntent::Watch);
    rig.page_says(PlayerEvent::Failed(PlayerFault::Refused));
    let watched = entry_id(7);
    assert_eq!(
        rig.sent,
        [
            PlaybackRequest::WatchPlayback { entry_id: watched },
            PlaybackRequest::ReportPlayback {
                entry_id: watched,
                report: disvoice_protocol::PlaybackReport::Blocked,
            },
        ]
    );
    rig.run(5);
    assert_eq!(rig.status(), Some(PlayerStatus::Refused));
    assert_eq!((rig.host.opened(), rig.host.open_now()), (1, 0));
    assert_eq!(rig.sent.len(), 2);
    // What is said is about the item that plays, open or not.
    rig.act(PlaybackIntent::Room(
        PlayerWindow::Main,
        PlayerRoom::TooSmall,
    ));
    rig.play(8);
    let why = crate::app::video_plan::PlayerHidden::NoRoom;
    assert_eq!(rig.status(), Some(PlayerStatus::Hidden(why)));
    rig.act(PlaybackIntent::Room(PlayerWindow::Main, PlayerRoom::Enough));
    assert_eq!(rig.host.open_now(), 1);
}

/// A breakdown here is seen here only; a click tries again.
#[test]
fn a_breakdown_here_stays_here() {
    let mut rig = Rig::watching(Role::Member);
    rig.page_says(PlayerEvent::Failed(PlayerFault::Broken));
    let entry_id = entry_id(7);
    assert_eq!(rig.sent, [PlaybackRequest::UnwatchPlayback { entry_id }]);
    rig.run(5);
    assert_eq!(
        (rig.host.open_now(), rig.status()),
        (0, Some(PlayerStatus::Broken))
    );
    rig.act(PlaybackIntent::Watch);
    assert_eq!(rig.host.open_now(), 1);
}

/// The system wants a click first: said until the video really plays.
#[test]
fn a_click_wanted_by_the_system_is_said() {
    let mut rig = Rig::new(Role::Member);
    rig.harness.model.interface.youtube = YoutubeAgreement::Given;
    rig.play(7);
    rig.act(PlaybackIntent::Watch);
    assert_eq!(rig.status(), Some(PlayerStatus::Loading));
    rig.page_says(PlayerEvent::NeedsClick);
    assert_eq!(rig.status(), Some(PlayerStatus::NeedsClick));
    rig.ready();
    rig.run(3);
    assert_eq!(rig.status(), Some(PlayerStatus::Playing));
}
