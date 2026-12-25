//! Theme of the server (migration 0025): at most one row, with its values
//! and its background image. The reference of the image is counted by
//! triggers.

use disvoice_protocol::{
    BackgroundDimensions, BackgroundFormat, BackgroundSize, ThemeBackground, ThemeId, ThemeValues,
};
use rusqlite::{OptionalExtension, Row, params};

use super::files::{count_to_sql, format_from_sql, format_to_sql, hash_from_sql, unsigned};
use super::{SqliteStore, decode};
use crate::server_theme::{ServerThemeReader, ServerThemeWriter, StoredBackground, StoredTheme};
use crate::storage::StoreError;

/// Identifier and values, content and format of the image, then its size,
/// width and height.
type ThemeRow = ([String; 2], [Option<String>; 2], [Option<i64>; 3]);

fn read_theme(row: &Row<'_>) -> rusqlite::Result<ThemeRow> {
    Ok((
        [row.get(0)?, row.get(1)?],
        [row.get(2)?, row.get(3)?],
        [row.get(4)?, row.get(5)?, row.get(6)?],
    ))
}

fn background_from_sql(
    [content, format]: [Option<String>; 2],
    [size, width, height]: [Option<i64>; 3],
) -> Result<Option<StoredBackground>, StoreError> {
    match (content, format, size, width, height) {
        (None, None, None, None, None) => Ok(None),
        (Some(content), Some(format), Some(size), Some(width), Some(height)) => {
            let format = format_from_sql(&format)?;
            let dimensions = BackgroundDimensions::new(unsigned(width)?, unsigned(height)?);
            Ok(Some(StoredBackground {
                content: hash_from_sql(&content)?,
                image: ThemeBackground {
                    size: decode(BackgroundSize::new(unsigned(size)?))?,
                    format: decode(BackgroundFormat::try_from(format))?,
                    dimensions: decode(dimensions)?,
                },
            }))
        }
        _ => Err(StoreError::Corrupt("inconsistent background image".into())),
    }
}

impl ServerThemeReader for SqliteStore {
    fn server_theme_id(&self) -> Result<Option<ThemeId>, StoreError> {
        let id: Option<String> = self
            .connection
            .query_row("SELECT theme_id FROM server_theme", [], |row| row.get(0))
            .optional()?;
        id.map(|id| decode(ThemeId::from_hex(&id))).transpose()
    }

    fn server_theme(&self) -> Result<Option<StoredTheme>, StoreError> {
        let row = self
            .connection
            .query_row(
                "SELECT theme_id, theme_values, background, background_format, background_size,
                        background_width, background_height
                 FROM server_theme",
                [],
                read_theme,
            )
            .optional()?;
        row.map(|([id, values], names, numbers)| {
            Ok(StoredTheme {
                id: decode(ThemeId::from_hex(&id))?,
                values: decode(ThemeValues::new(values))?,
                background: background_from_sql(names, numbers)?,
            })
        })
        .transpose()
    }
}

impl ServerThemeWriter for SqliteStore {
    fn put_server_theme(
        &mut self,
        values: &ThemeValues,
        background: Option<&StoredBackground>,
    ) -> Result<ThemeId, StoreError> {
        let image = background.map(|background| background.image);
        let number = |value: Option<u64>| value.map(count_to_sql).transpose();
        // 32 random hexadecimal characters, drawn by SQLite like the
        // identifiers of the pictures.
        let id: String = self.connection.query_row(
            "INSERT INTO server_theme (id, theme_id, theme_values, background, background_format,
                                       background_size, background_width, background_height)
             VALUES (1, lower(hex(randomblob(16))), ?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (id) DO UPDATE SET
                 theme_id = excluded.theme_id, theme_values = excluded.theme_values,
                 background = excluded.background,
                 background_format = excluded.background_format,
                 background_size = excluded.background_size,
                 background_width = excluded.background_width,
                 background_height = excluded.background_height
             RETURNING theme_id",
            params![
                values.as_str(),
                background.map(|background| background.content.as_str()),
                image.map(|image| format_to_sql(image.format.into())),
                number(image.map(|image| image.size.get()))?,
                number(image.map(|image| image.dimensions.width().get()))?,
                number(image.map(|image| image.dimensions.height().get()))?,
            ],
            |row| row.get(0),
        )?;
        decode(ThemeId::from_hex(&id))
    }

    fn clear_server_theme(&mut self) -> Result<bool, StoreError> {
        let cleared = self.connection.execute("DELETE FROM server_theme", [])?;
        Ok(cleared == 1)
    }
}
