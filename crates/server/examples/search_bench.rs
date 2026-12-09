//! Prototype T57 (jetable) : recherche dans SQLite.
//!
//! Génère une base d'au moins un million de messages avec le schéma réel du
//! serveur (migrations 0001 à 0004), puis mesure deux pistes :
//!
//! - **A** : table FTS5 sans contenu des mots pliés, requêtes par préfixe ;
//! - **B** : colonne du texte plié, `LIKE`, puis filtre par la règle pure.
//!
//! Le pliage (`fold`), le découpage en mots (`words`) et la règle
//! (`matches`) sont écrits ici ; T58 les reprendra dans `crates/text`.
//!
//! Lancer : `cargo run --release -p disvoice-server --example search_bench`
//! (options : `--messages N`, `--runs N`, `--tracks a,b`, `--fts "…"`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OpenFlags, params};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

// ---------------------------------------------------------------------------
// Texte : pliage, mots, règle de correspondance (F221).
// ---------------------------------------------------------------------------

/// Longueur maximale d'une recherche, en caractères (F221).
const MAX_QUERY_CHARS: usize = 100;

/// Marques englobantes (catégorie Me) : la lettre qui les porte devient un
/// symbole (touche `1️⃣`, `#️⃣`), donc un séparateur.
fn is_enclosing_mark(c: char) -> bool {
    matches!(
        c,
        '\u{0488}'..='\u{0489}'
            | '\u{1ABE}'
            | '\u{20DD}'..='\u{20E0}'
            | '\u{20E2}'..='\u{20E4}'
            | '\u{A670}'..='\u{A672}'
    )
}

/// Pliage d'un caractère sans marque : ligatures et formes que NFD ne
/// décompose pas.
fn push_folded(c: char, out: &mut String) {
    match c {
        'œ' => out.push_str("oe"),
        'æ' => out.push_str("ae"),
        'ß' => out.push_str("ss"),
        'ς' => out.push('σ'),
        _ => out.push(c),
    }
}

/// Plie un texte : minuscules (`char::to_lowercase`, sans contexte), puis
/// décomposition canonique (NFD), marques retirées (catégorie M, sélecteurs
/// de variante compris), ligatures `œ`, `æ`, `ß` développées, `ς` en `σ`.
/// Une lettre portant une marque englobante (touche d'emoji) devient un
/// espace. Les autres caractères (ponctuation, emojis) restent tels quels :
/// `words` les traite en séparateurs.
fn fold(text: &str) -> String {
    let chars: Vec<char> = text.chars().flat_map(char::to_lowercase).nfd().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let mut next = i + 1;
        let mut enclosed = false;
        while next < chars.len() && is_combining_mark(chars[next]) {
            enclosed |= is_enclosing_mark(chars[next]);
            next += 1;
        }
        if is_combining_mark(c) {
            // Marque sans base (début de texte) : retirée.
        } else if enclosed {
            out.push(' ');
        } else {
            push_folded(c, &mut out);
        }
        i = next;
    }
    out
}

/// Caractère d'un mot : lettre ou chiffre (`char::is_alphanumeric`), sauf
/// les symboles que Unicode range parmi les lettres et qui sont des emojis
/// ou des lettres encerclées : `ℹ`, `Ⓐ`–`ⓩ`, `🄰`–`🆉`.
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric()
        && !matches!(c, '\u{2139}' | '\u{24B6}'..='\u{24E9}' | '\u{1F130}'..='\u{1F189}')
}

/// Mots d'un texte déjà plié : suites maximales de caractères de mot.
fn words(folded: &str) -> impl Iterator<Item = &str> + Clone {
    folded
        .split(|c: char| !is_word_char(c))
        .filter(|w| !w.is_empty())
}

/// Mots cherchés : mots pliés de la requête d'au moins deux caractères,
/// sans doublon, dans l'ordre. Vide : rien à chercher.
fn query_words(query: &str) -> Vec<String> {
    let folded = fold(query);
    let mut out: Vec<String> = Vec::new();
    for word in words(&folded) {
        if word.chars().count() >= 2 && !out.iter().any(|w| w == word) {
            out.push(word.to_owned());
        }
    }
    out
}

/// Règle de F221 sur des mots déjà calculés.
fn matches_words<'a>(query: &[String], body_words: impl Iterator<Item = &'a str> + Clone) -> bool {
    !query.is_empty()
        && query
            .iter()
            .all(|q| body_words.clone().any(|w| w.starts_with(q.as_str())))
}

/// Règle pure de F221 : chaque mot cherché est le début d'un mot du message.
fn matches(query: &str, body: &str) -> bool {
    let folded = fold(body);
    matches_words(&query_words(query), words(&folded))
}

/// Texte indexé par la piste A : les mots pliés, sans doublon, séparés par
/// une espace. Le tokenizer `ascii` de FTS5 le redécoupe exactement.
fn index_words(body: &str) -> String {
    let folded = fold(body);
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out = String::with_capacity(folded.len());
    for word in words(&folded) {
        if seen.insert(word) {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(word);
        }
    }
    out
}

