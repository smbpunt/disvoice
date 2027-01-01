//! Bench flow: 0007 database generated, 0008 migration timed,
//! measurements on the launched server, index overhead on the database alone.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result};
use disvoice_protocol::ChannelId;
use rusqlite::Connection;
use tokio::runtime::Runtime;

use crate::Options;
use crate::check::{self, Sessions};
use crate::child::{Server, rss_kib};
use crate::clients::{self, Pool};
use crate::corpus::{self, CHANNELS, Generator};
use crate::direct;
use crate::measure::{self, QuerySet, RssWatch, summary};
use crate::reactions;

/// Member sessions (searches) and author sessions (sends, admins): the
/// server limits each session to 10 requests per second.
const SESSIONS: usize = 10;

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../tests/open_defaults.toml");

/// Server database file in its data folder.
const DATABASE: &str = "disvoice.sqlite";

struct Bench {
    root: PathBuf,
    data: PathBuf,
    config: PathBuf,
    base: PathBuf,
    members: Vec<String>,
    authors: Vec<String>,
}

pub(crate) fn run(options: &Options) -> Result<()> {
    let runtime = Runtime::new()?;
    let bench = Bench::new(&options.dir)?;
    machine("début");
    if !(options.reuse && bench.base.exists()) {
        bench.prepare(&runtime, options.messages)?;
    }
    if !options.only_checks {
        bench.migrations(options.passes)?;
        bench.measures(&runtime, options)?;
        bench.direct(options.passes)?;
    }
    bench.checks(&runtime, options.passes)?;
    machine("fin");
    Ok(())
}

/// Machine and load, to put the figures in context.
fn machine(moment: &str) {
    let read = |program: &str, args: &[&str]| {
        Command::new(program)
            .args(args)
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
            .unwrap_or_else(|_| "inconnu".into())
    };
    println!("== Machine ({moment})");
    println!(
        "processeur : {}",
        read("sysctl", &["-n", "machdep.cpu.brand_string"])
    );
    println!("cœurs : {}", read("sysctl", &["-n", "hw.ncpu"]));
    println!("mémoire : {} octets", read("sysctl", &["-n", "hw.memsize"]));
    println!("charge : {}", read("uptime", &[]));
}

impl Bench {
    fn new(root: &Path) -> Result<Self> {
        let data = root.join("data");
        std::fs::create_dir_all(&data)?;
        let names = |prefix: &str| (1..=SESSIONS).map(|i| format!("{prefix}{i}")).collect();
        Ok(Self {
            root: root.to_path_buf(),
            data,
            config: root.join("disvoice.toml"),
            base: root.join("base-0007.sqlite"),
            members: names("membre"),
            authors: names("auteur"),
        })
    }

    fn database(&self) -> PathBuf {
        self.data.join(DATABASE)
    }

    fn spawn(&self, log: &str) -> Result<Server> {
        Server::spawn(&self.data, &self.config, &self.root.join(log))
    }

    /// Configuration: 20 channels, authors are admins.
    fn write_config(&self) -> Result<()> {
        let mut admins = Vec::new();
        for author in &self.authors {
            let key = clients::identity(&self.root, author)?.public_key().to_hex();
            admins.push(format!("\"{key}\""));
        }
        let text = format!(
            "name = \"Banc T64\"\nmax_users = 100\n\
             admins = [{}]\n{OPEN_DEFAULTS}\n{}\n[network]\nbind_address = \"127.0.0.1\"\n\
             websocket_port = 0\naudio_port = 0\n",
            admins.join(", "),
            corpus::channels_toml()
        );
        std::fs::write(&self.config, text)?;
        Ok(())
    }

    /// New database created by the server, users connected once,
    /// then brought back to 0007 and filled; copy kept for the migrations.
    fn prepare(&self, runtime: &Runtime, messages: usize) -> Result<()> {
        println!("== Préparation de la base 0007");
        for entry in std::fs::read_dir(&self.data)? {
            std::fs::remove_file(entry?.path())?;
        }
        self.write_config()?;
        let server = self.spawn("preparation.log")?;
        runtime.block_on(async {
            for name in self.members.iter().chain(&self.authors) {
                clients::connect_as(&self.root, name, server.address)
                    .await?
                    .close()
                    .await?;
            }
            anyhow::Ok(())
        })?;
        server.stop()?;
        let db = self.database();
        let (authors, members) = (self.user_ids(&self.authors)?, self.user_ids(&self.members)?);
        let mean = corpus::fill(&db, messages, &authors, &members)?;
        let size = corpus::db_size(&db)?;
        println!("messages : {messages}, {mean:.1} caractères en moyenne");
        println!("base 0007 : {size} octets ({:.1} Mo)", mb(size));
        std::fs::copy(&db, &self.base)?;
        Ok(())
    }

