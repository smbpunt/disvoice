//! `[playback]` section (F542, F545): its switch always written, the key of
//! the music program only when one is declared.

use disvoice_protocol::FeatureState;
use toml_edit::{Table, Value};

use super::super::vocabulary as word;
use super::blocks::{Style, header_decor, set_field, write_switches};
use super::comments;
use crate::playback::settings::{CompanionKey, PlaybackSettings};

/// `[playback]` section.
pub(crate) fn playback_table(settings: PlaybackSettings, style: Style) -> Table {
    let mut table = Table::new();
    header_decor(&mut table, comments::PLAYBACK, style);
    apply_playback(&mut table, settings.state, style);
    apply_companion_key(&mut table, settings.companion_key, style);
    table
}

/// `enabled` of `[playback]`, always written.
pub(crate) fn apply_playback(table: &mut Table, state: FeatureState, style: Style) {
    let part = [(word::ENABLED, state, comments::PLAYBACK_ENABLED)];
    write_switches(table, part, style);
}

/// `companion_key` of `[playback]`; no music program: no line.
pub(crate) fn apply_companion_key(table: &mut Table, key: Option<CompanionKey>, style: Style) {
    let name = word::COMPANION_KEY;
    match key {
        Some(key) => {
            let key = Value::from(key.get().to_hex());
            set_field(table, name, key, comments::COMPANION_KEY, style);
        }
        None => {
            table.remove(name);
        }
    }
}
