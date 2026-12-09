//! Migrations numérotées, embarquées dans le binaire.
//!
//! La version du schéma est gardée dans `PRAGMA user_version` : la migration
//! d'indice `i` amène le schéma de la version `i` à la version `i + 1`.

use std::time::Instant;

use rusqlite::{Connection, Transaction};

mod search_index;

/// Une migration : son script SQL, puis, au besoin, une étape en Rust dans
/// la même transaction (ce que SQL ne sait pas faire, comme plier un
/// texte).
struct Migration {
    sql: &'static str,
    rust_step: Option<fn(&Transaction<'_>) -> rusqlite::Result<()>>,
}

/// Migration faite d'un seul script SQL.
const fn script(sql: &'static str) -> Migration {
    Migration {
        sql,
        rust_step: None,
    }
}

/// Migrations dans l'ordre ; ne jamais modifier une migration publiée,
/// toujours en ajouter une nouvelle.
const MIGRATIONS: &[Migration] = &[
    script(include_str!("../../migrations/0001_initial.sql")),
    script(include_str!("../../migrations/0002_channel_policies.sql")),
    script(include_str!("../../migrations/0003_keys_and_settings.sql")),
    script(include_str!("../../migrations/0004_voice_and_mentions.sql")),
    script(include_str!("../../migrations/0005_channel_formatting.sql")),
    script(include_str!("../../migrations/0006_replies.sql")),
    script(include_str!("../../migrations/0007_reactions_and_pins.sql")),
    Migration {
        sql: include_str!("../../migrations/0008_search_index.sql"),
        rust_step: Some(search_index::index_existing_messages),
    },
];

/// Applique les migrations manquantes, chacune dans sa transaction.
pub(crate) fn migrate(connection: &mut Connection) -> rusqlite::Result<()> {
    migrate_to(connection, MIGRATIONS.len())
}

/// Applique les migrations manquantes jusqu'à la version `target` incluse.
/// La durée de chacune va au journal : sur une grosse base, l'indexation
/// de 0008 prend quelques secondes au démarrage.
fn migrate_to(connection: &mut Connection, target: usize) -> rusqlite::Result<()> {
    let current: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let applied = usize::try_from(current).unwrap_or(0);
    let pending = MIGRATIONS.iter().take(target);
    for (version, migration) in (1_i64..).zip(pending).skip(applied) {
        let started = Instant::now();
        let transaction = connection.transaction()?;
        transaction.execute_batch(migration.sql)?;
        if let Some(step) = migration.rust_step {
            step(&transaction)?;
        }
        transaction.pragma_update(None, "user_version", version)?;
        transaction.commit()?;
        let elapsed = started.elapsed().as_millis();
        tracing::info!("migration {version} appliquée en {elapsed} ms");
    }
    Ok(())
}

/// Version de schéma attendue après migration.
#[cfg(test)]
pub(crate) fn latest_version() -> i64 {
    i64::try_from(MIGRATIONS.len()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests_0004;

#[cfg(test)]
mod tests_0005;

#[cfg(test)]
mod tests_0006;

#[cfg(test)]
mod tests_0007;

#[cfg(test)]
mod tests_0008;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_apply_once() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection).unwrap();
        migrate(&mut connection).unwrap();
        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, latest_version());
    }

    #[test]
    fn voice_channel_requires_bitrate() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection).unwrap();
        let insert =
            "INSERT INTO channels (name, kind, bitrate_kbps, position) VALUES (?1, ?2, ?3, 0)";
        assert!(
            connection
                .execute(insert, ("a", "voice", None::<i64>))
                .is_err()
        );
        assert!(connection.execute(insert, ("b", "text", Some(64))).is_err());
        assert!(connection.execute(insert, ("c", "voice", Some(64))).is_ok());
    }

    /// Migration 0002 sur une base V1 peuplée : canaux existants en « depuis
    /// l'arrivée » et ouverts à tous, plancher de chaque utilisateur calculé
    /// depuis sa date de création.
    #[test]
    fn migration_0002_on_a_populated_v1_database() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate_to(&mut connection, 1).unwrap();
        connection
            .execute_batch(
                "INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
                 VALUES (1, zeroblob(32), 'alice', 'alice', 100, 100);
                 INSERT INTO channels (id, name, kind, position) VALUES (1, 'général', 'text', 0);
                 INSERT INTO messages (channel_id, author_id, body, created_at)
                 VALUES (1, 1, 'un', 150), (1, 1, 'deux', 250), (1, 1, 'trois', 350);
                 INSERT INTO users (id, public_key, nickname, nickname_key, created_at, last_seen_at)
                 VALUES (2, randomblob(32), 'bob', 'bob', 300, 300),
                        (3, randomblob(32), 'carol', 'carol', 50, 50);",
            )
            .unwrap();
        migrate(&mut connection).unwrap();
        let channel: (String, String) = connection
            .query_row("SELECT history, audience FROM channels", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(channel, ("since_join".to_owned(), "everyone".to_owned()));
        let floors: Vec<(i64, i64)> = connection
            .prepare("SELECT id, history_floor FROM users ORDER BY id")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(floors, [(1, 0), (2, 2), (3, 0)]);
        let refused = connection.execute("UPDATE channels SET audience = 'tous'", []);
        assert!(refused.is_err());
    }

    /// Lignes d'une requête à deux colonnes.
    fn pairs<A: rusqlite::types::FromSql, B: rusqlite::types::FromSql>(
        connection: &Connection,
        sql: &str,
    ) -> Vec<(A, B)> {
        connection
            .prepare(sql)
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// Migration 0003 sur une base V1.1 peuplée d'admins et de bannis : les
    /// rôles deviennent des clés admins, les bannissements passent par la
    /// clé, les réglages prennent les valeurs par défaut.
    #[test]
    fn migration_0003_on_a_database_with_admins_and_bans() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate_to(&mut connection, 2).unwrap();
        connection
            .execute_batch(
                "INSERT INTO settings (id, name, created_at) VALUES (1, 'Serveur', 0);
                 INSERT INTO users (id, public_key, nickname, nickname_key, role, created_at,
                                    last_seen_at)
                 VALUES (1, zeroblob(32), 'alice', 'alice', 'admin', 10, 10),
                        (2, randomblob(32), 'bob', 'bob', 'member', 20, 20),
                        (3, randomblob(32), 'carol', 'carol', 'admin', 30, 30);
                 INSERT INTO bans (user_id, banned_by, created_at, expires_at)
                 VALUES (2, 1, 40, NULL), (1, 3, 50, 99);",
            )
            .unwrap();
        migrate(&mut connection).unwrap();
        let admins: Vec<(String, i64)> = pairs(
            &connection,
            "SELECT u.nickname, a.added_at FROM admin_keys a
             JOIN users u ON u.public_key = a.public_key ORDER BY u.id",
        );
        assert_eq!(admins, [("alice".to_owned(), 10), ("carol".to_owned(), 30)]);
        let bans: Vec<(String, Option<i64>)> = pairs(
            &connection,
            "SELECT u.nickname, b.expires_at FROM bans b
             JOIN users u ON u.public_key = b.public_key ORDER BY u.id",
        );
        assert_eq!(
            bans,
            [("alice".to_owned(), Some(99)), ("bob".to_owned(), None)]
        );
        let settings: Vec<(i64, i64)> = pairs(
            &connection,
            "SELECT max_users, default_bitrate_kbps FROM settings",
        );
        assert_eq!(settings, [(50, 64)]);
        let role = connection.execute("UPDATE users SET role = 'admin'", []);
        assert!(role.is_err(), "la colonne role a disparu");
        let refused = connection.execute("UPDATE settings SET max_users = 0", []);
        assert!(refused.is_err());
    }
}
