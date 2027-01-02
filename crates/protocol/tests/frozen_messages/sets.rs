//! The sets on the disk: one folder for each version, one file for each
//! direction.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::path::PathBuf;

use disvoice_protocol::companion::{FromCompanion, MusicBlock, ToCompanion};
use disvoice_protocol::{
    ClientFrame, CompanionOrder, MessageReader, PROTOCOL_VERSION, ServerMessage, read_client_frame,
};
use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;

use crate::catalog::{self, Examples, REQUEST};
use crate::json;

/// What goes in one direction on one kind of connection.
pub trait Message: Serialize + PartialEq + Debug + Sized {
    const FILE: &'static str;
    /// Every message, with its meaning.
    fn examples() -> Vec<(&'static str, Self)>;
    /// Reads it as the program that receives it does.
    fn read(text: &str) -> Result<Self, String>;
}

impl Message for ClientFrame {
    const FILE: &'static str = "client_to_server.json";

    fn examples() -> Examples<Self> {
        let numbered = |(label, message)| {
            let request_id = REQUEST;
            (
                label,
                ClientFrame {
                    request_id,
                    message,
                },
            )
        };
        let messages = catalog::client_messages().into_iter();
        messages.map(numbered).collect()
    }

    fn read(text: &str) -> Result<Self, String> {
        read_client_frame(text).map_err(|error| error.to_string())
    }
}

impl Message for ServerMessage {
    const FILE: &'static str = "server_to_client.json";

    fn examples() -> Examples<Self> {
        catalog::server_messages()
    }

    fn read(text: &str) -> Result<Self, String> {
        let read = MessageReader::default().read_server_message(text);
        read.map_err(|error| error.to_string())?
            .ok_or_else(|| "ignored as unknown".to_owned())
    }
}

impl Message for ToCompanion {
    const FILE: &'static str = "server_to_music.json";

    fn examples() -> Examples<Self> {
        catalog::to_companion()
    }

    fn read(text: &str) -> Result<Self, String> {
        let read = MessageReader::default().read_to_companion(text);
        match read.map_err(|error| error.to_string())? {
            Some(CompanionOrder::Known(message)) => Ok(message),
            Some(CompanionOrder::UnknownRequest(_)) | None => Err("ignored as unknown".to_owned()),
        }
    }
}

impl Message for FromCompanion {
    const FILE: &'static str = "music_to_server.json";

    fn examples() -> Examples<Self> {
        catalog::from_companion()
    }

    fn read(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|error| error.to_string())
    }
}

/// Examples under their full name: their type, then what sets them apart.
pub fn named<M: Message>() -> Vec<(String, M)> {
    let name = |(label, message): (&str, M)| {
        let written = serde_json::to_value(&message).unwrap();
        let kind = written["type"].as_str().unwrap();
        let name = match label {
            "" => kind.to_owned(),
            label => format!("{kind}: {label}"),
        };
        (name, message)
    };
    M::examples().into_iter().map(name).collect()
}

/// Messages of one direction, as a version froze them.
#[derive(Debug, Deserialize)]
pub struct Set {
    pub protocol_version: u32,
    pub messages: BTreeMap<String, Value>,
    /// For each field that can be left out, by example and by path: the value
    /// that its absence stands for.
    pub left_out: BTreeMap<String, BTreeMap<String, Value>>,
}

/// Pairs written in their order, which a map of `serde_json` may not keep.
struct Ordered<'a, V>(&'a [(String, V)]);

impl<V: Serialize> Serialize for Ordered<'_, V> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (name, value) in self.0 {
            map.serialize_entry(name, value)?;
        }
        map.end()
    }
}

/// The file of one direction, as this version would freeze it.
pub fn rendered<M: Message>() -> String {
    #[derive(Serialize)]
    struct Written<'a, M: Serialize> {
        protocol_version: u32,
        messages: Ordered<'a, M>,
        left_out: BTreeMap<&'a str, BTreeMap<String, Value>>,
    }
    let named = named::<M>();
    let mut left_out = BTreeMap::new();
    let mut known = Vec::new();
    for (name, message) in &named {
        let written = serde_json::to_value(message).unwrap();
        let mut fields = absences::<M>(&written);
        // Once for each field, whatever its place in a list and the example.
        fields.retain(|at, _| {
            let field = (written["type"].clone(), json::general(at));
            let new = !known.contains(&field);
            if new {
                known.push(field);
            }
            new
        });
        if !fields.is_empty() {
            left_out.insert(name.as_str(), fields);
        }
    }
    let written = Written {
        protocol_version: PROTOCOL_VERSION,
        messages: Ordered(&named),
        left_out,
    };
    serde_json::to_string_pretty(&written).unwrap() + "\n"
}

/// The fields that can be left out of a message, and the value that the absence
/// of each stands for. One whose absence is a meaning of its own is not here:
/// it has its examples.
fn absences<M: Message>(written: &Value) -> BTreeMap<String, Value> {
    let mut absences = BTreeMap::new();
    for at in json::fields(written) {
        let Ok(read) = M::read(&json::without(written, &at).to_string()) else {
            continue;
        };
        let read = serde_json::to_value(&read).unwrap();
        if let Some(value) = read.pointer(&at)
            && read == json::with(written, &at, value.clone())
        {
            absences.insert(at, value.clone());
        }
    }
    absences
}

/// Blocks of music in hexadecimal.
pub fn rendered_blocks() -> String {
    let blocks = catalog::blocks().into_iter();
    let written =
        |(name, block): (&str, MusicBlock)| (name.to_owned(), hex::encode(block.encode()));
    let blocks: Vec<_> = blocks.map(written).collect();
    serde_json::to_string_pretty(&Ordered(&blocks)).unwrap() + "\n"
}

pub fn rendered_proofs() -> String {
    let proofs = catalog::proofs().into_iter();
    let proofs: Vec<_> = proofs
        .map(|(name, proof)| (name.to_owned(), proof))
        .collect();
    serde_json::to_string_pretty(&Ordered(&proofs)).unwrap() + "\n"
}

/// A version on the disk.
pub struct Frozen {
    pub name: String,
    folder: PathBuf,
}

/// Folder of the sets.
pub fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/frozen")
}

/// Every version frozen so far.
pub fn versions() -> Vec<Frozen> {
    let entries = std::fs::read_dir(folder()).unwrap();
    let folders = entries.map(|entry| entry.unwrap().path());
    let mut versions: Vec<Frozen> = folders
        .filter(|folder| folder.is_dir())
        .map(|folder| Frozen {
            name: folder.file_name().unwrap().to_str().unwrap().to_owned(),
            folder,
        })
        .collect();
    versions.sort_by(|first, second| first.name.cmp(&second.name));
    versions
}

impl Frozen {
    /// Text of one of its files, with the ends of lines of the repository even
    /// where git changed them.
    pub fn text(&self, file: &str) -> String {
        let path = self.folder.join(file);
        let text = std::fs::read_to_string(&path);
        text.unwrap_or_else(|error| panic!("{}: {error}", path.display()))
            .replace("\r\n", "\n")
    }

    pub fn set<M: Message>(&self) -> Set {
        serde_json::from_str(&self.text(M::FILE)).unwrap()
    }
}
