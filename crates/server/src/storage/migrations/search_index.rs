//! Étape en Rust de la migration 0008 : indexer les messages existants.

use rusqlite::{Transaction, params};

/// Remplit l'index de recherche avec les mots pliés de chaque message
/// existant (`text::index_text`, pas de ligne pour un message sans mot),
/// puis le compacte une fois (`optimize`). C'est le seul `optimize` du
/// serveur : ni au démarrage ni sur minuterie, il bloquerait le fil de la
/// base (mesure de T57).
pub(super) fn index_existing_messages(transaction: &Transaction<'_>) -> rusqlite::Result<()> {
    let mut read = transaction.prepare("SELECT id, body FROM messages ORDER BY id")?;
    let mut insert =
        transaction.prepare("INSERT INTO message_words (rowid, words) VALUES (?1, ?2)")?;
    let mut rows = read.query([])?;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let body: String = row.get(1)?;
        let words = disvoice_text::index_text(&body);
        if !words.is_empty() {
            insert.execute(params![id, words])?;
        }
    }
    transaction.execute(
        "INSERT INTO message_words (message_words) VALUES ('optimize')",
        [],
    )?;
    Ok(())
}
