//! The root drawn in a window of GPUI's test platform, without a screen, on
//! the measuring engine of `client-core` (a thread of 200 pictures served
//! from memory). That window never calls back after a frame: the tests do.

use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_client_core::app::{
    CenterView, MEASURED_SERVER, MeasureCase, MessageId, MessageView, PictureId, PictureView,
    ThumbnailView, launch_measure,
};
use gpui::{
    ListOffset, Modifiers, ScrollDelta, ScrollWheelEvent, TestAppContext, WindowHandle, point, px,
    size,
};

use super::*;
use crate::views::attachments::{Part, key};

/// Longest wait for the engine, which first makes its pictures.
const PATIENCE: Duration = Duration::from_secs(120);

/// The window, and the runtime its engine runs on.
struct Drawn<'a> {
    engine: tokio::runtime::Runtime,
    window: WindowHandle<Root>,
    cx: &'a mut TestAppContext,
}

impl<'a> Drawn<'a> {
    /// The thread of `case`, open; its pictures may still be on their way.
    fn thread(case: MeasureCase, cx: &'a mut TestAppContext) -> Self {
        let engine = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let handle = {
            let _inside = engine.enter();
            launch_measure(case).expect("engine")
        };
        let theme = Arc::clone(&handle.views().borrow().theme);
        cx.update(|cx| theme::install(theme, cx));
        let window = cx.add_window(|window, cx| {
            let themes = handle.system_themes().clone();
            let views = handle.views();
            let backdrop = cx.new(|cx| Backdrop::new(views, &themes, window, cx));
            let places = VideoPlaces::default();
            Root::new(handle, PathBuf::new(), places, backdrop, window, cx)
        });
        let mut drawn = Self { engine, window, cx };
        drawn
            .cx
            .simulate_window_resize(window.into(), size(px(1100.), px(900.)));
        drawn.send(Intent::SelectServer(MEASURED_SERVER));
        drawn.until("the thread", |root, _| !messages(&root.view).is_empty());
        drawn
    }

    fn root<R>(&mut self, f: impl FnOnce(&mut Root, &mut Window, &mut Context<Root>) -> R) -> R {
        self.window.update(self.cx, f).expect("window")
    }

    fn send(&mut self, intent: Intent) {
        self.root(|root, _, _| root.intents.send(intent));
    }

    /// One draw of the root, what follows the frame, and the engine's turn.
    fn draw(&mut self) {
        self.root(|_, _, cx| cx.notify());
        self.cx.run_until_parked();
        self.root(|root, _, _| root.near.tell(&root.intents));
        self.engine
            .block_on(async { tokio::time::sleep(Duration::from_millis(1)).await });
        self.cx.run_until_parked();
    }

    fn until(&mut self, what: &str, done: impl Fn(&Root, &gpui::App) -> bool) {
        let begun = Instant::now();
        while !self.root(|root, _, cx| done(root, cx)) {
            assert!(begun.elapsed() < PATIENCE, "{what}: waited too long");
            self.draw();
        }
    }

    fn open_settings(&mut self) {
        self.send(Intent::OpenSettings);
        self.until("the settings page", |root, _| root.view.settings_page());
        // What the last draw of the thread told the engine is answered.
        for _ in 0..5 {
            self.draw();
        }
    }

    fn close_settings(&mut self) {
        self.send(Intent::Cancel);
        self.until("the thread", |root, _| !root.view.settings_page());
    }

    /// A screen of the engine where only the messages of the thread change.
    fn edit_messages(&mut self, edit: impl FnOnce(&mut Vec<MessageView>)) {
        self.root(|root, _, cx| {
            let mut view = AppView::clone(&root.view);
            let MainView::Server(server) = &mut view.main else {
                panic!("a server");
            };
            let CenterView::Chat(chat) = &mut server.center else {
                panic!("a thread");
            };
            let mut messages = chat.messages.to_vec();
            edit(&mut messages);
            chat.messages = messages.into();
            root.show(Arc::new(view), cx);
        });
    }

    /// Did a draw lay the thread out since all its messages changed?
    fn measured(&mut self) -> bool {
        self.root(|root, _, _| {
            let list = root.chat_list.state();
            list.max_offset_for_scrollbar().height > px(0.)
        })
    }
}

fn messages(view: &AppView) -> &[MessageView] {
    match &view.main {
        MainView::Server(server) => server.chat().map_or(&[], |chat| &chat.messages),
        _ => &[],
    }
}

