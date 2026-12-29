//! Where the title bar drawn by the client is: the row that moves the window and
//! its buttons (F228). Under Windows the system asks GPUI for them at each
//! press, and GPUI only knows those written in its last frame: a frame that
//! takes back the cached drawing of the root loses them. So the root records
//! them ([`TitleZones::marker`]) and the shell, never cached, writes them again
//! in every frame ([`TitleZones::renew`]), without drawing the root (F556). The
//! menus read them too: the press that closes one still reaches the title bar.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, Hitbox, HitboxBehavior, IntoElement, MouseButton, MouseDownEvent, Styled as _, Window,
    WindowControlArea, canvas,
};

/// The zones of the last drawing of the root, which fills them; the shell and
/// the menus read them.
#[derive(Clone, Default)]
pub(crate) struct TitleZones(Rc<RefCell<Vec<(WindowControlArea, Hitbox)>>>);

impl TitleZones {
    /// Forgets them: the root is drawn again.
    pub(crate) fn clear(&self) {
        self.0.borrow_mut().clear();
    }

    /// Records its parent as a zone of the title bar. It must come before the
    /// other children: those that block the mouse are then not in the zone.
    // Elsewhere, the system draws the title bar.
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    pub(super) fn marker(&self, area: WindowControlArea) -> impl IntoElement + use<> {
        let zones = self.clone();
        canvas(
            move |bounds, window, _| {
                let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
                zones.0.borrow_mut().push((area, hitbox));
            },
            |_, (), _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// Tells the window its zones, in each frame. GPUI keeps the identifiers of
    /// the zones along with the cached drawing.
    pub(crate) fn renew(&self) -> impl IntoElement + use<> {
        let zones = self.clone();
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                for (area, hitbox) in zones.0.borrow().iter() {
                    window.insert_window_control_hitbox(*area, hitbox.clone());
                }
            },
        )
        .absolute()
    }

    /// For the press outside a menu, which closes it: stopped before what is
    /// under it, except on the title bar ([`goes_on`]).
    pub(super) fn press_outside(&self, event: &MouseDownEvent, window: &Window, cx: &mut App) {
        if !goes_on(event.button, self.pressed(window)) {
            cx.stop_propagation();
        }
    }

    /// The zone under the pointer, if nothing clickable is over it.
    fn pressed(&self, window: &Window) -> Option<WindowControlArea> {
        let zones = self.0.borrow();
        let mut zones = zones.iter();
        let zone = zones.find(|(_, hitbox)| hitbox.is_hovered(window));
        zone.map(|(area, _)| *area)
    }
}

/// Does the press that closes a menu also do what it does without the menu
/// (F306, F556)? A left one only on the title bar: elsewhere, it closes the menu
/// and nothing else.
fn goes_on(button: MouseButton, zone: Option<WindowControlArea>) -> bool {
    button != MouseButton::Left || zone.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F306, F556: with a menu open, one press is enough on each button of the
    /// window and on the bar that moves it; anywhere else, it only closes the
    /// menu.
    #[test]
    fn a_press_goes_on_only_on_the_title_bar() {
        for zone in [
            WindowControlArea::Min,
            WindowControlArea::Max,
            WindowControlArea::Close,
            WindowControlArea::Drag,
        ] {
            assert!(goes_on(MouseButton::Left, Some(zone)));
        }
        assert!(!goes_on(MouseButton::Left, None));
        assert!(goes_on(MouseButton::Right, None));
    }
}
