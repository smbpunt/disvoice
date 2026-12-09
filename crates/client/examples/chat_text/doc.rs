//! Messages d'essai déjà « analysés » : le prototype mesure le dessin, pas
//! l'analyseur (T58). Fil de 300 messages d'environ 500 caractères, tirés
//! d'une graine fixe, qui mêlent les 8 mises en forme, des liens, des
//! emojis et des mentions.

/// Morceau d'un paragraphe.
#[derive(Clone, Debug)]
pub enum Span {
    Text {
        text: String,
        bold: bool,
        italic: bool,
        strike: bool,
    },
    Code(String),
    Link(String),
    Spoiler(String),
    Mention(String),
}

/// Bloc d'un message.
#[derive(Clone, Debug)]
pub enum Block {
    Para(Vec<Span>),
    Quote(Vec<Span>),
    Code(String),
    List(Vec<Vec<Span>>),
}

#[derive(Clone, Debug)]
pub struct Message {
    pub author: &'static str,
    pub time: String,
    pub blocks: Vec<Block>,
}

impl Message {
    /// Nombre de caractères du texte tel qu'il serait écrit (signes compris,
    /// approximativement : un signe par bord).
    pub fn chars(&self) -> usize {
        self.blocks
            .iter()
            .map(|b| match b {
                Block::Para(s) | Block::Quote(s) => spans_chars(s) + 2,
                Block::Code(c) => c.chars().count() + 8,
                Block::List(items) => items.iter().map(|s| spans_chars(s) + 3).sum(),
            })
            .sum()
    }
}

fn spans_chars(spans: &[Span]) -> usize {
    spans
        .iter()
        .map(|s| match s {
            Span::Text {
                text,
                bold,
                italic,
                strike,
            } => {
                text.chars().count()
                    + 4 * usize::from(*bold)
                    + 2 * usize::from(*italic)
                    + 4 * usize::from(*strike)
            }
            Span::Code(t) => t.chars().count() + 2,
            Span::Link(t) | Span::Mention(t) => t.chars().count(),
            Span::Spoiler(t) => t.chars().count() + 4,
        })
        .sum()
}

/// Générateur pseudo-aléatoire (xorshift), pour un fil reproductible.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

const WORDS: &[&str] = &[
    "salon",
    "réunion",
    "demain",
    "écoute",
    "été",
    "café",
    "projet",
    "serveur",
    "voix",
    "équipe",
    "déjà",
    "très",
    "bientôt",
    "à",
    "propos",
    "de",
    "la",
    "version",
    "réglage",
    "fenêtre",
    "message",
    "première",
    "dernière",
    "élève",
    "forêt",
    "garçon",
    "noël",
    "où",
    "ça",
    "marche",
    "plutôt",
    "bien",
    "le",
    "son",
    "coupé",
    "partage",
    "écran",
    "dîner",
    "ce",
    "soir",
    "quelqu'un",
    "sait",
    "pourquoi",
    "micro",
    "grésille",
    "après",
    "mise",
    "à",
    "jour",
    "tâche",
    "relecture",
    "testé",
];
const EMOJIS: &[&str] = &["😀", "🎉", "👍", "🔥", "❤️", "🚀", "🇫🇷", "👨‍👩‍👧", "🤔", "✅"];
const AUTHORS: &[&str] = &["alice", "bastien", "chloé", "david", "émilie", "farid"];
const CODE: &[&str] = &[
    "let x = 42;",
    "cargo test",
    "fn main()",
    "git push",
    "SELECT * FROM t",
];

fn words(rng: &mut Rng, n: usize) -> String {
    let mut out = String::new();
    for i in 0..n {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(WORDS[rng.below(WORDS.len())]);
        if rng.below(9) == 0 {
            out.push(' ');
            out.push_str(EMOJIS[rng.below(EMOJIS.len())]);
        }
    }
    out
}

fn plain(text: String) -> Span {
    Span::Text {
        text,
        bold: false,
        italic: false,
        strike: false,
    }
}

fn styled(text: String, bold: bool, italic: bool, strike: bool) -> Span {
    Span::Text {
        text,
        bold,
        italic,
        strike,
    }
}

/// Paragraphe riche : gras, italique, barré, code, lien, spoiler, mention,
/// emojis, liés par du texte ordinaire.
fn rich_para(rng: &mut Rng, ix: usize) -> Vec<Span> {
    let mut spans = vec![
        plain(format!("{} ", words(rng, 6))),
        styled(words(rng, 2), true, false, false),
        plain(format!(" {} ", words(rng, 4))),
        styled(words(rng, 3), false, true, false),
        plain(format!(" {} ", words(rng, 3))),
        Span::Mention(format!("@{}", AUTHORS[rng.below(AUTHORS.len())])),
        plain(format!(" {} ", words(rng, 5))),
        Span::Link(format!(
            "https://exemple.fr/salon/{ix}/page-{}",
            rng.below(1000)
        )),
        plain(format!(" {} ", words(rng, 4))),
        styled(words(rng, 2), false, false, true),
        plain(format!(" {} ", words(rng, 3))),
        Span::Code(CODE[rng.below(CODE.len())].to_string()),
        plain(format!(" {} ", words(rng, 4))),
        Span::Spoiler(words(rng, 3)),
        plain(format!(
            " {} {}",
            words(rng, 5),
            EMOJIS[rng.below(EMOJIS.len())]
        )),
    ];
    // Un second lien de temps en temps, pour varier les plages cliquables.
    if rng.below(3) == 0 {
        spans.push(plain(" voir ".to_string()));
        spans.push(Span::Link(format!("https://docs.exemple.org/{ix}")));
    }
    spans
}

