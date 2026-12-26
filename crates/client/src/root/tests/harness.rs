//! The root in a window of GPUI's test platform, without a screen, on the
//! measuring engine of `client-core` (a thread of 200 pictures served from
//! memory). That window never calls back after a frame: the harness does.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_client_core::app::{
    AppView, CenterView, ChatView, Intent, MEASURED_SERVER, MainView, MeasureCase, MessageView,
    PictureId, PictureView, ServerView, ThumbnailView, launch_measure,
};
use gpui::{
    AppContext as _, Context, Modifiers, Pixels, Point, ScrollDelta, ScrollWheelEvent,
    TestAppContext, VisualTestContext, Window, WindowHandle, point, px, size,
};

use crate::backdrop::Backdrop;
use crate::keys;
use crate::panels::{Panel, PanelKind, Places};
use crate::root::Root;
use crate::theme;
use crate::views::attachments::{Part, key};

/// Longest wait for the engine, which first makes its pictures.
const PATIENCE: Duration = Duration::from_secs(120);

/// The window, and the runtime its engine runs on.
pub(super) struct Drawn<'a> {
    engine: tokio::runtime::Runtime,
    window: WindowHandle<Root>,
    pub(super) cx: &'a mut TestAppContext,
}

impl<'a> Drawn<'a> {
    /// The thread of `case`, open; its pictures may still be on their way.
    pub(super) fn thread(case: MeasureCase, cx: &'a mut TestAppContext) -> Self {
        let engine = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let handle = {
            let _inside = engine.enter();
            launch_measure(case).expect("engine")
        };
        let theme = Arc::clone(&handle.views().borrow().theme);
        cx.update(|cx| {
            theme::install(theme, cx);
            keys::bind(handle.sender(), cx);
        });
        let window = cx.add_window(|window, cx| {
            let themes = handle.system_themes().clone();
            let views = handle.views();
            let backdrop = cx.new(|cx| Backdrop::new(views, &themes, window, cx));
            let places = Places::default();
            Root::new(handle, PathBuf::new(), &places, backdrop, window, cx)
        });
        let mut drawn = Self { engine, window, cx };
        drawn
            .cx
            .simulate_window_resize(window.into(), size(px(1100.), px(900.)));
        drawn.send(Intent::SelectServer(MEASURED_SERVER));
        drawn.until("the thread", |root, _| !messages(&root.view).is_empty());
        drawn
    }

    pub(super) fn root<R>(
        &mut self,
        f: impl FnOnce(&mut Root, &mut Window, &mut Context<Root>) -> R,
    ) -> R {
        self.window.update(self.cx, f).expect("window")
    }

    pub(super) fn send(&mut self, intent: Intent) {
        self.root(|root, _, _| root.shared.intents.send(intent));
    }

    /// One draw of all that is shown, then the engine's turn.
    pub(super) fn draw(&mut self) {
        self.root(|root, _, cx| root.redraw(cx));
        self.settle();
    }

    /// The draws asked for, what follows the frame, and the engine's turn.
    pub(super) fn settle(&mut self) {
        self.cx.run_until_parked();
        self.root(|root, _, cx| {
            let center = root.panels.get(PanelKind::Center).read(cx);
            center.near.tell(&root.shared.intents);
        });
        self.engine
            .block_on(async { tokio::time::sleep(Duration::from_millis(1)).await });
        self.cx.run_until_parked();
    }

    pub(super) fn until(&mut self, what: &str, done: impl Fn(&Root, &gpui::App) -> bool) {
        let begun = Instant::now();
        while !self.root(|root, _, cx| done(root, cx)) {
            assert!(begun.elapsed() < PATIENCE, "{what}: waited too long");
            self.draw();
        }
    }

    pub(super) fn open_settings(&mut self) {
        self.send(Intent::OpenSettings);
        self.until("the settings page", |root, _| root.view.settings_page());
        // What the last draw of the thread told the engine is answered.
        for _ in 0..5 {
            self.draw();
        }
    }

    pub(super) fn close_settings(&mut self) {
        self.send(Intent::Cancel);
        self.until("the thread", |root, _| !root.view.settings_page());
    }

    /// The screen of the engine, changed by `edit`.
    pub(super) fn edit(&mut self, edit: impl FnOnce(&mut AppView)) {
        self.root(|root, _, cx| {
            let mut view = AppView::clone(&root.view);
            edit(&mut view);
            root.show(Arc::new(view), cx);
        });
        self.cx.run_until_parked();
    }