    fn user_ids(&self, names: &[String]) -> Result<Vec<i64>> {
        let connection = Connection::open(self.database())?;
        names
            .iter()
            .map(|name| {
                connection
                    .query_row("SELECT id FROM users WHERE nickname = ?1", [name], |r| {
                        r.get(0)
                    })
                    .with_context(|| format!("user {name}"))
            })
            .collect()
    }

    /// The 0007 database copied, then the server started on it: duration of the
    /// 0008 migration read from its log, and delay until listening.
    fn migrations(&self, passes: usize) -> Result<()> {
        println!("== Migration 0008");
        let before = corpus::db_size(&self.base)?;
        let (mut migration, mut ready) = (Vec::new(), Vec::new());
        for pass in 1..=passes {
            let db = self.database();
            for suffix in ["-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", db.display()));
            }
            std::fs::copy(&self.base, &db)?;
            let server = self.spawn(&format!("migration-{pass}.log"))?;
            let ms = server
                .migration_ms(8)
                .context("migration duration missing from the log")?;
            migration.push(ms as f64 / 1000.0);
            ready.push(server.ready_after.as_secs_f64());
            server.stop()?;
        }
        let after = corpus::db_size(&self.database())?;
        println!(
            "durée de la migration 0008 (s) : {}",
            summary(&migration, true)
        );
        println!(
            "démarrage jusqu'à l'écoute, migration comprise (s) : {}",
            summary(&ready, true)
        );
        let grown = (after as f64 / before as f64 - 1.0) * 100.0;
        println!(
            "base : {before} → {after} octets ({:.1} → {:.1} Mo), +{grown:.1} %",
            mb(before),
            mb(after)
        );
        Ok(())
    }

    fn channel_ids(&self) -> Result<Vec<ChannelId>> {
        let connection = Connection::open(self.database())?;
        (1..=CHANNELS)
            .map(|c| {
                let id = corpus::channel_id(&connection, c)?;
                Ok(ChannelId::new(u64::try_from(id)?)?)
            })
            .collect()
    }

    /// Measurements on the launched server, migrated database.
    fn measures(&self, runtime: &Runtime, options: &Options) -> Result<()> {
        let generator = Generator::new(corpus::SEED);
        let three = corpus::three_word_queries(&self.database(), 20)?;
        let queries = QuerySet::new(&generator, three);
        let channels = self.channel_ids()?;
        let readable: Vec<ChannelId> = channels[..18].to_vec();
        let target = channels[19];
        let server = self.spawn("mesures.log")?;
        let started = server.ready_after.as_secs_f64();
        println!("== Serveur sur la base migrée : écoute après {started:.3} s");
        let context = Phases {
            root: &self.root,
            server: &server,
            members: &self.members,
            authors: &self.authors,
        };
        runtime.block_on(async {
            context
                .searches(&queries, &readable, options.passes)
                .await?;
            context.sends(&generator, target, options.passes).await?;
            let length = Duration::from_secs(options.seconds);
            let inputs = (&generator, &queries, &readable[..]);
            context
                .concurrent(target, inputs, length, options.passes)
                .await
        })?;
        server.stop()
    }

    /// T62 follow-up (reactions in a page) and T57 check (pure
    /// rule), on the restarted server; the database is modified afterwards.
    fn checks(&self, runtime: &Runtime, passes: usize) -> Result<()> {
        let channels = self.channel_ids()?;
        let author_ids = self.user_ids(&self.authors)?;
        let db = self.database();
        let server = self.spawn("controles.log")?;
        runtime.block_on(async {
            let mut sessions = Sessions {
                members: Pool::connect(&self.root, &self.members, server.address).await?,
                authors: Pool::connect(&self.root, &self.authors, server.address).await?,
                author_ids: &author_ids,
                channels: &channels,
            };
            let (with, without) = (channels[4], channels[5]);
            let (authors, members) = (&mut sessions.authors, &mut sessions.members);
            reactions::page_cost(authors, members, with, without, passes).await?;
            check::against_rule(&mut sessions, &db).await?;
            sessions.members.close().await?;
            sessions.authors.close().await
        })?;
        server.stop()
    }

    fn direct(&self, passes: usize) -> Result<()> {
        println!("== Surcoût de l'index sur la base seule (mêmes instructions, hors serveur)");
        let channels = self.channel_ids()?;
        let author = self.user_ids(&self.authors[..1])?[0];
        let channel = i64::try_from(channels[19].get())?;
        let mut overheads = Vec::new();
        for _ in 0..passes {
            let (plain, indexed) = direct::send_overhead(&self.database(), channel, author, 1000)?;
            println!("envoi sans index {plain:.4} ms, avec {indexed:.4} ms (médianes)");
            overheads.push(indexed - plain);
        }
        println!(
            "surcoût médian d'un envoi (ms) : {}",
            summary(&overheads, true)
        );
        Ok(())
    }
}

