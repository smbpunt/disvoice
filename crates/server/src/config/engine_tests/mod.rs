//! Tests of the configuration engine: an annotated reference file, and
//! shared helpers.

use std::collections::HashMap;

use disvoice_protocol::{ChannelId, CleanupCount};

use super::document::ConfigDocument;
use super::parse::parse;
use super::plan::MessageCounts;

mod attenuation;
mod diff;
mod direct;
mod gifs;
mod patch;
mod plan;
mod playback;
mod previews;
mod profile;
mod roundtrip;
mod rules;
mod server_photo;
mod video;

pub(super) const KEY_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(super) const KEY_C: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

/// File as an admin would have annotated it: each useful line is
/// preceded by a comment, some at the end of the line.
pub(super) const FIXTURE: &str = r#"# Mes notes sur ce serveur.
config_version = 2
# Le nom.
name = "Mon serveur"
# Le maximum.
max_users = 50
# Le débit.
default_bitrate_kbps = 64
# Les admins.
admins = ["aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"]

# Le réseau.
[network]            # appliqué au redémarrage seulement
# L'adresse.
bind_address = "0.0.0.0"
# Le port WebSocket.
websocket_port = 7443
# Le port audio.
audio_port = 7444

# Un fâcheux.
[[bans]]
# Sa clé.
public_key = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
# Jusqu'à quand.
expires = 2026-12-05T18:00:00Z   # absent : définitif

# L'accueil.
[[channels]]
# Son id.
id = 1               # écrit par le serveur, ne pas changer
# Son nom.
name = "accueil"
# Son type.
type = "text"
# Son historique.
history = "since_join"   # ou "full"
# Son accès.
audience = "everyone"    # ou "admins"
# Sa mise en forme.
formatting = "enabled"   # ou "disabled"
# Ses fichiers.
files = "everyone"       # ou "admins", "nobody"

# La catégorie générale.
[[categories]]
# Son id.
id = 1
# Son nom.
name = "Général"

# Le salon général.
[[categories.channels]]
# Son id.
id = 2
# Son nom.
name = "général"
# Son type.
type = "text"

# Le salon vocal.
[[categories.channels]]
# Son id.
id = 3
# Son nom.
name = "Salon vocal"
# Son type.
type = "voice"
# Son débit.
bitrate_kbps = 64

# Les jeux.
[[categories]]
# Son id.
id = 2
# Son nom.
name = "Jeux"

# La partie.
[[categories.channels]]
# Son id.
id = 4
# Son nom.
name = "Partie"
# Son type.
type = "voice"
# Son débit.
bitrate_kbps = 96
"#;

/// Parse that must succeed.
pub(super) fn doc(text: &str) -> ConfigDocument {
    match parse(text) {
        Ok(document) => document,
        Err(error) => panic!("parse refused: {error}\n{text}"),
    }
}

/// The fixture with a replacement, which must take place.
pub(super) fn edited(from: &str, to: &str) -> String {
    assert!(FIXTURE.contains(from), "absent du fichier : {from}");
    FIXTURE.replacen(from, to, 1)
}

/// F51: each useful line is preceded by a comment.
pub(super) fn assert_fully_commented(text: &str) {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    for (index, line) in lines.iter().enumerate() {
        if !line.is_empty() && !line.starts_with('#') {
            let previous = index.checked_sub(1).map_or("", |i| lines[i]);
            assert!(
                previous.starts_with('#'),
                "line {} without comment: {line}\n{text}",
                index + 1
            );
        }
    }
}

/// Number of messages per channel, what a retention removes, and what
/// the retention of the direct messages removes, in memory.
#[derive(Default)]
pub(super) struct Counts(
    pub(super) HashMap<ChannelId, u64>,
    pub(super) HashMap<ChannelId, CleanupCount>,
    pub(super) CleanupCount,
);

impl MessageCounts for Counts {
    fn message_count(&self, channel: ChannelId) -> u64 {
        self.0.get(&channel).copied().unwrap_or(0)
    }

    fn retention_cut(&self, channel: ChannelId) -> CleanupCount {
        self.1.get(&channel).copied().unwrap_or_default()
    }

    fn direct_cut(&self) -> CleanupCount {
        self.2
    }
}

pub(super) fn channel_id(value: u64) -> ChannelId {
    ChannelId::new(value).unwrap()
}
