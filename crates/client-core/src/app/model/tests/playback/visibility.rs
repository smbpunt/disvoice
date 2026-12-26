//! The player never plays unseen (F533): every way the call leaves the
//! screen, and everything drawn over it.

use super::super::{DISCUSSION, open_card};
use super::*;
use crate::app::intent::{
    AdminIntent, DirectIntent, LauncherIntent, LauncherTab, ParticipantIntent, SelectId,
    SelectIntent, SelectOpening, VideoIntent,
};
use crate::app::modal::Modal;
use crate::app::overlay::Overlay;
use crate::app::video_plan::PlayerHidden;
use crate::app::window_follow::WindowOf;
use crate::desktop::{WindowLook, WindowSeen};

pub(super) const SEEN: (bool, bool) = (true, true);
const GONE: (bool, bool) = (false, false);

/// Hidden for `why`: paused here, taken off, the server told; then back by
/// `back`, playing where the others are.
fn hides(name: &str, why: PlayerHidden, hide: impl Fn(&mut Rig), back: impl Fn(&mut Rig)) {
    hides_in(Rig::watching(Role::Member), name, why, (hide, back));
}

/// Same, wherever `rig` watches.
pub(super) fn hides_in(
    mut rig: Rig,
    name: &str,
    why: PlayerHidden,
    (hide, back): (impl Fn(&mut Rig), impl Fn(&mut Rig)),
) {
    let (opened, before) = (rig.host.opened(), rig.position.as_secs_f64());
    assert_eq!(rig.seen(), SEEN, "{name}");
    hide(&mut rig);
    assert_eq!(rig.status(), Some(PlayerStatus::Hidden(why)), "{name}");
    assert_eq!(rig.seen(), GONE, "{name}");
    // The pause leaves first: never a moment of sound unseen.
    let order = rig
        .calls
        .iter()
        .position(|call| *call == FakeCall::Ordered(PlayerOrder::Pause));
    let taken_off = FakeCall::Shown(PlayerShown::Hidden);
    let shown = rig.calls.iter().position(|call| *call == taken_off);
    assert!(order < shown, "{name}: {:?}", rig.calls);
    let entry_id = entry_id(7);
    assert_eq!(
        rig.sent,
        [PlaybackRequest::UnwatchPlayback { entry_id }],
        "{name}"
    );

    rig.run(20);
    assert_eq!(rig.seen(), GONE, "{name}");
    back(&mut rig);
    assert_eq!(rig.seen(), SEEN, "{name}");
    let watch = PlaybackRequest::WatchPlayback { entry_id };
    assert_eq!(rig.sent[1..], [watch], "{name}");
    rig.run(3);
    assert_eq!(rig.host.opened(), opened, "{name}");
    assert_eq!(rig.status(), Some(PlayerStatus::Playing), "{name}");
    // 20 and 3 s later: where the others are.
    let there = rig.position.as_secs_f64() - before;
    assert!((22.0..24.5).contains(&there), "{name}: {there}");
}

pub(super) fn window(rig: &mut Rig, seen: WindowSeen) {
    let look = WindowLook {
        seen,
        fullscreen: false,
        overlapped: false,
    };
    looks(rig, WindowOf::Main, look);
}

/// The system shows this window so, and goes on.
pub(super) fn looks(rig: &mut Rig, window: WindowOf, look: WindowLook) {
    rig.intent(Intent::Video(VideoIntent::Window(window, Some(look))));
    advance(&mut rig.harness, Duration::from_millis(300));
    let commands = rig.harness.model.settle_videos(&rig.harness.states);
    rig.carry_out(commands);
}