/// The pictures the thread can paint at once: the thumbnails, and the GIFs
/// playing, received by the engine and decoded by the window.
fn decoded(root: &Root, cx: &gpui::App) -> (Vec<PictureId>, Vec<PictureId>) {
    let cache = root.pictures.read(cx);
    let held = |part, picture: &PictureView| {
        let key = key(part, MEASURED_SERVER, &picture.picture);
        cache.decoded_size(&key).map(|_| picture.picture.clone())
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

/// Under the page, however often it draws, the pictures and the GIF of the
/// thread stay received and decoded; the keyboard leaves the message field,
/// then goes back to it.
#[gpui::test]
fn the_pictures_and_the_keyboard_are_found_again_after_the_settings(cx: &mut TestAppContext) {
    let mut drawn = Drawn::thread(MeasureCase::Gif, cx);
    drawn.until("the GIF at the bottom", |root, cx| {
        let shown = decoded(root, cx);
        shown.0.len() > 1 && shown.1.len() == 1
    });
    let composer = |drawn: &mut Drawn<'_>| {
        drawn.root(|root, window, cx| {
            let field = root.input(Field::Composer, cx).expect("composer");
            field.focus_handle(cx).is_focused(window)
        })
    };
    let shown = drawn.root(|root, _, cx| decoded(root, cx));
    assert!(composer(&mut drawn));

    drawn.open_settings();
    for _ in 0..20 {
        drawn.draw();
    }
    assert!(drawn.root(|root, window, _| root.focus.is_focused(window)));
    let kept = drawn.root(|root, _, cx| decoded(root, cx));
    assert_eq!(kept, shown, "nothing dropped");

    drawn.close_settings();
    assert!(composer(&mut drawn));
}

/// GPUI forgets the scroll of an element it does not draw: the column of
/// the members is found again where it was.
#[gpui::test]
fn a_scrolled_column_is_found_again_after_the_settings(cx: &mut TestAppContext) {
    let mut drawn = Drawn::thread(MeasureCase::Initials, cx);
    let offset =
        |drawn: &mut Drawn<'_>| drawn.root(|root, _, _| root.scrolls.of("members").offset().y);
    assert_eq!(offset(&mut drawn), px(0.));
    let over = drawn.root(|root, _, _| root.scrolls.of("members").bounds().center());
    let mut cx = gpui::VisualTestContext::from_window(drawn.window.into(), drawn.cx);
    cx.simulate_mouse_move(over, None, Modifiers::none());
    cx.simulate_event(ScrollWheelEvent {
        position: over,
        delta: ScrollDelta::Pixels(point(px(0.), px(-90.))),
        ..ScrollWheelEvent::default()
    });
    assert_eq!(offset(&mut drawn), px(-90.));
    drawn.open_settings();
    for _ in 0..5 {
        drawn.draw();
    }
    drawn.close_settings();
    drawn.draw();
    assert_eq!(offset(&mut drawn), px(-90.));
}

/// F35, F214: the page sends the thread back to its latest messages. Every
/// message changes under it, then one arrives: the thread is not laid out,
/// and is still found at its bottom.
#[gpui::test]
fn a_thread_changed_under_the_settings_is_not_drawn_and_is_found_at_its_bottom(
    cx: &mut TestAppContext,
) {
    let mut drawn = Drawn::thread(MeasureCase::Witness, cx);
    drawn.root(|root, _, _| {
        root.chat_list.state().scroll_to(ListOffset {
            item_ix: 50,
            offset_in_item: px(10.),
        });
    });
    drawn.draw();
    drawn.open_settings();
    drawn.edit_messages(|all| {
        for message in all {
            message.time.push('0');
        }
    });
    drawn.edit_messages(|all| {
        let mut arrived = all.last().expect("a message").clone();
        arrived.id = MessageId::new(900).expect("id");
        all.push(arrived);
    });
    let at_bottom = |drawn: &mut Drawn<'_>, messages: usize| {
        drawn.root(|root, _, _| {
            let list = root.chat_list.state();
            assert_eq!(list.item_count(), messages + 2);
            assert_eq!(list.logical_scroll_top().item_ix, list.item_count());
        });
    };
    for _ in 0..5 {
        drawn.draw();
    }
    assert!(!drawn.measured(), "the page draws alone");
    at_bottom(&mut drawn, 201);
    drawn.close_settings();
    at_bottom(&mut drawn, 200);
    assert!(drawn.measured());
}
