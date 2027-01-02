//! Paths inside a message, and what it becomes without one of its fields.

use serde_json::{Map, Value};

/// Every field of a message, however deep, as a JSON pointer.
pub fn fields(message: &Value) -> Vec<String> {
    let mut found = Vec::new();
    collect(message, "", &mut found);
    found
}

fn collect(value: &Value, at: &str, found: &mut Vec<String>) {
    match value {
        Value::Object(object) => {
            for (key, value) in object {
                let at = format!("{at}/{key}");
                collect(value, &at, found);
                found.push(at);
            }
        }
        Value::Array(items) => {
            for (rank, item) in items.iter().enumerate() {
                collect(item, &format!("{at}/{rank}"), found);
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
}

/// The object that has this field, and the name of the field.
pub fn parent<'a, 'b>(message: &'a Value, at: &'b str) -> (&'a Map<String, Value>, &'b str) {
    let (parent, key) = at.rsplit_once('/').unwrap();
    (message.pointer(parent).unwrap().as_object().unwrap(), key)
}

fn parent_mut<'a, 'b>(
    message: &'a mut Value,
    at: &'b str,
) -> (&'a mut Map<String, Value>, &'b str) {
    let (parent, key) = at.rsplit_once('/').unwrap();
    let object = message.pointer_mut(parent).unwrap();
    (object.as_object_mut().unwrap(), key)
}

pub fn without(message: &Value, at: &str) -> Value {
    let mut message = message.clone();
    let (object, key) = parent_mut(&mut message, at);
    object.remove(key);
    message
}

pub fn with(message: &Value, at: &str, value: Value) -> Value {
    let mut message = message.clone();
    let (object, key) = parent_mut(&mut message, at);
    object.insert(key.to_owned(), value);
    message
}

/// A path whatever the place in the lists: `/users/0/id` is `/users/*/id`.
pub fn general(at: &str) -> String {
    let parts = at.split('/');
    let parts = parts.map(|part| match part.parse::<usize>() {
        Ok(_) => "*",
        Err(_) => part,
    });
    parts.collect::<Vec<_>>().join("/")
}

/// Does `written` have all that `frozen` has, with the same values? It can have
/// more fields: whoever does not know them ignores them.
pub fn holds(written: &Value, frozen: &Value) -> bool {
    match (written, frozen) {
        (Value::Object(written), Value::Object(frozen)) => frozen
            .iter()
            .all(|(key, frozen)| written.get(key).is_some_and(|value| holds(value, frozen))),
        (Value::Array(written), Value::Array(frozen)) => {
            let mut pairs = written.iter().zip(frozen);
            written.len() == frozen.len() && pairs.all(|(written, frozen)| holds(written, frozen))
        }
        (written, frozen) => written == frozen,
    }
}
