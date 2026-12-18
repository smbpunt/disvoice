//! The window of the prototype: a channel column, the thread (a
//! virtualised `list` of 200 messages, an avatar of 36 px beside each),
//! and the list of the 50 members (36 px avatars, as `members.rs`).
//! Photos are images of the window's `PictureCache`, attached on each
//! `img` (never `img()` without it); the witness draws initials.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, Bounds, Context, Entity, FontWeight, ImageSource, IntoElement, ListState,
    ObjectFit, ParentElement as _, Pixels, Render, Resource, SharedString, Styled as _,
    StyledImage as _, Task, Window, canvas, div, img, list, px, rgb,
};

use crate::cache::PictureCache;
use crate::macos;
use crate::photos::{Data, Member};

/// Diameter of an avatar, in the thread and in the member list.
pub const AVATAR: f32 = 36.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Thread,
    Members,
}

/// What the run draws.
#[derive(Clone, Copy, Debug)]
pub struct Mode {
    /// Photos (else initials: the witness).
    pub photos: bool,
    /// Fallback 2: one key, so one decoded image, per member for the
    /// thread and the list (else one per member and per place).
    pub shared: bool,
    /// Fallback 3: no avatar on a message that follows one of the same
    /// author.
    pub grouped: bool,
}

/// Key of a member's photo in the cache.
pub fn key(mode: Mode, place: Place, member: usize) -> SharedString {
    if mode.shared {
        SharedString::from(format!("avatar/{member}"))
    } else {
        let place = match place {
            Place::Thread => "thread",
            Place::Members => "members",
        };
        SharedString::from(format!("avatar/{place}/{member}"))
    }
}

/// Draws of the window, stamped, and how often the prototype found
/// itself the active application (it hands activation back at once).
#[derive(Default)]
pub struct Probe {
    pub paints: Cell<u64>,
    pub stamps: RefCell<Vec<Instant>>,
    pub activations: Cell<u64>,
}

/// Rows laid out, by place and index: the frame that placed them, their
/// bounds, and the photo they asked for.
pub type Placed = Rc<RefCell<HashMap<(Place, usize), (u64, Bounds<Pixels>, Option<SharedString>)>>>;

pub struct Proto {
    pub data: Rc<Data>,
    pub mode: Mode,
    pub cache: Entity<PictureCache>,
    pub list: ListState,
    pub showing: bool,
    pub frame: Rc<Cell<u64>>,
    pub placed: Placed,
    /// Visible zone of the thread and of the member list.
    pub viewports: Rc<RefCell<HashMap<Place, Bounds<Pixels>>>>,
    pub probe: Rc<Probe>,
    pub task: Option<Task<()>>,
}

impl Render for Proto {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // What the previous draw did not ask for leaves (as `root.rs`).
        PictureCache::sweep(&self.cache, window, cx);
        let frame = self.frame.get() + 1;
        self.frame.set(frame);
        if macos::is_active() {
            macos::deactivate();
            self.probe.activations.set(self.probe.activations.get() + 1);
        }
        let content = if self.showing {
            self.layout(frame).into_any_element()
        } else {
            div().size_full().into_any_element()
        };
        let probe = Rc::clone(&self.probe);
        div()
            .relative()
            .size_full()
            .bg(rgb(0xF4F2EE))
            .text_color(rgb(0x15161A))
            .text_size(px(14.))
            .child(content)
            .child(
                canvas(
                    |_, _, _| {},
                    move |_, _, _, _| {
                        probe.paints.set(probe.paints.get() + 1);
                        probe.stamps.borrow_mut().push(Instant::now());
                    },
                )
                .absolute()
                .size_0(),
            )
    }
}

