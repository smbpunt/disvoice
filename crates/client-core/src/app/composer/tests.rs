//! Tests du brouillon : envoi, limite, modification, mentions.

use super::*;

fn id(value: u64) -> MessageId {
    MessageId::new(value).unwrap()
}

#[test]
fn plain_text_up_to_2000_chars_is_sent_then_cleared() {
    let mut revisions = Revisions::default();
    let mut composer = Composer::default();
    composer.edited("   ".to_owned());
    assert_eq!(composer.take(&mut revisions), None);
    assert_eq!(composer.error(), None);
    composer.edited("é".repeat(MAX_MESSAGE_CHARS));
    let Some(Outgoing::New(body)) = composer.take(&mut revisions) else {
        panic!("message attendu");
    };
    assert_eq!(body.as_str().chars().count(), MAX_MESSAGE_CHARS);
    assert_eq!(composer.draft().text(), "");
}

#[test]
fn too_long_draft_is_kept_with_an_error() {
    let mut revisions = Revisions::default();
    let mut composer = Composer::default();
    composer.edited("a".repeat(MAX_MESSAGE_CHARS + 1));
    assert_eq!(composer.take(&mut revisions), None);
    assert!(composer.error().unwrap().contains("2000"));
    assert_eq!(composer.chars(), MAX_MESSAGE_CHARS + 1);
}

/// F188 : l'erreur est gardée telle quelle et écrite dans la langue
/// affichée.
#[test]
fn the_error_follows_the_language() {
    let mut revisions = Revisions::default();
    let mut composer = Composer::default();
    composer.edited("a".repeat(MAX_MESSAGE_CHARS + 1));
    assert_eq!(composer.take(&mut revisions), None);
    assert_eq!(
        composer.error_in(Lang::En).as_deref(),
        Some("Message too long: 2000 characters at most")
    );
    assert!(composer.error_in(Lang::Fr).unwrap().contains("2000"));
}

#[test]
fn editing_sends_the_new_text_for_that_message() {
    let mut revisions = Revisions::default();
    let mut composer = Composer::default();
    composer.start_edit(id(7), "avant", &mut revisions);
    assert_eq!(composer.draft().text(), "avant");
    composer.edited("après".to_owned());
    let outgoing = composer.take(&mut revisions).unwrap();
    assert_eq!(
        outgoing,
        Outgoing::Edit(id(7), MessageBody::new("après").unwrap())
    );
    assert_eq!(composer.editing(), None);
    composer.edited("brouillon".to_owned());
    composer.start_edit(id(8), "x", &mut revisions);
    assert!(composer.cancel_edit(&mut revisions));
    assert!(!composer.cancel_edit(&mut revisions));
    assert_eq!(composer.draft().text(), "brouillon");
    composer.start_edit(id(8), "x", &mut revisions);
    assert!(composer.take(&mut revisions).is_some());
    assert_eq!(composer.draft().text(), "brouillon");
}

