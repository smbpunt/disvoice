//! Keyboard actions and shortcuts.

use disvoice_client_core::app::{FormatButton, Intent};
use gpui::{Action, App, KeyBinding, actions};
use tokio::sync::mpsc::UnboundedSender;

actions!(
    disvoice,
    [
        Backspace,
        Delete,
        Left,
        Right,
        Up,
        Down,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        Paste,
        Cut,
        Copy,
        Submit,
        FocusNext,
        FocusPrevious,
        Cancel,
        Quit,
        Newline,
        SelectUp,
        SelectDown,
        FormatBold,
        FormatItalic,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
        DeleteWordLeft,
        DeleteWordRight,
        SelectHome,
        SelectEnd,
        TextStart,
        TextEnd,
        SelectTextStart,
        SelectTextEnd,
        DeleteToLineStart,
        Undo,
        Redo,
        NextWordStart,
        SelectNextWordStart,
        DeleteToNextWordStart,
    ]
);

/// Context of the main window, outside its fields too.
pub(crate) const ROOT: &str = "Root";

/// Context of the settings page: what is under it stays out of Tab (F572).
pub(crate) const SETTINGS_PAGE: &str = "SettingsPage";

/// Context of the administration page: Tab never leaves it (F575).
pub(crate) const ADMIN_PAGE: &str = "AdminPage";

/// Context of the card of a member: over the administration page, Tab stays
/// in it (F587).
pub(crate) const MEMBER_CARD: &str = "MemberCard";

/// Context of a question over the administration page: Tab stays in it.
pub(crate) const ADMIN_QUESTION: &str = "AdminQuestion";

/// Context of the dialog of the picture of the server, where Tab goes round
/// (F572).
pub(crate) const SERVER_PHOTO: &str = "ServerPhoto";

/// Context of the input fields.
pub(crate) const TEXT_INPUT: &str = "TextInput";

/// Contexts of a name changed in place (F568): a field whose Enter is read
/// where the key goes down, an action not saying whether it is held.
pub(crate) const INLINE_INPUT: &str = "TextInput InlineEdit";

/// The fields sent by the [`Submit`] action: all the others.
const SUBMITTED_BY_ACTION: &str = "TextInput && !InlineEdit";

/// Context added to the multi-line field (composer, F197):
/// its shortcuts change nothing for single-line fields.
pub(crate) const MULTILINE: &str = "Multiline";

/// Contexts of the multi-line field: those of any field, plus the
/// its own.
pub(crate) const MULTILINE_INPUT: &str = "TextInput Multiline";

/// Formatting button of a composer shortcut (F196),
/// applied through the same path as the toolbar.
pub(crate) fn format_button(action: &dyn Action) -> Option<FormatButton> {
    let any = action.as_any();
    if any.is::<FormatBold>() {
        Some(FormatButton::Bold)
    } else if any.is::<FormatItalic>() {
        Some(FormatButton::Italic)
    } else {
        None
    }
}

/// Application shortcuts; "Quit" quits for real, the voice left and every
/// server disconnected first (F356).
pub(crate) fn bind(intents: UnboundedSender<Intent>, cx: &mut App) {
    cx.bind_keys(bindings());
    cx.on_action(move |_: &Quit, cx| crate::desktop::quit(&intents, cx));
}

fn bindings() -> Vec<KeyBinding> {
    let input = Some(TEXT_INPUT);
    let multiline = Some(MULTILINE);
    let mut bindings = vec![
        KeyBinding::new("backspace", Backspace, input),
        KeyBinding::new("delete", Delete, input),
        KeyBinding::new("left", Left, input),
        KeyBinding::new("right", Right, input),
        KeyBinding::new("up", Up, input),
        KeyBinding::new("down", Down, input),
        KeyBinding::new("shift-left", SelectLeft, input),
        KeyBinding::new("shift-right", SelectRight, input),
        KeyBinding::new("secondary-a", SelectAll, input),
        KeyBinding::new("home", Home, input),
        KeyBinding::new("end", End, input),
        KeyBinding::new("secondary-v", Paste, input),
        KeyBinding::new("secondary-x", Cut, input),
        KeyBinding::new("secondary-c", Copy, input),
        KeyBinding::new("enter", Submit, Some(SUBMITTED_BY_ACTION)),
        KeyBinding::new("tab", FocusNext, input),
        KeyBinding::new("shift-tab", FocusPrevious, input),
        // Outside the fields: the text selected in the thread (F560).
        KeyBinding::new("secondary-c", Copy, Some(ROOT)),
        // Outside the fields: from video to video in the call view (F462).
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrevious, None),
        // Composer: Shift+Enter inserts a line break, Enter
        // sends (F197); multi-line selection; bold and
        // italic (F196).
        KeyBinding::new("shift-enter", Newline, multiline),
        KeyBinding::new("shift-up", SelectUp, multiline),
        KeyBinding::new("shift-down", SelectDown, multiline),
        KeyBinding::new("secondary-b", FormatBold, multiline),
        KeyBinding::new("secondary-i", FormatItalic, multiline),
        KeyBinding::new("escape", Cancel, None),
        KeyBinding::new("secondary-q", Quit, None),
        // Every field, every platform (F225).
        KeyBinding::new("shift-home", SelectHome, input),
        KeyBinding::new("shift-end", SelectEnd, input),
        KeyBinding::new("secondary-z", Undo, input),
    ];
    bindings.extend(platform_bindings());
    bindings
}

