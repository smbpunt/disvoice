//! F242: a window drawn over the image viewer takes the keys first: Esc
//! closes it before the viewer, and ← → do not reach the viewer.

use super::pictures::{pictures, thread, viewer};
use super::pins::SERVER;
use crate::app::intent::Intent;

#[test]
fn a_window_over_the_viewer_takes_esc_and_the_arrows_first() {
    let mut harness = thread();
    harness.intent(pictures(&harness)[0].open.clone());
    assert!(harness.view().viewer_takes_keys());
    harness.intent(Intent::RemoveServer(SERVER));
    let view = harness.view();
    assert!(view.modal.is_some() && view.image_viewer().is_some());
    assert!(!view.viewer_takes_keys(), "the window takes the arrows");
    harness.intent(Intent::Cancel);
    assert_eq!(harness.view().modal, None);
    assert!(viewer(&harness).is_some(), "the viewer stays");
    assert!(harness.view().viewer_takes_keys());
    harness.intent(Intent::Cancel);
    assert_eq!(viewer(&harness), None);
}
