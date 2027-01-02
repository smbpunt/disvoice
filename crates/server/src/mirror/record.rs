//! Last synchronized version, as the data folder keeps it: what the
//! configuration file says, with the identifiers of everything that the server
//! created from it, whether or not they could be written into the file (F629).
//!
//! On disk, a first line of comment tells what the configuration file does not
//! have yet; without it, both are the same. It travels with the text, in a
//! single file, for one never to be there without the other.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use disvoice_protocol::{CategoryId, ChannelId, RoleId};

use super::MirrorPaths;
use super::identity::Ids;
use super::sync::Synced;
use super::write::{blocking, read_optional, write_atomic};
use crate::config::{ConfigOption, left_out};

/// Start of the first line, before its JSON.
const MARK: &str = "#disvoice-synced ";

/// Last synchronized version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Record {
    /// The file, with the identifiers that it should have.
    pub(crate) synced: Synced,
    /// Those that it does not show.
    pub(crate) unwritten: Ids,
    /// Options that it does not show either, which it is to receive (F627).
    pub(crate) options: Vec<ConfigOption>,
    /// Those of elements that a client deleted since, whose blocks are still in
    /// the file. The database may have given them to others.
    pub(crate) gone: Ids,
}

/// The file shows all it should.
impl From<Synced> for Record {
    fn from(synced: Synced) -> Self {
        Self {
            synced,
            unwritten: Ids::default(),
            options: Vec::new(),
            gone: Ids::default(),
        }
    }
}

/// First line of the record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Header {
    /// Identifiers that the configuration file does not show.
    pub(super) unwritten: Ids,
    /// Options that it does not show, and is to receive.
    pub(super) options: Vec<ConfigOption>,
    /// Options that the text has not, and that its admin does not want there: a
    /// later version must not take them for new ones (F628).
    pub(super) left_out: Vec<ConfigOption>,
    /// Identifiers whose elements a client deleted.
    pub(super) gone: Ids,
    /// Fingerprint of the content that the server was about to write there.
    next: Option<String>,
}

/// The first line of a record is not one that the server writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("unreadable first line")]
pub(super) struct BadHeader;

impl Header {
    /// Is `file` what the server was about to write? It was then stopped after
    /// having done it, and before having noted it.
    pub(super) fn announced(&self, file: &str) -> bool {
        self.next.as_deref() == Some(fingerprint(file).as_str())
    }

    /// Header of the content that this one announced: it shows everything.
    pub(super) fn once_written(self) -> Self {
        Self {
            left_out: self.left_out,
            ..Self::default()
        }
    }

    fn line(&self) -> String {
        let content = json!({
            "unwritten": write_ids(&self.unwritten),
            "options": write_options(&self.options),
            "left_out": write_options(&self.left_out),
            "gone": write_ids(&self.gone),
            "next": self.next,
        });
        format!("{MARK}{content}\n")
    }

    fn read(content: &str) -> Option<Self> {
        let content: Value = serde_json::from_str(content).ok()?;
        let next = match content.get("next")? {
            Value::Null => None,
            next => Some(next.as_str()?.to_owned()),
        };
        Some(Self {
            unwritten: read_ids(content.get("unwritten")?)?,
            options: read_options(content.get("options"))?,
            left_out: read_options(content.get("left_out"))?,
            gone: read_ids(content.get("gone")?)?,
            next,
        })
    }
}

fn write_options(options: &[ConfigOption]) -> Vec<String> {
    options.iter().map(ConfigOption::to_string).collect()
}

/// None of them if the line does not speak of it; `None` if it is not a list of
/// names. A name unknown to this version is passed over.
fn read_options(content: Option<&Value>) -> Option<Vec<ConfigOption>> {
    let Some(content) = content else {
        return Some(Vec::new());
    };
    let names = content.as_array()?.iter().map(Value::as_str);
    let names: Vec<&str> = names.collect::<Option<_>>()?;
    Some(names.into_iter().filter_map(ConfigOption::named).collect())
}

fn write_ids(ids: &Ids) -> Value {
    let Ids {
        roles,
        categories,
        channels,
    } = ids;
    json!({
        "roles": roles.iter().map(|id| id.get()).collect::<Vec<_>>(),
        "categories": categories.iter().map(|id| id.get()).collect::<Vec<_>>(),
        "channels": channels.iter().map(|id| id.get()).collect::<Vec<_>>(),
    })
}

/// `None` if one of them is not an identifier.
fn read_ids(content: &Value) -> Option<Ids> {
    let numbers = |key: &str| -> Option<Vec<u64>> {
        let list = content.get(key)?.as_array()?;
        list.iter().map(Value::as_u64).collect()
    };
    let (roles, categories) = (numbers("roles")?, numbers("categories")?);
    let channels = numbers("channels")?.into_iter().map(ChannelId::new);
    Some(Ids {
        roles: roles
            .into_iter()
            .map(RoleId::new)
            .collect::<Result<_, _>>()
            .ok()?,
        categories: categories
            .into_iter()
            .map(CategoryId::new)
            .collect::<Result<_, _>>()
            .ok()?,
        channels: channels.collect::<Result<_, _>>().ok()?,
    })
}

