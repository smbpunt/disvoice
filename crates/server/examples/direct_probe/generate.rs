//! The database of the table: 2,000 members, 100,000 conversations of
//! which 1,000 for the same member (`ME`), 1,000,000 direct messages and
//! 1,000,000 channel messages, interleaved in time over two years.

use std::collections::HashSet;

use anyhow::Result;
use rusqlite::{Connection, Transaction, params};

pub(crate) const MEMBERS: i64 = 2_000;
/// The member with 1,000 conversations.
pub(crate) const ME: i64 = 1;
pub(crate) const MY_CONVERSATIONS: usize = 1_000;
const MY_GROUPS: usize = 100;
pub(crate) const CONVERSATIONS: usize = 100_000;
pub(crate) const DIRECT_MESSAGES: usize = 1_000_000;
pub(crate) const CHANNEL_MESSAGES: usize = 1_000_000;
/// Direct messages the retention pass removes (measure (c)).
pub(crate) const RETAINED_OUT: usize = 200_000;
pub(crate) const TEXT_CHANNELS: i64 = 20;
const VOICE_CHANNELS: i64 = 5;
/// First conversation id; the layout channels are below.
pub(crate) const FIRST_CONVERSATION: i64 = 1_000;
const START: i64 = 1_700_000_000_000;
const SPAN_MS: i64 = 730 * 24 * 3_600_000;

/// Reproducible pseudo-random generator (SplitMix64).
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
    pub(crate) fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn member(&mut self) -> i64 {
        2 + self.below(MEMBERS as usize - 1) as i64
    }
}

/// Fills `connection`; without `with_direct`, only the channel part (the
/// same channels, members and channel messages, for measure (d)).
pub(crate) fn build(connection: &mut Connection, with_direct: bool) -> Result<()> {
    let mut rng = Rng::new(17);
    let tx = connection.transaction()?;
    members(&tx, &mut rng)?;
    layout(&tx)?;
    let participants = if with_direct {
        conversations(&tx, &mut rng)?
    } else {
        Vec::new()
    };
    tx.commit()?;
    let mine = messages(connection, &mut rng, &participants)?;
    let tx = connection.transaction()?;
    read_states(&tx, &mut rng, &mine)?;
    tx.commit()?;
    Ok(())
}

fn members(tx: &Transaction<'_>, rng: &mut Rng) -> Result<()> {
    let mut insert = tx.prepare(
        "INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
         VALUES (?1, ?2, ?3, ?3, ?4, ?4)",
    )?;
    for id in 1..=MEMBERS {
        let mut key = [0u8; 32];
        key[..8].copy_from_slice(&id.to_le_bytes());
        key[8..16].copy_from_slice(&rng.next().to_le_bytes());
        insert.execute(params![id, key.to_vec(), format!("membre{id}"), START])?;
    }
    Ok(())
}

fn layout(tx: &Transaction<'_>) -> Result<()> {
    for category in 1..=4 {
        tx.execute(
            "INSERT INTO categories (id, name, position) VALUES (?1, ?2, ?1)",
            params![category, format!("catégorie {category}")],
        )?;
    }
    let mut insert = tx.prepare(
        "INSERT INTO channels (id, category_id, name, kind, bitrate_kbps, position)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for id in 1..=TEXT_CHANNELS + VOICE_CHANNELS {
        let voice = id > TEXT_CHANNELS;
        let (kind, bitrate) = if voice {
            ("voice", Some(64))
        } else {
            ("text", None)
        };
        insert.execute(params![
            id,
            1 + id % 4,
            format!("canal {id}"),
            kind,
            bitrate,
            id
        ])?;
    }
    Ok(())
}

/// Participants of a conversation `index`, `ME` first in his own.
fn pick_participants(rng: &mut Rng, index: usize, pairs: &mut HashSet<(i64, i64)>) -> Vec<i64> {
    if index < MY_CONVERSATIONS - MY_GROUPS {
        return vec![ME, 2 + index as i64];
    }
    let group = |rng: &mut Rng, first: Option<i64>| {
        let size = 3 + rng.below(8);
        let mut chosen: Vec<i64> = first.into_iter().collect();
        while chosen.len() < size {
            let member = rng.member();
            if !chosen.contains(&member) {
                chosen.push(member);
            }
        }
        chosen
    };
    if index < MY_CONVERSATIONS {
        return group(rng, Some(ME));
    }
    if rng.unit() < 0.1 {
        return group(rng, None);
    }
    loop {
        let (a, b) = (rng.member(), rng.member());
        let pair = (a.min(b), a.max(b));
        if a != b && pairs.insert(pair) {
            return vec![pair.0, pair.1];
        }
    }
}

