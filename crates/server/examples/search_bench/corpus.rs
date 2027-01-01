//! Bench corpus, taken from the T57 prototype (`proto/v1.5`): pseudo-random
//! generator, accented French vocabulary in a Zipf law, edge
//! cases, and a database of a million messages written in schema 0007.

use std::collections::HashSet;
use std::path::Path;

use anyhow::{Context, Result};
use disvoice_text::{Query, fold};
use rusqlite::{Connection, params};

/// Seed of the T57 generator: same vocabulary, hence same frequent
/// words and same rare words.
pub(crate) const SEED: u64 = 1;

/// Pseudo-random generator (SplitMix64), reproducible.
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed)
    }
    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub(crate) fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    pub(crate) fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }
    pub(crate) fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub(crate) fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// Common French words, from most to least frequent (approximate).
const COMMON: &str = "de la le et les des en un une du est à que pour dans qui pas ce sur au il elle on avec ne se plus par je tu nous vous mais ou son sa ses leur été être avoir fait faire comme tout très bien aussi même après avant encore déjà jamais toujours là où quand donc car alors puis ici demain hier ça voilà oui non merci salut bonjour bonsoir peut faut veux sais crois pense dit vu mis pris fini parti venu allé arrivé resté serveur canal message vocal micro casque voix appel partage salon admin membre pseudo lien image fichier bouton réglage version mise jour soir matin semaine mois temps chose monde gens personne ami amie travail projet code test essai erreur retour question réponse recherche chat achat chaton élève école café thé crème fenêtre forêt hôpital île maïs noël naïf cœur œuvre sœur garçon français leçon reçu façade début préféré réunion problème système mémoire numéro idée réseau vidéo écran clé entrée journée soirée année épinglé réglé résultat paramètre téléphone général sécurité qualité activité événement élément intérêt côté goût août hôtel château bâtiment tâche fête tête honnête prêt arrêt chaîne maître connaître boîte sûr mûr déçu aperçu gâteau pâte âge âme près exprès succès accès procès progrès collègue règle siècle mère père frère lumière première dernière manière matière rivière prière soleil plage montagne voiture vélo train gare ville pays maison cuisine repas dîner déjeuner musique chanson film série livre jeu partie équipe match victoire défaite";

/// Syllables of the synthetic words of the long tail.
const SYLLABLES: &[&str] = &[
    "ba", "bé", "bri", "ca", "ché", "ço", "cru", "da", "dé", "dra", "é", "è", "fa", "fê", "gè",
    "gri", "la", "lé", "lu", "ma", "mè", "mo", "na", "né", "no", "pa", "pé", "pli", "ra", "ré",
    "ro", "sa", "sé", "su", "ta", "té", "tro", "va", "vé", "vo", "zo", "œu", "an", "on", "in",
    "eau", "ou", "ille", "tion", "ment", "ête", "oî", "ûr", "ïe", "qua", "gue", "ki", "xa", "yé",
    "ja", "jo", "chu", "gn", "ph", "tz", "wa",
];

