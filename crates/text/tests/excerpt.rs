//! Extraits sur une ligne (F193, F200) et extraits de résultats de recherche
//! (F222).

use disvoice_text::{Excerpt, Query, Segment, SegmentKind, excerpt, parse, plain, search_excerpt};

fn seg(text: &str, kind: SegmentKind) -> Segment {
    Segment {
        text: text.to_owned(),
        kind,
    }
}

fn t(text: &str) -> Segment {
    seg(text, SegmentKind::Text)
}

fn hidden(text: &str) -> Segment {
    seg(text, SegmentKind::Spoiler)
}

fn hit(text: &str) -> Segment {
    seg(text, SegmentKind::Highlight)
}

fn formatted(message: &str) -> Vec<Segment> {
    excerpt(&parse(message)).segments().to_vec()
}

fn found(query: &str, message: &str) -> Vec<Segment> {
    search_excerpt(&Query::new(query), &parse(message))
        .segments()
        .to_vec()
}

fn found_plain(query: &str, message: &str) -> Vec<Segment> {
    search_excerpt(&Query::new(query), &plain(message))
        .segments()
        .to_vec()
}

// --- Extrait (F193) ---

#[test]
fn signs_are_removed() {
    assert_eq!(formatted("**gras** *it* ~~b~~ `c`"), [t("gras it b c")]);
}

#[test]
fn line_breaks_become_spaces() {
    assert_eq!(formatted("un\ndeux\n\n  \ntrois"), [t("un deux trois")]);
}

#[test]
fn code_block_without_its_language_word() {
    assert_eq!(
        formatted("voici :\n```rust\nfn a() {}\nfn b() {}\n```\nfin"),
        [t("voici : fn a() {} fn b() {} fin")]
    );
}

#[test]
fn list_and_quote_lose_their_signs_but_numbers_stay() {
    assert_eq!(
        formatted("> cité\n- puce\n1. un\n2. deux"),
        [t("cité puce 1. un 2. deux")]
    );
}

#[test]
fn spoiler_stays_hidden() {
    assert_eq!(
        formatted("fin : ||**il** meurt|| hélas"),
        [t("fin : "), hidden("il meurt"), t(" hélas")]
    );
}

#[test]
fn links_and_mentions_are_plain_text() {
    assert_eq!(formatted("@alice https://x.fr"), [t("@alice https://x.fr")]);
}

#[test]
fn channel_without_formatting_keeps_every_sign() {
    let message = "**gras** ||secret||\n```rust\nx\n```";
    assert_eq!(
        excerpt(&plain(message)).segments().to_vec(),
        [t("**gras** ||secret|| ```rust x ```")]
    );
}

#[test]
fn empty_message_gives_an_empty_excerpt() {
    assert_eq!(excerpt(&parse("")), Excerpt::default());
    assert_eq!(excerpt(&parse("\n\n")), Excerpt::default());
}

// --- Extrait d'un résultat (F222) ---

#[test]
fn found_word_is_highlighted_whole() {
    assert_eq!(
        found("epingl", "Message épinglé hier"),
        [t("Message "), hit("épinglé"), t(" hier")]
    );
}

#[test]
fn every_found_word_is_highlighted() {
    assert_eq!(
        found("ETE chat", "L'été, le chat et l'Été"),
        [
            t("L'"),
            hit("été"),
            t(", le "),
            hit("chat"),
            t(" et l'"),
            hit("Été")
        ]
    );
}

#[test]
fn word_far_in_the_text_shifts_the_excerpt() {
    let message = format!("{} enfin le trésor caché", "bla ".repeat(40));
    let segments = found("tresor", &message);
    assert_eq!(segments.len(), 3, "{segments:?}");
    assert!(segments[0].text.starts_with('…'), "{segments:?}");
    assert!(segments[0].text.chars().count() <= 21, "{segments:?}");
    assert!(segments[0].text.ends_with("enfin le "), "{segments:?}");
    assert_eq!(segments[1], hit("trésor"));
    assert_eq!(segments[2], t(" caché"));
}

#[test]
fn shifted_excerpt_keeps_its_context() {
    // Le seul blanc des 20 caractères qui précèdent est juste avant le mot :
    // le contexte est gardé, coupé au caractère.
    let message = format!("{} mot", "a".repeat(40));
    let lead = format!("…{} ", "a".repeat(19));
    assert_eq!(found("mot", &message), [t(&lead), hit("mot")]);
    // Aucun blanc avant le mot : même chose.
    let message = format!("{}-mot", "é".repeat(40));
    let lead = format!("…{}-", "é".repeat(19));
    assert_eq!(found("mot", &message), [t(&lead), hit("mot")]);
    // La coupe tombe pile au début d'un mot : elle y reste.
    let message = format!("{} {} mot", "b".repeat(30), "c".repeat(19));
    let lead = format!("…{} ", "c".repeat(19));
    assert_eq!(found("mot", &message), [t(&lead), hit("mot")]);
}

#[test]
fn shifted_excerpt_starts_at_the_next_word_when_there_is_one() {
    let message = format!("{} un deux mot", "x".repeat(30));
    assert_eq!(found("mot", &message), [t("…un deux "), hit("mot")]);
}

#[test]
fn word_near_the_start_does_not_shift() {
    assert_eq!(
        found("trois", "un deux trois"),
        [t("un deux "), hit("trois")]
    );
}

#[test]
fn word_only_in_a_spoiler_gives_the_start_without_highlight() {
    let message = format!("{} ||le trésor||", "bla ".repeat(40));
    let segments = found("tresor", &message);
    assert!(segments.iter().all(|s| s.kind != SegmentKind::Highlight));
    assert!(segments[0].text.starts_with("bla bla"));
    assert_eq!(segments.last(), Some(&hidden("le trésor")));
}

#[test]
fn word_in_a_spoiler_and_outside_is_highlighted_outside_only() {
    assert_eq!(
        found("chat", "||chat|| et chaton"),
        [hidden("chat"), t(" et "), hit("chaton")]
    );
}

#[test]
fn word_only_in_the_language_word_gives_the_start() {
    let message = "```rust\nfn main() {}\n```";
    assert!(disvoice_text::matches("rust", message));
    assert_eq!(found("rust", message), [t("fn main() {}")]);
}

#[test]
fn channel_without_formatting_highlights_everywhere() {
    assert_eq!(
        found_plain("chat", "||chat|| ```chat"),
        [t("||"), hit("chat"), t("|| ```"), hit("chat")]
    );
}

#[test]
fn highlight_follows_folding() {
    assert_eq!(found("oeuvre", "Une Œuvre"), [t("Une "), hit("Œuvre")]);
    assert_eq!(
        found("ete", "e\u{301}te\u{301} !"),
        [hit("e\u{301}te\u{301}"), t(" !")]
    );
}

#[test]
fn word_cut_by_signs_is_one_shown_word() {
    // Limite connue : le message est trouvé, rien n'est mis en évidence.
    assert!(disvoice_text::matches("ngl", "épi**nglé**"));
    assert_eq!(found("ngl", "épi**nglé**"), [t("épinglé")]);
    assert_eq!(found("epi", "épi**nglé**"), [hit("épinglé")]);
}

#[test]
fn one_letter_words_are_never_highlighted() {
    assert_eq!(found("a", "a b c"), [t("a b c")]);
}
