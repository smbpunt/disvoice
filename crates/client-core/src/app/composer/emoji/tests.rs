use disvoice_protocol::{ChannelFormatting, Emoji, MAX_MESSAGE_CHARS};

use super::super::super::field_text::Revisions;
use super::super::{Arrow, Composer};
use super::*;

const ON: ChannelFormatting = ChannelFormatting::Enabled;
const OFF: ChannelFormatting = ChannelFormatting::Disabled;

fn emoji(text: &str) -> Emoji {
    Emoji::new(text).unwrap()
}

/// Brouillon tapé, curseur à l'endroit marqué par `|` (à la fin sans
/// marque).
fn composer(text: &str) -> Composer {
    let mut composer = Composer::default();
    let caret = text.find('|');
    composer.edited(text.replace('|', ""));
    if let Some(caret) = caret {
        composer.moved(caret);
    }
    composer
}

fn names(composer: &Composer, formatting: ChannelFormatting) -> Vec<&'static str> {
    composer
        .emoji_proposed(formatting)
        .map(|list| list.entries.iter().map(|entry| entry.name).collect())
        .unwrap_or_default()
}

/// F203 : l'emoji va à la place du curseur, le curseur juste après lui ;
/// le message contient l'emoji, pas son nom.
#[test]
fn a_picked_emoji_is_inserted_at_the_caret() {
    let mut revisions = Revisions::default();
    let mut draft = composer("salut| toi");
    assert!(draft.insert_emoji(emoji("👋"), &mut revisions));
    assert_eq!(draft.draft().text(), "salut👋 toi");
    assert_eq!(&draft.draft().text()[draft.caret()..], " toi");
    // Curseur jamais signalé : à la fin.
    let mut draft = composer("fin");
    assert!(draft.insert_emoji(emoji("❤️"), &mut revisions));
    assert_eq!(draft.draft().text(), "fin❤️");
    assert_eq!(draft.caret(), draft.draft().text().len());
    // 2 000 caractères : rien.
    let mut full = composer(&"a".repeat(MAX_MESSAGE_CHARS));
    assert!(!full.insert_emoji(emoji("👋"), &mut revisions));
    assert_eq!(full.chars(), MAX_MESSAGE_CHARS);
}

/// F204 : un `:` en début de texte ou après un blanc, puis deux
/// caractères au moins.
#[test]
fn completion_needs_a_colon_after_a_blank_and_two_characters() {
    assert!(names(&composer(":s"), ON).is_empty());
    assert_eq!(names(&composer(":smil"), ON)[0], "smile");
    assert_eq!(names(&composer("bonjour :thumbsu"), ON), ["thumbsup"]);
    assert_eq!(names(&composer("vu :+1"), ON), ["+1"]);
    // « 10:10 » : le `:` suit un chiffre.
    assert!(names(&composer("rendez-vous à 10:10"), ON).is_empty());
    assert!(names(&composer("std::fmt"), ON).is_empty());
    // Un nom fermé reste du texte ; un blanc arrête le nom.
    assert!(names(&composer(":smile:"), ON).is_empty());
    assert!(names(&composer(":smile "), ON).is_empty());
    // Le nom est celui devant le curseur.
    assert_eq!(names(&composer(":smi| et la suite"), ON)[0], "smile");
    assert!(names(&composer(":smi et| la suite"), ON).is_empty());
}

/// F204 : pas dans du code quand le canal a la mise en forme ; sans elle,
/// il n'y a pas de code (F200).
#[test]
fn completion_stays_out_of_code() {
    assert!(names(&composer("`a :smi|`"), ON).is_empty());
    assert!(names(&composer("```\n:smi|\n```"), ON).is_empty());
    assert_eq!(names(&composer("`a :smi|`"), OFF)[0], "smile");
    assert_eq!(names(&composer("`code` :smi"), ON)[0], "smile");
}

/// F204 : les flèches font le tour, Entrée ou Tab valide, l'emoji
/// remplace le nom tapé.
#[test]
fn arrows_choose_and_validation_replaces_the_name() {
    let mut revisions = Revisions::default();
    let mut draft = composer("bravo :thumbs| !");
    let list = draft.emoji_proposed(ON).unwrap();
    assert_eq!(list.selected, 0);
    let count = list.entries.len();
    assert!(count >= 2);
    assert!(draft.emoji_arrow(Arrow::Down, ON));
    assert_eq!(draft.emoji_proposed(ON).unwrap().selected, 1);
    assert!(draft.emoji_arrow(Arrow::Up, ON));
    assert!(draft.emoji_arrow(Arrow::Up, ON));
    assert_eq!(draft.emoji_proposed(ON).unwrap().selected, count - 1);
    let chosen = draft.emoji_proposed(ON).unwrap().entries[count - 1].emoji;
    assert!(draft.emoji_accept(None, ON, &mut revisions));
    let expected = format!("bravo {} !", chosen.as_str());
    assert_eq!(draft.draft().text(), expected);
    assert_eq!(&draft.draft().text()[draft.caret()..], " !");
    // Liste fermée jusqu'à la prochaine frappe : Entrée enverra.
    assert!(draft.emoji_proposed(ON).is_none());
    assert!(!draft.emoji_accept(None, ON, &mut revisions));
}

/// F204 : un clic choisit par la place ; Échap ferme la liste sans rien
/// changer, et la frappe suivante la rouvre.
#[test]
fn a_click_picks_and_escape_closes() {
    let mut revisions = Revisions::default();
    let mut draft = composer(":heart");
    let second = draft.emoji_proposed(ON).unwrap().entries[1].emoji;
    assert!(draft.emoji_accept(Some(1), ON, &mut revisions));
    assert_eq!(draft.draft().text(), second.as_str());
    let mut draft = composer(":heart");
    assert!(draft.emoji_dismiss(ON));
    assert!(draft.emoji_proposed(ON).is_none());
    assert!(!draft.emoji_dismiss(ON));
    assert_eq!(draft.draft().text(), ":heart");
    draft.edited(":hearts".to_owned());
    assert!(draft.emoji_proposed(ON).is_some());
    // Sans liste, les flèches ne font rien.
    let mut plain = composer("rien");
    assert!(!plain.emoji_arrow(Arrow::Down, ON));
}

/// Fonctions pures : remplacement et insertion.
#[test]
fn replacing_keeps_the_rest_of_the_draft() {
    let draft = "a :smi b";
    let found = typed(draft, 6, &[]).unwrap();
    assert_eq!(
        found,
        Typed {
            colon: 2,
            name: "smi"
        }
    );
    assert_eq!(
        complete(draft, found, emoji("😄")),
        Some(("a 😄 b".to_owned(), 2 + "😄".len()))
    );
    assert_eq!(insert("ab", 1, emoji("😄")), Some(("a😄b".to_owned(), 5)));
    assert_eq!(insert("é", 1, emoji("😄")), None);
}