/// Fil de `count` messages, le dernier montrant les 8 mises en forme de
/// façon compacte (vitrine de la capture).
pub fn thread(count: usize, seed: u64) -> Vec<Message> {
    let mut rng = Rng::new(seed);
    let mut out = Vec::with_capacity(count);
    for ix in 0..count {
        let mut blocks = vec![Block::Para(rich_para(&mut rng, ix))];
        match ix % 4 {
            0 => blocks.push(Block::Quote(vec![
                plain(format!("{} ", words(&mut rng, 8))),
                styled(words(&mut rng, 2), true, false, false),
                plain(format!(" {} ", words(&mut rng, 4))),
                Span::Spoiler(words(&mut rng, 2)),
                plain(format!(" {}", words(&mut rng, 3))),
            ])),
            1 => blocks.push(Block::Code(format!(
                "fn essai_{ix}() {{\n    let voix = \"{}\";\n    println!(\"{{voix}}\");\n}}",
                words(&mut rng, 2)
            ))),
            2 => {
                let mut items: Vec<Vec<Span>> =
                    (0..3).map(|_| vec![plain(words(&mut rng, 5))]).collect();
                items[1].push(plain(" ".into()));
                items[1].push(Span::Link(format!("https://liste.exemple.fr/{ix}")));
                blocks.push(Block::List(items));
            }
            _ => blocks.push(Block::Para(vec![plain(words(&mut rng, 14))])),
        }
        out.push(Message {
            author: AUTHORS[ix % AUTHORS.len()],
            time: format!("{:02}:{:02}", 8 + ix / 60 % 12, ix % 60),
            blocks,
        });
    }
    if let Some(last) = out.last_mut() {
        *last = showcase();
    }
    out
}

/// Message vitrine : chaque mise en forme isolée et nommée.
fn showcase() -> Message {
    Message {
        author: "bastien",
        time: "21:40".to_string(),
        blocks: vec![
            Block::Para(vec![
                plain("Normal, ".into()),
                styled("gras".into(), true, false, false),
                plain(", ".into()),
                styled("italique".into(), false, true, false),
                plain(", ".into()),
                styled("barré".into(), false, false, true),
                plain(", ".into()),
                Span::Code("code en ligne".into()),
                plain(", spoiler : ".into()),
                Span::Spoiler("texte caché".into()),
                plain(", lien ".into()),
                Span::Link("https://exemple.fr".into()),
                plain(", mention ".into()),
                Span::Mention("@alice".into()),
                plain(", emojis 😀🎉👍🇫🇷👨‍👩‍👧 dans la phrase.".into()),
            ]),
            Block::Code("fn main() {\n    println!(\"bloc de code\");\n}".into()),
            Block::Quote(vec![plain("Une citation, sur une ligne.".into())]),
            Block::List(vec![
                vec![plain("premier point de la liste".into())],
                vec![plain("second point".into())],
            ]),
        ],
    }
}

/// Brouillon de `chars` caractères environ sur `lines` lignes, de longueurs
/// variées (certaines se replient à la largeur de la saisie).
pub fn draft(chars: usize, lines: usize, seed: u64) -> Vec<String> {
    let mut rng = Rng::new(seed);
    let per = chars / lines;
    let mut out: Vec<String> = Vec::with_capacity(lines);
    for i in 0..lines {
        // Longueurs de 0,3 à 2 fois la moyenne, pour avoir des lignes repliées.
        let target = if i % 5 == 0 {
            per * 2
        } else {
            per * (3 + rng.below(9)) / 10
        };
        let mut line = String::new();
        while line.chars().count() < target {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(WORDS[rng.below(WORDS.len())]);
        }
        out.push(line);
    }
    // Une ligne vide, pour les clics.
    if let Some(line) = out.get_mut(EMPTY_LINE) {
        line.clear();
    }
    // Ajuste la longueur totale (sauts de ligne compris) à `chars`.
    let total = |v: &Vec<String>| v.iter().map(|l| l.chars().count()).sum::<usize>() + v.len() - 1;
    while total(&out) > chars {
        let longest = (0..out.len())
            .max_by_key(|&i| out[i].chars().count())
            .unwrap_or(0);
        out[longest].pop();
    }
    while total(&out) < chars {
        let i = rng.below(out.len());
        if i != EMPTY_LINE {
            out[i].push('e');
        }
    }
    out
}

/// Rang de la ligne vide du brouillon.
pub const EMPTY_LINE: usize = 10;
