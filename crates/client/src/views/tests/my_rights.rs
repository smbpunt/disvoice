//! What a missing right changes on screen, checked on the text of the views (the
//! client has no rendering in tests).

use super::section;

/// F605: one may react without writing: the emoji picker opens above the reason
/// that replaces the composer, as above the composer.
#[test]
fn the_emoji_picker_opens_without_the_composer() {
    let composer = include_str!("../composer.rs");
    let render = section(composer, "pub(crate) fn render(", "\n}");
    let replaced = section(render, "Some(closed) =>", "None =>");
    for part in [
        ".relative()",
        "closed_entry(closed",
        ".children(picker(chat",
    ] {
        assert!(replaced.contains(part), "{part}");
    }
    let open = section(composer, "fn open_entry(", "\n}");
    assert!(open.contains(".children(picker(chat"));
}

/// F605: where I only listen, the microphone is greyed and inactive, not on the
/// red ground of a cut.
#[test]
fn the_microphone_is_greyed_where_i_only_listen() {
    let buttons = section(include_str!("../controls.rs"), "fn mute_buttons(", "\n}");
    for part in [
        "controls.mic_lock == Some(MicLock::ListenOnly)",
        "controls.mic_muted && !listens",
        "controls.mic_lock.is_none().then_some(Intent::ToggleMic)",
        ".when(listens, |mic| mic.opacity(t.opacity.disabled))",
    ] {
        assert!(buttons.contains(part), "{part}");
    }
}