impl Proto {
    fn layout(&self, frame: u64) -> impl IntoElement {
        let (data, mode, cache, placed) = (
            Rc::clone(&self.data),
            self.mode,
            self.cache.clone(),
            Rc::clone(&self.placed),
        );
        let thread = list(self.list.clone(), move |ix, _, _| {
            message(ix, &data, mode, &cache, frame, &placed)
        })
        .size_full();
        div()
            .flex()
            .size_full()
            .child(channels())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .h(px(48.))
                            .px(px(16.))
                            .flex()
                            .items_center()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("# général"),
                    )
                    .child(zone(
                        Place::Thread,
                        &self.viewports,
                        div().flex_1().min_h_0().child(thread),
                    )),
            )
            .child(zone(Place::Members, &self.viewports, self.members(frame)))
    }

    fn members(&self, frame: u64) -> gpui::Div {
        let rows = self.data.members.iter().enumerate().map(|(i, member)| {
            let key = self.mode.photos.then(|| key(self.mode, Place::Members, i));
            placed_row(
                Place::Members,
                i,
                frame,
                key.clone(),
                &self.placed,
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(12.))
                    .py(px(6.))
                    .child(avatar(member, key, &self.cache))
                    .child(
                        div()
                            .truncate()
                            .child(SharedString::from(member.name.clone())),
                    ),
            )
        });
        div()
            .flex()
            .flex_col()
            .w(px(260.))
            .h_full()
            .overflow_hidden()
            .bg(rgb(0xECE9E3))
            .child(
                div()
                    .px(px(12.))
                    .py(px(12.))
                    .text_color(rgb(0x6B6E76))
                    .child(format!("En ligne · {}", self.data.members.len())),
            )
            .children(rows)
    }
}

/// A zone whose visible bounds are recorded at each layout.
fn zone(
    place: Place,
    viewports: &Rc<RefCell<HashMap<Place, Bounds<Pixels>>>>,
    content: gpui::Div,
) -> gpui::Div {
    let viewports = Rc::clone(viewports);
    content.relative().child(
        canvas(
            move |bounds, _, _| {
                viewports.borrow_mut().insert(place, bounds);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full(),
    )
}

/// A row whose bounds, frame and photo are recorded at each layout.
fn placed_row(
    place: Place,
    ix: usize,
    frame: u64,
    key: Option<SharedString>,
    placed: &Placed,
    row: gpui::Div,
) -> AnyElement {
    let placed = Rc::clone(placed);
    row.relative()
        .child(
            canvas(
                move |bounds, _, _| {
                    placed
                        .borrow_mut()
                        .insert((place, ix), (frame, bounds, key.clone()));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .into_any_element()
}

fn channels() -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .w(px(240.))
        .h_full()
        .p(px(16.))
        .bg(rgb(0xE6E2DA))
        .children(
            ["général", "jeux", "musique", "annonces", "aide"]
                .into_iter()
                .map(|name| div().child(format!("# {name}"))),
        )
}

fn message(
    ix: usize,
    data: &Data,
    mode: Mode,
    cache: &Entity<PictureCache>,
    frame: u64,
    placed: &Placed,
) -> AnyElement {
    let message = &data.messages[ix];
    let member = &data.members[message.author];
    let hidden = mode.grouped && message.follows;
    let key = (mode.photos && !hidden).then(|| key(mode, Place::Thread, message.author));
    let face = if hidden {
        div().w(px(AVATAR)).flex_none().into_any_element()
    } else {
        avatar(member, key.clone(), cache)
    };
    placed_row(
        Place::Thread,
        ix,
        frame,
        key,
        placed,
        div()
            .flex()
            .gap(px(12.))
            .px(px(16.))
            .py(px(6.))
            .child(face)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(SharedString::from(member.name.clone())),
                            )
                            .child(div().text_color(rgb(0x6B6E76)).child(format!(
                                "{:02}:{:02}",
                                9 + ix / 60,
                                ix % 60
                            ))),
                    )
                    .child(SharedString::from(message.text.clone())),
            ),
    )
}

/// The avatar of a member: their photo from the cache, or their
/// initials (witness).
fn avatar(member: &Member, key: Option<SharedString>, cache: &Entity<PictureCache>) -> AnyElement {
    match key {
        Some(key) => img(ImageSource::Resource(Resource::Embedded(key)))
            .image_cache(cache)
            .flex_none()
            .size(px(AVATAR))
            .rounded_full()
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(AVATAR))
            .rounded_full()
            .bg(rgb(member.tint))
            .text_color(rgb(0xFFFFFF))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(SharedString::from(member.initials.clone()))
            .into_any_element(),
    }
}
