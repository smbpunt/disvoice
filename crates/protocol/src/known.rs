//! What this version knows, and what a newer one added (F622).
//!
//! What a server sends is read with tolerance: an unknown value becomes the
//! variant `Unknown` of its type, and an unknown element leaves its list. What
//! a client sends is read strictly, by [`only_known`]: an `Unknown` variant
//! has no written form, so whatever can be written holds none.

use serde::de::value::StrDeserializer;
use serde::de::{DeserializeOwned, Error};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::types::lists::{BoundedList, ListRule};

/// A value holds something that this version does not know.
#[derive(Debug, thiserror::Error)]
#[error("unknown value: {0}")]
pub struct UnknownValue(serde_json::Error);

/// Refuses a value that holds something this version does not know, however
/// deep: for what is read from elsewhere than a server.
pub fn only_known<T: Serialize>(value: T) -> Result<T, UnknownValue> {
    serde_json::to_writer(std::io::sink(), &value).map_err(UnknownValue)?;
    Ok(value)
}

/// Element of a list sent by the server, recognized by one of its words.
pub(crate) trait Named: DeserializeOwned {
    /// Type of that word.
    type Word: DeserializeOwned;
    /// Where it is in the element, as a JSON pointer.
    const AT: &'static str;
}

/// Is this word one of the type `W`?
pub(crate) fn is_known<W: DeserializeOwned>(word: &str) -> bool {
    W::deserialize(StrDeserializer::<serde::de::value::Error>::new(word)).is_ok()
}

/// Is this element named by a word of this version? One without any word is
/// for its type to judge.
fn is_recognized<T: Named>(element: &Value) -> bool {
    let word = element.pointer(T::AT).and_then(Value::as_str);
    word.is_none_or(is_known::<T::Word>)
}

/// Reads a list without the elements that this version does not know. A
/// malformed element still refuses the whole list.
pub(crate) fn known_elements<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Named,
{
    Vec::<Value>::deserialize(deserializer)?
        .into_iter()
        .filter(is_recognized::<T>)
        .map(|element| T::deserialize(element).map_err(Error::custom))
        .collect()
}

/// [`known_elements`], for a bounded list: its rule applies to what is left.
pub(crate) fn known_list<'de, D, R>(deserializer: D) -> Result<BoundedList<R>, D::Error>
where
    D: Deserializer<'de>,
    R: ListRule<Item: Named>,
{
    BoundedList::new(known_elements(deserializer)?).map_err(Error::custom)
}

/// Reads a value that can be `null`: `None` too if this version does not know
/// it. The field stays required.
pub(crate) fn known_or_none<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Named,
{
    Option::<Value>::deserialize(deserializer)?
        .filter(is_recognized::<T>)
        .map(|value| T::deserialize(value).map_err(Error::custom))
        .transpose()
}
