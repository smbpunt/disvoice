//! The root drawn without a screen ([`harness`]).

mod harness;
mod panels;
mod voice;

use disvoice_client_core::app::{MeasureCase, MessageId};
use gpui::{ListOffset, TestAppContext, px};

use self::harness::{Drawn, decoded};
use super::*;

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
    let members =
        |drawn: &mut Drawn<'_>| drawn.panel(PanelKind::Side, |side, _| side.scrolls.of("members"));
    let offset = |drawn: &mut Drawn<'_>| members(drawn).offset().y;
    assert_eq!(offset(&mut drawn), px(0.));
    let over = members(&mut drawn).bounds().center();
    drawn.wheel(over, -90.);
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
        root.shared.chat_list.state().scroll_to(ListOffset {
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
            let list = root.shared.chat_list.state();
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
