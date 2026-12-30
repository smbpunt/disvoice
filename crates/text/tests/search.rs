//! Folding, words and search rule (F221).

use disvoice_text::{Query, fold, index_text, matches, matches_nickname, words};

fn folded_words(text: &str) -> Vec<String> {
    words(&fold(text)).map(str::to_owned).collect()
}

#[test]
fn fold_lowers_and_strips_accents() {
    assert_eq!(fold("Été À l'HÔPITAL, Noël"), "ete a l'hopital, noel");
    assert_eq!(fold("e\u{301}te\u{301}"), "ete");
    assert_eq!(fold("ПРИВЕТ Ελλάδα"), "привет ελλαδα");
}

#[test]
fn fold_table_written_by_hand() {
    assert_eq!(fold("Œuvre æ Straße ẞ"), "oeuvre ae strasse ss");
    assert_eq!(fold("ΣΟΦΙΑΣ σοφίας"), "σοφιασ σοφιασ");
    assert_eq!(fold("Øre Łódź Đorđe ﬁn ﬂeur"), "ore lodz dorde fin fleur");
}

#[test]
fn fold_turns_keycaps_into_separators() {
    assert_eq!(fold("1️⃣0️⃣"), "  ");
    assert_eq!(fold("#️⃣a"), " a");
}

#[test]
fn fold_drops_variation_selectors_and_skin_tones_stay_symbols() {
    assert_eq!(fold("ℹ️"), "ℹ");
    assert_eq!(folded_words("bonjour👍🏽ça va"), ["bonjour", "ca", "va"]);
}

#[test]
fn fold_keeps_compatibility_forms() {
    // Known limit: no NFKD.
    assert_eq!(fold("２０２６ x²"), "２０２６ x²");
}

#[test]
fn words_split_on_everything_but_letters_and_digits() {
    assert_eq!(
        folded_words("**gras** ||spoiler|| l'été, snake_case 😀 l’ami 3,14"),
        [
            "gras", "spoiler", "l", "ete", "snake", "case", "l", "ami", "3", "14"
        ]
    );
}

#[test]
fn letter_like_symbols_are_not_words() {
    assert!(folded_words("ℹ️ Ⓜ️ 🅰️ 🆎 Ⓐⓩ").is_empty());
    assert_eq!(folded_words("🅰️ma"), ["ma"]);
}

#[test]
fn query_keeps_words_of_two_chars_or_more_without_duplicates() {
    assert_eq!(Query::new("A bc BC é œ déjà").words(), ["bc", "oe", "deja"]);
    assert!(Query::new("a b c").is_empty());
    assert!(Query::new("😀 ** ||").is_empty());
    assert!(Query::new("").is_empty());
}

#[test]
fn matches_ignores_case_and_accents() {
    assert!(matches("ete", "Cet Été-là"));
    assert!(matches("ÉTÉ", "il a ete"));
    assert!(matches("ete", "e\u{301}te\u{301}"));
    assert!(matches("istanbul", "İstanbul"));
    assert!(matches("привет", "ПРИВЕТ"));
    assert!(matches("oeuvre", "Œuvre complète"));
    assert!(matches("œuvre", "oeuvres"));
    assert!(matches("strasse", "Straße"));
}

#[test]
fn matches_by_word_start() {
    assert!(matches("épingl", "message épinglé"));
    assert!(matches("chat", "Les chatons"));
    assert!(!matches("chat", "un achat"));
    assert!(matches("日本", "日本語"));
}

#[test]
fn matches_needs_every_word_in_any_order() {
    assert!(matches("chat noir", "un noir chaton"));
    assert!(!matches("chat noir", "un chat blanc"));
    assert!(matches("chat chat", "chat"));
}

#[test]
fn one_char_words_are_ignored() {
    assert!(!matches("a", "a b c"));
    assert!(matches("a bc", "bcd"));
    assert!(matches("x chat", "chat"));
}

#[test]
fn emojis_are_not_searchable() {
    assert!(!matches("😀", "😀 salut"));
    assert!(matches("bonjour", "bonjour👍🏽"));
    assert!(!matches("10", "1️⃣0️⃣"));
    assert!(!matches("aa", "🅰️🅰️"));
}

#[test]
fn formatting_signs_are_not_searchable() {
    assert!(matches("gras", "**gras**"));
    assert!(matches("spoiler", "||spoiler||"));
    assert!(matches("code", "`code`"));
    assert!(!matches("**", "**gras**"));
    assert!(matches("snake", "snake_case"));
    assert!(matches("case", "snake_case"));
    assert!(matches("ete", "l'été"));
    assert!(matches("ete", "l’été"));
}

#[test]
fn compatibility_forms_do_not_match() {
    assert!(!matches("2026", "２０２６"));
}

#[test]
fn index_text_is_the_deduplicated_folded_words() {
    assert_eq!(index_text("L'Été, l'été et **ÉTÉ** 😀 !"), "l ete et");
    assert_eq!(index_text("😀 **"), "");
}

#[test]
fn index_and_rule_agree() {
    // What FTS5 will do: each searched word is the prefix of an indexed word.
    let bodies = ["Cet Été-là", "un achat", "Œuvre", "snake_case", "1️⃣0️⃣ dix"];
    let queries = ["ete", "chat", "oeuvre", "case", "10", "dix"];
    for body in bodies {
        let indexed = index_text(body);
        for query in queries {
            let q = Query::new(query);
            let by_index = !q.is_empty()
                && q.words()
                    .iter()
                    .all(|w| indexed.split(' ').any(|i| i.starts_with(w.as_str())));
            assert_eq!(by_index, matches(query, body), "{query:?} in {body:?}");
        }
    }
}

/// F321: the words by their start, or the start of the nickname when the
/// query has no word of two characters.
#[test]
fn a_nickname_answers_by_words_or_by_its_start() {
    assert!(matches_nickname("eli", "Éliane"));
    assert!(matches_nickname("dupont mar", "Marie Dupont"));
    assert!(!matches_nickname("ian", "Éliane"));
    assert!(matches_nickname("é", "Éliane"));
    assert!(matches_nickname("e", "éliane"));
    assert!(!matches_nickname("l", "Éliane"));
}
