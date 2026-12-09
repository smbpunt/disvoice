//! Curseurs (R6) : une barre continue avec sa poignée, qu'on clique ou
//! fait glisser, et la barre de niveau du micro qui accompagne le seuil.
//! La valeur sous le pointeur et la place de la poignée viennent de
//! `client-core` ; ici, seulement le dessin et la conversion d'unité.

use std::cell::Cell;
use std::rc::Rc;

use disvoice_client_core::app::{Intent, LevelView, Slider, SliderView, TrackPoint};
use gpui::{
    AppContext as _, Bounds, Context, DefiniteLength, Div, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Pixels, Point, Render, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, relative,
};

use super::widgets::caption;
use crate::intents::Intents;
use crate::theme::Theme;

/// Curseur (R6) : libellé et valeur, puis une barre continue avec sa
/// poignée, à la place que donne le modèle. Un clic ou un glisser sur la
/// barre transmet le point touché ; `client-core` en tire la valeur.
pub(crate) fn slider(view: &SliderView, id: &str, intents: &Intents, t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .child(
            div()
                .flex()
                .justify_between()
                .gap(t.space.md)
                .child(caption(view.label.to_uppercase(), t).min_w_0().truncate())
                .child(caption(view.value.clone(), t).flex_none()),
        )
        .child(track(view, id, intents, t))
}

/// Glisser en cours sur la barre d'un curseur : seul ce curseur suit le
/// pointeur. Rien n'est dessiné sous le pointeur.
#[derive(Clone, Copy)]
struct SliderDrag(Slider);

impl Render for SliderDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Zone saisissable du curseur : la barre et un demi-diamètre de poignée
/// de chaque côté, pour que la poignée entière se saisisse aux bornes.
/// Un appui transmet le point touché, puis chaque mouvement du glisser,
/// même hors de la barre ; le relâchement, sur la barre ou ailleurs,
/// termine le geste. Rien ne se redessine au repos.
fn track(view: &SliderView, id: &str, intents: &Intents, t: &Theme) -> Stateful<Div> {
    let slider = view.slider;
    // Rectangle de la barre, relevé quand elle se place à l'écran : les
    // points sont comptés depuis son bord gauche, pas depuis la zone.
    let placed: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::default();
    let send_at = {
        let (placed, intents) = (Rc::clone(&placed), intents.clone());
        move |position| {
            if let Some(point) = placed.get().and_then(|bar| track_point(position, bar)) {
                intents.send(Intent::Slide(slider, point));
            }
        }
    };
    let (pressed, dragged) = (send_at.clone(), send_at);
    let (released, released_out) = (intents.clone(), intents.clone());
    div()
        .id(SharedString::from(format!("{id}-track")))
        .px(t.size.slider_handle / 2.)
        .cursor_pointer()
        .child(bar(view.permille, &placed, t))
        .on_mouse_down(MouseButton::Left, move |event, _, _| {
            pressed(event.position)
        })
        .on_drag(SliderDrag(slider), |drag, _, _, cx| cx.new(|_| *drag))
        .on_drag_move::<SliderDrag>(move |event, _, cx| {
            if event.drag(cx).0 == slider {
                dragged(event.event.position);
            }
        })
        .on_mouse_up(MouseButton::Left, move |_, _, _| {
            released.send(Intent::ReleaseSlider(slider));
        })
        // Hors de la zone, seul un glisser en cours se termine ; le modèle
        // ignore le relâchement d'un curseur qui n'était pas tenu.
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
            if cx.has_active_drag() {
                released_out.send(Intent::ReleaseSlider(slider));
            }
        })
}

/// Dessin de la barre : la course, la part remplie jusqu'à la poignée,
/// la poignée ; `placed` reçoit le rectangle de la course.
fn bar(permille: u16, placed: &Rc<Cell<Option<Bounds<Pixels>>>>, t: &Theme) -> Div {
    let place = relative(f32::from(permille) / 1000.);
    let marker = {
        let placed = Rc::clone(placed);
        canvas(
            move |bounds, _, _| placed.set(Some(bounds)),
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    };
    let line = div()
        .relative()
        .w_full()
        .h(t.size.slider_track)
        .rounded_full()
        .bg(t.color.selected)
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .h_full()
                .w(place)
                .rounded_full()
                .bg(t.color.accent),
        );
    div()
        .relative()
        .flex()
        .items_center()
        .w_full()
        .h(t.size.slider_handle)
        .child(marker)
        .child(line)
        .child(handle(place, t))
}

/// Poignée, centrée sur sa place.
fn handle(place: DefiniteLength, t: &Theme) -> Div {
    div()
        .absolute()
        .top_0()
        .left(place)
        .ml(-(t.size.slider_handle / 2.))
        .size(t.size.slider_handle)
        .rounded_full()
        .border(t.size.border_thick)
        .border_color(t.color.raised)
        .bg(t.color.accent)
        .shadow(vec![t.shadow.card.clone()])
}

/// Conversion d'unité : position du pointeur dans la fenêtre en point
/// entier de la barre.
fn track_point(position: Point<Pixels>, bounds: Bounds<Pixels>) -> Option<TrackPoint> {
    let whole = |value: Pixels| f32::from(value).round();
    // Points entiers d'une fenêtre : tiennent dans un i32, la longueur
    // négative d'une barre écrasée devient 0 (refusée).
    TrackPoint::new(
        whole(position.x - bounds.origin.x) as i32,
        whole(bounds.size.width).max(0.) as u32,
    )
}

/// Niveau du micro en direct, avec le seuil marqué (F20).
pub(crate) fn meter(level: Option<&LevelView>, threshold: u16, t: &Theme) -> Div {
    let fraction = |permille: u16| relative(f32::from(permille) / 1000.);
    let fill = level.map(|level| {
        let color = if level.above_threshold {
            t.color.online
        } else {
            t.color.muted
        };
        div()
            .absolute()
            .top_0()
            .left_0()
            .h_full()
            .w(fraction(level.permille))
            .rounded(t.radius.xs)
            .bg(color)
    });
    // Même retrait que la barre du seuil : le repère est au droit de sa
    // poignée.
    div().px(t.size.slider_handle / 2.).child(
        div()
            .relative()
            .w_full()
            .h(t.size.meter)
            .rounded(t.radius.xs)
            .bg(t.color.selected)
            .children(fill)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .h_full()
                    .w(t.size.caret)
                    .left(fraction(threshold))
                    .bg(t.color.text),
            ),
    )
}

#[cfg(test)]
mod tests {
    use gpui::{point, px, size};

    use super::*;

    /// R6 : le point touché est compté depuis le bord gauche de la barre,
    /// en points entiers, même au-delà de ses bords.
    #[test]
    fn a_pointer_becomes_a_point_of_the_bar() {
        let bar = Bounds::new(point(px(100.), px(50.)), size(px(200.), px(16.)));
        let at = |x: f32| track_point(point(px(x), px(58.)), bar);
        assert_eq!(at(150.4), TrackPoint::new(50, 200));
        assert_eq!(at(100.), TrackPoint::new(0, 200));
        assert_eq!(at(320.), TrackPoint::new(220, 200));
        assert_eq!(at(60.), TrackPoint::new(-40, 200));
        let empty = Bounds::new(point(px(0.), px(0.)), size(px(0.), px(16.)));
        assert_eq!(track_point(point(px(5.), px(5.)), empty), None);
    }
}
