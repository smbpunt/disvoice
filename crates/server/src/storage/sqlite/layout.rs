//! Catégories et canaux.

use disvoice_protocol::{
    Bitrate, CategoryInfo, CategoryName, ChannelAudience, ChannelFormatting, ChannelInfo,
    ChannelKind, ChannelName, HistoryMode, Position, SharePolicy,
};
use rusqlite::{Connection, params};

use super::{SqliteStore, decode, id_from_sql};
use crate::bootstrap::{InitialLayout, NewChannel};
use crate::server_info::{Layout, LayoutStore};
use crate::storage::StoreError;

fn position_to_sql(index: usize) -> Result<i64, StoreError> {
    decode(i64::try_from(index))
}

fn position_from_sql(value: i64) -> Result<Position, StoreError> {
    decode(u32::try_from(value)).map(Position)
}

/// Colonnes `kind`, `bitrate_kbps` et `share` d'un canal ; un canal texte
/// garde le droit de partager par défaut, sans effet.
pub(super) fn kind_to_sql(kind: ChannelKind) -> (&'static str, Option<u32>, &'static str) {
    match kind {
        ChannelKind::Voice { bitrate, share } => {
            ("voice", Some(bitrate.kbps()), share_to_sql(share))
        }
        ChannelKind::Text => ("text", None, share_to_sql(SharePolicy::default())),
    }
}

fn kind_from_sql(kind: &str, bitrate: Option<u32>, share: &str) -> Result<ChannelKind, StoreError> {
    match (kind, bitrate) {
        ("voice", Some(kbps)) => Ok(ChannelKind::Voice {
            bitrate: decode(Bitrate::from_kbps(kbps))?,
            share: share_from_sql(share)?,
        }),
        ("text", None) => Ok(ChannelKind::Text),
        (other, _) => Err(StoreError::Corrupt(format!(
            "canal de type {other} incohérent"
        ))),
    }
}

/// Historique tel qu'écrit dans la colonne `channels.history`.
pub(super) fn history_to_sql(history: HistoryMode) -> &'static str {
    match history {
        HistoryMode::Full => "full",
        HistoryMode::SinceJoin => "since_join",
    }
}

pub(super) fn history_from_sql(text: &str) -> Result<HistoryMode, StoreError> {
    match text {
        "full" => Ok(HistoryMode::Full),
        "since_join" => Ok(HistoryMode::SinceJoin),
        other => Err(StoreError::Corrupt(format!("historique inconnu : {other}"))),
    }
}

/// Accès tel qu'écrit dans la colonne `channels.audience`.
pub(super) fn audience_to_sql(audience: ChannelAudience) -> &'static str {
    match audience {
        ChannelAudience::Everyone => "everyone",
        ChannelAudience::Admins => "admins",
    }
}

pub(super) fn audience_from_sql(text: &str) -> Result<ChannelAudience, StoreError> {
    match text {
        "everyone" => Ok(ChannelAudience::Everyone),
        "admins" => Ok(ChannelAudience::Admins),
        other => Err(StoreError::Corrupt(format!("accès inconnu : {other}"))),
    }
}

/// Mise en forme telle qu'écrite dans la colonne `channels.formatting`.
pub(super) fn formatting_to_sql(formatting: ChannelFormatting) -> &'static str {
    match formatting {
        ChannelFormatting::Enabled => "enabled",
        ChannelFormatting::Disabled => "disabled",
    }
}

fn formatting_from_sql(text: &str) -> Result<ChannelFormatting, StoreError> {
    match text {
        "enabled" => Ok(ChannelFormatting::Enabled),
        "disabled" => Ok(ChannelFormatting::Disabled),
        other => Err(StoreError::Corrupt(format!(
            "mise en forme inconnue : {other}"
        ))),
    }
}

/// Droit de partager tel qu'écrit dans la colonne `channels.share`.
fn share_to_sql(share: SharePolicy) -> &'static str {
    match share {
        SharePolicy::Everyone => "everyone",
        SharePolicy::Admins => "admins",
        SharePolicy::Nobody => "nobody",
    }
}

fn share_from_sql(text: &str) -> Result<SharePolicy, StoreError> {
    match text {
        "everyone" => Ok(SharePolicy::Everyone),
        "admins" => Ok(SharePolicy::Admins),
        "nobody" => Ok(SharePolicy::Nobody),
        other => Err(StoreError::Corrupt(format!(
            "droit de partager inconnu : {other}"
        ))),
    }
}

/// Ligne lue dans `channels` : identifiant, catégorie, nom, type, débit,
/// position, historique, accès, droit de partager, mise en forme.
type ChannelRow = (
    i64,
    Option<i64>,
    String,
    String,
    Option<u32>,
    i64,
    String,
    String,
    String,
    String,
);

