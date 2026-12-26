//! The window's life on the desktop (F350 to F356): the icon near the
//! clock, the badge, the launch at session start, the system's
//! notifications (F341), its "Do not disturb" mode (F344), the screen
//! kept on (F489) and its request for fewer animations (F497), given to the engine; the close button that hides or
//! quits; the one path that brings the window back, whatever asks for it (the icon, "Open Disvoice", the
//! Dock, a second launch, an invitation link, a click on a notification);
//! quitting once the engine has disconnected every server.
//!
//! The system is only called through `disvoice-platform`, and never waited
//! on here: the icon and the badge take their orders on the system's own
//! thread, the registration is read by the engine.

use std::time::Duration;

use disvoice_client_core::app::{
    AppHandle, CloseAction, DesktopBackend, DesktopIntent, Intent, LauncherIntent, NotifyIntent,
    PlaybackIntent, tray_intent,
};
use disvoice_client_core::desktop::{NotifierEvent, TrayEvent};
use disvoice_platform::autostart;
use disvoice_platform::awake;
use disvoice_platform::badge::{self, BadgeLink};
use disvoice_platform::motion;
use disvoice_platform::notify;
use disvoice_platform::quiet;
use disvoice_platform::tray::{self, TrayLink};
use disvoice_platform::url::Received;
use disvoice_platform::window::MainWindow;
use gpui::{App, Window};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// Longest wait for the engine to disconnect after "Quit": past it, the
/// client quits anyway.
const QUIT_WAIT: Duration = Duration::from_secs(3);

/// What the interface keeps of the desktop: the badge's link, until the
/// window is open, then the window as the system knows it; the icon's
/// link, to take it away at the end.
pub(crate) struct Desktop {
    badge: BadgeLink,
    window: Option<MainWindow>,
    tray: TrayLink,
}

impl gpui::Global for Desktop {}

/// What the icon and the notifications tell, received on the
/// interface's side.
pub(crate) struct SystemEvents {
    icon: UnboundedReceiver<TrayEvent>,
    notifications: UnboundedReceiver<NotifierEvent>,
}

/// The system's icon, badge, registration and notifications for the
/// engine, and what they tell. On the main thread, while the application
/// finishes launching and before the window opens: on macOS, the launch
/// by the session is only told then, and the notifications' delegate must
/// be set before a click can come.
pub(crate) fn open(autostart_argument: bool, cx: &mut App) -> (DesktopBackend, SystemEvents) {
    let (events, icon) = unbounded_channel();
    let (tray, tray_link) = tray::open(Box::new(move |event| {
        let _ = events.send(event);
    }));
    let (events, notifications) = unbounded_channel();
    let notifier = notify::open(
        Box::new(move |event| {
            let _ = events.send(event);
        }),
        &tray_link,
    );
    let (badge, link) = badge::open();
    cx.set_global(Desktop {
        badge: link,
        window: None,
        tray: tray_link,
    });
    let backend = DesktopBackend {
        tray,
        badge,
        autostart: autostart::system(),
        launch: autostart::launch_origin(autostart_argument),
        notifier,
        quiet: quiet::system(),
        awake: awake::system(),
        motion: motion::system(),
    };
    (
        backend,
        SystemEvents {
            icon,
            notifications,
        },
    )
}

/// The window is open: the system's handle on it, its close button, its
/// state in the foreground given to the engine now (the engine assumes
/// nothing before), then at each change by the shell.
pub(crate) fn window_opened(window: &mut Window, engine: &AppHandle, shown: bool, cx: &mut App) {
    if let Some(desktop) = cx.try_global::<Desktop>() {
        let found = MainWindow::of(window, desktop.badge.clone());
        cx.global_mut::<Desktop>().window = found;
    }
    let views = engine.views();
    let intents = engine.sender();
    window.on_window_should_close(cx, move |_, cx| {
        let close = views.borrow().desktop.close;
        match close {
            // At the next turn of the loop, out of the system's call (T116):
            // hiding calls GPUI back, which holds the application meanwhile.
            CloseAction::Hide => {
                let intents = intents.clone();
                cx.spawn(async move |cx| {
                    let _ = cx.update(|cx| hide(&intents, cx));
                })
                .detach();
            }
            CloseAction::Quit => quit(&intents, cx),
        }
        false
    });
    let active = shown && window.is_window_active();
    let _ = engine
        .sender()
        .send(Intent::Desktop(DesktopIntent::Foreground(active)));
}

