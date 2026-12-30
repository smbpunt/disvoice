//! Which actions a message permits, and their labels (F226, F227).

use super::MessageAction::{CopyText, Delete, Edit, Pin, React, RemovePreview, Reply, Unpin};
use super::*;

fn standing(online: bool, own: bool, admin: bool, pinned: bool) -> Standing {
    Standing {
        online,
        own,
        authority: if admin {
            Authority::Admin
        } else {
            Authority::Member
        },
        entry: Entry::Open,
        pin: if pinned {
            PinState::Pinned
        } else {
            PinState::Unpinned
        },
        preview: false,
    }
}

/// F33, F206, F211, F227: a member edits and deletes only their own
/// messages, and never pins.
#[test]
fn a_member_acts_on_their_own_messages_only() {
    assert_eq!(
        permitted(standing(true, true, false, false)),
        [React, Reply, Edit, CopyText, Delete]
    );
    assert_eq!(
        permitted(standing(true, false, false, false)),
        [React, Reply, CopyText]
    );
    assert_eq!(
        permitted(standing(true, false, false, true)),
        [React, Reply, CopyText],
        "a pinned message gives a member nothing more"
    );
}

/// F34, F217: an admin deletes and pins any message, and edits only
/// their own; a pinned message offers "Unpin" instead.
#[test]
fn an_admin_pins_and_deletes_any_message() {
    assert_eq!(
        permitted(standing(true, false, true, false)),
        [React, Reply, Pin, CopyText, Delete]
    );
    assert_eq!(
        permitted(standing(true, false, true, true)),
        [React, Reply, Unpin, CopyText, Delete]
    );
    assert_eq!(
        permitted(standing(true, true, true, false)),
        [React, Reply, Edit, Pin, CopyText, Delete]
    );
}

/// F316, F326: in a conversation, a participant, admin or member,
/// pins any message and deletes only their own.
#[test]
fn a_participant_pins_and_deletes_only_their_own() {
    use disvoice_protocol::Role;
    for role in [Role::Member, Role::Admin] {
        let direct = |own, pinned| Standing {
            authority: Authority::Participant,
            ..standing(true, own, role == Role::Admin, pinned)
        };
        assert_eq!(
            permitted(direct(false, false)),
            [React, Reply, Pin, CopyText],
            "{role:?}"
        );
        assert_eq!(
            permitted(direct(false, true)),
            [React, Reply, Unpin, CopyText]
        );
        assert_eq!(
            permitted(direct(true, false)),
            [React, Reply, Edit, Pin, CopyText, Delete]
        );
    }
}

/// F332, F336, F339: where the composer is replaced, nothing adds to the
/// place: no reaction, reply, edit nor pin; unpinning, copying and
/// deleting my message stay.
#[test]
fn a_replaced_composer_leaves_only_what_removes() {
    let user = disvoice_protocol::UserId::new(2).unwrap();
    for entry in [
        Entry::Blocked(user),
        Entry::ReadOnly(user),
        Entry::Refused(user),
    ] {
        let closed = |own, pinned| Standing {
            authority: Authority::Participant,
            entry,
            ..standing(true, own, false, pinned)
        };
        assert_eq!(permitted(closed(false, false)), [CopyText]);
        assert_eq!(permitted(closed(false, true)), [Unpin, CopyText]);
        assert_eq!(permitted(closed(true, false)), [CopyText, Delete]);
    }
}

/// F206, F211: offline, reacting and replying are gone; the rest stays
/// as before (the server judges when the connection is back).
#[test]
fn offline_drops_react_and_reply() {
    assert_eq!(
        permitted(standing(false, true, false, false)),
        [Edit, CopyText, Delete]
    );
    assert_eq!(
        permitted(standing(false, false, true, true)),
        [Unpin, CopyText, Delete]
    );
    assert_eq!(permitted(standing(false, false, false, false)), [CopyText]);
}

/// F226: the bar holds the actions of the menu that come first (React,
/// Reply, Edit), in the same order; what takes two
/// presses is set apart.
#[test]
fn bar_actions_lead_the_menu_and_what_goes_is_set_apart() {
    let all = [
        React,
        Reply,
        Edit,
        Pin,
        Unpin,
        CopyText,
        RemovePreview,
        Delete,
    ];
    let bar: Vec<_> = all.into_iter().filter(|a| a.in_bar()).collect();
    assert_eq!(bar, [React, Reply, Edit]);
    let apart: Vec<_> = all.into_iter().filter(|a| a.is_destructive()).collect();
    assert_eq!(apart, [RemovePreview, Delete]);
    for flags in 0..32_u8 {
        let base = standing(
            flags & 1 != 0,
            flags & 2 != 0,
            flags & 4 != 0,
            flags & 8 != 0,
        );
        let preview = flags & 16 != 0;
        let actions = permitted(Standing { preview, ..base });
        let leading = actions.iter().take_while(|a| a.in_bar()).count();
        let in_bar = actions.iter().filter(|a| a.in_bar()).count();
        assert_eq!(leading, in_bar, "{actions:?}");
        assert!(actions.contains(&CopyText), "{actions:?}");
        assert!(
            actions.last().is_some_and(|a| a.is_destructive())
                || !actions.iter().any(|a| a.is_destructive()),
            "{actions:?}"
        );
    }
}

/// F226, F227: every action has its French and English label.
#[test]
fn labels_in_french_and_english() {
    let expected = [
        (React, "Réagir", "React"),
        (Reply, "Répondre", "Reply"),
        (Edit, "Modifier", "Edit"),
        (Pin, "Épingler", "Pin"),
        (Unpin, "Désépingler", "Unpin"),
        (CopyText, "Copier le texte", "Copy text"),
        (RemovePreview, "Retirer l'aperçu", "Remove the preview"),
        (Delete, "Supprimer", "Delete"),
    ];
    for (action, fr, en) in expected {
        assert_eq!(label(action, Lang::Fr), fr);
        assert_eq!(label(action, Lang::En), en);
    }
}
