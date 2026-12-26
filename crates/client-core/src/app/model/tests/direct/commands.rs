//! Commands of the chat in a conversation (F516): refused, never published.

use super::{BOB_PLACE, listed, open, with_bob};
use crate::app::intent::{Field, Intent};
use crate::app::view::ComposerView;

#[test]
fn a_command_does_not_leave_from_a_conversation() {
    let mut harness = listed(vec![with_bob(2_000, false)]);
    open(&mut harness, BOB_PLACE);
    let composer = |harness: &super::super::Harness| -> ComposerView {
        harness.server_view().chat().cloned().unwrap().composer
    };
    harness.intent(Intent::Edit(Field::Composer, "!".to_owned()));
    assert!(composer(&harness).suggestions.is_empty());
    harness.intent(Intent::Edit(Field::Composer, "!skip".to_owned()));
    assert!(harness.intent(Intent::Submit(Field::Composer)).is_empty());
    assert_eq!(composer(&harness).draft.text, "!skip");
    let why = "Les commandes de lecture s'écrivent dans un canal, pas dans un message privé";
    assert_eq!(composer(&harness).error.as_deref(), Some(why));
}
