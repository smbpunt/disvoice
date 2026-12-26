//! Categories and channels.

use disvoice_protocol::{
    Bitrate, CategoryInfo, CategoryName, ChannelAudience, ChannelFormatting, ChannelInfo,
    ChannelKind, ChannelName, HistoryMode, PlaybackPolicy, Position, Retention, SharePolicy,
};
use rusqlite::{Connection, params};

use super::files::files_from_sql;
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

/// Columns `kind`, `bitrate_kbps`, `share`, `webcam` and `playback` of a
/// channel.
pub(super) struct KindColumns {
    pub(super) kind: &'static str,
    pub(super) bitrate: Option<u32>,
    pub(super) share: &'static str,
    pub(super) webcam: &'static str,
    pub(super) playback: &'static str,
}

/// A text channel keeps the default rights to share, to send a webcam and to
/// launch music or a video, without effect.
pub(super) fn kind_to_sql(kind: ChannelKind) -> KindColumns {
    match kind {
        ChannelKind::Voice {
            bitrate,
            share,
            webcam,
            playback,
        } => KindColumns {
            kind: "voice",
            bitrate: Some(bitrate.kbps()),
            share: share_to_sql(share),
            webcam: share_to_sql(webcam),
            playback: playback_to_sql(playback),
        },
        ChannelKind::Text => KindColumns {
            kind: "text",
            bitrate: None,
            share: share_to_sql(SharePolicy::default()),
            webcam: share_to_sql(SharePolicy::default()),
            playback: playback_to_sql(PlaybackPolicy::default()),
        },
    }
}

fn kind_from_sql(
    kind: &str,
    bitrate: Option<u32>,
    [share, webcam, playback]: [&str; 3],
) -> Result<ChannelKind, StoreError> {
    match (kind, bitrate) {
        ("voice", Some(kbps)) => Ok(ChannelKind::Voice {
            bitrate: decode(Bitrate::from_kbps(kbps))?,
            share: share_from_sql(share)?,
            webcam: share_from_sql(webcam)?,
            playback: playback_from_sql(playback)?,
        }),
        ("text", None) => Ok(ChannelKind::Text),
        (other, _) => Err(StoreError::Corrupt(format!(
            "channel of inconsistent type {other}"
        ))),
    }
}

/// History as written in the column `channels.history`.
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
        other => Err(StoreError::Corrupt(format!("unknown history: {other}"))),
    }
}

/// Access as written in the column `channels.audience`.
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
        other => Err(StoreError::Corrupt(format!("unknown access: {other}"))),
    }
}

/// Formatting as written in the column `channels.formatting`.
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
        other => Err(StoreError::Corrupt(format!("unknown formatting: {other}"))),
    }
}

/// Right as written in the columns `channels.share` and `channels.webcam`.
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
            "unknown right to send a video: {other}"
        ))),
    }
}

/// Right as written in the column `channels.playback`.
fn playback_to_sql(playback: PlaybackPolicy) -> &'static str {
    match playback {
        PlaybackPolicy::Everyone => "everyone",
        PlaybackPolicy::Admins => "admins",
        PlaybackPolicy::Nobody => "nobody",
    }
}

fn playback_from_sql(text: &str) -> Result<PlaybackPolicy, StoreError> {
    match text {
        "everyone" => Ok(PlaybackPolicy::Everyone),
        "admins" => Ok(PlaybackPolicy::Admins),
        "nobody" => Ok(PlaybackPolicy::Nobody),
        other => Err(StoreError::Corrupt(format!(
            "unknown right to launch music or a video: {other}"
        ))),
    }
}

/// Retention as written in the columns `keep_files` and `keep_messages`.
pub(super) fn retention_to_sql(retention: Retention) -> &'static str {
    match retention {
        Retention::Forever => "forever",
        Retention::Days7 => "days_7",
        Retention::Days30 => "days_30",
        Retention::Days90 => "days_90",
        Retention::Days365 => "days_365",
    }
}

pub(super) fn retention_from_sql(text: &str) -> Result<Retention, StoreError> {
    match text {
        "forever" => Ok(Retention::Forever),
        "days_7" => Ok(Retention::Days7),
        "days_30" => Ok(Retention::Days30),
        "days_90" => Ok(Retention::Days90),
        "days_365" => Ok(Retention::Days365),
        other => Err(StoreError::Corrupt(format!("unknown retention: {other}"))),
    }
}

/// Row read from `channels`: identifier, category, name, type, bitrate,
/// position, history, access, rights to share, to send a webcam and to launch
/// music or a video, formatting, files, then the retention of the files and
/// of the messages.
type ChannelRow = (
    i64,
    Option<i64>,
    String,
    String,
    Option<u32>,
    i64,
    String,
    String,
    [String; 3],
    String,
    String,
    (String, String),
);

fn channel_from_row(row: ChannelRow) -> Result<ChannelInfo, StoreError> {
    let (id, category, name, kind, bitrate, position, history, audience, rights, formatting, files) = (
        row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7, row.8, row.9, row.10,
    );
    let (keep_files, keep_messages) = row.11;
    Ok(ChannelInfo {
        id: id_from_sql(id)?,
        category_id: category.map(id_from_sql).transpose()?,
        name: decode(ChannelName::new(name))?,
        kind: kind_from_sql(&kind, bitrate, [&rights[0], &rights[1], &rights[2]])?,
        position: position_from_sql(position)?,
        history: history_from_sql(&history)?,
        audience: audience_from_sql(&audience)?,
        formatting: formatting_from_sql(&formatting)?,
        files: files_from_sql(&files)?,
        keep_files: retention_from_sql(&keep_files)?,
        keep_messages: retention_from_sql(&keep_messages)?,
    })
}

fn insert_channels(
    connection: &Connection,
    category: Option<i64>,
    channels: &[NewChannel],
) -> Result<(), StoreError> {
    for (index, channel) in channels.iter().enumerate() {
        let columns = kind_to_sql(channel.kind);
        connection.execute(
            "INSERT INTO channels (category_id, name, kind, bitrate_kbps, position, share,
                                   webcam, playback)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                category,
                channel.name.as_str(),
                columns.kind,
                columns.bitrate,
                position_to_sql(index)?,
                columns.share,
                columns.webcam,
                columns.playback
            ],
        )?;
    }
    Ok(())
}

/// Writes the initial layout (in the caller's transaction).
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
                    c.history, c.audience, c.share, c.formatting, c.files, c.keep_files,
                    c.keep_messages, c.webcam, c.playback
             FROM channels c LEFT JOIN categories k ON k.id = c.category_id
             WHERE c.place = 'layout'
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
                [row.get(8)?, row.get(13)?, row.get(14)?],
                row.get(9)?,
                row.get(10)?,
                (row.get(11)?, row.get(12)?),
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
            playback: PlaybackPolicy::Nobody,
            bitrate: Bitrate::from_kbps(96).unwrap(),
            share: SharePolicy::Nobody,
            webcam: SharePolicy::Admins,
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
