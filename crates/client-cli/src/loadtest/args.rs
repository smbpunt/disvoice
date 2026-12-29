//! Arguments of the load test.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::bail;
use disvoice_protocol::{MAX_SHARES_PER_CHANNEL, MAX_WEBCAMS_PER_CHANNEL};

/// Arguments of `disvoice-cli loadtest`.
#[derive(Debug, clap::Args)]
pub(crate) struct LoadtestArgs {
    /// Adresse du serveur (hôte:port) ; inutile avec --server-bin.
    pub(super) address: Option<String>,
    /// Nombre de clients simulés.
    #[arg(long, default_value_t = 50)]
    pub(super) clients: usize,
    /// Nombre de canaux vocaux entre lesquels les répartir.
    #[arg(long, default_value_t = 5)]
    pub(super) channels: usize,
    /// Locuteurs simultanés par canal (les autres écoutent).
    #[arg(long, default_value_t = 5)]
    pub(super) speakers_per_channel: usize,
    /// Durée de la mesure, en secondes.
    #[arg(long, default_value_t = 30)]
    pub(super) seconds: u64,
    /// Délai maximal pour que tous entrent et s'entendent, en secondes.
    #[arg(long, default_value_t = 90)]
    pub(super) setup_timeout: u64,
    /// Mot de passe du serveur, s'il en demande un.
    #[arg(long, env = "DISVOICE_PASSWORD", hide_env_values = true)]
    pub(super) password: Option<String>,
    /// Jeton admin du premier démarrage, pour créer les canaux du test.
    #[arg(long)]
    pub(super) admin_token: Option<String>,
    /// Lance ce binaire `disvoice-server` sur la boucle locale (dossier
    /// temporaire, identité du client admin) et mesure sa mémoire.
    #[arg(long, conflicts_with_all = ["address", "server_pid", "docker_container"])]
    pub(super) server_bin: Option<PathBuf>,
    /// PID du serveur, pour mesurer sa mémoire.
    #[arg(long, conflicts_with = "docker_container")]
    pub(super) server_pid: Option<u32>,
    /// Conteneur Docker du serveur, pour mesurer sa mémoire (`docker stats`).
    #[arg(long)]
    pub(super) docker_container: Option<String>,
    /// Pertes maximales, en pourcentage des trames attendues.
    #[arg(long, default_value_t = 1.0)]
    pub(super) max_loss_percent: f64,
    /// Délai de relais maximal au 95e centile, en millisecondes. Budget de
    /// la spec (bouche-oreille < 80 ms en réseau local) moins une trame
    /// de 20 ms et le tampon de gigue minimal de 20 ms.
    #[arg(long, default_value_t = 40.0)]
    pub(super) max_p95_delay_ms: f64,
    /// Mémoire maximale du serveur (pic de RSS), en Mio (spec : < 256).
    #[arg(long, default_value_t = 256.0)]
    pub(super) max_rss_mib: f64,
    #[command(flatten)]
    pub(super) video: VideoArgs,
    #[command(flatten)]
    pub(super) music: MusicArgs,
}

/// Music played in every channel alongside the voice.
#[derive(Debug, clap::Args)]
pub(crate) struct MusicArgs {
    /// Fait jouer une musique dans chaque canal, lue par un faux programme de
    /// musique que l'outil tient lui-même : rien ne contacte YouTube. La file
    /// du premier canal a 200 éléments, déplacés sans cesse ; dans le second,
    /// le morceau saute régulièrement.
    #[arg(long)]
    pub(super) music: bool,
    /// Durée des morceaux, en secondes.
    #[arg(long, default_value_t = 45, value_parser = clap::value_parser!(u32).range(1..=600), requires = "music")]
    pub(super) piece_seconds: u32,
    /// Personnes, en plus des clients, qui passent sans cesse d'un canal à
    /// l'autre.
    #[arg(long, default_value_t = 1, requires = "music")]
    pub(super) passers: usize,
    /// Écart de cadence maximal au 99e centile, en millisecondes.
    #[arg(long, default_value_t = 5.0, requires = "music")]
    pub(super) max_cadence_p99_ms: f64,
    /// Écart de cadence maximal, en millisecondes.
    #[arg(long, default_value_t = 40.0, requires = "music")]
    pub(super) max_cadence_ms: f64,
    /// Silence maximal à un saut ou entre deux morceaux, en millisecondes.
    #[arg(long, default_value_t = 60, requires = "music")]
    pub(super) max_silence_ms: u32,
    /// Attente maximale du premier son pour qui arrive, en millisecondes.
    #[arg(long, default_value_t = 1000, requires = "music")]
    pub(super) max_first_sound_ms: u32,
}

impl MusicArgs {
    /// People connected besides the clients, for the music alone.
    pub(super) fn people(&self) -> usize {
        if self.music { self.passers } else { 0 }
    }
}