/// Megabytes (10⁶ bytes).
fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1_000_000.0
}

/// What the measurement phases need.
struct Phases<'a> {
    root: &'a Path,
    server: &'a Server,
    members: &'a [String],
    authors: &'a [String],
}

impl Phases<'_> {
    fn watch(&self) -> RssWatch {
        let pid = self.server.pid();
        RssWatch::start(move || rss_kib(pid))
    }

    async fn searches(
        &self,
        queries: &QuerySet,
        readable: &[ChannelId],
        passes: usize,
    ) -> Result<()> {
        let mut pool = Pool::connect(self.root, self.members, self.server.address).await?;
        let idle = rss_kib(self.server.pid()).unwrap_or(0) as f64 / 1024.0;
        println!(
            "mémoire du serveur au repos, {} sessions : {idle:.1} Mo",
            self.members.len()
        );
        // Warm-up round (hot cache, like T57), not counted.
        measure::query_pass(&mut pool, queries, readable, 1).await?;
        let watch = self.watch();
        let mut rows: Vec<(String, Vec<f64>, f64)> = Vec::new();
        for _ in 0..passes {
            for (i, (label, p95, found)) in measure::query_pass(&mut pool, queries, readable, 5)
                .await?
                .into_iter()
                .enumerate()
            {
                match rows.get_mut(i) {
                    Some(row) => row.1.push(p95),
                    None => rows.push((label, vec![p95], found)),
                }
            }
        }
        let peak = watch.finish();
        pool.close().await?;
        println!("== Page de 25 : p95 (ms), médiane des passes (pire)");
        for (label, values, found) in rows {
            println!(
                "{label} : {} ; {found:.1} résultats par page en moyenne",
                summary(&values, true)
            );
        }
        println!("mémoire du serveur pendant les recherches (pic) : {peak:.1} Mo");
        Ok(())
    }

    async fn sends(&self, generator: &Generator, target: ChannelId, passes: usize) -> Result<()> {
        println!(
            "== Envoi : avec mots (indexé) contre sans mot (rien à indexer), aller-retour client"
        );
        let mut pool = Pool::connect(self.root, self.authors, self.server.address).await?;
        let mut overheads = Vec::new();
        for _ in 0..passes {
            let (with_words, without) =
                measure::send_pass(&mut pool, target, generator, 500).await?;
            println!("médianes : avec mots {with_words:.3} ms, sans mot {without:.3} ms");
            overheads.push(with_words - without);
        }
        pool.close().await?;
        println!("écart médian (ms) : {}", summary(&overheads, true));
        Ok(())
    }

    async fn concurrent(
        &self,
        target: ChannelId,
        inputs: (&Generator, &QuerySet, &[ChannelId]),
        length: Duration,
        passes: usize,
    ) -> Result<()> {
        println!(
            "== Envois (50/s) pendant 10 recherches/s, {} s par passe",
            length.as_secs()
        );
        let (mut sends, mut searches) = (Vec::new(), Vec::new());
        let watch = self.watch();
        for _ in 0..passes {
            let authors = Pool::connect(self.root, self.authors, self.server.address).await?;
            let members = Pool::connect(self.root, self.members, self.server.address).await?;
            let run = measure::concurrent_pass(authors, members, target, inputs, length).await?;
            println!(
                "envoi p95 {:.3} ms, médiane {:.3} ms ({} envois) ; recherche p95 {:.3} ms ({} recherches)",
                run.send_p95, run.send_median, run.sends, run.search_p95, run.searches
            );
            sends.push(run.send_p95);
            searches.push(run.search_p95);
        }
        let peak = watch.finish();
        println!("envoi p95 (ms) : {}", summary(&sends, true));
        println!(
            "recherche p95 pendant les envois (ms) : {}",
            summary(&searches, true)
        );
        println!("mémoire du serveur pendant l'essai simultané (pic) : {peak:.1} Mo");
        Ok(())
    }
}
