//! Tests du moteur de configuration : un fichier annoté de référence, et
//! des aides partagées.

use std::collections::HashMap;

use disvoice_protocol::ChannelId;

use super::document::ConfigDocument;
use super::parse::parse;
use super::plan::MessageCounts;

mod diff;
mod patch;
mod plan;
mod roundtrip;
mod rules;

pub(super) const KEY_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(super) const KEY_C: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

/// Fichier tel qu'un admin l'aurait annoté : chaque ligne utile est
/// précédée d'un commentaire, certains en fin de ligne.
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

/// Analyse qui doit réussir.
pub(super) fn doc(text: &str) -> ConfigDocument {
    match parse(text) {
        Ok(document) => document,
        Err(error) => panic!("analyse refusée : {error}\n{text}"),
    }
}

/// Le fixture avec un remplacement, qui doit avoir lieu.
pub(super) fn edited(from: &str, to: &str) -> String {
    assert!(FIXTURE.contains(from), "absent du fichier : {from}");
    FIXTURE.replacen(from, to, 1)
}

/// F51 : chaque ligne utile est précédée d'un commentaire.
pub(super) fn assert_fully_commented(text: &str) {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    for (index, line) in lines.iter().enumerate() {
        if !line.is_empty() && !line.starts_with('#') {
            let previous = index.checked_sub(1).map_or("", |i| lines[i]);
            assert!(
                previous.starts_with('#'),
                "ligne {} sans commentaire : {line}\n{text}",
                index + 1
            );
        }
    }
}

/// Nombre de messages par canal, en mémoire.
#[derive(Default)]
pub(super) struct Counts(pub(super) HashMap<ChannelId, u64>);

impl MessageCounts for Counts {
    fn message_count(&self, channel: ChannelId) -> u64 {
        self.0.get(&channel).copied().unwrap_or(0)
    }
}

pub(super) fn channel_id(value: u64) -> ChannelId {
    ChannelId::new(value).unwrap()
}