/// Rare tokens and edge cases, slipped into the messages.
pub(crate) const EXOTIC: &[&str] = &[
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

/// Vocabulary (common words then long tail) and Zipf law.
pub(crate) struct Generator {
    pub(crate) vocab: Vec<String>,
    cumulative: Vec<f64>,
}

/// Total number of words of the vocabulary.
const VOCAB: usize = 30_000;

impl Generator {
    pub(crate) fn new(seed: u64) -> Self {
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

    pub(crate) fn zipf(&self, rng: &mut Rng) -> &str {
        let total = self.cumulative[VOCAB - 1];
        let x = rng.unit() * total;
        let i = self.cumulative.partition_point(|&c| c < x).min(VOCAB - 1);
        &self.vocab[i]
    }

    /// A message of about 80 characters on average.
    pub(crate) fn message(&self, rng: &mut Rng) -> String {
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

/// Bench channels: 20 text channels; 1 to 4 and 19 "since arrival";
/// 19 and 20 reserved to admins (19 is thus both reserved and "since
/// arrival"), like T57.
pub(crate) const CHANNELS: u32 = 20;

pub(crate) fn since_join(channel: u32) -> bool {
    channel <= 4 || channel == 19
}

pub(crate) fn reserved(channel: u32) -> bool {
    channel >= 19
}

/// Channels of the configuration file.
pub(crate) fn channels_toml() -> String {
    (1..=CHANNELS)
        .map(|c| {
            let history = if since_join(c) { "since_join" } else { "full" };
            let view = if reserved(c) {
                "[]"
            } else {
                "[\"Tout le monde\"]"
            };
            format!(
                "[[channels]]\nname = \"canal-{c}\"\ntype = \"text\"\n\
                 history = \"{history}\"\nview = {view}\n"
            )
        })
        .collect()
}

/// Database identifier of channel `canal-{c}`.
pub(crate) fn channel_id(connection: &Connection, c: u32) -> Result<i64> {
    let name = format!("canal-{c}");
    connection
        .query_row("SELECT id FROM channels WHERE name = ?1", [&name], |r| {
            r.get(0)
        })
        .with_context(|| format!("channel {name}"))
}

/// Size of the database file, journal emptied first.
pub(crate) fn db_size(path: &Path) -> Result<u64> {
    let connection = Connection::open(path)?;
    connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    let pages: i64 = connection.query_row("PRAGMA page_count", [], |r| r.get(0))?;
    let size: i64 = connection.query_row("PRAGMA page_size", [], |r| r.get(0))?;
    Ok(u64::try_from(pages * size)?)
}

/// Channel drawn from a soft Zipf law (1/rank^0.7, ranks shuffled).
fn pick_channel(rng: &mut Rng) -> u32 {
    const ORDER: [u32; 20] = [
        7, 1, 12, 19, 3, 15, 9, 20, 5, 2, 17, 11, 4, 14, 8, 18, 6, 13, 10, 16,
    ];
    let weights = (1..=ORDER.len()).map(|r| 1.0 / (r as f64).powf(0.7));
    let total: f64 = weights.clone().sum();
    let mut x = rng.unit() * total;
    for (w, &c) in weights.zip(&ORDER) {
        if x < w {
            return c;
        }
        x -= w;
    }
    ORDER[ORDER.len() - 1]
}

/// Brings the database created by the server back to schema 0007 (without the search
/// index), writes `n` messages of `authors` into it, and sets the floor of
/// `members` at half of the history (T57: member who joined
/// mid-way). Returns the mean length of a message, in characters.
/// Same draw as T57 (generator 1, randomness 42 advanced by the 60 user
/// keys, author among 60): same texts, same channels.
pub(crate) fn fill(path: &Path, n: usize, authors: &[i64], members: &[i64]) -> Result<f64> {
    let generator = Generator::new(SEED);
    let mut connection = Connection::open(path)?;
    connection.execute_batch(
        "DROP TRIGGER message_words_after_delete;
         DROP TABLE message_words;
         PRAGMA user_version = 7;",
    )?;
    let ids: Vec<i64> = (1..=CHANNELS)
        .map(|c| channel_id(&connection, c))
        .collect::<Result<_>>()?;
    let mut rng = Rng::new(42);
    for _ in 0..60 * 32 {
        rng.next();
    }
    let mut chars = 0usize;
    let tx = connection.transaction()?;
    {
        let mut insert = tx.prepare(
            "INSERT INTO messages (channel_id, author_id, body, created_at) VALUES (?1, ?2, ?3, ?4)",
        )?;
        for i in 0..n {
            let channel = pick_channel(&mut rng);
            let mut body = generator.message(&mut rng);
            // Frequent word of the reserved channels only: worst case of the rights.
            if reserved(channel) && rng.chance(0.3) {
                body.push_str(" confidentiel");
            }
            chars += body.chars().count();
            let author = authors[rng.below(60) % authors.len()];
            let at = 1_700_000_000_000i64 + i64::try_from(i)? * 1000;
            insert.execute(params![ids[channel as usize - 1], author, body, at])?;
            if i + 1 == n / 2 {
                let floor = tx.last_insert_rowid();
                for member in members {
                    tx.execute(
                        "UPDATE channel_access SET floor_message_id = ?2 WHERE user_id = ?1",
                        params![member, floor],
                    )?;
                }
            }
        }
    }
    tx.commit()?;
    Ok(chars as f64 / n as f64)
}

/// Searches of three words, drawn like T57: identifiers at random
/// in the whole database (randomness 99), three words of at least two characters
/// taken from the same message.
pub(crate) fn three_word_queries(path: &Path, count: usize) -> Result<Vec<String>> {
    let connection = Connection::open(path)?;
    let max: i64 = connection.query_row("SELECT MAX(id) FROM messages", [], |r| r.get(0))?;
    let mut rng = Rng::new(99);
    let mut queries = Vec::with_capacity(count);
    while queries.len() < count {
        let id = 1 + i64::try_from(rng.next() % u64::try_from(max)?)?;
        let body = connection.query_row("SELECT body FROM messages WHERE id = ?1", [id], |r| {
            r.get::<_, String>(0)
        });
        let Ok(body) = body else { continue };
        let mut words = Query::new(&body).words().to_vec();
        if words.len() < 3 {
            continue;
        }
        let chosen: Vec<String> = (0..3)
            .map(|_| words.remove(rng.below(words.len())))
            .collect();
        queries.push(chosen.join(" "));
    }
    Ok(queries)
}
