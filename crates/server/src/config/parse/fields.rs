//! Typed reading of the fields of a TOML table, each error located.

use std::net::IpAddr;

use disvoice_protocol::{
    AlertPercent, Bitrate, BoundedText, ChannelAudience, ChannelFormatting, ChannelType,
    FilePolicy, GifLibraryState, HistoryMode, Id, MaxFileSize, PriorityAttenuation, PublicKey,
    QuotaBytes, Retention, SharePolicy, TextRule, VideoBitrate,
};
use toml_edit::{Item, Table};

use super::super::PublicAudioAddress;
use super::super::vocabulary as word;
use super::{Location, ParseError, Problem};

/// Value that is read from a TOML element.
pub(super) trait FromItem: Sized {
    /// Converts the element, or explains why it is impossible.
    fn from_item(item: &Item) -> Result<Self, String>;
}

/// Conversion of an element to a type that knows how to read itself.
pub(super) fn convert<T: FromItem>(item: &Item) -> Result<T, String> {
    T::from_item(item)
}

/// Fields of a table, whose allowed names are checked at creation.
pub(super) struct Fields<'a> {
    text: &'a str,
    table: &'a Table,
}

impl<'a> Fields<'a> {
    /// Refuses any field outside `allowed`.
    pub(super) fn new(
        text: &'a str,
        table: &'a Table,
        allowed: &[&str],
    ) -> Result<Self, ParseError> {
        let unknown = table.iter().find(|(key, _)| !allowed.contains(key));
        if let Some((key, _)) = unknown {
            let span = table.key(key).and_then(|key| key.span());
            return Err(ParseError {
                location: Location::of_span(text, span),
                problem: Problem::UnknownField(key.to_owned()),
            });
        }
        Ok(Self { text, table })
    }

    /// Full text of the file.
    pub(super) fn text(&self) -> &'a str {
        self.text
    }

    /// Required field.
    pub(super) fn required<T>(
        &self,
        key: &'static str,
        read: impl Fn(&Item) -> Result<T, String>,
    ) -> Result<T, ParseError> {
        self.optional(key, read)?
            .ok_or_else(|| self.error_here(Problem::MissingField(key)))
    }

    /// Optional field.
    pub(super) fn optional<T>(
        &self,
        key: &'static str,
        read: impl Fn(&Item) -> Result<T, String>,
    ) -> Result<Option<T>, ParseError> {
        let Some(item) = self.table.get(key) else {
            return Ok(None);
        };
        read(item).map(Some).map_err(|reason| ParseError {
            location: Location::of_span(self.text, item.span()),
            problem: Problem::InvalidValue { field: key, reason },
        })
    }

    /// Required sub-table (`[network]`).
    pub(super) fn required_table(&self, key: &'static str) -> Result<&'a Table, ParseError> {
        self.optional_table(key)?
            .ok_or_else(|| self.error_here(Problem::MissingField(key)))
    }

    /// Optional sub-table (`[storage]`).
    pub(super) fn optional_table(
        &self,
        key: &'static str,
    ) -> Result<Option<&'a Table>, ParseError> {
        match self.table.get(key) {
            None => Ok(None),
            Some(item) => item.as_table().map(Some).ok_or_else(|| ParseError {
                location: Location::of_span(self.text, item.span()),
                problem: Problem::InvalidValue {
                    field: key,
                    reason: format!("section [{key}] attendue"),
                },
            }),
        }
    }

    /// `[[key]]` blocks, read one by one; absent or `[]`: none.
    pub(super) fn tables<T>(
        &self,
        key: &'static str,
        allowed: &[&str],
        read: impl Fn(&Fields<'a>) -> Result<T, ParseError>,
    ) -> Result<Vec<T>, ParseError> {
        let Some(item) = self.table.get(key) else {
            return Ok(Vec::new());
        };
        if item.as_array().is_some_and(|array| array.is_empty()) {
            return Ok(Vec::new());
        }
        let Some(tables) = item.as_array_of_tables() else {
            return Err(ParseError {
                location: Location::of_span(self.text, item.span()),
                problem: Problem::InvalidValue {
                    field: key,
                    reason: format!("blocs [[{key}]] attendus"),
                },
            });
        };
        tables
            .iter()
            .map(|table| read(&Fields::new(self.text, table, allowed)?))
            .collect()
    }

    /// Refused value of a present field.
    pub(super) fn invalid(&self, key: &'static str, reason: &str) -> ParseError {
        let span = self.table.get(key).and_then(Item::span);
        ParseError {
            location: Location::of_span(self.text, span),
            problem: Problem::InvalidValue {
                field: key,
                reason: reason.to_owned(),
            },
        }
    }

    /// Error located on the header of the table.
    fn error_here(&self, problem: Problem) -> ParseError {
        ParseError {
            location: Location::of_span(self.text, self.table.span()),
            problem,
        }
    }
}