#[test]
fn drafts_are_parked_per_channel() {
    let mut revisions = Revisions::default();
    let mut composer = Composer::default();
    composer.edited("pour #a".to_owned());
    composer.start_edit(id(3), "x", &mut revisions);
    assert_eq!(composer.park(&mut revisions), "pour #a");
    assert_eq!((composer.draft().text(), composer.editing()), ("", None));
    composer.unpark("pour #b", &mut revisions);
    assert_eq!(composer.draft().text(), "pour #b");
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

/// F113 : un brouillon réécrit par le modèle (message à modifier,
/// modification abandonnée, brouillon d'un autre canal) n'ouvre pas la
/// liste : Entrée envoie au lieu de compléter.
#[test]
fn a_rewritten_draft_keeps_the_list_closed() {
    let mut revisions = Revisions::default();
    let candidates = names(&["bob", "bobby"]);
    let mut composer = Composer::default();
    composer.start_edit(id(4), "salut @bob", &mut revisions);
    assert_eq!(composer.proposed(&candidates), None);
    assert!(!composer.accept(None, &candidates, &mut revisions));
    composer.edited("salut @bo".to_owned());
    assert!(composer.proposed(&candidates).is_some());
    composer.cancel_edit(&mut revisions);
    composer.edited("@b".to_owned());
    assert_eq!(composer.park(&mut revisions), "@b");
    composer.unpark("@b", &mut revisions);
    assert_eq!(composer.proposed(&candidates), None);
    assert!(!composer.mentioning());
}

/// F113 : la mention complétée est celle devant le curseur, et le
/// curseur passe après elle ; curseur en début de texte, rien à
/// compléter.
#[test]
fn the_mention_at_the_caret_is_completed() {
    let mut revisions = Revisions::default();
    let candidates = names(&["bob", "carol"]);
    let mut composer = Composer::default();
    composer.edited("@bo et @carol".to_owned());
    composer.moved(0);
    assert_eq!(composer.proposed(&candidates), None);
    composer.moved(3);
    assert!(composer.accept(None, &candidates, &mut revisions));
    assert_eq!(composer.draft().text(), "@bob et @carol");
    assert_eq!(&composer.draft().text()[composer.caret()..], "et @carol");
    // Curseur signalé hors d'un caractère : fin du texte.
    composer.edited("é".to_owned());
    composer.moved(1);
    assert_eq!(composer.caret(), 2);
}

#[test]
fn failed_send_restores_an_empty_draft() {
    let mut revisions = Revisions::default();
    let mut composer = Composer::default();
    let body = MessageBody::new("perdu ?").unwrap();
    composer.restore(&body, &mut revisions);
    assert_eq!(composer.draft().text(), "perdu ?");
    composer.edited("autre".to_owned());
    composer.restore(&body, &mut revisions);
    assert_eq!(composer.draft().text(), "autre");
}

/// F113 dans la zone à plusieurs lignes (F197) : un `@` en début de
/// ligne propose les pseudos, la complétion garde les sauts de ligne.
#[test]
fn a_mention_after_a_line_break_is_completed() {
    let mut revisions = Revisions::default();
    let candidates = names(&["bob", "carol"]);
    let mut composer = Composer::default();
    composer.edited("salut\n@ca\nfin".to_owned());
    composer.moved("salut\n@ca".len());
    let proposed = composer.proposed(&candidates).expect("liste ouverte");
    assert_eq!(proposed.names, ["carol"]);
    assert!(composer.accept(None, &candidates, &mut revisions));
    assert_eq!(composer.draft().text(), "salut\n@carol\nfin");
}

/// Message modifié écrit avec `\r\n` : le brouillon est celui que montre
/// le champ, et un bouton sur la sélection du champ tombe au bon endroit.
#[test]
fn an_edited_message_with_carriage_returns_is_cleaned() {
    let mut revisions = Revisions::default();
    let mut composer = Composer::default();
    composer.start_edit(id(1), "un\r\ndeux\u{7}", &mut revisions);
    assert_eq!(composer.draft().text(), "un\ndeux");
    composer.format(FormatButton::Bold, 3..7, &mut revisions);
    assert_eq!(composer.draft().text(), "un\n**deux**");
    assert_eq!((composer.anchor(), composer.caret()), (Some(5), 9));
}

/// F225: a toolbar button, a completion and an emoji are undoable in the
/// field; sending, editing a message, a channel change and a restored
/// draft start its history afresh.
#[test]
fn the_rewrites_tell_the_field_what_to_undo() {
    use super::super::field_text::Rewrite;
    use disvoice_protocol::Emoji;

    let mut revisions = Revisions::default();
    let mut composer = Composer::default();
    let rewrite = |composer: &Composer| composer.draft().rewrite();
    composer.edited("salut @al".to_owned());
    let candidates = vec!["alice".to_owned()];
    assert!(composer.accept(None, &candidates, &mut revisions));
    assert_eq!(rewrite(&composer), Rewrite::Edit);
    composer.format(FormatButton::Bold, 0..5, &mut revisions);
    assert_eq!(rewrite(&composer), Rewrite::Edit);
    let wave = Emoji::new("👋").expect("emoji");
    assert!(composer.insert_emoji(wave, &mut revisions));
    assert_eq!(rewrite(&composer), Rewrite::Edit);
    assert!(composer.take(&mut revisions).is_some());
    assert_eq!(rewrite(&composer), Rewrite::Reset);
    composer.start_edit(id(1), "ancien", &mut revisions);
    assert_eq!(rewrite(&composer), Rewrite::Reset);
    composer.format(FormatButton::Italic, 0..6, &mut revisions);
    assert_eq!(rewrite(&composer), Rewrite::Edit);
    assert!(composer.cancel_edit(&mut revisions));
    assert_eq!(rewrite(&composer), Rewrite::Reset);
    let body = MessageBody::new("perdu").expect("body");
    composer.park(&mut revisions);
    composer.restore(&body, &mut revisions);
    assert_eq!(rewrite(&composer), Rewrite::Reset);
}