#[test]
fn off_the_screen_it_is_paused_and_told() {
    use PlayerHidden::{BehindFullscreen, CallNotShown, NoRoom, WindowReduced};
    let call = |rig: &mut Rig| rig.intent(Intent::OpenCall);
    hides(
        "chat",
        CallNotShown,
        |rig| rig.intent(Intent::SelectChannel(channel(DISCUSSION))),
        call,
    );
    hides(
        "home",
        CallNotShown,
        |rig| rig.intent(Intent::OpenHome),
        call,
    );
    hides(
        "settings",
        CallNotShown,
        |rig| rig.intent(Intent::OpenSettings),
        |rig| rig.intent(Intent::Cancel),
    );
    hides(
        "minimized",
        WindowReduced,
        |rig| window(rig, WindowSeen::Reduced),
        |rig| window(rig, WindowSeen::Visible),
    );
    hides(
        "fullscreen",
        BehindFullscreen,
        |rig| window(rig, WindowSeen::Covered),
        |rig| window(rig, WindowSeen::Visible),
    );
    hides(
        "no room",
        NoRoom,
        |rig| {
            rig.act(PlaybackIntent::Room(
                PlayerWindow::Main,
                PlayerRoom::TooSmall,
            ))
        },
        |rig| rig.act(PlaybackIntent::Room(PlayerWindow::Main, PlayerRoom::Enough)),
    );
}

/// Another server displayed: the voice goes on, the player does not.
#[test]
fn on_another_server_it_is_paused() {
    let mut rig = Rig::watching(Role::Member);
    rig.harness.connect_in_background(2, "Beta", Role::Member);
    rig.intent(Intent::SelectServer(crate::servers::ServerId(2)));
    assert_eq!(rig.seen(), GONE);
    let why = PlayerHidden::CallNotShown;
    assert_eq!(rig.status(), Some(PlayerStatus::Hidden(why)));
}

pub(super) type Act = fn(&mut Rig);

fn escape(rig: &mut Rig) {
    rig.intent(Intent::Cancel);
}

pub(super) fn modal(modal: Modal) -> impl Fn(&mut Rig) {
    move |rig| {
        rig.harness.model.modals.push(modal.clone());
        rig.settle();
    }
}

/// Opens each overlay that can reach the player, and closes it; `None`, it
/// never does. No default: a new overlay needs its line.
pub(super) fn over(overlay: Overlay) -> Option<(Act, Act)> {
    match overlay {
        Overlay::Window => Some((|rig| rig.intent(open_card(BOB)), escape)),
        Overlay::Launcher => Some((
            |rig| {
                let open = LauncherIntent::Open(LauncherTab::Windows);
                rig.intent(Intent::Launcher(open));
            },
            |rig| rig.intent(Intent::Launcher(LauncherIntent::Close)),
        )),
        Overlay::ShareMenu => Some((
            |rig| {
                rig.harness.model.share.menu = true;
                rig.settle();
            },
            |rig| rig.intent(Intent::Launcher(LauncherIntent::CloseMenu)),
        )),
        Overlay::ParticipantMenu => Some((
            |rig| {
                let spot = (A, channel(SALON), user(BOB));
                rig.harness.model.direct.participant_menu = Some(spot);
                rig.settle();
            },
            |rig| {
                let close = DirectIntent::Participant(ParticipantIntent::CloseMenu);
                rig.intent(Intent::Direct(close));
            },
        )),
        Overlay::Dropdown => Some((
            |rig| {
                let list = SelectOpening {
                    id: SelectId::new("any"),
                    choices: vec![Some(Intent::DismissNotice)],
                    current: None,
                };
                rig.intent(Intent::Select(SelectIntent::Open(list)));
            },
            |rig| rig.intent(Intent::Select(SelectIntent::Close)),
        )),
        // In the column of the channels.
        Overlay::ServerMenu | Overlay::LevelMenu | Overlay::StatusMenu => None,
        // On a page that is never there with the call view.
        Overlay::FolderMenu
        | Overlay::MessageMenu
        | Overlay::Pickers
        | Overlay::ReactionTip
        | Overlay::ImageViewer => None,
    }
}

/// F533: every menu, panel or card that can reach the player.
#[test]
fn each_overlay_that_reaches_the_player_hides_it() {
    let mut reaching = 0;
    for overlay in Overlay::ALL {
        if let Some((open, close)) = over(overlay) {
            hides(&format!("{overlay:?}"), PlayerHidden::Overlay, open, close);
            reaching += 1;
        }
    }
    assert_eq!(reaching, 5);
}

