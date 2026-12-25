//! Where each panel that scrolls is. GPUI forgets the offset of an element
//! it does not draw once: under the settings page, the panels are not
//! drawn, and must be found again where they were. The rule stays that of
//! GPUI between the draws of the panels: one that a draw leaves out starts
//! again from its top.

use std::cell::RefCell;

use disvoice_client_core::app::Retention;
use gpui::ScrollHandle;

/// Scroll handles of the panels, by element identifier.
#[derive(Default)]
pub(crate) struct Scrolls(RefCell<Retention<&'static str, ScrollHandle>>);

impl Scrolls {
    /// A draw of the panels begins.
    pub(crate) fn begin_draw(&self) {
        self.0.borrow_mut().begin_frame();
    }

    /// Handle of the panel `id`, drawn now.
    pub(crate) fn of(&self, id: &'static str) -> ScrollHandle {
        let mut scrolls = self.0.borrow_mut();
        if let Some(scroll) = scrolls.touch(&id) {
            return scroll.clone();
        }
        let scroll = ScrollHandle::new();
        scrolls.insert(id, scroll.clone());
        scroll
    }
}