/// The 100,000 conversations; returns their participants.
fn conversations(tx: &Transaction<'_>, rng: &mut Rng) -> Result<Vec<Vec<i64>>> {
    let mut channel = tx.prepare(
        "INSERT INTO channels (id, category_id, name, kind, position, place)
         VALUES (?1, NULL, '', 'text', 0, ?2)",
    )?;
    let mut conversation = tx.prepare(
        "INSERT INTO conversations (channel_id, kind, name, manager_id, created_at,
                                    last_activity, low_user_id, high_user_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6, ?7)",
    )?;
    let mut member = tx.prepare(
        "INSERT INTO conversation_members (user_id, channel_id, joined_at, hidden)
         VALUES (?1, ?2, ?3, ?4)",
    )?;
    let mut pairs = HashSet::new();
    let mut all = Vec::with_capacity(CONVERSATIONS);
    for index in 0..CONVERSATIONS {
        let id = FIRST_CONVERSATION + index as i64;
        let people = pick_participants(rng, index, &mut pairs);
        // Groups have 3 participants or more.
        let direct = people.len() == 2;
        let kind = if direct { "direct" } else { "group" };
        channel.execute(params![id, kind])?;
        let (name, manager, low, high) = if direct {
            (
                None,
                None,
                Some(people[0].min(people[1])),
                Some(people[0].max(people[1])),
            )
        } else {
            let name = (index % 2 == 0).then(|| format!("groupe {index}"));
            (name, Some(people[0]), None, None)
        };
        conversation.execute(params![id, kind, name, manager, START, low, high])?;
        for &user in &people {
            let hidden = rng.unit() < if user == ME { 0.1 } else { 0.05 };
            member.execute(params![user, id, START, hidden])?;
        }
        all.push(people);
    }
    Ok(all)
}

const WORDS: &[&str] = &[
    "salut",
    "merci",
    "demain",
    "soir",
    "ce",
    "on",
    "se",
    "voit",
    "ok",
    "partie",
    "serveur",
    "canal",
    "vocal",
    "micro",
    "jeu",
    "match",
    "équipe",
    "victoire",
    "projet",
    "code",
    "test",
    "erreur",
    "réponse",
    "question",
    "image",
    "lien",
    "fichier",
    "photo",
    "film",
    "série",
    "musique",
    "repas",
    "café",
    "train",
    "voiture",
    "week-end",
    "vacances",
    "travail",
    "réunion",
    "bonjour",
    "bonsoir",
    "oui",
    "non",
    "peut-être",
    "toujours",
    "jamais",
    "encore",
    "déjà",
    "très",
    "bien",
    "trop",
    "cool",
    "génial",
    "dommage",
    "attends",
    "regarde",
    "écoute",
    "viens",
];

fn body(rng: &mut Rng, mention: Option<i64>) -> String {
    let count = 3 + rng.below(18);
    let mut words: Vec<String> = (0..count)
        .map(|_| {
            let skewed = rng.unit().powi(3) * WORDS.len() as f64;
            WORDS[(skewed as usize).min(WORDS.len() - 1)].to_owned()
        })
        .collect();
    if let Some(user) = mention {
        words.insert(0, format!("@membre{user}"));
    }
    words.join(" ")
}

/// The place of the next message and its author; `None` for a direct
/// message in a channel-only build.
fn place(rng: &mut Rng, direct: bool, participants: &[Vec<i64>]) -> Option<(i64, i64, usize)> {
    if !direct {
        let channel = 1 + rng.below(TEXT_CHANNELS as usize) as i64;
        return Some((channel, 1 + rng.below(MEMBERS as usize) as i64, usize::MAX));
    }
    if participants.is_empty() {
        return None;
    }
    let index = if rng.unit() < 0.3 {
        let skewed = rng.unit() * rng.unit() * MY_CONVERSATIONS as f64;
        (skewed as usize).min(MY_CONVERSATIONS - 1)
    } else {
        MY_CONVERSATIONS + rng.below(CONVERSATIONS - MY_CONVERSATIONS)
    };
    let people = &participants[index];
    let author = if people[0] == ME && rng.unit() < 0.4 {
        ME
    } else {
        people[1 + rng.below(people.len() - 1)]
    };
    Some((FIRST_CONVERSATION + index as i64, author, index))
}

