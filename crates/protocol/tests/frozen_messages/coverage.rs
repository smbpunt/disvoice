//! Nothing is missing from the examples: each variant, and each field that can
//! be absent or `null`, shown both ways.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use disvoice_protocol::companion::{FromCompanion, ToCompanion};
use disvoice_protocol::{ClientFrame, ServerMessage};
use serde_json::{Map, Value};

use crate::json;
use crate::sets::{Message, named};
use crate::sources;

fn source() -> String {
    sources::read_all(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"))
}

/// F626: every message and every value of an enumeration is in the examples.
#[test]
fn every_variant_has_an_example() {
    let variants = sources::variants(&source());
    assert!(variants.len() > 400, "{} variants found", variants.len());
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/frozen_messages/catalog");
    let catalog = sources::read_all(&folder);
    let missing: Vec<_> = variants
        .iter()
        .filter(|variant| !sources::names(&catalog, variant))
        .collect();
    assert!(
        missing.is_empty(),
        "without an example in {}: {missing:?}",
        folder.display()
    );
}

/// What makes two objects of the same kind: the type of the message, or, inside
/// it, the fields that are always written.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Message(String),
    Fields(BTreeSet<String>),
}

/// An object of a message, with what each of its fields can become.
struct Shown {
    object: Map<String, Value>,
    /// Those that can be `null`.
    nullable: BTreeSet<String>,
    /// Those that are left out when they have nothing to say.
    skipped: BTreeSet<String>,
}

impl Shown {
    fn kind(&self) -> Kind {
        if let Some(kind) = self.object.get("type").and_then(Value::as_str) {
            return Kind::Message(kind.to_owned());
        }
        let keys = self.object.keys();
        let keys = keys.filter(|key| !self.skipped.contains(*key));
        Kind::Fields(keys.cloned().collect())
    }
}

/// Every object of a message, under its path.
fn objects<M: Message>(message: &M) -> Vec<Shown> {
    let message = serde_json::to_value(message).unwrap();
    // Does this version write again a message that it reads so?
    let kept = |changed: Value| {
        let read = M::read(&changed.to_string());
        read.is_ok_and(|read| serde_json::to_value(read).unwrap() == changed)
    };
    let mut objects: BTreeMap<String, Shown> = BTreeMap::new();
    for at in json::fields(&message) {
        let (object, key) = json::parent(&message, &at);
        let path = at[..at.len() - key.len()].to_owned();
        let shown = objects.entry(path).or_insert_with(|| Shown {
            object: object.clone(),
            nullable: BTreeSet::new(),
            skipped: BTreeSet::new(),
        });
        if kept(json::with(&message, &at, Value::Null)) {
            shown.nullable.insert(key.to_owned());
        }
        if kept(json::without(&message, &at)) {
            shown.skipped.insert(key.to_owned());
        }
    }
    objects.into_values().collect()
}

/// The fields of one direction that can hold nothing, and that the examples only
/// show in one way.
fn half_shown<M: Message>() -> Vec<String> {
    let mut groups: BTreeMap<Kind, Vec<Shown>> = BTreeMap::new();
    for (_, message) in named::<M>() {
        for shown in objects(&message) {
            groups.entry(shown.kind()).or_default().push(shown);
        }
    }
    let mut half = Vec::new();
    for (kind, group) in &groups {
        let nullable: BTreeSet<_> = group.iter().flat_map(|shown| &shown.nullable).collect();
        let skipped: BTreeSet<_> = group.iter().flat_map(|shown| &shown.skipped).collect();
        let any = |seen: &dyn Fn(Option<&Value>) -> bool, key: &str| {
            group.iter().any(|shown| seen(shown.object.get(key)))
        };
        let valued = |key: &str| any(&|value| value.is_some_and(|value| !value.is_null()), key);
        for key in nullable {
            if !(valued(key) && any(&|value| value.is_some_and(Value::is_null), key)) {
                half.push(format!("{key}, null or not, in {kind:?}"));
            }
        }
        for key in skipped {
            if !(valued(key) && any(&|value| value.is_none(), key)) {
                half.push(format!("{key}, there or not, in {kind:?}"));
            }
        }
    }
    half
}

/// F626: a field that can hold nothing is shown with and without a value.
#[test]
fn every_optional_field_is_shown_both_ways() {
    let half = [
        half_shown::<ClientFrame>(),
        half_shown::<ServerMessage>(),
        half_shown::<ToCompanion>(),
        half_shown::<FromCompanion>(),
    ]
    .concat();
    assert!(half.is_empty(), "only shown in one way: {half:#?}");
}

/// A field never written in any example would be seen by no other test.
#[test]
fn every_field_left_out_when_empty_is_shown() {
    let source = source();
    let skipped = sources::skipped_fields(&source);
    assert!(skipped.contains(&"own_settings"), "{skipped:?}");
    let keys = [
        keys::<ClientFrame>(),
        keys::<ServerMessage>(),
        keys::<ToCompanion>(),
        keys::<FromCompanion>(),
    ]
    .concat();
    let unseen: Vec<_> = skipped
        .iter()
        .filter(|field| !keys.iter().any(|key| key == *field))
        .collect();
    assert!(unseen.is_empty(), "never shown: {unseen:?}");
}

/// Names of the fields of one direction.
fn keys<M: Message>() -> Vec<String> {
    let mut keys = BTreeSet::new();
    for (_, message) in named::<M>() {
        let message = serde_json::to_value(message).unwrap();
        let fields = json::fields(&message);
        keys.extend(
            fields
                .iter()
                .map(|at| json::parent(&message, at).1.to_owned()),
        );
    }
    keys.into_iter().collect()
}

/// Each example has its own name: one cannot hide another.
#[test]
fn every_example_has_its_own_name() {
    fn twice<M: Message>() -> Vec<String> {
        let mut known = BTreeSet::new();
        let names = named::<M>().into_iter().map(|(name, _)| name);
        names.filter(|name| !known.insert(name.clone())).collect()
    }
    let twice = [
        twice::<ClientFrame>(),
        twice::<ServerMessage>(),
        twice::<ToCompanion>(),
        twice::<FromCompanion>(),
    ]
    .concat();
    assert!(twice.is_empty(), "{twice:?}");
}