    /// The same, where only the server changes.
    pub(super) fn edit_server(&mut self, edit: impl FnOnce(&mut ServerView)) {
        self.edit(|view| match &mut view.main {
            MainView::Server(server) => edit(server),
            _ => panic!("a server"),
        });
    }

    /// The same, where only the messages of the thread change.
    pub(super) fn edit_messages(&mut self, edit: impl FnOnce(&mut Vec<MessageView>)) {
        self.edit_server(|server| {
            let chat = chat(server);
            let mut messages = chat.messages.to_vec();
            edit(&mut messages);
            chat.messages = messages.into();
        });
    }

    pub(super) fn panel<R>(
        &mut self,
        kind: PanelKind,
        f: impl FnOnce(&mut Panel, &mut Context<Panel>) -> R,
    ) -> R {
        self.root(|root, _, cx| root.panels.get(kind).clone().update(cx, f))
    }

    /// Draws of each panel so far.
    pub(super) fn draws(&mut self) -> Vec<(PanelKind, usize)> {
        PanelKind::ALL
            .map(|kind| (kind, self.panel(kind, |panel, _| panel.draws)))
            .into()
    }

    /// The panels `act` had drawn again, and nothing else of the window.
    pub(super) fn drawn_by(&mut self, act: impl FnOnce(&mut Self)) -> Vec<PanelKind> {
        self.cx.run_until_parked();
        let before = self.draws();
        act(self);
        self.cx.run_until_parked();
        let drawn = before.into_iter().zip(self.draws());
        drawn
            .filter(|(before, now)| before != now)
            .map(|(_, (kind, _))| kind)
            .collect()
    }

    /// The panel is drawn alone, as many times.
    pub(super) fn draw_alone(&mut self, kind: PanelKind, times: usize) {
        for _ in 0..times {
            let drawn = self.drawn_by(|drawn| drawn.panel(kind, |_, cx| cx.notify()));
            assert_eq!(drawn, [kind]);
        }
    }

    /// The window, to send it the events of the mouse and the keyboard.
    pub(super) fn events(&self) -> VisualTestContext {
        VisualTestContext::from_window(self.window.into(), self.cx)
    }

    /// The pointer goes to `at`, then the wheel turns there.
    pub(super) fn wheel(&self, at: Point<Pixels>, by: f32) {
        let mut events = self.events();
        events.simulate_mouse_move(at, None, Modifiers::none());
        events.simulate_event(ScrollWheelEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.), px(by))),
            ..ScrollWheelEvent::default()
        });
    }

    /// Did a draw lay the thread out since all its messages changed?
    pub(super) fn measured(&mut self) -> bool {
        self.root(|root, _, _| {
            let list = root.shared.chat_list.state();
            list.max_offset_for_scrollbar().height > px(0.)
        })
    }
}

/// The displayed chat.
pub(super) fn chat(server: &mut ServerView) -> &mut ChatView {
    match &mut server.center {
        CenterView::Chat(chat) => chat,
        CenterView::Call(_) | CenterView::NoChannel => panic!("a thread"),
    }
}

pub(super) fn messages(view: &AppView) -> &[MessageView] {
    match &view.main {
        MainView::Server(server) => server.chat().map_or(&[], |chat| &chat.messages),
        _ => &[],
    }
}

/// The pictures the thread can paint at once: the thumbnails, and the GIFs
/// playing, received by the engine and decoded by the window.
pub(super) fn decoded(root: &Root, cx: &gpui::App) -> (Vec<PictureId>, Vec<PictureId>) {
    let center = root.panels.get(PanelKind::Center).read(cx);
    let cache = center.pictures.read(cx);
    let held = |part, picture: &PictureView| {
        let key = key(part, MEASURED_SERVER, &picture.picture);
        cache
            .decoded_size(&key, cx)
            .map(|_| picture.picture.clone())
    };
    let pictures = || {
        let all = messages(&root.view).iter();
        all.flat_map(|message| &message.attachments.pictures)
    };
    let thumbnails = pictures().filter(|one| matches!(one.thumbnail, ThumbnailView::Ready(_)));
    let playing = pictures().filter(|one| one.animation.is_some());
    (
        thumbnails
            .filter_map(|one| held(Part::Thumbnail, one))
            .collect(),
        playing
            .filter_map(|one| held(Part::Animation, one))
            .collect(),
    )
}
