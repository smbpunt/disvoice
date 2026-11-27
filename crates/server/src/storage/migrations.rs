//! Migrations numérotées, embarquées dans le binaire.
//!
//! La version du schéma est gardée dans `PRAGMA user_version` : la migration
//! d'indice `i` amène le schéma de la version `i` à la version `i + 1`.

use rusqlite::Connection;

/// Migrations dans l'ordre ; ne jamais modifier une migration publiée,
/// toujours en ajouter une nouvelle.
const MIGRATIONS: &[&str] = &[include_str!("../../migrations/0001_initial.sql")];

/// Applique les migrations manquantes, chacune dans sa transaction.
pub(crate) fn migrate(connection: &mut Connection) -> rusqlite::Result<()> {
    let current: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let applied = usize::try_from(current).unwrap_or(0);
    for (version, sql) in (1_i64..).zip(MIGRATIONS).skip(applied) {
        let transaction = connection.transaction()?;
        transaction.execute_batch(sql)?;
        transaction.pragma_update(None, "user_version", version)?;
        transaction.commit()?;
    }
    Ok(())
}

/// Version de schéma attendue après migration.
#[cfg(test)]
pub(crate) fn latest_version() -> i64 {
    i64::try_from(MIGRATIONS.len()).unwrap_or(i64::MAX)
}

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
}
