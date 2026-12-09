//! Ce que les vues ne doivent plus faire, vérifié sur leur texte : le
//! client n'a pas de rendu en test.

/// R4 : l'en-tête du serveur n'a plus le lien « Retirer » ; la colonne
/// des salons ne retire un serveur que par l'entrée de son menu, et
/// « Retirer ce serveur » de l'écran hors ligne ne change pas.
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

/// R2, R3 : les boutons sans action n'ont pas d'intent ; − et + des
/// curseurs ont disparu.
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

/// Texte de `source` de `start` jusqu'à la première `end` qui suit.
fn section<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let from = source.find(start).expect("début");
    let rest = &source[from..];
    &rest[..rest.find(end).expect("fin")]
}
