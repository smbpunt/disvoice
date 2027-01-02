//! Enumerations of the protocol, read in its source: what the examples are
//! compared with.

use std::path::Path;

/// Enumerations that never travel: reasons of a refusal, rules of the texts,
/// results of a reading, parts of a video.
const APART: &[&str] = &[
    "ValidationError",
    "MusicBlockError",
    "YoutubeLink",
    "LinkRefusal",
    "Lines",
    "Edges",
    "Alphabet",
    "Unreadable",
    "CompanionOrder",
    "NalKind",
];

/// Text of every source file under `folder`, without the tests.
pub fn read_all(folder: &Path) -> String {
    let mut all = String::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        if name.contains("tests") {
            continue;
        }
        if path.is_dir() {
            all += &read_all(&path);
        } else {
            all += &std::fs::read_to_string(&path).unwrap();
        }
    }
    all
}

/// Every `Enumeration::Variant` that has a written form.
pub fn variants(source: &str) -> Vec<String> {
    let mut all = Vec::new();
    for body in source.split("\npub enum ").skip(1) {
        let (name, body) = body.split_once(" {").unwrap();
        let name = name.split('<').next().unwrap();
        // One without variants, which names a rule, closes on its first line.
        let Some((body, _)) = body.split_once("\n}\n").filter(|_| !body.starts_with('}')) else {
            continue;
        };
        if APART.contains(&name) {
            continue;
        }
        let mut written = true;
        for line in body.lines() {
            let line = line.strip_prefix("    ").unwrap_or(line);
            if line.starts_with(|first: char| first.is_ascii_uppercase()) {
                let variant = line.split(|c: char| !c.is_alphanumeric()).next();
                if std::mem::replace(&mut written, true) {
                    all.push(format!("{name}::{}", variant.unwrap()));
                }
            } else if line.starts_with("#[serde(other, skip_serializing)]") {
                written = false;
            }
        }
    }
    all
}

/// Fields that are left out of a message when they have nothing to say: no
/// example shows them if none has them.
pub fn skipped_fields(source: &str) -> Vec<&str> {
    let lines: Vec<&str> = source.lines().map(str::trim).collect();
    let mut fields = Vec::new();
    for (rank, line) in lines.iter().enumerate() {
        if line.starts_with("#[serde(") && line.contains("skip_serializing_if") {
            let field = lines[rank..]
                .iter()
                .find_map(|line| line.strip_prefix("pub "));
            fields.extend(field.and_then(|field| field.split(':').next()));
        }
    }
    fields
}

/// Is this name in the text, not as the start of a longer one?
pub fn names(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let next = text[at + name.len()..].chars().next();
        !next.is_some_and(|c| c.is_alphanumeric() || c == '_')
    })
}