fn text(item: &Item) -> Result<&str, String> {
    item.as_str()
        .ok_or_else(|| "texte entre guillemets attendu".to_owned())
}

fn integer(item: &Item) -> Result<i64, String> {
    item.as_integer()
        .ok_or_else(|| "nombre entier attendu".to_owned())
}

impl FromItem for bool {
    fn from_item(item: &Item) -> Result<Self, String> {
        item.as_bool()
            .ok_or_else(|| "true ou false attendu (sans guillemets)".to_owned())
    }
}

impl FromItem for u16 {
    fn from_item(item: &Item) -> Result<Self, String> {
        let value = integer(item)?;
        u16::try_from(value).map_err(|_| format!("{value} hors de 0 à 65535"))
    }
}

impl FromItem for u32 {
    fn from_item(item: &Item) -> Result<Self, String> {
        let value = integer(item)?;
        u32::try_from(value).map_err(|_| format!("{value} n'est pas un entier positif"))
    }
}

impl FromItem for Bitrate {
    fn from_item(item: &Item) -> Result<Self, String> {
        Bitrate::from_kbps(u32::from_item(item)?).map_err(|error| error.to_string())
    }
}

impl FromItem for VideoBitrate {
    fn from_item(item: &Item) -> Result<Self, String> {
        VideoBitrate::from_kbps(u32::from_item(item)?).map_err(|error| error.to_string())
    }
}

impl FromItem for PriorityAttenuation {
    fn from_item(item: &Item) -> Result<Self, String> {
        PriorityAttenuation::from_percent(u32::from_item(item)?)
            .map_err(|_| "de 0 à 100, par pas de 10".to_owned())
    }
}

impl<M> FromItem for Id<M> {
    fn from_item(item: &Item) -> Result<Self, String> {
        let value = integer(item)?;
        let positive = u64::try_from(value).map_err(|_| format!("{value} est négatif"))?;
        Id::new(positive).map_err(|error| error.to_string())
    }
}

impl<R: TextRule> FromItem for BoundedText<R> {
    fn from_item(item: &Item) -> Result<Self, String> {
        BoundedText::new(text(item)?).map_err(|error| error.to_string())
    }
}

impl FromItem for PublicKey {
    fn from_item(item: &Item) -> Result<Self, String> {
        PublicKey::from_hex(text(item)?).map_err(|error| error.to_string())
    }
}

impl FromItem for Vec<PublicKey> {
    fn from_item(item: &Item) -> Result<Self, String> {
        let array = item.as_array().ok_or("liste [\"…\", \"…\"] attendue")?;
        array
            .iter()
            .map(|value| {
                let key = value
                    .as_str()
                    .ok_or("clé publique entre guillemets attendue")?;
                PublicKey::from_hex(key).map_err(|error| error.to_string())
            })
            .collect()
    }
}

impl FromItem for IpAddr {
    fn from_item(item: &Item) -> Result<Self, String> {
        let value = text(item)?;
        value
            .parse()
            .map_err(|_| format!("« {value} » n'est pas une adresse IP"))
    }
}

impl FromItem for PublicAudioAddress {
    fn from_item(item: &Item) -> Result<Self, String> {
        text(item)?
            .parse()
            .map_err(|error: super::super::PublicAddressError| error.to_string())
    }
}

/// Word of the file vocabulary, or the list of allowed words.
fn word_of<T>(item: &Item, from: fn(&str) -> Option<T>, expected: &str) -> Result<T, String> {
    from(text(item)?).ok_or_else(|| format!("{expected} attendu"))
}

impl FromItem for ChannelType {
    fn from_item(item: &Item) -> Result<Self, String> {
        word_of(item, word::channel_type_from, "\"voice\" ou \"text\"")
    }
}

impl FromItem for HistoryMode {
    fn from_item(item: &Item) -> Result<Self, String> {
        word_of(item, word::history_from, "\"full\" ou \"since_join\"")
    }
}

