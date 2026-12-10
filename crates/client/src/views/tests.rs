//! What the views must no longer do, checked on their text: the
//! client has no rendering in tests.

/// R4: the server header no longer has the "Retirer" link; the channels
/// column only removes a server through its menu entry, and
/// "Retirer ce serveur" of the offline screen does not change.
#[test]
fn the_server_header_has_no_remove_link() {
    let channels = include_str!("channels.rs");
    assert!(!channels.contains("RemoveServer"));
    assert!(!channels.contains("\"remove-server\""));
    assert!(channels.contains("item.intent(server.id)"));
    let main_area = include_str!("main_area.rs");
    assert!(main_area.contains("Intent::RemoveServer(offline.server)"));
    assert!(main_area.contains("ServersLabel::RemoveThisServer"));
}

/// R2, R3: the buttons without action have no intent; the − and + of the
/// sliders are gone.
#[test]
fn buttons_without_action_send_nothing() {
    let call = include_str!("call.rs");
    let more = section(call, "\"call-more-options\"", "))");
    assert!(more.contains("None") && !more.contains("Intent"));
    let top_bar = include_str!("top_bar.rs");
    let avatar = section(top_bar, "fn my_avatar", "\n}");
    assert!(!avatar.contains("on_click") && !avatar.contains("Intent"));
    let slider = include_str!("slider.rs");
    assert!(!slider.contains("Nudge"));
    assert!(!slider.contains("\"−\""));
}

/// Text of `source` from `start` up to the first `end` that follows.
fn section<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let from = source.find(start).expect("start");
    let rest = &source[from..];
    &rest[..rest.find(end).expect("end")]
}
