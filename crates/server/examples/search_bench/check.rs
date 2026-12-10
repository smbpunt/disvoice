//! Contrôle de T57 refait sur le vrai serveur : 2 000 modifications et
//! 1 000 suppressions par de vrais clients, puis 1 000 recherches tirées
//! au hasard (demandeur, portée, texte) comparées à la règle pure
//! (`Query::matches` de `crates/text`) appliquée à tous les messages de la
//! base, avec le droit de lecture recalculé depuis la configuration du
//! banc. Le serveur rend des pages de 25 : chaque recherche compare sa
//! première page et son `more` ; une sur cinq suit jusqu'à 4 pages.

use std::path::Path;
use std::time::Instant;

use anyhow::{Result, bail};
use disvoice_protocol::{ChannelId, ErrorCode, MessageId, SearchQuery, SearchScope};
use disvoice_text::Query;
use rusqlite::Connection;

use crate::clients::{self, Answer, Page, Pool};
use crate::corpus::{self, CHANNELS, EXOTIC, Generator, Rng};

/// Résultats d'une page (F222).
const PAGE: usize = 25;
/// Longueur maximale d'une recherche (F221).
const MAX_QUERY_CHARS: usize = 100;

/// Message relu en base.
struct Stored {
    id: u64,
    /// Numéro du canal dans le banc (1 à 20).
    channel: u32,
    author: i64,
    body: String,
}

/// Demandeur : admin ou membre, et son plancher d'historique.
#[derive(Clone, Copy, Debug)]
struct Viewer {
    admin: bool,
    floor: u64,
}

/// Droit de lecture recalculé depuis la configuration du banc (règle de
/// `rights.rs`, `can_read_message`).
fn may_read(viewer: Viewer, channel: u32, id: u64) -> bool {
    let sees = viewer.admin || !corpus::reserved(channel);
    sees && (!corpus::since_join(channel) || id > viewer.floor)
}

/// Bilan du contrôle.
#[derive(Default)]
struct Report {
    compared: usize,
    non_empty: usize,
    refused: usize,
    paginated: usize,
    pages: usize,
    mismatches: usize,
}

impl Report {
    fn fail(&mut self, what: String) {
        self.mismatches += 1;
        if self.mismatches <= 10 {
            println!("  écart : {what}");
        }
    }
}

/// Sessions du contrôle.
pub(crate) struct Sessions<'a> {
    pub(crate) members: Pool,
    pub(crate) authors: Pool,
    pub(crate) author_ids: &'a [i64],
    pub(crate) channels: &'a [ChannelId],
}