/// Keys of the system text fields of macOS (F225): Option by word,
/// Command by line and by text.
#[cfg(target_os = "macos")]
fn platform_bindings() -> Vec<KeyBinding> {
    let input = Some(TEXT_INPUT);
    vec![
        KeyBinding::new("alt-left", WordLeft, input),
        KeyBinding::new("alt-right", WordRight, input),
        KeyBinding::new("alt-shift-left", SelectWordLeft, input),
        KeyBinding::new("alt-shift-right", SelectWordRight, input),
        KeyBinding::new("alt-backspace", DeleteWordLeft, input),
        KeyBinding::new("alt-delete", DeleteWordRight, input),
        KeyBinding::new("cmd-left", Home, input),
        KeyBinding::new("cmd-right", End, input),
        KeyBinding::new("cmd-shift-left", SelectHome, input),
        KeyBinding::new("cmd-shift-right", SelectEnd, input),
        KeyBinding::new("cmd-up", TextStart, input),
        KeyBinding::new("cmd-down", TextEnd, input),
        KeyBinding::new("cmd-shift-up", SelectTextStart, input),
        KeyBinding::new("cmd-shift-down", SelectTextEnd, input),
        KeyBinding::new("cmd-backspace", DeleteToLineStart, input),
        KeyBinding::new("cmd-shift-z", Redo, input),
    ]
}

/// Keys of the system text fields of Windows (F225): Control by word
/// (rightwards, to the start of the next word) and, with Home and End, by
/// text.
#[cfg(not(target_os = "macos"))]
fn platform_bindings() -> Vec<KeyBinding> {
    let input = Some(TEXT_INPUT);
    vec![
        KeyBinding::new("ctrl-left", WordLeft, input),
        KeyBinding::new("ctrl-right", NextWordStart, input),
        KeyBinding::new("ctrl-shift-left", SelectWordLeft, input),
        KeyBinding::new("ctrl-shift-right", SelectNextWordStart, input),
        KeyBinding::new("ctrl-backspace", DeleteWordLeft, input),
        KeyBinding::new("ctrl-delete", DeleteToNextWordStart, input),
        KeyBinding::new("ctrl-home", TextStart, input),
        KeyBinding::new("ctrl-end", TextEnd, input),
        KeyBinding::new("ctrl-shift-home", SelectTextStart, input),
        KeyBinding::new("ctrl-shift-end", SelectTextEnd, input),
        KeyBinding::new("ctrl-y", Redo, input),
        KeyBinding::new("ctrl-shift-z", Redo, input),
    ]
}

#[cfg(test)]
mod tests {
    use gpui::{Action, KeyContext, Keymap, Keystroke};

    use super::*;

    /// Shortcut typed `keys` in an element with contexts `context`.
    fn binding(keys: &str, context: &str) -> Option<KeyBinding> {
        let keymap = Keymap::new(bindings());
        let typed = [Keystroke::parse(keys).expect("key")];
        let contexts = [KeyContext::parse(context).expect("context")];
        let (found, _) = keymap.bindings_for_input(&typed, &contexts);
        found.into_iter().next()
    }