/// Synthetic videos sent alongside the voice. Those of one kind of test name
/// the other as a conflict: `requires` alone is not checked against an argument
/// that this other excludes.
#[derive(Debug, clap::Args)]
pub(crate) struct VideoArgs {
    /// Ajoute des partages d'écran synthétiques, chacun dans son canal.
    #[arg(long, group = "video")]
    pub(super) screen: bool,
    /// Réunit ce nombre de webcams synthétiques (1 à 16) dans le premier
    /// canal, où chacun reçoit toutes celles des autres.
    #[arg(long, group = "video")]
    pub(super) webcams: Option<usize>,
    /// Personnes sans webcam dans le canal des webcams (avec --webcams).
    #[arg(
        long,
        default_value_t = 1,
        requires = "webcams",
        conflicts_with = "screen"
    )]
    pub(super) watchers: usize,
    /// Partages d'écran : 3 par défaut avec --screen, chacun dans son canal ;
    /// aucun avec --webcams, 3 au plus, dans le canal des webcams, regardés
    /// par tous.
    #[arg(long, requires = "video")]
    shares: Option<usize>,
    /// Spectateurs par partage, pris parmi les clients (avec --screen).
    #[arg(
        long,
        default_value_t = 10,
        requires = "screen",
        conflicts_with = "webcams"
    )]
    pub(super) viewers_per_share: usize,
    /// Débit d'un partage en version pleine, en kbit/s.
    #[arg(long, default_value_t = 6000, requires = "video")]
    pub(super) share_kbps: u32,
    /// Images par seconde d'un partage en version pleine.
    #[arg(long, default_value_t = 30, requires = "video")]
    pub(super) share_fps: u32,
    /// Débit d'une webcam en version pleine, en kbit/s.
    #[arg(
        long,
        default_value_t = 1500,
        requires = "webcams",
        conflicts_with = "screen"
    )]
    pub(super) webcam_kbps: u32,
    /// Regarde les vidéos en version légère plutôt qu'en version pleine.
    #[arg(long, requires = "video")]
    pub(super) light: bool,
    /// Délai entre le début de la mesure et `set_video_views`, en secondes.
    #[arg(long, default_value_t = 2, requires = "video")]
    pub(super) watch_after: u64,
    /// Change la version de toutes les vues à la fois, à cet intervalle en
    /// secondes : légère, pleine, en pause, pleine (0 : jamais).
    #[arg(
        long,
        default_value_t = 0,
        requires = "video",
        conflicts_with = "light"
    )]
    change_every: u64,
    /// Fait demander à tous une image clé de chaque vidéo à la fois, à cet
    /// intervalle en secondes (0 : jamais).
    #[arg(long, default_value_t = 0, requires = "video")]
    keyframes_every: u64,
    /// Parmi les personnes sans webcam, celles dont la connexion est lente
    /// (avec --webcams).
    #[arg(
        long,
        default_value_t = 0,
        requires = "webcams",
        conflicts_with = "screen"
    )]
    pub(super) slow_watchers: usize,
    /// Débit descendant d'une connexion lente, en kbit/s.
    #[arg(
        long,
        default_value_t = 5000,
        requires = "webcams",
        conflicts_with = "screen"
    )]
    pub(super) slow_kbps: u32,
    /// Première image d'une vue, ou d'un changement de version, maximale au
    /// 95e centile, en millisecondes.
    #[arg(long, default_value_t = 1000.0, requires = "video")]
    pub(super) max_first_frame_ms: f64,
}

impl LoadtestArgs {
    /// Refuses what no server can take.
    pub(super) fn check(&self) -> anyhow::Result<()> {
        if self.clients == 0 || self.channels == 0 || self.seconds == 0 {
            bail!("--clients, --channels and --seconds must be positive");
        }
        if self.video.any() && self.video.watch_after >= self.seconds {
            bail!("--watch-after must be below --seconds: nobody would watch anything");
        }
        self.video.check()
    }
}

impl VideoArgs {
    /// Are there videos?
    pub(super) fn any(&self) -> bool {
        self.screen || self.webcams.is_some()
    }

    /// Shares, in all.
    pub(super) fn shares(&self) -> usize {
        self.shares.unwrap_or(if self.screen { 3 } else { 0 })
    }

    /// Interval between two changes of version.
    pub(super) fn change_every(&self) -> Option<Duration> {
        (self.change_every > 0).then(|| Duration::from_secs(self.change_every))
    }

    /// Interval between two keyframe requests of everyone.
    pub(super) fn keyframes_every(&self) -> Option<Duration> {
        (self.keyframes_every > 0).then(|| Duration::from_secs(self.keyframes_every))
    }

    /// Keyframes that a slow connection may cost the others on a view: one
    /// every 2 s, and one for each version that starts because of it. `None`
    /// when nobody is slow, or when others ask for some on purpose.
    pub(super) fn max_extra_keyframes(&self, seconds: u64) -> Option<u64> {
        let quiet = self.change_every == 0 && self.keyframes_every == 0;
        (self.slow_watchers > 0 && quiet).then(|| seconds.div_ceil(2) + 1)
    }

    fn check(&self) -> anyhow::Result<()> {
        let Some(webcams) = self.webcams else {
            return Ok(());
        };
        if !(1..=MAX_WEBCAMS_PER_CHANNEL).contains(&webcams) {
            bail!("--webcams must be between 1 and {MAX_WEBCAMS_PER_CHANNEL}");
        }
        if self.shares() > MAX_SHARES_PER_CHANNEL.min(webcams) {
            bail!("--shares: at most {MAX_SHARES_PER_CHANNEL}, by those who have a webcam");
        }
        if self.slow_watchers > self.watchers {
            bail!("--slow-watchers: at most --watchers");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
