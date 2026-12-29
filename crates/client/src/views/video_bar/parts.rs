//! Buttons of the bar under the video (F528), and the text under the pointer.
//! In the call view it is an ordinary tooltip, which opens under the pointer,
//! away from the video. In the windows of the player, where the bar is at the
//! very bottom, it would open over the video, which hides it: it is written in
//! the bar, in the place of the title.

use std::rc::Rc;

use disvoice_client_core::app::{Intent, PlaybackControlsView, SpeedView, VideoBar, ViewerMove};
use gpui::{
    App, Div, InteractiveElement as _, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Svg, div, svg,
};

use super::super::controls::by_tab;
use super::super::watch_notice;
use super::super::widgets::clickable;
use super::Drawing;
use crate::theme::Theme;
use crate::tooltip::Tooltip;
use crate::{icons, playback_icons};

/// What the pointer can be on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum Part {
    /// Title and line.
    Texts,
    /// Pause, or play again.
    Toggle,
    Next,
    Speeds,
    Queue,
    Progress,
    /// "Watch", "Join again"…
    Main,
    /// To another window.
    Move(ViewerMove),
    /// "Stop watching".
    Stop,
}

impl Part {
    fn id(self) -> SharedString {
        format!("video-{self:?}").into()
    }
}

/// What is read with the pointer on it; `None` if the bar does not have it, or
/// if it already says it all.
pub(in super::super) fn text_of(bar: VideoBar, part: Part) -> Option<String> {
    let (banner, watch) = (bar.banner, bar.watch);
    let controls = banner.controls.as_ref();
    match part {
        Part::Texts => Some(bar.whole()),
        Part::Toggle => controls.map(|controls| controls.toggle.0.clone()),
        Part::Next => controls.map(|controls| controls.next.0.clone()),
        Part::Speeds => controls?.speeds.first().map(|speed| speed.hint.clone()),
        Part::Queue => banner.queue.as_ref().map(|queue| match &queue.count {
            Some(count) => format!("{} \u{b7} {count}", queue.label),
            None => queue.label.clone(),
        }),
        Part::Progress => {
            let progress = banner.progress.as_ref();
            progress.map(|progress| progress.slider.label.clone())
        }
        Part::Main => {
            let main = watch.main.as_ref()?;
            // Greyed, it says why.
            let why = watch.note.clone().filter(|_| main.intent.is_none());
            why.or_else(|| watch.advice.clone())
        }
        Part::Move(goes) => {
            let mut moves = watch.moves.iter();
            let found = moves.find(|one| one.goes == goes);
            found.map(|one| one.label.clone())
        }
        Part::Stop => watch.stop.as_ref().map(|stop| stop.label.clone()),
    }
}

/// The part under the pointer, once it came on `part` or left it: coming on
/// the next one can be told before leaving the one before.
pub(in super::super) fn hover(under: Option<Part>, part: Part, on: bool) -> Option<Part> {
    if on {
        Some(part)
    } else {
        under.filter(|under| *under != part)
    }
}

/// Tells the window that the pointer came on a part, or left it.
type Tell = Rc<dyn Fn(Part, bool, &mut App)>;

/// Where the text under the pointer is read.
pub(in super::super) enum Hints {
    /// In a tooltip.
    Floating,
    /// In the bar.
    Written {
        /// The part under the pointer.
        under: Option<Part>,
        /// Told when it changes.
        tell: Tell,
    },
}

impl Hints {
    /// What is written now in the place of the title.
    pub(super) fn written(&self, bar: VideoBar) -> Option<String> {
        match self {
            Self::Floating => None,
            Self::Written { under, .. } => under.and_then(|part| text_of(bar, part)),
        }
    }

    pub(super) fn on(&self, drawn: Stateful<Div>, part: Part, bar: VideoBar) -> Stateful<Div> {
        match (self, text_of(bar, part)) {
            (_, None) => drawn,
            (Self::Floating, Some(text)) => drawn.tooltip(Tooltip::text(text)),
            (Self::Written { tell, .. }, Some(_)) => {
                let (came, left) = (Rc::clone(tell), Rc::clone(tell));
                // Each move says it is there: after a way out GPUI did not see,
                // `on_hover` would not say it comes back.
                drawn
                    .on_mouse_move(move |_, _, cx| came(part, true, cx))
                    .on_hover(move |on, _, cx| {
                        if !on {
                            left(part, false, cx);
                        }
                    })
            }
        }
    }
}

/// What holds for everyone: pause, next, speeds, for whoever controls the
/// video, then its queue.
pub(super) fn shared(d: Drawing) -> Div {
    let controls = d.bar.banner.controls.as_ref();
    let queue = d.bar.banner.queue.as_ref().map(|queue| {
        let drawn = icon_button(Part::Queue, playback_icons::QUEUE, &queue.intent, d);
        let ground = &d.ctx.theme.color;
        if queue.open {
            drawn.bg(ground.selected)
        } else {
            drawn
        }
    });
    group(d)
        .children(controls.map(|controls| orders(controls, d)))
        .children(queue)
}