    /// Name of the action triggered by `keys` in `context`.
    fn action(keys: &str, context: &str) -> Option<&'static str> {
        binding(keys, context).map(|binding| binding.action().name())
    }

    /// F196: ⌘B / Ctrl+B and ⌘I / Ctrl+I give the "Bold" and
    /// "Italic" button of the toolbar; no other key gives a button.
    #[test]
    fn shortcuts_give_the_buttons_of_the_toolbar() {
        let button = |keys| {
            binding(keys, MULTILINE_INPUT).and_then(|binding| format_button(binding.action()))
        };
        assert_eq!(button("secondary-b"), Some(FormatButton::Bold));
        assert_eq!(button("secondary-i"), Some(FormatButton::Italic));
        for keys in ["secondary-v", "shift-enter", "enter", "secondary-a"] {
            assert_eq!(button(keys), None, "{keys}");
        }
    }

    /// F197: in the composer, Enter sends and Shift+Enter inserts
    /// a line break; Shift+arrows select across several lines.
    /// F196: ⌘B / Ctrl+B and ⌘I / Ctrl+I bold and
    /// italicize there. Single-line fields have none of these shortcuts.
    #[test]
    fn the_multiline_field_has_its_own_keys() {
        assert_eq!(action("enter", MULTILINE_INPUT), Some(Submit.name()));
        assert_eq!(action("shift-enter", MULTILINE_INPUT), Some(Newline.name()));
        assert_eq!(action("shift-up", MULTILINE_INPUT), Some(SelectUp.name()));
        assert_eq!(
            action("shift-down", MULTILINE_INPUT),
            Some(SelectDown.name())
        );
        assert_eq!(
            action("secondary-b", MULTILINE_INPUT),
            Some(FormatBold.name())
        );
        assert_eq!(
            action("secondary-i", MULTILINE_INPUT),
            Some(FormatItalic.name())
        );
        assert_eq!(action("up", MULTILINE_INPUT), Some(Up.name()));
        assert_eq!(action("secondary-v", MULTILINE_INPUT), Some(Paste.name()));
        for keys in [
            "shift-enter",
            "shift-up",
            "shift-down",
            "secondary-b",
            "secondary-i",
        ] {
            assert_eq!(action(keys, TEXT_INPUT), None, "{keys}");
        }
        assert_eq!(action("enter", TEXT_INPUT), Some(Submit.name()));
    }

    /// F462: Tab goes on outside the fields, to the videos of the call view
    /// and their buttons; the fields keep theirs.
    #[test]
    fn tab_works_in_and_out_of_the_fields() {
        for context in [ROOT, TEXT_INPUT, MULTILINE_INPUT] {
            assert_eq!(action("tab", context), Some(FocusNext.name()));
            assert_eq!(action("shift-tab", context), Some(FocusPrevious.name()));
        }
    }

    /// F560: the copy also works on the window itself, and stays that of the
    /// fields in them.
    #[test]
    fn copy_works_in_and_out_of_the_fields() {
        for context in [ROOT, TEXT_INPUT, MULTILINE_INPUT] {
            assert_eq!(action("secondary-c", context), Some(Copy.name()));
        }
        assert_eq!(action("secondary-x", ROOT), None);
    }

    /// Typed `keys` give `expected` in every field, one line or several.
    fn everywhere(table: &[(&str, &'static str)]) {
        for (keys, expected) in table {
            for context in [TEXT_INPUT, MULTILINE_INPUT] {
                assert_eq!(
                    action(keys, context),
                    Some(*expected),
                    "{keys} in {context}"
                );
            }
        }
    }

    /// F225: keys of every platform, in every field.
    #[test]
    fn editing_keys_hold_in_every_field() {
        everywhere(&[
            ("shift-home", SelectHome.name()),
            ("shift-end", SelectEnd.name()),
            ("secondary-z", Undo.name()),
            // Unchanged (S6, F197): Home and End on the written line,
            // arrows, Enter, Escape.
            ("home", Home.name()),
            ("end", End.name()),
            ("up", Up.name()),
            ("down", Down.name()),
            ("enter", Submit.name()),
            ("escape", Cancel.name()),
            ("backspace", Backspace.name()),
            ("delete", Delete.name()),
        ]);
    }

    /// F225, macOS: Option by word, Command by line and by text.
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_keys() {
        everywhere(&[
            ("alt-left", WordLeft.name()),
            ("alt-right", WordRight.name()),
            ("alt-shift-left", SelectWordLeft.name()),
            ("alt-shift-right", SelectWordRight.name()),
            ("alt-backspace", DeleteWordLeft.name()),
            ("alt-delete", DeleteWordRight.name()),
            ("cmd-left", Home.name()),
            ("cmd-right", End.name()),
            ("cmd-shift-left", SelectHome.name()),
            ("cmd-shift-right", SelectEnd.name()),
            ("cmd-up", TextStart.name()),
            ("cmd-down", TextEnd.name()),
            ("cmd-shift-up", SelectTextStart.name()),
            ("cmd-shift-down", SelectTextEnd.name()),
            ("cmd-backspace", DeleteToLineStart.name()),
            ("cmd-z", Undo.name()),
            ("cmd-shift-z", Redo.name()),
        ]);
        // Control is not the word key on macOS.
        assert_eq!(action("ctrl-left", TEXT_INPUT), None);
        assert_eq!(action("ctrl-y", TEXT_INPUT), None);
    }

    /// F225, Windows: Control by word and, with Home and End, by text.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn windows_keys() {
        everywhere(&[
            ("ctrl-left", WordLeft.name()),
            ("ctrl-right", NextWordStart.name()),
            ("ctrl-shift-left", SelectWordLeft.name()),
            ("ctrl-shift-right", SelectNextWordStart.name()),
            ("ctrl-backspace", DeleteWordLeft.name()),
            ("ctrl-delete", DeleteToNextWordStart.name()),
            ("ctrl-home", TextStart.name()),
            ("ctrl-end", TextEnd.name()),
            ("ctrl-shift-home", SelectTextStart.name()),
            ("ctrl-shift-end", SelectTextEnd.name()),
            ("ctrl-z", Undo.name()),
            ("ctrl-y", Redo.name()),
            ("ctrl-shift-z", Redo.name()),
        ]);
        assert_eq!(action("alt-left", TEXT_INPUT), None);
    }
}
