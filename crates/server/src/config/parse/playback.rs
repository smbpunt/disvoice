//! `[playback]` section, optional (F542, F545): music and videos enabled
//! and no music program declared when absent; and the right to launch of a
//! voice channel (F541).

use disvoice_protocol::{PlaybackPolicy, PublicKey};
use toml_edit::Item;

use super::super::vocabulary as word;
use super::fields::{FromItem, word_of};
use super::{Fields, ParseError, convert, switch};
use crate::playback::settings::{CompanionKey, PlaybackSettings};

/// Reads `[playback]`: the switch, then the key of the music program.
pub(super) fn playback(root: &Fields) -> Result<PlaybackSettings, ParseError> {
    let Some(table) = root.optional_table(word::PLAYBACK)? else {
        return Ok(PlaybackSettings::default());
    };
    let fields = Fields::new(root.text(), table, word::PLAYBACK_KEYS)?;
    Ok(PlaybackSettings {
        state: switch(&fields, word::ENABLED)?,
        companion_key: fields.optional(word::COMPANION_KEY, convert)?,
    })
}

impl FromItem for CompanionKey {
    fn from_item(item: &Item) -> Result<Self, String> {
        const EXPECTED: &str = "clé publique du programme de musique attendue entre guillemets : \
             64 caractères hexadécimaux ; retirer la ligne pour n'en déclarer aucun";
        let text = item.as_str().ok_or(EXPECTED)?;
        let key = PublicKey::from_hex(text).map_err(|_| EXPECTED)?;
        CompanionKey::new(key).map_err(|_| {
            "ce n'est pas une clé publique Ed25519 : recopier celle qu'affiche le programme de \
             musique"
                .to_owned()
        })
    }
}

impl FromItem for PlaybackPolicy {
    fn from_item(item: &Item) -> Result<Self, String> {
        word_of(
            item,
            word::playback_from,
            "\"everyone\", \"admins\" ou \"nobody\"",
        )
    }
}
