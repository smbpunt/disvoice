//! Frozen messages (F626): the examples that each stable version published, in
//! `tests/frozen/<version>/`, are read by this one with the same meaning, and
//! this one still writes all that they hold.
//!
//! `scripts/freeze.sh <version>` writes a set. Once its stable version is out,
//! it never changes: `scripts/release/check-frozen.sh` compares it with the tag.

mod catalog;
mod coverage;
mod json;
mod sending;
mod sets;
mod sources;

use std::collections::BTreeMap;

use disvoice_protocol::companion::{FromCompanion, MusicBlock, ToCompanion};
use disvoice_protocol::{ClientFrame, PROTOCOL_VERSION, ServerMessage, is_accepted_version};
use ed25519_dalek::VerifyingKey;
use serde_json::Value;

use catalog::Proof;
use sets::{Frozen, Message, Set, named, rendered, rendered_blocks, rendered_proofs, versions};

const BLOCKS: &str = "music_blocks.json";
const PROOFS: &str = "signatures.json";

/// The messages that outlive a break: without them, no side can tell the other
/// to update.
const FIRST_FRAMES: [&str; 3] = ["hello", "auth", "unsupported version"];

/// What is still to be read in a set: everything, or the first frames alone if
/// its version is no longer accepted.
fn still_read(set: &Set) -> BTreeMap<&str, &Value> {
    let accepted = is_accepted_version(set.protocol_version);
    let messages = set.messages.iter();
    let first = |name: &str| {
        let mut parts = name.split([':', ',']).map(str::trim);
        parts.any(|part| FIRST_FRAMES.contains(&part))
    };
    let messages = messages.filter(|(name, _)| accepted || first(name));
    messages.map(|(name, json)| (name.as_str(), json)).collect()
}

/// What changed of a set for this version.
fn changes<M: Message>(set: &Set) -> Vec<String> {
    let expected: BTreeMap<String, M> = named().into_iter().collect();
    let mut changes = Vec::new();
    for (name, frozen) in still_read(set) {
        let Some(expected) = expected.get(name) else {
            changes.push(format!("{name}: no longer in the catalog"));
            continue;
        };
        match M::read(&frozen.to_string()) {
            Ok(read) if read == *expected => {}
            Ok(read) => changes.push(format!("{name}: read as\n{read:?}\nnot as\n{expected:?}")),
            Err(error) => changes.push(format!("{name}: no longer read, {error}")),
        }
        let written = serde_json::to_value(expected).unwrap();
        if !json::holds(&written, frozen) {
            changes.push(format!("{name}: now written {written}, not {frozen}"));
        }
        for (at, value) in set.left_out.get(name).into_iter().flatten() {
            let absent = M::read(&json::without(frozen, at).to_string());
            let present = M::read(&json::with(frozen, at, value.clone()).to_string());
            if absent.is_err() || absent != present {
                changes.push(format!("{name}: {at} left out no longer means {value}"));
            }
        }
    }
    changes
}

/// F626: what each stable version wrote is read with the same meaning, and what
/// this one writes still holds all that they expect.
#[test]
fn every_frozen_message_keeps_its_meaning() {
    for version in versions() {
        let directions = [
            changes::<ClientFrame>(&version.set::<ClientFrame>()),
            changes::<ServerMessage>(&version.set::<ServerMessage>()),
            changes::<ToCompanion>(&version.set::<ToCompanion>()),
            changes::<FromCompanion>(&version.set::<FromCompanion>()),
        ];
        let changes = directions.concat();
        assert!(
            changes.is_empty(),
            "{} messages of {} changed: this breaks the compatibility (docs/PROTOCOL.md, \
             \"Faire évoluer le protocole\").\n{}",
            changes.len(),
            version.name,
            changes.join("\n")
        );
    }
}

/// F626: the same for the blocks of music, byte for byte.
#[test]
fn every_frozen_block_of_music_keeps_its_bytes() {
    let expected: BTreeMap<&str, MusicBlock> = catalog::blocks().into_iter().collect();
    for version in versions() {
        let frozen: BTreeMap<String, String> = serde_json::from_str(&version.text(BLOCKS)).unwrap();
        assert!(!frozen.is_empty());
        for (name, bytes) in frozen {
            let expected = &expected[name.as_str()];
            let read = MusicBlock::decode(&hex::decode(&bytes).unwrap());
            assert_eq!(read.as_ref(), Ok(expected), "{}, {name}", version.name);
            assert_eq!(hex::encode(expected.encode()), bytes, "{}", version.name);
        }
    }
}

/// F625, F626: a signature made by a stable version is still the proof that
/// this one asks for.
#[test]
fn every_frozen_signature_is_still_accepted() {
    for version in versions() {
        let frozen: BTreeMap<String, Proof> = serde_json::from_str(&version.text(PROOFS)).unwrap();
        assert_eq!(frozen.len(), 2);
        for (name, proof) in frozen {
            let key = VerifyingKey::from_bytes(proof.public_key.as_bytes()).unwrap();
            let signature = ed25519_dalek::Signature::from_bytes(proof.signature.as_bytes());
            let verified = key.verify_strict(&proof.payload(), &signature);
            assert!(verified.is_ok(), "{}, {name}", version.name);
        }
    }
}

/// Every file of a set, as this version would write it.
fn files() -> [(&'static str, String); 6] {
    [
        (ClientFrame::FILE, rendered::<ClientFrame>()),
        (ServerMessage::FILE, rendered::<ServerMessage>()),
        (ToCompanion::FILE, rendered::<ToCompanion>()),
        (FromCompanion::FILE, rendered::<FromCompanion>()),
        (BLOCKS, rendered_blocks()),
        (PROOFS, rendered_proofs()),
    ]
}

/// A protocol version has one set of messages: whatever changes them changes
/// its number, or, before the stable version is out, its set.
#[test]
fn the_messages_of_a_frozen_protocol_version_do_not_move() {
    let current =
        |version: &Frozen| version.set::<ClientFrame>().protocol_version == PROTOCOL_VERSION;
    for version in versions().iter().filter(|version| current(version)) {
        for (file, expected) in files() {
            assert!(
                version.text(file) == expected,
                "{file} of {name} is not what protocol {PROTOCOL_VERSION} says now. If {name} is \
                 published, PROTOCOL_VERSION goes up; if not, scripts/freeze.sh {name} writes \
                 the set again.",
                name = version.name,
            );
        }
    }
}

/// No stable version goes out without its set.
#[test]
fn a_stable_version_is_frozen() {
    let stable = !env!("CARGO_PKG_VERSION").contains('-');
    let mut frozen = versions().into_iter();
    let frozen =
        frozen.any(|version| version.set::<ClientFrame>().protocol_version == PROTOCOL_VERSION);
    assert!(
        frozen || !stable,
        "no set for protocol {PROTOCOL_VERSION}: run scripts/freeze.sh before a stable version, \
         or give this one a beta number (docs/WORKFLOW.md, \"Publier\")"
    );
}

/// Writes the set of the version named by `FREEZE`: `scripts/freeze.sh` runs it.
#[test]
#[ignore = "writes the reference files: run by scripts/freeze.sh"]
fn freeze() {
    let version = std::env::var("FREEZE").expect("FREEZE names the version");
    let folder = sets::folder().join(version);
    std::fs::create_dir_all(&folder).unwrap();
    for (file, text) in files() {
        std::fs::write(folder.join(file), text).unwrap();
    }
}