fn channel_from_row(row: ChannelRow) -> Result<ChannelInfo, StoreError> {
    let (id, category, name, kind, bitrate, position, history, audience, share, formatting) = row;
    Ok(ChannelInfo {
        id: id_from_sql(id)?,
        category_id: category.map(id_from_sql).transpose()?,
        name: decode(ChannelName::new(name))?,
        kind: kind_from_sql(&kind, bitrate, &share)?,
        position: position_from_sql(position)?,
        history: history_from_sql(&history)?,
        audience: audience_from_sql(&audience)?,
        formatting: formatting_from_sql(&formatting)?,
    })
}

fn insert_channels(
    connection: &Connection,
    category: Option<i64>,
    channels: &[NewChannel],
) -> Result<(), StoreError> {
    for (index, channel) in channels.iter().enumerate() {
        let (kind, bitrate, share) = kind_to_sql(channel.kind);
        connection.execute(
            "INSERT INTO channels (category_id, name, kind, bitrate_kbps, position, share)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                category,
                channel.name.as_str(),
                kind,
                bitrate,
                position_to_sql(index)?,
                share
            ],
        )?;
    }
    Ok(())
}

/// Écrit la disposition initiale (dans la transaction de l'appelant).
pub(super) fn insert_layout(
    connection: &Connection,
    layout: &InitialLayout,
) -> Result<(), StoreError> {
    insert_channels(connection, None, &layout.channels)?;
    for (index, category) in layout.categories.iter().enumerate() {
        connection.execute(
            "INSERT INTO categories (name, position) VALUES (?1, ?2)",
            params![category.name.as_str(), position_to_sql(index)?],
        )?;
        let id = connection.last_insert_rowid();
        insert_channels(connection, Some(id), &category.channels)?;
    }
    Ok(())
}

impl SqliteStore {
    fn categories(&self) -> Result<Vec<CategoryInfo>, StoreError> {
        let mut statement = self
            .connection
            .prepare("SELECT id, name, position FROM categories ORDER BY position, id")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        rows.map(|row| {
            let (id, name, position) = row?;
            Ok(CategoryInfo {
                id: id_from_sql(id)?,
                name: decode(CategoryName::new(name))?,
                position: position_from_sql(position)?,
            })
        })
        .collect()
    }

    fn channels(&self) -> Result<Vec<ChannelInfo>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT c.id, c.category_id, c.name, c.kind, c.bitrate_kbps, c.position,
                    c.history, c.audience, c.share, c.formatting
             FROM channels c LEFT JOIN categories k ON k.id = c.category_id
             ORDER BY k.position IS NOT NULL, k.position, k.id, c.position, c.id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get(6)?,
                row.get(7)?,
                row.get(8)?,
                row.get(9)?,
            ))
        })?;
        rows.map(|row| channel_from_row(row?)).collect()
    }
}

impl LayoutStore for SqliteStore {
    fn layout(&self) -> Result<Layout, StoreError> {
        Ok(Layout {
            categories: self.categories()?,
            channels: self.channels()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bootstrap::NewCategory;

    fn channel(name: &str, kind: ChannelKind) -> NewChannel {
        NewChannel {
            name: ChannelName::new(name).unwrap(),
            kind,
        }
    }

    #[test]
    fn layout_round_trips_in_order() {
        let store = SqliteStore::open_in_memory().unwrap();
        let voice = ChannelKind::Voice {
            bitrate: Bitrate::from_kbps(96).unwrap(),
            share: SharePolicy::Nobody,
        };
        let layout = InitialLayout {
            channels: vec![channel("accueil", ChannelKind::Text)],
            categories: vec![
                NewCategory {
                    name: CategoryName::new("A").unwrap(),
                    channels: vec![channel("a1", voice), channel("a2", ChannelKind::Text)],
                },
                NewCategory {
                    name: CategoryName::new("B").unwrap(),
                    channels: vec![channel("b1", ChannelKind::Text)],
                },
            ],
        };
        insert_layout(&store.connection, &layout).unwrap();
        let read = store.layout().unwrap();
        let names: Vec<&str> = read.categories.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["A", "B"]);
        let channels: Vec<&str> = read.channels.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(channels, ["accueil", "a1", "a2", "b1"]);
        assert_eq!(read.channels[0].category_id, None);
        assert_eq!(read.channels[1].category_id, Some(read.categories[0].id));
        assert_eq!(read.channels[1].kind, voice);
        assert_eq!(read.channels[2].position, Position(1));
    }
}