impl FromItem for ChannelAudience {
    fn from_item(item: &Item) -> Result<Self, String> {
        word_of(item, word::audience_from, "\"everyone\" ou \"admins\"")
    }
}

impl FromItem for ChannelFormatting {
    fn from_item(item: &Item) -> Result<Self, String> {
        word_of(item, word::formatting_from, "\"enabled\" ou \"disabled\"")
    }
}

impl FromItem for FilePolicy {
    fn from_item(item: &Item) -> Result<Self, String> {
        word_of(
            item,
            word::files_from,
            "\"everyone\", \"admins\" ou \"nobody\"",
        )
    }
}

impl FromItem for GifLibraryState {
    fn from_item(item: &Item) -> Result<Self, String> {
        word_of(item, word::gif_library_from, "\"enabled\" ou \"disabled\"")
    }
}

impl FromItem for SharePolicy {
    fn from_item(item: &Item) -> Result<Self, String> {
        word_of(
            item,
            word::share_from,
            "\"everyone\", \"admins\" ou \"nobody\"",
        )
    }
}

impl FromItem for Retention {
    fn from_item(item: &Item) -> Result<Self, String> {
        const EXPECTED: &str = "\"forever\", 7, 30, 90 ou 365 attendu";
        if item.as_str() == Some(word::FOREVER) {
            return Ok(Retention::Forever);
        }
        let days = item.as_integer().ok_or(EXPECTED)?;
        word::retention_from_days(days).ok_or_else(|| EXPECTED.to_owned())
    }
}

/// Bytes in a mebibyte, the unit of the sizes of `[storage]`.
pub(crate) const MIB: u64 = 1024 * 1024;

/// Size written in mebibytes, whole or decimal, as bytes: the decimal
/// must give a whole number of bytes (a size set in bytes by a client is
/// written back exactly).
fn mebibytes(item: &Item) -> Result<u64, String> {
    if let Some(whole) = item.as_integer() {
        let whole = u64::try_from(whole).map_err(|_| format!("{whole} est négatif"))?;
        return whole
            .checked_mul(MIB)
            .ok_or_else(|| format!("{whole} Mio est trop grand"));
    }
    let decimal = item.as_float().ok_or("nombre de Mio attendu")?;
    let bytes = decimal * MIB as f64;
    let exact =
        bytes.is_finite() && bytes >= 0.0 && bytes.fract() == 0.0 && bytes < u64::MAX as f64;
    if !exact {
        return Err(format!(
            "{decimal} Mio ne fait pas un nombre entier d'octets"
        ));
    }
    // Whole and within bounds: the conversion is exact.
    Ok(bytes as u64)
}

impl FromItem for MaxFileSize {
    fn from_item(item: &Item) -> Result<Self, String> {
        MaxFileSize::new(mebibytes(item)?).map_err(|_| "de 1 à 1024 Mio".to_owned())
    }
}

impl FromItem for AlertPercent {
    fn from_item(item: &Item) -> Result<Self, String> {
        const EXPECTED: &str = "un nombre entier de 1 à 100 (pourcentage) attendu";
        let percent = item.as_integer().ok_or(EXPECTED)?;
        u64::try_from(percent)
            .ok()
            .and_then(|percent| AlertPercent::new(percent).ok())
            .ok_or_else(|| EXPECTED.to_owned())
    }
}

impl FromItem for QuotaBytes {
    fn from_item(item: &Item) -> Result<Self, String> {
        let quota = QuotaBytes::new(mebibytes(item)?)
            .map_err(|_| "plus de 0 Mio ; retirer la ligne pour n'avoir aucun quota".to_owned())?;
        if !crate::files::storable(quota) {
            let most = crate::files::MAX_STORED_QUOTA / MIB;
            return Err(format!("{most} Mio au plus"));
        }
        Ok(quota)
    }
}

/// Total quota written in mebibytes outside the file, by the environment
/// variable `DISVOICE_TOTAL_QUOTA_MB` (F271): the rules of
/// `total_quota_mb`.
pub(crate) fn quota_from_mb(text: &str) -> Result<QuotaBytes, String> {
    let value: toml_edit::Value = text
        .trim()
        .parse()
        .map_err(|_| format!("« {text} » n'est pas un nombre de Mio"))?;
    QuotaBytes::from_item(&Item::Value(value))
}