fn fingerprint(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

/// Separates the first line of a record from its text.
pub(super) fn split(text: String) -> Result<(Header, String), BadHeader> {
    let Some(rest) = text.strip_prefix(MARK) else {
        return Ok((Header::default(), text));
    };
    let (content, rest) = rest.split_once('\n').ok_or(BadHeader)?;
    let header = Header::read(content).ok_or(BadHeader)?;
    Ok((header, rest.to_owned()))
}

/// Keeps `record` in the data folder; `next` is the content that the server is
/// about to write into the configuration file, if it is.
pub(super) async fn save(
    paths: &MirrorPaths,
    record: &Record,
    next: Option<&str>,
) -> std::io::Result<()> {
    let synced = &record.synced;
    let left_out = left_out(&synced.text, &synced.document).map_err(std::io::Error::other)?;
    let header = Header {
        unwritten: record.unwritten.clone(),
        options: record.options.clone(),
        left_out,
        gone: record.gone.clone(),
        next: next.map(fingerprint),
    };
    // A copy of the record put in place of the configuration file starts with a
    // line that is not to be taken for the one of this record.
    let bare = header == Header::default() && !record.synced.text.starts_with(MARK);
    let line = if bare { String::new() } else { header.line() };
    let (path, text) = (paths.synced.clone(), line + &record.synced.text);
    blocking(move || {
        // Tried again and again while the file cannot be written: the disk is
        // left alone.
        if read_optional(&path)?.as_ref() == Some(&text) {
            return Ok(());
        }
        write_atomic(&path, &text)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> ConfigOption {
        ConfigOption::named(name).unwrap()
    }

    fn header() -> Header {
        Header {
            unwritten: Ids {
                roles: [RoleId::new(4).unwrap()].into(),
                categories: [CategoryId::new(2).unwrap()].into(),
                channels: [5, 6].map(|id| ChannelId::new(id).unwrap()).into(),
            },
            gone: Ids {
                channels: [ChannelId::new(7).unwrap()].into(),
                ..Ids::default()
            },
            options: ["server_photo", "defaults.view"].map(named).into(),
            left_out: vec![named("profile.links")],
            next: Some(fingerprint("suite")),
        }
    }

    #[test]
    fn the_first_line_is_read_as_it_was_written() {
        let text = header().line() + "name = \"x\"\n";
        assert!(text.starts_with('#'), "still a TOML file: {text}");
        let (read, rest) = split(text).unwrap();
        assert_eq!((read, rest.as_str()), (header(), "name = \"x\"\n"));
    }

    #[test]
    fn a_record_without_first_line_is_the_file_itself() {
        let text = "# Notes.\nname = \"x\"\n".to_owned();
        assert_eq!(split(text.clone()), Ok((Header::default(), text)));
    }

    /// A line of before the options says nothing of them.
    #[test]
    fn a_first_line_without_options_is_read() {
        let line = format!(
            "{MARK}{{\"gone\":{0},\"next\":null,\"unwritten\":{0}}}\n",
            r#"{"roles":[],"categories":[],"channels":[]}"#
        );
        assert_eq!(split(line), Ok((Header::default(), String::new())));
    }

    /// Nothing is guessed: without the identifiers that the file does not show,
    /// its blocks would be created again.
    #[test]
    fn a_damaged_first_line_is_refused() {
        let damaged = [
            MARK.to_owned(),
            format!("{MARK}{{}}\n"),
            header().line().replace("[5,6]", "[5,0]"),
            header().line().replace("[5,6]", "[5,\"6\"]"),
            header().line().replace("[\"profile.links\"]", "[3]"),
        ];
        for text in damaged {
            assert_eq!(split(text.clone()), Err(BadHeader), "{text}");
        }
    }

    /// An admin restores the configuration file from the record.
    #[tokio::test]
    async fn the_first_line_of_a_copy_is_not_read_as_that_of_the_record() {
        let dir = tempfile::tempdir().unwrap();
        let paths = MirrorPaths::new(dir.path().join("disvoice.toml"), dir.path());
        let text = header().line() + crate::config::DEFAULT_CONFIG;
        let record = Record::from(Synced::read(text.clone()).unwrap());
        save(&paths, &record, None).await.unwrap();
        let saved = read_optional(&paths.synced).unwrap().unwrap();
        assert_eq!(split(saved), Ok((Header::default(), text)));
    }

    #[test]
    fn only_the_announced_content_is_recognized() {
        assert!(header().announced("suite"));
        assert!(!header().announced("suite "));
        assert!(!Header::default().announced(""));
    }
}
