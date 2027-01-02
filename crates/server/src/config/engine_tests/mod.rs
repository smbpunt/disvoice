//! Tests of the configuration engine: an annotated reference file, and
//! shared helpers.

use std::collections::HashMap;

use disvoice_protocol::{ChannelId, CleanupCount, RoleId};

use super::document::ConfigDocument;
use super::parse::parse;
use super::plan::ServerFacts;

mod attenuation;
mod complete;
mod complete_roles;
mod complete_shapes;
mod diff;
mod direct;
mod gifs;
mod kept;
mod meanwhile;
mod model;
mod patch;
mod plan;
mod playback;
mod previews;
mod profile;
mod roles;
mod roundtrip;
mod rules;
mod server_photo;
mod settings;
mod video;

pub(super) const KEY_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(super) const KEY_C: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

/// File as an admin would have annotated it: each useful line is
/// preceded by a comment, some at the end of the line.
pub(super) const FIXTURE: &str = r#"# Mes notes sur ce serveur.
config_version = 3
# Le nom.
name = "Mon serveur"
# Le maximum.
max_users = 50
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

# Les chefs.
[[roles]]
# Son id.
id = 61
# D'office.
kind = "admin"   # toujours là
# Son nom.
name = "Admin"
# Sa couleur.
color = "orange"

# Ceux du raid.
[[roles]]
# Son id.
id = 65
# Son nom.
name = "Raid"
# Sa couleur.
color = "pink"
# Au-dessus de lui.
parent = "Membre"   # ce qu'ils ont aussi
# Ses droits.
rights = []

# Les membres.
[[roles]]
# Son id.
id = 64
# Son nom.
name = "Membre"
# Sa couleur.
color = "blue"
# Au-dessus de lui.
parent = "Tout le monde"
# Ses droits.
rights = ["see_members"]

# Les visiteurs.
[[roles]]
# Son id.
id = 62
# D'office.
kind = "visitor"
# Son nom.
name = "Visiteur"
# Sa couleur.
color = "gray"

# Tous.
[[roles]]
# Son id.
id = 63
# D'office.
kind = "everyone"
# Son nom.
name = "Tout le monde"
# Sa couleur.
color = "white"
# Ses droits.
rights = []

# Tous les canaux.
[defaults]
# Qui voit.
view = ["Membre"]
# Qui écrit.
write = ["Membre"]
# Qui réagit.
react = ["Membre"]
# Qui envoie.
send_files = ["Membre"]
# Qui crie.
mention_everyone = []   # les admins
# Qui parle.
speak = ["Membre"]
# Qui partage.
share = ["Membre"]
# Qui se montre.
webcam = ["Membre"]
# Qui met la musique.
launch = ["Membre"]
# Qui la contrôle.
control = []
# L'historique.
history = "since_join"
# La mise en forme.
formatting = "enabled"
# Les fichiers.
keep_files = "forever"
# Les messages.
keep_messages = "forever"
# Le débit.
bitrate_kbps = 64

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
view = ["Tout le monde"]    # ou []
# Sa mise en forme.
formatting = "enabled"   # ou "disabled"
# Ses fichiers.
send_files = ["Raid"]       # ou []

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

/// Number of messages per channel, what a retention removes, and what the
/// retention of the direct messages removes, in memory. Each role has as many
/// holders as the last digit of its identifier says.
#[derive(Default)]
pub(super) struct Counts(
    pub(super) HashMap<ChannelId, u64>,
    pub(super) HashMap<ChannelId, CleanupCount>,
    pub(super) CleanupCount,
);

impl ServerFacts for Counts {
    fn role_holders(&self, role: RoleId) -> usize {
        usize::try_from(role.get() % 10).unwrap()
    }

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