/// The two million messages in time order. Returns the ids of the
/// messages of each conversation of `ME`.
fn messages(
    connection: &mut Connection,
    rng: &mut Rng,
    participants: &[Vec<i64>],
) -> Result<Vec<Vec<i64>>> {
    let total = CHANNEL_MESSAGES + DIRECT_MESSAGES;
    let (mut channel_left, mut direct_left) = (CHANNEL_MESSAGES, DIRECT_MESSAGES);
    let mut last_in_place = vec![0i64; FIRST_CONVERSATION as usize + CONVERSATIONS];
    let mut mine = vec![Vec::new(); MY_CONVERSATIONS];
    let mut step = 0;
    while step < total {
        let tx = connection.transaction()?;
        let mut insert = tx.prepare_cached(
            "INSERT INTO messages (channel_id, author_id, body, created_at, reply_to)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        let mut words =
            tx.prepare_cached("INSERT INTO message_words (rowid, words) VALUES (?1, ?2)")?;
        let mut mention = tx
            .prepare_cached("INSERT INTO message_mentions (message_id, user_id) VALUES (?1, ?2)")?;
        let mut pin = tx.prepare_cached("INSERT INTO pins (message_id) VALUES (?1)")?;
        for _ in 0..100_000.min(total - step) {
            let direct = rng.below(channel_left + direct_left) < direct_left;
            let at = START + SPAN_MS * step as i64 / total as i64;
            step += 1;
            if direct {
                direct_left -= 1;
            } else {
                channel_left -= 1;
            }
            let Some((channel, author, index)) = place(rng, direct, participants) else {
                continue;
            };
            let mentioned = (rng.unit() < if direct { 0.01 } else { 0.03 }).then(|| rng.member());
            let text = body(rng, mentioned);
            let previous = last_in_place[channel as usize];
            let reply = (previous > 0 && rng.unit() < 0.05).then_some(previous);
            insert.execute(params![channel, author, text, at, reply])?;
            let id = tx.last_insert_rowid();
            last_in_place[channel as usize] = id;
            let indexed = disvoice_text::index_text(&text);
            if !indexed.is_empty() {
                words.execute(params![id, indexed])?;
            }
            if let Some(user) = mentioned {
                mention.execute(params![id, user])?;
            }
            if rng.unit() < 0.0002 {
                pin.execute([id])?;
            }
            if let Some(ids) = mine.get_mut(index) {
                ids.push(id);
            }
        }
        drop((insert, words, mention, pin));
        tx.commit()?;
    }
    Ok(mine)
}

/// Read states: everyone has read everything, except `ME`: 100 unread
/// messages per text channel, and in his conversations 35 % partly read
/// (1 to 50 unread) and 5 % never read.
fn read_states(tx: &Transaction<'_>, rng: &mut Rng, mine: &[Vec<i64>]) -> Result<()> {
    tx.execute_batch(&format!(
        "INSERT INTO read_states (user_id, channel_id, last_read_message_id)
         SELECT u.id, c.id, (SELECT MAX(id) FROM messages WHERE channel_id = c.id)
         FROM users u, channels c WHERE c.kind = 'text' AND c.place = 'layout' AND u.id <> {ME};
         INSERT INTO read_states (user_id, channel_id, last_read_message_id)
         SELECT {ME}, c.id, (SELECT id FROM messages WHERE channel_id = c.id
                             ORDER BY id DESC LIMIT 1 OFFSET 100)
         FROM channels c WHERE c.kind = 'text' AND c.place = 'layout';
         INSERT INTO read_states (user_id, channel_id, last_read_message_id)
         SELECT cm.user_id, cm.channel_id, last
         FROM (SELECT cm.user_id, cm.channel_id,
                      (SELECT MAX(id) FROM messages WHERE channel_id = cm.channel_id) AS last
               FROM conversation_members cm WHERE cm.user_id <> {ME}) cm
         WHERE last IS NOT NULL;
         UPDATE conversations SET last_activity = COALESCE(
             (SELECT MAX(created_at) FROM messages WHERE channel_id = conversations.channel_id),
             created_at);"
    ))?;
    let mut insert = tx.prepare(
        "INSERT INTO read_states (user_id, channel_id, last_read_message_id) VALUES (?1, ?2, ?3)",
    )?;
    for (index, ids) in mine.iter().enumerate() {
        let draw = rng.unit();
        let Some(&last) = ids.last() else { continue };
        let read = if draw < 0.05 {
            continue;
        } else if draw < 0.40 {
            let unread = 1 + rng.below(ids.len().min(50));
            ids.get(ids.len() - unread).map_or(0, |id| id - 1)
        } else {
            last
        };
        insert.execute(params![ME, FIRST_CONVERSATION + index as i64, read])?;
    }
    Ok(())
}