pub(crate) async fn against_rule(sessions: &mut Sessions<'_>, db: &Path) -> Result<()> {
    println!("== Écarts avec la règle pure (contrôle de T57, vrai serveur)");
    let started = Instant::now();
    let generator = Generator::new(corpus::SEED);
    let mut rng = Rng::new(2026);
    let stored = load(db, sessions.channels)?;
    churn(sessions, &stored, &generator, &mut rng).await?;
    let stored = load(db, sessions.channels)?;
    let (member, admin) = (floor(db, false)?, floor(db, true)?);
    let mut report = Report::default();
    while report.compared < 1000 {
        let query = random_query(&mut rng, &generator, &stored);
        if SearchQuery::new(&query).is_err() {
            continue;
        }
        let viewer = if rng.chance(0.2) { admin } else { member };
        let channel = match rng.below(4) {
            0 | 1 => None,
            2 => Some(19),
            _ => Some(1 + rng.below(CHANNELS as usize) as u32),
        };
        let before = report.compared;
        compare(sessions, &stored, &query, viewer, channel, &mut report).await?;
        if report.compared > before && report.compared.is_multiple_of(100) {
            println!("  {} requêtes comparées", report.compared);
        }
    }
    println!(
        "écarts avec la règle pure : {} ; {} requêtes comparées (dont {} à résultat non vide), \
         {} refus de canal vérifiés, {} suites de pages vérifiées ({} pages), \
         après 2 000 modifications et 1 000 suppressions, en {:.0} s",
        report.mismatches,
        report.compared,
        report.non_empty,
        report.refused,
        report.paginated,
        report.pages,
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

/// Une recherche : refus attendu pour un canal réservé à un membre, sinon
/// pages comparées à la règle pure.
async fn compare(
    sessions: &mut Sessions<'_>,
    stored: &[Stored],
    query: &str,
    viewer: Viewer,
    channel: Option<u32>,
    report: &mut Report,
) -> Result<()> {
    let scope = match channel {
        Some(c) => SearchScope::Channel {
            channel_id: sessions.channels[c as usize - 1],
        },
        None => SearchScope::Server,
    };
    let pool = if viewer.admin {
        &mut sessions.authors
    } else {
        &mut sessions.members
    };
    let hidden = channel.is_some_and(|c| !viewer.admin && corpus::reserved(c));
    let first = clients::search_page(pool.take().await, scope, query, None).await?;
    let page = match (first, hidden) {
        (Answer::Refused(ErrorCode::NotFound), true) => {
            report.refused += 1;
            return Ok(());
        }
        (Answer::Done(Some(page)), false) => page,
        _ => {
            report.fail(format!(
                "{query:?} {channel:?} {viewer:?} : réponse inattendue"
            ));
            return Ok(());
        }
    };
    let expected = expected_ids(stored, &Query::new(query), viewer, channel);
    report.compared += 1;
    report.non_empty += usize::from(!expected.is_empty());
    let mut pages = vec![page];
    if report.compared.is_multiple_of(5) {
        report.paginated += 1;
        follow(pool, scope, query, &mut pages).await?;
        report.pages += pages.len();
    }
    let label = format!("{query:?} {channel:?} {viewer:?}");
    check_pages(&pages, &expected, &label, report);
    Ok(())
}

/// Suit les pages par `before`, 4 au plus.
async fn follow(
    pool: &mut Pool,
    scope: SearchScope,
    query: &str,
    pages: &mut Vec<Page>,
) -> Result<()> {
    while pages.len() < 4 && pages.last().is_some_and(|page| page.more) {
        let before = pages.last().and_then(|page| page.ids.last().copied());
        match clients::search_page(pool.take().await, scope, query, before).await? {
            Answer::Done(Some(page)) => pages.push(page),
            _ => bail!("page suivante refusée"),
        }
    }
    Ok(())
}

/// Chaque page doit être la tranche attendue, et `more` dire s'il en reste.
fn check_pages(pages: &[Page], expected: &[u64], label: &str, report: &mut Report) {
    for (index, page) in pages.iter().enumerate() {
        let start = (index * PAGE).min(expected.len());
        let end = (start + PAGE).min(expected.len());
        let ids: Vec<u64> = page.ids.iter().map(|id| id.get()).collect();
        if ids != expected[start..end] || page.more != (expected.len() > end) {
            report.fail(format!(
                "{label}, page {} : attendu {} au total, obtenu {}",
                index + 1,
                expected.len(),
                ids.len()
            ));
        }
    }
}

/// Attendu : règle pure et droit recalculé sur tous les messages, en
/// parallèle, du plus récent au plus ancien.
fn expected_ids(
    stored: &[Stored],
    query: &Query,
    viewer: Viewer,
    channel: Option<u32>,
) -> Vec<u64> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = stored.len().div_ceil(threads).max(1);
    let keep = |message: &Stored| {
        channel.is_none_or(|c| c == message.channel)
            && may_read(viewer, message.channel, message.id)
            && query.matches(&message.body)
    };
    std::thread::scope(|scope| {
        let handles: Vec<_> = stored
            .chunks(chunk)
            .map(|part| {
                let keep = &keep;
                scope.spawn(move || {
                    part.iter()
                        .filter(|message| keep(message))
                        .map(|message| message.id)
                        .collect::<Vec<u64>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().unwrap_or_default())
            .collect()
    })
}

/// 2 000 modifications (chaque auteur modifie ses messages) et 1 000
/// suppressions (les auteurs sont admins), par le serveur.
async fn churn(
    sessions: &mut Sessions<'_>,
    stored: &[Stored],
    generator: &Generator,
    rng: &mut Rng,
) -> Result<()> {
    let own: Vec<Vec<u64>> = sessions
        .author_ids
        .iter()
        .map(|author| {
            stored
                .iter()
                .filter(|m| m.author == *author)
                .map(|m| m.id)
                .collect()
        })
        .collect();
    for _ in 0..2000 {
        let (index, connection) = sessions.authors.take_indexed().await;
        let id = *rng.pick(&own[index]);
        let body = generator.message(rng);
        clients::edit(connection, MessageId::new(id)?, &body).await?;
    }
    for _ in 0..1000 {
        let id = rng.pick(stored).id;
        let connection = sessions.authors.take().await;
        // Un message tiré deux fois est déjà supprimé : `not_found`.
        let _ = clients::delete(connection, MessageId::new(id)?).await;
    }
    Ok(())
}

/// Messages de la base, du plus récent au plus ancien.
fn load(db: &Path, channels: &[ChannelId]) -> Result<Vec<Stored>> {
    let connection = Connection::open(db)?;
    let mut statement = connection
        .prepare("SELECT id, channel_id, author_id, body FROM messages ORDER BY id DESC")?;
    let mut rows = statement.query([])?;
    let mut stored = Vec::new();
    while let Some(row) = rows.next()? {
        let channel_id: i64 = row.get(1)?;
        let Some(position) = channels
            .iter()
            .position(|c| i64::try_from(c.get()).is_ok_and(|id| id == channel_id))
        else {
            continue;
        };
        stored.push(Stored {
            id: u64::try_from(row.get::<_, i64>(0)?)?,
            channel: u32::try_from(position + 1)?,
            author: row.get(2)?,
            body: row.get(3)?,
        });
    }
    Ok(stored)
}

/// Plancher d'un membre ou d'un auteur (admin), relu en base.
fn floor(db: &Path, admin: bool) -> Result<Viewer> {
    let connection = Connection::open(db)?;
    let name = if admin { "auteur1" } else { "membre1" };
    let floor: Option<i64> = connection.query_row(
        "SELECT history_floor FROM users WHERE nickname = ?1",
        [name],
        |row| row.get(0),
    )?;
    Ok(Viewer {
        admin,
        floor: u64::try_from(floor.unwrap_or(0))?,
    })
}

/// Recherche tirée comme T57 : morceaux de messages réels (casse,
/// accents, troncatures, ponctuation, emojis), mots du vocabulaire,
/// deux lettres, cas limites.
fn random_query(rng: &mut Rng, generator: &Generator, stored: &[Stored]) -> String {
    let r = rng.unit();
    let mut query = String::new();
    if r < 0.6 {
        let body = &rng.pick(stored).body;
        let tokens: Vec<&str> = body.split_whitespace().collect();
        for _ in 0..1 + rng.below(3) {
            let token = *rng.pick(&tokens);
            let keep = 1 + rng.below(token.chars().count().max(1));
            let mut piece: String = token.chars().take(keep).collect();
            match rng.below(4) {
                0 => piece = piece.to_uppercase(),
                1 => piece = disvoice_text::fold(&piece),
                _ => {}
            }
            query.push_str(&piece);
            query.push_str(rng.pick(&[" ", ", ", "  ", "'", " 👍 ", "-"]));
        }
    } else if r < 0.8 {
        for _ in 0..1 + rng.below(3) {
            query.push_str(generator.zipf(rng));
            query.push(' ');
        }
    } else if r < 0.9 {
        let letters = [
            'a', 'e', 'é', 'è', 'c', 'ç', 'o', 'œ', 'i', 'î', 'u', 'r', 's', 't', 'l', 'm', 'n',
            'p', 'd',
        ];
        for _ in 0..2 {
            query.push(*rng.pick(&letters));
        }
    } else {
        query.push_str(rng.pick(EXOTIC));
        if rng.chance(0.5) {
            query.push(' ');
            query.push_str(generator.zipf(rng));
        }
    }
    query.chars().take(MAX_QUERY_CHARS).collect()
}