/// Vérifications de la règle, lancées au début du banc.
fn check_text_rules() -> Result<()> {
    let cases: &[(&str, &str, bool)] = &[
        ("ete", "Cet Été-là", true),
        ("ÉTÉ", "il a ete", true),
        ("chat", "un achat", false),
        ("chat", "Les chatons", true),
        ("épingl", "message épinglé", true),
        ("a", "a b c", false),
        ("a bc", "bcd", true),
        ("oeuvre", "Œuvre complète", true),
        ("œuvre", "oeuvres", true),
        ("strasse", "Straße", true),
        ("istanbul", "İstanbul", true),
        ("σοφιας", "ΣΟΦΙΑΣ", true),
        ("ete", "e\u{301}te\u{301}", true),
        ("1", "1️⃣", false),
        ("10", "1️⃣0️⃣", false),
        ("gras", "**gras**", true),
        ("spoiler", "||spoiler||", true),
        ("ete", "l'été", true),
        ("ete", "l’été", true),
        ("snake", "snake_case", true),
        ("case", "snake_case", true),
        ("bonjour", "bonjour👍🏽", true),
        ("😀", "😀 salut", false),
        ("ma", "🅰️ ma", true),
        ("aa", "🅰️🅰️", false),
        ("日本", "日本語", true),
        ("привет", "ПРИВЕТ", true),
        ("2026", "２０２６", false),
    ];
    for &(query, body, expected) in cases {
        if matches(query, body) != expected {
            bail!("règle : matches({query:?}, {body:?}) devrait valoir {expected}");
        }
    }
    let mut rng = Rng::new(7);
    let generator = Generator::new(7);
    for _ in 0..20_000 {
        let text = generator.message(&mut rng);
        let once = fold(&text);
        if fold(&once) != once {
            bail!("pliage non idempotent sur {text:?}");
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Génération de la base.
// ---------------------------------------------------------------------------

/// Générateur pseudo-aléatoire (SplitMix64) : reproductible, sans dépendance.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// Mots français courants, du plus fréquent au moins fréquent (approché).
const COMMON: &str = "de la le et les des en un une du est à que pour dans qui pas ce sur au il elle on avec ne se plus par je tu nous vous mais ou son sa ses leur été être avoir fait faire comme tout très bien aussi même après avant encore déjà jamais toujours là où quand donc car alors puis ici demain hier ça voilà oui non merci salut bonjour bonsoir peut faut veux sais crois pense dit vu mis pris fini parti venu allé arrivé resté serveur canal message vocal micro casque voix appel partage salon admin membre pseudo lien image fichier bouton réglage version mise jour soir matin semaine mois temps chose monde gens personne ami amie travail projet code test essai erreur retour question réponse recherche chat achat chaton élève école café thé crème fenêtre forêt hôpital île maïs noël naïf cœur œuvre sœur garçon français leçon reçu façade début préféré réunion problème système mémoire numéro idée réseau vidéo écran clé entrée journée soirée année épinglé réglé résultat paramètre téléphone général sécurité qualité activité événement élément intérêt côté goût août hôtel château bâtiment tâche fête tête honnête prêt arrêt chaîne maître connaître boîte sûr mûr déçu aperçu gâteau pâte âge âme près exprès succès accès procès progrès collègue règle siècle mère père frère lumière première dernière manière matière rivière prière soleil plage montagne voiture vélo train gare ville pays maison cuisine repas dîner déjeuner musique chanson film série livre jeu partie équipe match victoire défaite";

/// Syllabes des mots synthétiques de la longue traîne.
const SYLLABLES: &[&str] = &[
    "ba", "bé", "bri", "ca", "ché", "ço", "cru", "da", "dé", "dra", "é", "è", "fa", "fê", "gè",
    "gri", "la", "lé", "lu", "ma", "mè", "mo", "na", "né", "no", "pa", "pé", "pli", "ra", "ré",
    "ro", "sa", "sé", "su", "ta", "té", "tro", "va", "vé", "vo", "zo", "œu", "an", "on", "in",
    "eau", "ou", "ille", "tion", "ment", "ête", "oî", "ûr", "ïe", "qua", "gue", "ki", "xa", "yé",
    "ja", "jo", "chu", "gn", "ph", "tz", "wa",
];

/// Jetons rares et cas limites, glissés dans les messages.
const EXOTIC: &[&str] = &[
    "Straße",
    "Œuvre",
    "ŒUF",
    "ΣΟΦΊΑΣ",
    "σοφίας",
    "İstanbul",
    "ISTANBUL",
    "naïve",
    "Ⓜ️",
    "1️⃣",
    "#️⃣",
    "ﬁn",
    "２０２６",
    "日本語",
    "東京",
    "Привет",
    "ПРИВЕТ",
    "مرحبا",
    "हिन्दी",
    "x²",
    "½",
    "🅰️",
    "™",
    "ℹ️",
    "e\u{301}te\u{301}",
    "ÉTÉ",
    "snake_case",
    "C++",
    "l’été",
    "aujourd'hui",
    "co-op",
    "10:30",
    "3,14",
    "œ",
    "Ⓐⓑⓒ",
    "ǅungla",
    "ÆON",
    "Ꙩ",
];

const EMOJIS: &[&str] = &[
    "😀",
    "👍",
    "👍🏽",
    "❤️",
    "🇫🇷",
    "👨\u{200D}👩\u{200D}👧",
    "🎉",
    "🔥",
    "😂",
    "🙏",
];
const WRAPS: &[(&str, &str)] = &[
    ("**", "**"),
    ("*", "*"),
    ("`", "`"),
    ("||", "||"),
    ("~~", "~~"),
];
const CONTRACTIONS: &[&str] = &["l'", "d'", "qu'", "j'", "n'", "s'", "l’"];

/// Vocabulaire (mots courants puis longue traîne) et loi de Zipf.
struct Generator {
    vocab: Vec<String>,
    cumulative: Vec<f64>,
}

/// Nombre total de mots du vocabulaire.
const VOCAB: usize = 30_000;

impl Generator {
    fn new(seed: u64) -> Self {
        let mut vocab: Vec<String> = COMMON.split(' ').map(str::to_owned).collect();
        let mut seen: HashSet<String> = vocab.iter().map(|w| fold(w)).collect();
        let mut rng = Rng::new(seed ^ 0xABCD);
        while vocab.len() < VOCAB {
            let parts = 2 + rng.below(3);
            let word: String = (0..parts).map(|_| *rng.pick(SYLLABLES)).collect();
            if seen.insert(fold(&word)) {
                vocab.push(word);
            }
        }
        let mut cumulative = Vec::with_capacity(VOCAB);
        let mut total = 0.0;
        for rank in 1..=VOCAB {
            total += 1.0 / rank as f64;
            cumulative.push(total);
        }
        Self { vocab, cumulative }
    }

    fn zipf(&self, rng: &mut Rng) -> &str {
        let total = self.cumulative[VOCAB - 1];
        let x = rng.unit() * total;
        let i = self.cumulative.partition_point(|&c| c < x).min(VOCAB - 1);
        &self.vocab[i]
    }

    /// Un message d'environ 80 caractères en moyenne.
    fn message(&self, rng: &mut Rng) -> String {
        let target = 15 + rng.below(131);
        let mut s = String::with_capacity(target + 16);
        let mut len = 0;
        if rng.chance(0.03) {
            s.push_str(rng.pick(&["> ", "- ", "1. "]));
        }
        let mut first = true;
        while len < target {
            if !first {
                s.push(if rng.chance(0.02) { '\n' } else { ' ' });
            }
            let token = self.token(rng, first);
            len += token.chars().count() + 1;
            s.push_str(&token);
            first = false;
        }
        s
    }

    fn token(&self, rng: &mut Rng, first: bool) -> String {
        let r = rng.unit();
        if r < 0.02 {
            return (*rng.pick(EMOJIS)).to_owned();
        }
        if r < 0.025 {
            return (*rng.pick(EXOTIC)).to_owned();
        }
        if r < 0.03 {
            return format!("https://exemple.fr/{}", self.zipf(rng));
        }
        if r < 0.04 {
            return rng.below(3000).to_string();
        }
        let mut word = self.zipf(rng).to_owned();
        if first || rng.chance(0.02) {
            word = capitalize(&word);
        } else if rng.chance(0.02) {
            word = word.to_uppercase();
        }
        if rng.chance(0.06) && word.starts_with(['a', 'e', 'é', 'i', 'o', 'u', 'â', 'î', 'œ']) {
            word = format!("{}{word}", rng.pick(CONTRACTIONS));
        }
        if rng.chance(0.03) {
            let (open, close) = rng.pick(WRAPS);
            word = format!("{open}{word}{close}");
        }
        let p = rng.unit();
        let punct = if p < 0.08 {
            ","
        } else if p < 0.13 {
            "."
        } else if p < 0.15 {
            "!"
        } else if p < 0.17 {
            " ?"
        } else if p < 0.18 {
            "…"
        } else {
            ""
        };
        word.push_str(punct);
        word
    }
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Canaux du banc : 20 canaux texte ; 1 à 4 et 19 « depuis l'arrivée » ;
/// 19 et 20 réservés aux admins (19 est donc réservé et « depuis
/// l'arrivée » à la fois).
const CHANNELS: u32 = 20;
fn channel_since_join(channel: u32) -> bool {
    channel <= 4 || channel == 19
}
fn channel_reserved(channel: u32) -> bool {
    channel >= 19
}

const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_initial.sql"),
    include_str!("../migrations/0002_channel_policies.sql"),
    include_str!("../migrations/0003_keys_and_settings.sql"),
    include_str!("../migrations/0004_voice_and_mentions.sql"),
];

/// Ouvre une connexion comme le serveur (`SqliteStore::prepare`).
fn open(path: &Path) -> Result<Connection> {
    let connection = Connection::open(path)?;
    connection.pragma_update(None, "foreign_keys", true)?;
    connection.pragma_update(None, "journal_mode", "WAL")?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(connection)
}

/// Connexion de lecture à part (même fichier, WAL).
fn open_reader(path: &Path) -> Result<Connection> {
    let connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    Ok(connection)
}

/// Poids du fichier de base (WAL vidé d'abord).
fn db_size(connection: &Connection) -> Result<u64> {
    connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    let pages: i64 = connection.query_row("PRAGMA page_count", [], |r| r.get(0))?;
    let size: i64 = connection.query_row("PRAGMA page_size", [], |r| r.get(0))?;
    Ok((pages * size) as u64)
}

/// Crée la base d'essai : schéma réel, 60 utilisateurs, 20 canaux, `n`
/// messages répartis selon une loi de Zipf douce entre les canaux.
fn generate(path: &Path, n: usize, generator: &Generator) -> Result<(f64, u64)> {
    let mut connection = open(path)?;
    for (version, sql) in (1_i64..).zip(MIGRATIONS) {
        let tx = connection.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    let mut rng = Rng::new(42);
    let tx = connection.transaction()?;
    for user in 1..=60u32 {
        let key: Vec<u8> = (0..32).map(|_| rng.next() as u8).collect();
        tx.execute(
            "INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
             VALUES (?1, ?2, ?3, ?3, 0, 0)",
            params![user, key, format!("user{user}")],
        )?;
    }
    for channel in 1..=CHANNELS {
        tx.execute(
            "INSERT INTO channels (id, name, kind, position, history, audience)
             VALUES (?1, ?2, 'text', ?1, ?3, ?4)",
            params![
                channel,
                format!("canal-{channel}"),
                if channel_since_join(channel) {
                    "since_join"
                } else {
                    "full"
                },
                if channel_reserved(channel) {
                    "admins"
                } else {
                    "everyone"
                },
            ],
        )?;
    }
    // Poids des canaux : 1/rang^0,7, rangs mélangés.
    let order = [
        7u32, 1, 12, 19, 3, 15, 9, 20, 5, 2, 17, 11, 4, 14, 8, 18, 6, 13, 10, 16,
    ];
    let weights: Vec<f64> = (1..=order.len())
        .map(|r| 1.0 / (r as f64).powf(0.7))
        .collect();
    let total: f64 = weights.iter().sum();
    let mut chars = 0usize;
    {
        let mut insert = tx.prepare(
            "INSERT INTO messages (channel_id, author_id, body, created_at) VALUES (?1, ?2, ?3, ?4)",
        )?;
        for i in 0..n {
            let mut x = rng.unit() * total;
            let mut channel = order[order.len() - 1];
            for (w, &c) in weights.iter().zip(&order) {
                if x < *w {
                    channel = c;
                    break;
                }
                x -= w;
            }
            let mut body = generator.message(&mut rng);
            // Mot fréquent des seuls canaux réservés : pire cas des droits
            // appliqués après l'index (tout est lu, tout est écarté).
            if channel_reserved(channel) && rng.chance(0.3) {
                body.push_str(" confidentiel");
            }
            chars += body.chars().count();
            let author = 1 + rng.below(60) as u32;
            insert.execute(params![
                channel,
                author,
                body,
                1_700_000_000_000i64 + i as i64 * 1000
            ])?;
        }
    }
    tx.commit()?;
    let size = db_size(&connection)?;
    Ok((chars as f64 / n as f64, size))
}

// ---------------------------------------------------------------------------
// Pistes : index, envoi, recherche.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Track {
    A,
    B,
}

/// Canaux lisibles d'une recherche, calculés par la règle des droits :
/// `full` sans plancher, `since_join` au-dessus de `floor`.
#[derive(Clone, Debug)]
struct Readable {
    full: Vec<u32>,
    since_join: Vec<u32>,
    floor: u64,
}

impl Readable {
    /// Borne basse commune à tous les canaux lisibles (pour FTS5).
    fn lower_bound(&self) -> u64 {
        if self.full.is_empty() { self.floor } else { 0 }
    }
}

/// Demandeur : rôle et plancher d'arrivée (comme `rights::Viewer`).
#[derive(Clone, Copy, Debug)]
struct Viewer {
    admin: bool,
    floor: u64,
}

/// Portée de la recherche.
#[derive(Clone, Copy, Debug)]
enum Scope {
    Channel(u32),
    Server,
}

/// Règle des droits (miroir de `rights::can_see_channel` et
/// `rights::readable_floor`) : `None` si le canal visé n'est pas lisible.
fn readable(viewer: Viewer, scope: Scope) -> Option<Readable> {
    let channels: Vec<u32> = match scope {
        Scope::Channel(c) => vec![c],
        Scope::Server => (1..=CHANNELS).collect(),
    };
    let visible: Vec<u32> = channels
        .into_iter()
        .filter(|&c| viewer.admin || !channel_reserved(c))
        .collect();
    if visible.is_empty() {
        return None;
    }
    let (since_join, full) = visible.into_iter().partition(|&c| channel_since_join(c));
    Some(Readable {
        full,
        since_join,
        floor: viewer.floor,
    })
}

/// Message rendu par une recherche (colonnes de `search_results`).
#[allow(dead_code)]
struct Found {
    id: u64,
    channel: u32,
    author: u32,
    body: String,
    created_at: i64,
    edited_at: Option<i64>,
}

struct Page {
    ids: Vec<u64>,
    more: bool,
}

const PAGE: usize = 25;

const RIGHTS_SQL: &str = "(m.channel_id IN (SELECT value FROM json_each(?3))
        OR (m.channel_id IN (SELECT value FROM json_each(?4)) AND m.id > ?5))";

fn json_list(items: &[u32]) -> String {
    let inner: Vec<String> = items.iter().map(u32::to_string).collect();
    format!("[{}]", inner.join(","))
}

/// Expression FTS5 : chaque mot en préfixe, ET implicite.
fn fts_query(words: &[String]) -> String {
    let parts: Vec<String> = words.iter().map(|w| format!("\"{w}\"*")).collect();
    parts.join(" ")
}

fn sql_a(limited: bool) -> String {
    format!(
        "SELECT m.id, m.channel_id, m.author_id, m.body, m.created_at, m.edited_at
         FROM message_words w CROSS JOIN messages m ON m.id = w.rowid
         WHERE w.message_words MATCH ?1
           AND w.rowid < ?2 AND w.rowid > ?6
           AND {RIGHTS_SQL}
         ORDER BY w.rowid DESC{}",
        if limited { " LIMIT ?7" } else { "" }
    )
}

fn sql_b(n_words: usize) -> String {
    let likes: Vec<String> = (0..n_words)
        .map(|i| format!("AND m.search_text LIKE ?{}", 7 + i))
        .collect();
    format!(
        "SELECT m.id, m.channel_id, m.author_id, m.body, m.created_at, m.edited_at, m.search_text
         FROM messages m
         WHERE m.id < ?2 AND m.id > ?6 AND ?1 = ?1
           AND {RIGHTS_SQL}
           {}
         ORDER BY m.id DESC",
        likes.join(" ")
    )
}

fn found(row: &rusqlite::Row<'_>) -> rusqlite::Result<Found> {
    Ok(Found {
        id: row.get::<_, i64>(0)? as u64,
        channel: row.get(1)?,
        author: row.get(2)?,
        body: row.get(3)?,
        created_at: row.get(4)?,
        edited_at: row.get(5)?,
    })
}

/// Une page de résultats (ou tous les résultats si `limit` est `None`),
/// droits appliqués dans la requête, avant la limite.
fn search(
    connection: &Connection,
    track: Track,
    words: &[String],
    rights: &Readable,
    before: Option<u64>,
    limit: Option<usize>,
) -> Result<Page> {
    if words.is_empty() {
        return Ok(Page {
            ids: Vec::new(),
            more: false,
        });
    }
    let before = before.unwrap_or(i64::MAX as u64) as i64;
    let full = json_list(&rights.full);
    let since_join = json_list(&rights.since_join);
    let floor = rights.floor as i64;
    let lower = rights.lower_bound() as i64;
    let wanted = limit.map(|l| l + 1);
    let mut ids = Vec::new();
    match track {
        Track::A => {
            let mut stmt = connection.prepare_cached(&sql_a(wanted.is_some()))?;
            let fts = fts_query(words);
            let mut rows = match wanted {
                Some(w) => stmt.query(params![
                    fts, before, full, since_join, floor, lower, w as i64
                ])?,
                None => stmt.query(params![fts, before, full, since_join, floor, lower])?,
            };
            while let Some(row) = rows.next()? {
                let message = found(row)?;
                ids.push(message.id);
            }
        }
        Track::B => {
            let mut stmt = connection.prepare_cached(&sql_b(words.len()))?;
            let mut values: Vec<Box<dyn rusqlite::ToSql>> = vec![
                Box::new(0),
                Box::new(before),
                Box::new(full),
                Box::new(since_join),
                Box::new(floor),
                Box::new(lower),
            ];
            for w in words {
                values.push(Box::new(format!("%{w}%")));
            }
            let mut rows = stmt.query(rusqlite::params_from_iter(values.iter()))?;
            while let Some(row) = rows.next()? {
                let text: String = row.get(6)?;
                if matches_words(words, crate::words(&text)) {
                    let message = found(row)?;
                    ids.push(message.id);
                    if wanted.is_some_and(|w| ids.len() >= w) {
                        break;
                    }
                }
            }
        }
    }
    let more = limit.is_some_and(|l| ids.len() > l);
    if let Some(l) = limit {
        ids.truncate(l);
    }
    Ok(Page { ids, more })
}

/// DDL de la piste A (options FTS5 réglables pour comparer).
fn ddl_a(options: &str) -> String {
    format!(
        "CREATE VIRTUAL TABLE message_words USING fts5(
            words, content='', contentless_delete=1, tokenize='ascii'{options})"
    )
}

/// Construit l'index d'une piste pour les messages existants.
fn build_index(connection: &mut Connection, track: Track, fts_options: &str) -> Result<()> {
    let tx = connection.transaction()?;
    match track {
        Track::A => {
            tx.execute_batch(&ddl_a(fts_options))?;
            {
                let mut read = tx.prepare("SELECT id, body FROM messages ORDER BY id")?;
                let mut insert =
                    tx.prepare("INSERT INTO message_words (rowid, words) VALUES (?1, ?2)")?;
                let mut rows = read.query([])?;
                while let Some(row) = rows.next()? {
                    let id: i64 = row.get(0)?;
                    let body: String = row.get(1)?;
                    let indexed = index_words(&body);
                    if !indexed.is_empty() {
                        insert.execute(params![id, indexed])?;
                    }
                }
            }
            tx.execute(
                "INSERT INTO message_words (message_words) VALUES ('optimize')",
                [],
            )?;
        }
        Track::B => {
            tx.execute_batch(
                "ALTER TABLE messages ADD COLUMN search_text TEXT NOT NULL DEFAULT ''",
            )?;
            let mut read = tx.prepare("SELECT id, body FROM messages ORDER BY id")?;
            let mut update = tx.prepare("UPDATE messages SET search_text = ?2 WHERE id = ?1")?;
            let mut rows = read.query([])?;
            while let Some(row) = rows.next()? {
                let id: i64 = row.get(0)?;
                let body: String = row.get(1)?;
                update.execute(params![id, fold(&body)])?;
            }
        }
    }
    tx.commit()?;
    Ok(())
}

/// Envoi d'un message : une transaction, index tenu à jour dedans si
/// `indexed`. Rend l'identifiant du message.
fn send(
    connection: &mut Connection,
    track: Track,
    channel: u32,
    author: u32,
    body: &str,
    indexed: bool,
) -> Result<u64> {
    let tx = connection.transaction()?;
    let id = if indexed && track == Track::B {
        tx.prepare_cached(
            "INSERT INTO messages (channel_id, author_id, body, created_at, search_text)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?
        .execute(params![
            channel,
            author,
            body,
            1_800_000_000_000i64,
            fold(body)
        ])?;
        tx.last_insert_rowid()
    } else {
        tx.prepare_cached(
            "INSERT INTO messages (channel_id, author_id, body, created_at) VALUES (?1, ?2, ?3, ?4)",
        )?
        .execute(params![channel, author, body, 1_800_000_000_000i64])?;
        tx.last_insert_rowid()
    };
    if indexed && track == Track::A {
        let words = index_words(body);
        if !words.is_empty() {
            tx.prepare_cached("INSERT INTO message_words (rowid, words) VALUES (?1, ?2)")?
                .execute(params![id, words])?;
        }
    }
    tx.commit()?;
    Ok(id as u64)
}

/// Modification d'un message, index compris.
fn edit(connection: &mut Connection, track: Track, id: u64, body: &str) -> Result<()> {
    let tx = connection.transaction()?;
    let id = id as i64;
    match track {
        Track::A => {
            tx.execute(
                "UPDATE messages SET body = ?2, edited_at = 1 WHERE id = ?1",
                params![id, body],
            )?;
            tx.execute("DELETE FROM message_words WHERE rowid = ?1", [id])?;
            let words = index_words(body);
            if !words.is_empty() {
                tx.execute(
                    "INSERT INTO message_words (rowid, words) VALUES (?1, ?2)",
                    params![id, words],
                )?;
            }
        }
        Track::B => {
            tx.execute(
                "UPDATE messages SET body = ?2, edited_at = 1, search_text = ?3 WHERE id = ?1",
                params![id, body, fold(body)],
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// Suppression d'un message, index compris.
fn delete(connection: &mut Connection, track: Track, id: u64) -> Result<()> {
    let tx = connection.transaction()?;
    let id = id as i64;
    tx.execute("DELETE FROM messages WHERE id = ?1", [id])?;
    if track == Track::A {
        tx.execute("DELETE FROM message_words WHERE rowid = ?1", [id])?;
    }
    tx.commit()?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Mesures.
// ---------------------------------------------------------------------------

/// Plus grand identifiant de message.
fn max_id(connection: &Connection) -> Result<u64> {
    let max: i64 = connection.query_row("SELECT max(id) FROM messages", [], |r| r.get(0))?;
    Ok(max as u64)
}

fn percentile(values: &mut [f64], p: f64) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    values.sort_by(f64::total_cmp);
    let rank = ((p * values.len() as f64).ceil() as usize).clamp(1, values.len());
    values[rank - 1]
}

fn median(values: &[f64]) -> f64 {
    let mut v = values.to_vec();
    percentile(&mut v, 0.5)
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// Classes de requêtes mesurées.
struct QuerySet {
    frequent: Vec<Vec<String>>,
    rare: Vec<Vec<String>>,
    three: Vec<Vec<String>>,
    two_chars: Vec<Vec<String>>,
    /// Hors critère : mot fréquent des seuls canaux réservés, cherché par
    /// un membre (pire cas : toutes les correspondances sont écartées).
    hidden: Vec<Vec<String>>,
}

impl QuerySet {
    fn new(generator: &Generator, connection: &Connection) -> Result<Self> {
        // Les 20 mots les plus fréquents qui donnent un mot cherchable
        // (« à » ne donne rien : une lettre).
        let frequent = generator
            .vocab
            .iter()
            .map(|w| query_words(w))
            .filter(|q| !q.is_empty())
            .take(20)
            .collect();
        let rare = (0..20)
            .map(|i| query_words(&generator.vocab[20_000 + i * 487]))
            .collect();
        // Trois mots d'au moins deux caractères tirés d'un même message.
        let mut rng = Rng::new(99);
        let max = max_id(connection)?;
        let mut three = Vec::new();
        while three.len() < 20 {
            let id = 1 + rng.next() % max;
            let body: Option<String> = connection
                .query_row(
                    "SELECT body FROM messages WHERE id = ?1",
                    [id as i64],
                    |r| r.get(0),
                )
                .ok();
            let Some(body) = body else { continue };
            let mut ws = query_words(&body);
            if ws.len() < 3 {
                continue;
            }
            let mut chosen = Vec::new();
            while chosen.len() < 3 {
                let w = ws.remove(rng.below(ws.len()));
                chosen.push(w);
            }
            three.push(chosen);
        }
        let two_chars = ["de", "pa", "ch", "re", "ma", "co", "et", "le", "mo", "su"]
            .iter()
            .map(|w| vec![(*w).to_owned()])
            .collect();
        Ok(Self {
            frequent,
            rare,
            three,
            two_chars,
            hidden: vec![vec!["confidentiel".to_owned()]; 20],
        })
    }

    fn classes(&self) -> [(&'static str, &Vec<Vec<String>>); 5] {
        [
            ("mot fréquent", &self.frequent),
            ("mot rare", &self.rare),
            ("trois mots", &self.three),
            ("préfixe de 2 lettres", &self.two_chars),
            ("mot des canaux réservés", &self.hidden),
        ]
    }

    /// Requêtes des critères (sans le pire cas des droits).
    fn all(&self) -> Vec<Vec<String>> {
        self.classes()[..4]
            .iter()
            .flat_map(|(_, q)| q.iter().cloned())
            .collect()
    }

    /// Toutes les classes, pire cas des droits compris, en alternant « tout
    /// le serveur » et « ce canal » (canaux lisibles par le membre, en
    /// rotation) : le mélange de l'essai simultané.
    fn mixed(&self) -> Vec<(Vec<String>, Scope)> {
        let channels = member_channels();
        self.classes()
            .iter()
            .flat_map(|(_, q)| q.iter().cloned())
            .enumerate()
            .map(|(i, words)| {
                let scope = if i % 2 == 0 {
                    Scope::Server
                } else {
                    Scope::Channel(channels[(i / 2) % channels.len()])
                };
                (words, scope)
            })
            .collect()
    }
}

/// Demandeur des mesures : membre arrivé à mi-parcours de l'historique.
fn bench_viewer(max_id: u64) -> Viewer {
    Viewer {
        admin: false,
        floor: max_id / 2,
    }
}

/// Canaux lisibles par le membre (pour « ce canal »).
fn member_channels() -> Vec<u32> {
    (1..=CHANNELS).filter(|&c| !channel_reserved(c)).collect()
}

/// p95 (ms) d'une première page de 25 par classe et par portée.
fn measure_queries(
    connection: &Connection,
    track: Track,
    queries: &QuerySet,
    viewer: Viewer,
    reps: usize,
) -> Result<Vec<(String, f64, f64, usize)>> {
    let channels = member_channels();
    let mut out = Vec::new();
    for (name, list) in queries.classes() {
        for scope_name in ["ce canal", "tout le serveur"] {
            let mut times = Vec::new();
            let mut hits = 0usize;
            for rep in 0..reps {
                for (i, words) in list.iter().enumerate() {
                    let scope = if scope_name == "ce canal" {
                        Scope::Channel(channels[(i + rep) % channels.len()])
                    } else {
                        Scope::Server
                    };
                    let start = Instant::now();
                    let rights = readable(viewer, scope).context("canal lisible")?;
                    let page = search(connection, track, words, &rights, None, Some(PAGE))?;
                    times.push(ms(start.elapsed()));
                    hits += page.ids.len();
                }
            }
            let n = times.len();
            let p95 = percentile(&mut times, 0.95);
            let med = percentile(&mut times, 0.5);
            out.push((format!("{name} / {scope_name}"), p95, med, hits / n.max(1)));
        }
    }
    Ok(out)
}

/// Surcoût médian de l'envoi (ms) : envois alternés sans et avec index.
/// Les messages de la mesure sont retirés ensuite.
fn measure_send(
    connection: &mut Connection,
    track: Track,
    bodies: &[String],
) -> Result<(f64, f64)> {
    let mut plain = Vec::new();
    let mut indexed = Vec::new();
    let mut ids = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        let with_index = i % 2 == 1;
        let start = Instant::now();
        let id = send(connection, track, 1 + (i as u32 % 18), 1, body, with_index)?;
        let t = ms(start.elapsed());
        if with_index {
            indexed.push(t);
        } else {
            plain.push(t);
        }
        ids.push(id);
    }
    for id in ids {
        delete(connection, track, id)?;
    }
    Ok((median(&plain), median(&indexed)))
}

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

/// Attend l'heure prévue et rend l'origine de la latence : l'heure prévue
/// si on est déjà en retard (file bloquée : le retard compte), sinon
/// l'heure du réveil (le retard du réveil de macOS ne compte pas).
fn wait_until(due: Instant) -> Instant {
    match due.checked_duration_since(Instant::now()) {
        Some(wait) if !wait.is_zero() => {
            std::thread::sleep(wait);
            Instant::now()
        }
        _ => due,
    }
}

/// Résultat d'un essai d'écritures et recherches simultanées.
struct Concurrent {
    send_p95: f64,
    send_median: f64,
    sends: usize,
    search_p95: f64,
    searches: usize,
    seconds: f64,
}

/// 50 envois par seconde et 10 recherches par seconde (« tout le
/// serveur ») pendant `seconds`. Recherches sur la connexion unique (file
/// de travaux du thread de la base, comme `Database`) ou sur une connexion
/// de lecture à part dans son propre thread.
fn measure_concurrent(
    path: &Path,
    track: Track,
    separate_reader: bool,
    seconds: u64,
    bodies: Vec<String>,
    queries: Vec<(Vec<String>, Scope)>,
    viewer: Viewer,
) -> Result<Concurrent> {
    let (jobs, receiver) = mpsc::channel::<Job>();
    let mut connection = open(path)?;
    let db_thread = std::thread::spawn(move || {
        for job in receiver {
            job(&mut connection);
        }
    });
    let start = Instant::now();
    let end = start + Duration::from_secs(seconds);
    let writer_jobs = jobs.clone();
    let writer = std::thread::spawn(move || -> Result<(Vec<f64>, Vec<u64>)> {
        let mut latencies = Vec::new();
        let mut ids = Vec::new();
        for (k, body) in bodies.into_iter().enumerate() {
            let due = start + Duration::from_millis(20 * k as u64);
            if due >= end {
                break;
            }
            let origin = wait_until(due);
            let (reply, response) = mpsc::channel();
            writer_jobs
                .send(Box::new(move |c: &mut Connection| {
                    let _ = reply.send(send(c, track, 1 + (k as u32 % 18), 2, &body, true));
                }))
                .ok()
                .context("thread de la base")?;
            let id = response.recv()??;
            // Latence comptée depuis `wait_until` : un envoi retardé par la
            // file compte son retard (pas d'omission).
            latencies.push(ms(origin.elapsed()));
            ids.push(id);
        }
        Ok((latencies, ids))
    });
    let reader_path = path.to_owned();
    let search_jobs = jobs.clone();
    let searcher = std::thread::spawn(move || -> Result<Vec<f64>> {
        let reader = if separate_reader {
            Some(open_reader(&reader_path)?)
        } else {
            None
        };
        let (done, results) = mpsc::channel::<Result<f64>>();
        let mut submitted = 0;
        let mut latencies = Vec::new();
        for k in 0.. {
            let due = start + Duration::from_millis(100 * k as u64);
            if due >= end {
                break;
            }
            let origin = wait_until(due);
            let (words, scope) = queries[k % queries.len()].clone();
            let rights = readable(viewer, scope).context("droits")?;
            // Latence comptée depuis `wait_until`.
            let t = origin;
            match &reader {
                Some(reader) => {
                    search(reader, track, &words, &rights, None, Some(PAGE))?;
                    latencies.push(ms(t.elapsed()));
                }
                None => {
                    let done = done.clone();
                    submitted += 1;
                    search_jobs
                        .send(Box::new(move |c: &mut Connection| {
                            let r = search(c, track, &words, &rights, None, Some(PAGE))
                                .map(|_| ms(t.elapsed()));
                            let _ = done.send(r);
                        }))
                        .ok()
                        .context("thread de la base")?;
                }
            }
        }
        drop(done);
        for _ in 0..submitted {
            latencies.push(results.recv()??);
        }
        Ok(latencies)
    });
    let (mut send_lat, ids) = writer.join().map_err(|_| anyhow::anyhow!("écrivain"))??;
    let mut search_lat = searcher
        .join()
        .map_err(|_| anyhow::anyhow!("chercheur"))??;
    let elapsed = start.elapsed().as_secs_f64();
    // Retire les messages de l'essai.
    let (reply, response) = mpsc::channel();
    jobs.send(Box::new(move |c: &mut Connection| {
        let r = ids.iter().try_for_each(|&id| delete(c, track, id));
        let _ = reply.send(r);
    }))
    .ok()
    .context("thread de la base")?;
    response.recv()??;
    drop(jobs);
    db_thread
        .join()
        .map_err(|_| anyhow::anyhow!("thread de la base"))?;
    Ok(Concurrent {
        send_p95: percentile(&mut send_lat, 0.95),
        send_median: percentile(&mut send_lat, 0.5),
        sends: send_lat.len(),
        search_p95: percentile(&mut search_lat, 0.95),
        searches: search_lat.len(),
        seconds: elapsed,
    })
}

/// Mémoire résidente du processus (Kio), lue par `ps`.
fn rss_kib(pid: u32) -> Option<u64> {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

/// Sous-commande `mem` : ouvre la base, cherche en boucle pendant
/// `seconds` (toutes les classes, tout le serveur) et relève la mémoire
/// résidente toutes les 50 ms. Écrit `avant max`.
fn memory_child(path: &Path, track: Track, seconds: u64) -> Result<()> {
    let generator = Generator::new(1);
    let connection = open(path)?;
    let queries = QuerySet::new(&generator, &connection)?.all();
    let max_id = max_id(&connection)?;
    let rights = readable(bench_viewer(max_id), Scope::Server).context("droits")?;
    let pid = std::process::id();
    let before = rss_kib(pid).unwrap_or(0);
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    let sampler = std::thread::spawn(move || {
        let mut max = 0;
        loop {
            if let Some(v) = rss_kib(pid) {
                max = max.max(v);
            }
            if stop_rx.recv_timeout(Duration::from_millis(50)).is_ok() {
                return max;
            }
        }
    });
    let end = Instant::now() + Duration::from_secs(seconds);
    let mut i = 0;
    while Instant::now() < end {
        search(
            &connection,
            track,
            &queries[i % queries.len()],
            &rights,
            None,
            Some(PAGE),
        )?;
        i += 1;
    }
    let _ = stop_tx.send(());
    let max = sampler
        .join()
        .map_err(|_| anyhow::anyhow!("échantillonneur"))?;
    println!("{before} {max} {i}");
    Ok(())
}

fn measure_memory(path: &Path, track: Track) -> Result<(u64, u64, u64)> {
    let exe = std::env::current_exe()?;
    let out = std::process::Command::new(exe)
        .args([
            "mem",
            &path.display().to_string(),
            if track == Track::A { "a" } else { "b" },
            "8",
        ])
        .output()?;
    if !out.status.success() {
        bail!("mem : {}", String::from_utf8_lossy(&out.stderr));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let v: Vec<u64> = text
        .split_whitespace()
        .filter_map(|x| x.parse().ok())
        .collect();
    match v.as_slice() {
        [a, b, c] => Ok((*a, *b, *c)),
        _ => bail!("mem : sortie {text:?}"),
    }
}

// ---------------------------------------------------------------------------
// Écarts avec la règle pure.
// ---------------------------------------------------------------------------

/// Requête tirée au hasard : morceaux de messages réels (casse, accents,
/// troncatures, ponctuation, emojis), mots du vocabulaire, cas limites.
fn random_query(rng: &mut Rng, generator: &Generator, bodies: &[(u64, u32, String)]) -> String {
    let r = rng.unit();
    let mut q = String::new();
    if r < 0.6 {
        let (_, _, body) = rng.pick(bodies);
        let tokens: Vec<&str> = body.split_whitespace().collect();
        let n = 1 + rng.below(3);
        for _ in 0..n {
            let token = rng.pick(&tokens);
            let keep = 1 + rng.below(token.chars().count().max(1));
            let mut t: String = token.chars().take(keep).collect();
            match rng.below(4) {
                0 => t = t.to_uppercase(),
                1 => t = fold(&t),
                _ => {}
            }
            q.push_str(&t);
            q.push_str(rng.pick(&[" ", ", ", "  ", "'", " 👍 ", "-"]));
        }
    } else if r < 0.8 {
        for _ in 0..1 + rng.below(3) {
            q.push_str(generator.zipf(rng));
            q.push(' ');
        }
    } else if r < 0.9 {
        let letters = [
            'a', 'e', 'é', 'è', 'c', 'ç', 'o', 'œ', 'i', 'î', 'u', 'r', 's', 't', 'l', 'm', 'n',
            'p', 'd',
        ];
        for _ in 0..2 {
            q.push(*rng.pick(&letters));
        }
    } else {
        q.push_str(rng.pick(EXOTIC));
        if rng.chance(0.5) {
            q.push(' ');
            q.push_str(generator.zipf(rng));
        }
    }
    q.chars().take(MAX_QUERY_CHARS).collect()
}

/// Droit de lecture recalculé sans passer par `readable()` : depuis le
/// demandeur, le canal et l'identifiant du message, avec les colonnes
/// `audience` et `history` relues en base (règle de `rights.rs`,
/// `can_read_message`).
fn may_read(viewer: Viewer, audience: &str, history: &str, id: u64) -> bool {
    let sees_channel = audience == "everyone" || viewer.admin;
    let above_floor = history == "full" || id > viewer.floor;
    sees_channel && above_floor
}

/// Bilan du contrôle contre la règle pure.
struct CheckReport {
    compared: usize,
    non_empty: usize,
    refused: usize,
    pages: usize,
    paginated: usize,
    mismatches: usize,
}

impl CheckReport {
    fn fail(&mut self, what: String) {
        self.mismatches += 1;
        if self.mismatches <= 10 {
            eprintln!("  écart : {what}");
        }
    }
}

/// Messages en base : (id, canal, texte), du plus récent au plus ancien.
fn load_bodies(connection: &Connection) -> Result<Vec<(u64, u32, String)>> {
    let mut bodies = Vec::new();
    let mut stmt =
        connection.prepare("SELECT id, channel_id, body FROM messages ORDER BY id DESC")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        bodies.push((row.get::<_, i64>(0)? as u64, row.get(1)?, row.get(2)?));
    }
    Ok(bodies)
}

/// Réglages des canaux relus en base : canal → (audience, history).
fn load_policies(connection: &Connection) -> Result<HashMap<u32, (String, String)>> {
    let mut out = HashMap::new();
    let mut stmt = connection.prepare("SELECT id, audience, history FROM channels")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        out.insert(row.get(0)?, (row.get(1)?, row.get(2)?));
    }
    Ok(out)
}

/// Attendu : règle pure et droit recalculé sur tous les messages, en
/// parallèle, du plus récent au plus ancien.
fn expected_ids(
    bodies: &[(u64, u32, String)],
    folded: &[String],
    policies: &HashMap<u32, (String, String)>,
    viewer: Viewer,
    scope: Scope,
    words: &[String],
) -> Vec<u64> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = bodies.len().div_ceil(threads).max(1);
    let keep = |id: u64, channel: u32, folded: &str| {
        let in_scope = match scope {
            Scope::Channel(c) => c == channel,
            Scope::Server => true,
        };
        let readable = policies
            .get(&channel)
            .is_some_and(|(audience, history)| may_read(viewer, audience, history, id));
        in_scope && readable && matches_words(words, crate::words(folded))
    };
    std::thread::scope(|s| {
        let handles: Vec<_> = bodies
            .chunks(chunk)
            .zip(folded.chunks(chunk))
            .map(|(b, f)| {
                let keep = &keep;
                s.spawn(move || {
                    b.iter()
                        .zip(f)
                        .filter(|((id, ch, _), f)| keep(*id, *ch, f))
                        .map(|((id, _, _), _)| *id)
                        .collect::<Vec<u64>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    })
}

/// Suit les pages par `before` (4 au plus) : chaque page doit être la
/// tranche attendue, pleine sauf la dernière, et `more` doit dire s'il
/// reste des résultats. Rend (pages lues, conforme).
fn check_pages(
    connection: &Connection,
    track: Track,
    words: &[String],
    rights: &Readable,
    expected: &[u64],
) -> Result<(usize, bool)> {
    let mut before = None;
    let mut offset = 0;
    for read in 1..=4 {
        let page = search(connection, track, words, rights, before, Some(PAGE))?;
        let end = (offset + PAGE).min(expected.len());
        let more_expected = expected.len() > offset + PAGE;
        if page.ids[..] != expected[offset..end] || page.more != more_expected {
            return Ok((read, false));
        }
        if !page.more {
            return Ok((read, true));
        }
        offset = end;
        before = page.ids.last().copied();
    }
    Ok((4, true))
}

/// Modifie et supprime des messages par la piste, puis tire des requêtes
/// au hasard (demandeur, plancher et portée tirés aussi) jusqu'à 1 000
/// comparaisons réelles avec la règle pure appliquée à tous les messages.
fn check_against_rule(
    connection: &mut Connection,
    track: Track,
    generator: &Generator,
) -> Result<CheckReport> {
    let mut rng = Rng::new(2026);
    let max_id = max_id(connection)?;
    for _ in 0..2000 {
        let id = 1 + rng.next() % max_id;
        let body = generator.message(&mut rng);
        edit(connection, track, id, &body)?;
    }
    for _ in 0..1000 {
        let id = 1 + rng.next() % max_id;
        delete(connection, track, id)?;
    }
    let bodies = load_bodies(connection)?;
    let policies = load_policies(connection)?;
    let folded: Vec<String> = bodies.iter().map(|(_, _, b)| fold(b)).collect();
    let mut report = CheckReport {
        compared: 0,
        non_empty: 0,
        refused: 0,
        pages: 0,
        paginated: 0,
        mismatches: 0,
    };
    while report.compared < 1000 {
        let query = random_query(&mut rng, generator, &bodies);
        // Demandeur : un admin sur cinq ; plancher tiré, parfois nul.
        let viewer = Viewer {
            admin: rng.chance(0.2),
            floor: if rng.chance(0.1) {
                0
            } else {
                rng.next() % max_id
            },
        };
        // Portée : moitié serveur, moitié un canal tiré (réservés compris,
        // et 19 plus souvent : réservé et « depuis l'arrivée »).
        let scope = match rng.below(4) {
            0 | 1 => Scope::Server,
            2 => Scope::Channel(19),
            _ => Scope::Channel(1 + rng.below(CHANNELS as usize) as u32),
        };
        let words = query_words(&query);
        let Some(rights) = readable(viewer, scope) else {
            // Refus (`not_found`) : le canal doit être invisible pour la
            // règle recalculée.
            let Scope::Channel(c) = scope else {
                report.fail(format!("portée serveur refusée pour {viewer:?}"));
                continue;
            };
            let visible = policies
                .get(&c)
                .is_some_and(|(audience, _)| audience == "everyone" || viewer.admin);
            if visible {
                report.fail(format!("canal {c} refusé à tort pour {viewer:?}"));
            }
            report.refused += 1;
            continue;
        };
        let expected = expected_ids(&bodies, &folded, &policies, viewer, scope, &words);
        let got = search(connection, track, &words, &rights, None, None)?;
        report.compared += 1;
        if !expected.is_empty() {
            report.non_empty += 1;
        }
        if got.ids != expected {
            report.fail(format!(
                "{query:?} {scope:?} {viewer:?} → mots {words:?}, attendu {}, obtenu {}",
                expected.len(),
                got.ids.len()
            ));
        }
        if report.compared.is_multiple_of(5) {
            let (pages, ok) = check_pages(connection, track, &words, &rights, &expected)?;
            report.pages += pages;
            report.paginated += 1;
            if !ok {
                report.fail(format!("pagination {query:?} {scope:?}"));
            }
        }
        // La règle pure telle quelle (texte brut) sur un message tiré.
        let (id, _, body) = rng.pick(&bodies);
        if matches(&query, body) != matches_words(&words, crate::words(&fold(body))) {
            report.fail(format!("règle/mots : message {id}, {query:?}"));
        }
    }
    Ok(report)
}

// ---------------------------------------------------------------------------
// Index vivant et suppression d'un canal.
// ---------------------------------------------------------------------------

/// Envois du vieillissement de l'index (un par un, sans `optimize`).
const AGING_SENDS: usize = 100_000;

/// Vieillit une base : `AGING_SENDS` envois un par un (une transaction
/// chacun), puis un dixième de modifications et un vingtième de
/// suppressions tirées. Index tenu à jour si `track` est donné, sinon base
/// sans index (référence de poids). Rend la durée en secondes.
fn age(connection: &mut Connection, track: Option<Track>, generator: &Generator) -> Result<f64> {
    let mut rng = Rng::new(77);
    let start = Instant::now();
    for k in 0..AGING_SENDS {
        let body = generator.message(&mut rng);
        let channel = 1 + (k as u32 % CHANNELS);
        match track {
            Some(t) => send(connection, t, channel, 3, &body, true)?,
            None => send(connection, Track::A, channel, 3, &body, false)?,
        };
    }
    let max = max_id(connection)?;
    for _ in 0..AGING_SENDS / 10 {
        let id = 1 + rng.next() % max;
        let body = generator.message(&mut rng);
        match track {
            Some(t) => edit(connection, t, id, &body)?,
            None => {
                connection.execute(
                    "UPDATE messages SET body = ?2, edited_at = 1 WHERE id = ?1",
                    params![id as i64, body],
                )?;
            }
        }
    }
    for _ in 0..AGING_SENDS / 20 {
        let id = 1 + rng.next() % max;
        match track {
            Some(t) => delete(connection, t, id)?,
            None => {
                connection.execute("DELETE FROM messages WHERE id = ?1", [id as i64])?;
            }
        }
    }
    Ok(start.elapsed().as_secs_f64())
}

/// Vide le WAL et ferme la connexion, pour copier le fichier seul.
fn close_for_copy(connection: Connection) -> Result<()> {
    connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    connection.close().map_err(|(_, e)| e)?;
    Ok(())
}

fn copy_db(from: &Path, to: &Path) -> Result<()> {
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", to.display()));
    }
    std::fs::copy(from, to)?;
    Ok(())
}

/// Trigger proposé pour T64 : la ligne d'index part avec le message, y
/// compris quand le message part par la cascade d'un canal supprimé.
const DELETE_TRIGGER: &str = "CREATE TRIGGER message_words_after_delete AFTER DELETE ON messages
BEGIN
    DELETE FROM message_words WHERE rowid = old.id;
END";

/// Suppression du canal le plus proche de 50 000 messages, sur des copies
/// neuves de `path`, sans puis avec le trigger : durée, lignes d'index
/// orphelines après la cascade.
fn measure_channel_delete(options: &Options, path: &Path, dir: &Path) -> Result<()> {
    let connection = open(path)?;
    let (channel, count): (u32, i64) = connection.query_row(
        "SELECT channel_id, count(*) AS n FROM messages GROUP BY channel_id
         ORDER BY abs(n - 50000) LIMIT 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    close_for_copy(connection)?;
    println!("Suppression du canal {channel} ({count} messages) :");
    let copy = dir.join("channel_delete.db");
    for with_trigger in [false, true] {
        let mut times = Vec::new();
        for _ in 0..options.runs {
            copy_db(path, &copy)?;
            let mut connection = open(&copy)?;
            if with_trigger {
                connection.execute_batch(DELETE_TRIGGER)?;
            }
            let recursive: i64 =
                connection.query_row("PRAGMA recursive_triggers", [], |r| r.get(0))?;
            let foreign: i64 = connection.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?;
            connection.execute_batch(&format!(
                "CREATE TEMP TABLE gone AS SELECT id FROM messages WHERE channel_id = {channel}"
            ))?;
            let indexed: i64 = connection.query_row(
                "SELECT count(*) FROM message_words WHERE rowid IN (SELECT id FROM temp.gone)",
                [],
                |r| r.get(0),
            )?;
            let total_before: i64 =
                connection.query_row("SELECT count(*) FROM message_words", [], |r| r.get(0))?;
            let start = Instant::now();
            let tx = connection.transaction()?;
            tx.execute("DELETE FROM channels WHERE id = ?1", [channel])?;
            tx.commit()?;
            times.push(ms(start.elapsed()));
            let left: i64 = connection.query_row(
                "SELECT count(*) FROM messages WHERE channel_id = ?1",
                [channel],
                |r| r.get(0),
            )?;
            let orphans: i64 = connection.query_row(
                "SELECT count(*) FROM message_words WHERE rowid IN (SELECT id FROM temp.gone)",
                [],
                |r| r.get(0),
            )?;
            let total_after: i64 =
                connection.query_row("SELECT count(*) FROM message_words", [], |r| r.get(0))?;
            println!(
                "  {} (recursive_triggers={recursive}, foreign_keys={foreign}) : {:.0} ms, messages restants {left}, lignes d'index du canal {indexed} → orphelines {orphans} (index {total_before} → {total_after})",
                if with_trigger {
                    "avec trigger"
                } else {
                    "sans trigger"
                },
                times[times.len() - 1]
            );
        }
        println!(
            "Suppression du canal, {} (ms) : {}",
            if with_trigger {
                "avec trigger"
            } else {
                "sans trigger"
            },
            fmt_runs(&times)
        );
    }
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", copy.display()));
    }
    Ok(())
}

/// Index vivant : vieillit la base de la piste (et une copie de la base
/// sans index, pour le poids), remesure pages et envois, puis mesure ce
/// que coûte un `optimize` sur cet index.
/// `paths` : (base de la piste, base sans index, dossier d'essai).
fn live_section(
    options: &Options,
    track: Track,
    paths: (&Path, &Path, &Path),
    queries: &QuerySet,
    viewer: Viewer,
    generator: &Generator,
    rng: &mut Rng,
) -> Result<()> {
    let (path, base, dir) = paths;
    println!(
        "\n--- Index vivant : {AGING_SENDS} envois indexés un par un, {} modifications, {} suppressions, sans optimize ---",
        AGING_SENDS / 10,
        AGING_SENDS / 20
    );
    let plain_path = dir.join("aged_plain.db");
    copy_db(base, &plain_path)?;
    let mut plain = open(&plain_path)?;
    age(&mut plain, None, generator)?;
    let plain_size = db_size(&plain)?;
    drop(plain);
    let mut connection = open(path)?;
    let seconds = age(&mut connection, Some(track), generator)?;
    let size = db_size(&connection)?;
    println!("Vieillissement de la piste : {seconds:.1} s");
    println!(
        "Poids, index vivant : {:.1} Mo sans index (même vieillissement), {:.1} Mo avec (+{:.1} %)",
        plain_size as f64 / 1e6,
        size as f64 / 1e6,
        (size as f64 / plain_size as f64 - 1.0) * 100.0
    );
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", plain_path.display()));
    }
    measure_pages_and_sends(
        options,
        track,
        &mut connection,
        queries,
        viewer,
        generator,
        rng,
    )?;
    drop(connection);
    Ok(())
}

/// Durée d'un `optimize` sur l'index vivant (une copie par passe), puis
/// poids après.
fn measure_optimize(options: &Options, path: &Path, dir: &Path) -> Result<()> {
    let copy = dir.join("optimize.db");
    let mut times = Vec::new();
    let mut size = 0;
    for _ in 0..options.runs {
        copy_db(path, &copy)?;
        let connection = open(&copy)?;
        let start = Instant::now();
        connection.execute(
            "INSERT INTO message_words (message_words) VALUES ('optimize')",
            [],
        )?;
        times.push(start.elapsed().as_secs_f64());
        size = db_size(&connection)?;
    }
    println!(
        "optimize sur l'index vivant (s) : {} ; poids après : {:.1} Mo (pages libres non rendues sans VACUUM)",
        fmt_runs(&times),
        size as f64 / 1e6
    );
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", copy.display()));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Programme.
// ---------------------------------------------------------------------------

struct Options {
    messages: usize,
    runs: usize,
    tracks: Vec<Track>,
    fts: String,
    concurrent_seconds: u64,
    skip_check: bool,
    concurrent_only: bool,
}

fn parse_options() -> Result<Options> {
    let mut options = Options {
        messages: 1_000_000,
        runs: 3,
        tracks: vec![Track::A, Track::B],
        fts: ", detail=none, prefix='2'".to_owned(),
        concurrent_seconds: 15,
        skip_check: false,
        concurrent_only: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().context("valeur manquante");
        match arg.as_str() {
            "--messages" => options.messages = value()?.parse()?,
            "--runs" => options.runs = value()?.parse()?,
            "--fts" => options.fts = value()?,
            "--seconds" => options.concurrent_seconds = value()?.parse()?,
            "--skip-check" => options.skip_check = true,
            "--concurrent-only" => options.concurrent_only = true,
            "--tracks" => {
                options.tracks = value()?
                    .split(',')
                    .map(|t| match t {
                        "a" => Ok(Track::A),
                        "b" => Ok(Track::B),
                        _ => bail!("piste inconnue {t}"),
                    })
                    .collect::<Result<_>>()?;
            }
            _ => bail!("option inconnue {arg}"),
        }
    }
    Ok(options)
}

fn fmt_runs(values: &[f64]) -> String {
    let parts: Vec<String> = values.iter().map(|v| format!("{v:.2}")).collect();
    let worst = values.iter().copied().fold(f64::NAN, f64::max);
    format!(
        "médiane {:.2}, pire {:.2} ({})",
        median(values),
        worst,
        parts.join(" / ")
    )
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("mem") {
        let track = if args.get(3).map(String::as_str) == Some("b") {
            Track::B
        } else {
            Track::A
        };
        let seconds = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(8);
        return memory_child(Path::new(args.get(2).context("chemin")?), track, seconds);
    }
    let options = parse_options()?;
    if options.messages < 1_000_000 {
        println!(
            "!!! PASSE D'ESSAI : {} messages (< 1 000 000), SES CHIFFRES NE COMPTENT PAS !!!",
            options.messages
        );
    }
    check_text_rules()?;
    println!("Règle : cas limites et idempotence du pliage vérifiés.");

    let dir = tempfile::Builder::new().prefix("disvoice-t57-").tempdir()?;
    println!("Dossier d'essai : {}", dir.path().display());
    let base = dir.path().join("base.db");
    let generator = Generator::new(1);
    let start = Instant::now();
    let (avg_chars, base_size) = generate(&base, options.messages, &generator)?;
    println!(
        "Base : {} messages, {:.1} caractères en moyenne, {:.1} Mo, générée en {:.1} s",
        options.messages,
        avg_chars,
        base_size as f64 / 1e6,
        start.elapsed().as_secs_f64()
    );

    for &track in &options.tracks {
        run_track(&options, track, dir.path(), &base, base_size, &generator)?;
    }
    println!("\nDossier d'essai supprimé : {}", dir.path().display());
    Ok(())
}

fn run_track(
    options: &Options,
    track: Track,
    dir: &Path,
    base: &Path,
    base_size: u64,
    generator: &Generator,
) -> Result<()> {
    println!(
        "\n=== Piste {track:?} {} ===",
        if track == Track::A { &options.fts } else { "" }
    );
    let path: PathBuf = dir.join(format!("track_{track:?}.db"));
    // Construction de l'index, 3 fois sur une copie neuve.
    let mut builds = Vec::new();
    let mut size = 0;
    for _ in 0..options.runs {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
        std::fs::copy(base, &path)?;
        let mut connection = open(&path)?;
        let start = Instant::now();
        build_index(&mut connection, track, &options.fts)?;
        builds.push(start.elapsed().as_secs_f64());
        if track == Track::B {
            size = db_size(&connection)?;
            connection.execute_batch("VACUUM")?;
        }
        let vacuumed = db_size(&connection)?;
        if track == Track::A {
            size = vacuumed;
        } else {
            println!(
                "Piste B : {:.1} Mo avant VACUUM, {:.1} Mo après",
                size as f64 / 1e6,
                vacuumed as f64 / 1e6
            );
            size = vacuumed;
        }
    }
    println!("Construction de l'index (s) : {}", fmt_runs(&builds));
    println!(
        "Poids : {:.1} Mo sans index, {:.1} Mo avec (+{:.1} %)",
        base_size as f64 / 1e6,
        size as f64 / 1e6,
        (size as f64 / base_size as f64 - 1.0) * 100.0
    );

    let mut connection = open(&path)?;
    let max_id = max_id(&connection)?;
    let viewer = bench_viewer(max_id);
    let queries = QuerySet::new(generator, &connection)?;
    explain(&connection, track, &queries, viewer)?;

    let mut rng = Rng::new(5);
    if !options.concurrent_only {
        println!("\n--- Index juste construit, après optimize ---");
        measure_pages_and_sends(
            options,
            track,
            &mut connection,
            &queries,
            viewer,
            generator,
            &mut rng,
        )?;
    }
    drop(connection);
    if !options.concurrent_only {
        live_section(
            options,
            track,
            (&path, base, dir),
            &queries,
            viewer,
            generator,
            &mut rng,
        )?;
        println!("\n--- Suite sur l'index vivant ---");
    }
    concurrent_section(options, track, &path, &queries, viewer, generator, &mut rng)?;
    if options.concurrent_only {
        return Ok(());
    }
    memory_and_check(options, track, &path, generator)?;
    if track == Track::A {
        measure_optimize(options, &path, dir)?;
        measure_channel_delete(options, &path, dir)?;
    }
    Ok(())
}

/// Pages de 25 et surcoût de l'envoi.
fn measure_pages_and_sends(
    options: &Options,
    track: Track,
    connection: &mut Connection,
    queries: &QuerySet,
    viewer: Viewer,
    generator: &Generator,
    rng: &mut Rng,
) -> Result<()> {
    let reps = if track == Track::A { 5 } else { 1 };
    let mut runs: Vec<Vec<(String, f64, f64, usize)>> = Vec::new();
    for _ in 0..options.runs {
        runs.push(measure_queries(connection, track, queries, viewer, reps)?);
    }
    println!(
        "Page de 25, p95 en ms, cache chaud (médiane et pire des p95 sur {} passes ; {} requêtes par passe) :",
        options.runs,
        20 * reps
    );
    for (i, (name, _, _, hits)) in runs[0].iter().enumerate() {
        let p95s: Vec<f64> = runs.iter().map(|r| r[i].1).collect();
        let meds: Vec<f64> = runs.iter().map(|r| r[i].2).collect();
        println!(
            "  {name:<40} p95 {}  | médiane {:.2} | {hits} résultats en moyenne",
            fmt_runs(&p95s),
            median(&meds)
        );
    }

    let mut overheads = Vec::new();
    for _ in 0..options.runs {
        let bodies: Vec<String> = (0..2000).map(|_| generator.message(rng)).collect();
        let (plain, indexed) = measure_send(connection, track, &bodies)?;
        println!("  envoi : sans index {plain:.4} ms, avec {indexed:.4} ms (médianes)");
        overheads.push(indexed - plain);
    }
    println!("Surcoût médian de l'envoi (ms) : {}", fmt_runs(&overheads));
    Ok(())
}

/// Écritures et recherches simultanées, connexion unique puis lecture à part.
fn concurrent_section(
    options: &Options,
    track: Track,
    path: &Path,
    queries: &QuerySet,
    viewer: Viewer,
    generator: &Generator,
    rng: &mut Rng,
) -> Result<()> {
    for separate in [false, true] {
        let mut p95 = Vec::new();
        for _ in 0..options.runs {
            let bodies: Vec<String> = (0..options.concurrent_seconds as usize * 50 + 10)
                .map(|_| generator.message(rng))
                .collect();
            let r = measure_concurrent(
                path,
                track,
                separate,
                options.concurrent_seconds,
                bodies,
                queries.mixed(),
                viewer,
            )?;
            println!(
                "  {} : envoi p95 {:.2} ms (médiane {:.2}, {} envois), recherche p95 {:.1} ms ({} recherches en {:.1} s)",
                if separate {
                    "connexion de lecture à part"
                } else {
                    "connexion unique"
                },
                r.send_p95,
                r.send_median,
                r.sends,
                r.search_p95,
                r.searches,
                r.seconds
            );
            p95.push(r.send_p95);
        }
        println!(
            "Envoi p95 pendant 10 recherches/s (5 classes, serveur et canal en alternance), {} (ms) : {}",
            if separate {
                "connexion de lecture à part"
            } else {
                "connexion unique"
            },
            fmt_runs(&p95)
        );
    }

    Ok(())
}

/// Mémoire pendant la recherche et écarts avec la règle pure.
fn memory_and_check(
    options: &Options,
    track: Track,
    path: &Path,
    generator: &Generator,
) -> Result<()> {
    let mut maxes = Vec::new();
    for _ in 0..options.runs {
        let (before, max, n) = measure_memory(path, track)?;
        println!(
            "  mémoire : {:.1} Mo à l'ouverture, {:.1} Mo au plus pendant {n} recherches (surcoût {:.1} Mo)",
            before as f64 / 1024.0,
            max as f64 / 1024.0,
            max.saturating_sub(before) as f64 / 1024.0
        );
        maxes.push(max as f64 / 1024.0);
    }
    println!(
        "Mémoire pendant la recherche, processus nu (banc seul, pas le serveur) : résidente max (Mo) : {}",
        fmt_runs(&maxes)
    );

    // Écarts avec la règle pure.
    if !options.skip_check {
        let mut connection = open(path)?;
        let start = Instant::now();
        let r = check_against_rule(&mut connection, track, generator)?;
        println!(
            "Écarts avec la règle pure : {} ; {} requêtes comparées (dont {} à résultat non vide), {} refus de canal vérifiés, {} suites de pages vérifiées ({} pages), après 2 000 modifications et 1 000 suppressions, en {:.0} s",
            r.mismatches,
            r.compared,
            r.non_empty,
            r.refused,
            r.paginated,
            r.pages,
            start.elapsed().as_secs_f64()
        );
    }
    Ok(())
}

/// Plan de requête, pour vérifier que FTS5 mène et que le tri est gratuit.
fn explain(
    connection: &Connection,
    track: Track,
    queries: &QuerySet,
    viewer: Viewer,
) -> Result<()> {
    let rights = readable(viewer, Scope::Server).context("droits")?;
    let words = &queries.three[0];
    let sql = match track {
        Track::A => sql_a(true),
        Track::B => sql_b(words.len()),
    };
    let mut stmt = connection.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
    let mut values: Vec<Box<dyn rusqlite::ToSql>> = vec![
        Box::new(fts_query(words)),
        Box::new(i64::MAX),
        Box::new(json_list(&rights.full)),
        Box::new(json_list(&rights.since_join)),
        Box::new(rights.floor as i64),
        Box::new(0),
    ];
    match track {
        Track::A => values.push(Box::new(26)),
        Track::B => {
            for w in words {
                values.push(Box::new(format!("%{w}%")));
            }
        }
    }
    let mut rows = stmt.query(rusqlite::params_from_iter(values.iter()))?;
    println!("Plan de la requête :");
    while let Some(row) = rows.next()? {
        let detail: String = row.get(3)?;
        println!("  {detail}");
    }
    Ok(())
}