fn orders(controls: &PlaybackControlsView, d: Drawing) -> Div {
    let toggle = if controls.paused {
        playback_icons::PLAY
    } else {
        playback_icons::PAUSE
    };
    group(d)
        .child(icon_button(Part::Toggle, toggle, &controls.toggle.1, d))
        .child(icon_button(
            Part::Next,
            playback_icons::NEXT,
            &controls.next.1,
            d,
        ))
        .child(speeds(&controls.speeds, d))
}

/// What is for me alone: to another window (F535), then, at the very right, to
/// watch no more.
pub(super) fn mine(d: Drawing) -> Div {
    let moves = d.bar.watch.moves.iter().map(|one| {
        let icon = playback_icons::watch_move(one.goes);
        icon_button(Part::Move(one.goes), icon, &one.intent(), d)
    });
    let stop = d.bar.watch.stop.as_ref();
    let stop = stop.and_then(|stop| stop.intent.as_ref());
    group(d)
        .children(moves)
        .children(stop.map(|intent| icon_button(Part::Stop, icons::STOP_WATCHING, intent, d)))
}

/// "Watch", "Join again", "Bring back"…; greyed, it does nothing and the
/// keyboard goes past it.
pub(super) fn main(d: Drawing) -> Option<Stateful<Div>> {
    let t = d.ctx.theme;
    let c = &t.color;
    let view = d.bar.watch.main.as_ref()?;
    let watch = d.bar.offers().then(|| {
        let icon = svg().path(playback_icons::PLAY).size(t.size.icon_sm);
        icon.flex_none().text_color(c.on_solid)
    });
    let base = div()
        .id(Part::Main.id())
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.sm)
        .h(d.sizes.main)
        .px(t.space.lg)
        .rounded(t.radius.sm)
        .border(t.size.border)
        .border_color(c.solid)
        .bg(c.solid)
        .text_color(c.on_solid)
        .text_size(t.text.sm)
        .font_weight(t.weight.semibold)
        .children(watch)
        .child(SharedString::from(view.label.clone()));
    let button = match view.intent.clone() {
        Some(intent) => {
            let on_click = d.ctx.intents.on_click_here(intent);
            by_tab(clickable(base, Some(on_click), t), t)
        }
        None => base.opacity(t.opacity.disabled),
    };
    Some(d.hints.on(button, Part::Main, d.bar))
}

/// Help for a component that is missing or does not start (F538).
pub(super) fn help(d: Drawing) -> Option<Stateful<Div>> {
    let help = d.bar.watch.help.as_ref()?;
    Some(watch_notice::page_link("video-help", help, d.ctx).flex_none())
}

/// The speeds, side by side in one frame: a list that opens could cover the
/// player (F533).
fn speeds(views: &[SpeedView], d: Drawing) -> Stateful<Div> {
    let t = d.ctx.theme;
    let each = views.iter().enumerate();
    let each = each.map(|(rank, view)| speed(("video-speed", rank), view, d));
    let frame = div()
        .id(Part::Speeds.id())
        .flex()
        .flex_none()
        .items_center()
        .h(d.sizes.button)
        .p(t.size.border)
        .rounded(t.radius.sm)
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .children(each);
    d.hints.on(frame, Part::Speeds, d.bar)
}

fn speed(id: (&'static str, usize), view: &SpeedView, d: Drawing) -> Stateful<Div> {
    let t = d.ctx.theme;
    let c = &t.color;
    let (ground, ink) = if view.chosen {
        (c.solid, c.on_solid)
    } else {
        (c.transparent, c.text)
    };
    let base = div()
        .id(id)
        .flex()
        .items_center()
        .h_full()
        .px(d.sizes.speed)
        .rounded(t.radius.sm)
        // Room for the frame of the keyboard.
        .border(t.size.border)
        .border_color(c.transparent)
        .bg(ground)
        .text_color(ink)
        .text_size(t.text.caption)
        .font_weight(t.weight.semibold)
        .child(SharedString::from(view.label.clone()));
    let on_click = d.ctx.intents.on_click_here(view.intent.clone());
    by_tab(clickable(base, Some(on_click), t), t)
}

fn group(d: Drawing) -> Div {
    div().flex().flex_none().items_center().gap(d.sizes.gap)
}

/// Button reduced to its icon; its text is under the pointer.
fn icon_button(part: Part, icon: &'static str, intent: &Intent, d: Drawing) -> Stateful<Div> {
    let t = d.ctx.theme;
    let base = div()
        .id(part.id())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(d.sizes.button)
        .rounded(t.radius.sm)
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .bg(t.color.field)
        .child(pictured(icon, t));
    let on_click = d.ctx.intents.on_click_here(intent.clone());
    let button = by_tab(clickable(base, Some(on_click), t), t);
    d.hints.on(button, part, d.bar)
}

fn pictured(icon: &'static str, t: &Theme) -> Svg {
    svg()
        .path(icon)
        .size(t.size.icon)
        .flex_none()
        .text_color(t.color.text)
}