/// All that a "window" is: blocking questions, forms and panels.
#[test]
fn each_window_over_the_call_hides_it() {
    let over = PlayerHidden::Overlay;
    hides("removal", over, modal(Modal::ConfirmRemoval(A)), escape);
    let leave = Modal::ConfirmLeave(A, channel(SALON));
    hides("leave", over, modal(leave), escape);
    let add = |rig: &mut Rig| rig.intent(Intent::OpenAddServer);
    hides("add a server", over, add, escape);
    let mut rig = Rig::watching(Role::Admin);
    rig.intent(Intent::Admin(AdminIntent::Open));
    assert_eq!(rig.status(), Some(PlayerStatus::Hidden(over)));
    assert_eq!(rig.seen(), GONE);
}

/// F533: the next video opens alone with the player on screen, and only once
/// it is back when it is not.
#[test]
fn the_next_video_never_opens_unseen() {
    let mut rig = Rig::watching(Role::Member);
    rig.intent(Intent::OpenSettings);
    rig.sent.clear();
    rig.play(8);
    rig.run(10);
    assert_eq!((rig.host.opened(), rig.host.open_now()), (1, 0));
    let why = PlayerHidden::CallNotShown;
    assert_eq!(rig.status(), Some(PlayerStatus::Hidden(why)));
    assert_eq!(rig.sent, []);
    rig.intent(Intent::Cancel);
    assert_eq!((rig.host.opened(), rig.host.open_now()), (2, 1));
    rig.ready();
    let entry_id = entry_id(8);
    assert_eq!(rig.sent, [PlaybackRequest::WatchPlayback { entry_id }]);
}

/// F530: freed after a minute off the screen, opened again on its return, at
/// the time of the others.
#[test]
fn the_component_is_freed_after_a_minute_unseen() {
    let mut rig = Rig::watching(Role::Member);
    rig.intent(Intent::OpenSettings);
    rig.run(59);
    assert_eq!(rig.host.open_now(), 1);
    rig.run(2);
    assert_eq!(rig.host.open_now(), 0);
    assert_eq!(rig.harness.model.playback_due_in(), None, "no wake-up left");
    rig.intent(Intent::Cancel);
    assert_eq!((rig.host.opened(), rig.host.open_now()), (2, 1));
    rig.ready();
    rig.run(3);
    assert_eq!(rig.status(), Some(PlayerStatus::Playing));
    let there = rig.position.as_secs_f64();
    assert!((131.0..134.0).contains(&there), "{there}");
}

/// F489: the video keeps the screen on while it plays in sight.
#[test]
fn the_screen_stays_on_while_it_plays() {
    let mut rig = Rig::watching(Role::Member);
    let awake = |rig: &Rig| rig.harness.model.wants_screen_awake(&rig.harness.states);
    assert!(awake(&rig));
    rig.intent(Intent::OpenSettings);
    assert!(!awake(&rig));
}

/// F530, F534: paused for myself, it stays so even once its component was
/// freed, until "Join again".
#[test]
fn a_pause_for_myself_outlives_the_component() {
    let mut rig = Rig::watching(Role::Member);
    rig.playing = false;
    rig.run(2);
    assert_eq!(rig.status(), Some(PlayerStatus::Alone));
    rig.intent(Intent::OpenSettings);
    rig.run(61);
    assert_eq!(rig.host.open_now(), 0);
    rig.intent(Intent::Cancel);
    rig.ready();
    rig.run(5);
    assert_eq!(rig.host.opened(), 2);
    assert_eq!(
        (rig.playing, rig.status()),
        (false, Some(PlayerStatus::Alone))
    );
    rig.act(PlaybackIntent::Rejoin);
    rig.run(3);
    assert_eq!(
        (rig.playing, rig.status()),
        (true, Some(PlayerStatus::Playing))
    );
}