/// Hides the main window (F350); the engine is told at once, whatever the
/// system then says of its activation (F324).
fn hide(intents: &UnboundedSender<Intent>, cx: &mut App) {
    if let Some(window) = cx
        .try_global::<Desktop>()
        .and_then(|desktop| desktop.window.as_ref())
    {
        window.hide();
    }
    let _ = intents.send(Intent::Desktop(DesktopIntent::Foreground(false)));
    // Out of sight, what it shows is no longer captured, a camera above all
    // (F486).
    let _ = intents.send(Intent::Launcher(LauncherIntent::Close));
    // Nor does a video play without the window that opened it (F535).
    let _ = intents.send(Intent::Playback(PlaybackIntent::MainWindowClosed));
}

/// Brings the main window back in front, at its place (F353): the one
/// path, whatever asks for it. At the next turn of the loop, out of the
/// system's call that asks (the Dock's reopen holds the application).
pub(crate) fn reopen(cx: &mut App) {
    cx.spawn(async |cx| {
        let _ = cx.update(bring_back);
    })
    .detach();
}

fn bring_back(cx: &mut App) {
    cx.activate(true);
    if let Some(window) = cx
        .try_global::<Desktop>()
        .and_then(|desktop| desktop.window.as_ref())
    {
        window.reopen();
    }
    if let Some(window) = cx.windows().first() {
        // Nothing was drawn while it was hidden.
        let _ = window.update(cx, |_, window, _| {
            window.activate_window();
            window.refresh();
        });
    }
}

/// Asks the engine to quit (F356); the interface ends when it has
/// disconnected, or after [`QUIT_WAIT`].
pub(crate) fn quit(intents: &UnboundedSender<Intent>, cx: &mut App) {
    if intents.send(Intent::Quit).is_err() {
        end(cx);
        return;
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(QUIT_WAIT).await;
        let _ = cx.update(end);
    })
    .detach();
}

/// The interface ends; the icon is taken away first, in case the engine
/// has not let go of it (Windows would leave it behind).
fn end(cx: &mut App) {
    if let Some(desktop) = cx.try_global::<Desktop>() {
        desktop.tray.close();
    }
    cx.quit();
}

/// What the icon tells: "Open Disvoice" and the click on the icon bring
/// the window back, every other entry sends the action of its button, and
/// the icon's arrival or departure goes to the engine; what the
/// notifications tell; then the end, once the engine has disconnected
/// every server.
pub(crate) fn follow(events: SystemEvents, engine: &AppHandle, cx: &mut App) {
    follow_notifications(events.notifications, engine, cx);
    let mut events = events.icon;
    let intents = engine.sender();
    cx.spawn(async move |cx| {
        while let Some(event) = events.recv().await {
            let action = match event {
                TrayEvent::Action(action) => action,
                TrayEvent::Available(available) => {
                    let _ = intents.send(Intent::Desktop(DesktopIntent::TrayAvailable(available)));
                    // No icon for good: a window hidden at launch would
                    // have no way back but a second launch.
                    if !available {
                        let _ = cx.update(reopen);
                    }
                    continue;
                }
            };
            match tray_intent(action) {
                None => {
                    let _ = cx.update(reopen);
                }
                Some(Intent::Quit) => {
                    let _ = cx.update(|cx| quit(&intents, cx));
                }
                Some(intent) => {
                    let _ = intents.send(intent);
                }
            }
        }
    })
    .detach();
    let mut views = engine.views();
    cx.spawn(async move |cx| {
        // The engine ends after "Quit", once every server is disconnected.
        while views.changed().await.is_ok() {
            if views.borrow().desktop.quit {
                break;
            }
        }
        let _ = cx.update(end);
    })
    .detach();
}

/// A click on a notification brings the window back, then the engine
/// opens its server and place (F346); the authorization goes to the
/// engine (F348).
fn follow_notifications(
    mut events: UnboundedReceiver<NotifierEvent>,
    engine: &AppHandle,
    cx: &mut App,
) {
    let intents = engine.sender();
    cx.spawn(async move |cx| {
        while let Some(event) = events.recv().await {
            let intent = match event {
                NotifierEvent::Clicked(key) => {
                    let _ = cx.update(reopen);
                    NotifyIntent::Clicked(key)
                }
                NotifierEvent::Authorization(authorization) => {
                    NotifyIntent::Authorization(authorization)
                }
            };
            if intents.send(Intent::Notify(intent)).is_err() {
                break;
            }
        }
    })
    .detach();
}

/// Brings the window back on every link or relaunch received (F353), and
/// forwards the link text to the engine.
pub(crate) fn follow_links(
    cx: &mut App,
    mut received: UnboundedReceiver<Received>,
    intents: UnboundedSender<Intent>,
) {
    cx.spawn(async move |cx| {
        while let Some(received) = received.recv().await {
            let _ = cx.update(reopen);
            if let Received::Link(link) = received
                && intents.send(Intent::OpenInvite(link)).is_err()
            {
                break;
            }
        }
    })
    .detach();
}
