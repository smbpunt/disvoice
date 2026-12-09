//! Lecture typée des champs d'une table TOML, chaque erreur située.

use std::net::IpAddr;

use disvoice_protocol::{
    Bitrate, BoundedText, ChannelAudience, ChannelFormatting, ChannelType, HistoryMode, Id,
    PublicKey, SharePolicy, TextRule, VideoBitrate,
};
use toml_edit::{Item, Table};

use super::super::PublicAudioAddress;
use super::super::vocabulary as word;
use super::{Location, ParseError, Problem};

/// Valeur qui se lit depuis un élément TOML.
pub(super) trait FromItem: Sized {
    /// Convertit l'élément, ou explique pourquoi c'est impossible.
    fn from_item(item: &Item) -> Result<Self, String>;
}

/// Conversion d'un élément vers un type qui sait se lire.
pub(super) fn convert<T: FromItem>(item: &Item) -> Result<T, String> {
    T::from_item(item)
}

/// Champs d'une table, dont les noms admis sont vérifiés à la création.
pub(super) struct Fields<'a> {
    text: &'a str,
    table: &'a Table,
}

impl<'a> Fields<'a> {
    /// Refuse tout champ hors de `allowed`.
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

    /// Texte complet du fichier.
    pub(super) fn text(&self) -> &'a str {
        self.text
    }

    /// Champ obligatoire.
    pub(super) fn required<T>(
        &self,
        key: &'static str,
        read: impl Fn(&Item) -> Result<T, String>,
    ) -> Result<T, ParseError> {
        self.optional(key, read)?
            .ok_or_else(|| self.error_here(Problem::MissingField(key)))
    }

    /// Champ facultatif.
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

    /// Sous-table obligatoire (`[network]`).
    pub(super) fn required_table(&self, key: &'static str) -> Result<&'a Table, ParseError> {
        match self.table.get(key) {
            None => Err(self.error_here(Problem::MissingField(key))),
            Some(item) => item.as_table().ok_or_else(|| ParseError {
                location: Location::of_span(self.text, item.span()),
                problem: Problem::InvalidValue {
                    field: key,
                    reason: format!("section [{key}] attendue"),
                },
            }),
        }
    }

    /// Blocs `[[key]]`, lus un par un ; absent ou `[]` : aucun.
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

    /// Valeur refusée d'un champ présent.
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

    /// Erreur située sur l'en-tête de la table.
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

/// Mot du vocabulaire du fichier, ou la liste des mots admis.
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

impl FromItem for SharePolicy {
    fn from_item(item: &Item) -> Result<Self, String> {
        word_of(
            item,
            word::share_from,
            "\"everyone\", \"admins\" ou \"nobody\"",
        )
    }
}
