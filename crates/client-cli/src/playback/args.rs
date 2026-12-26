//! Arguments of `disvoice-cli playback`.

use clap::{Subcommand, ValueEnum};
use disvoice_protocol::PlaybackSpeed;

#[derive(Debug, Subcommand)]
pub(crate) enum PlaybackCommand {
    /// Lance une vidéo par son lien. La lecture s'arrête 30 s après le départ
    /// de la dernière personne du canal vocal.
    Play {
        #[command(flatten)]
        channel: VoiceChannel,
        /// Lien YouTube d'une vidéo.
        link: String,
        /// Canal texte du message de la vidéo : identifiant ou nom ; la
        /// discussion du canal vocal si absent.
        #[arg(long)]
        text: Option<String>,
        /// Durée de présence dans le canal après le lancement, en secondes.
        #[arg(long, default_value_t = 0)]
        seconds: u64,
    },
    /// Affiche la lecture en cours, le volume commun et la file.
    Queue(VoiceChannel),
    /// Met en pause pour tous.
    Pause(VoiceChannel),
    /// Reprend pour tous.
    Resume(VoiceChannel),
    /// Va à une position.
    Seek {
        #[command(flatten)]
        channel: VoiceChannel,
        /// Position, en secondes depuis le début.
        seconds: u64,
    },
    /// Passe à l'élément suivant.
    Skip(VoiceChannel),
    /// Retire un élément en attente.
    Remove {
        #[command(flatten)]
        channel: VoiceChannel,
        /// Numéro dans la file, tel que `queue` l'affiche.
        number: usize,
    },
    /// Change la vitesse de la vidéo.
    Speed {
        #[command(flatten)]
        channel: VoiceChannel,
        /// Vitesse.
        speed: SpeedArg,
    },
    /// Règle le volume commun.
    Volume {
        #[command(flatten)]
        channel: VoiceChannel,
        /// De 0 à 100.
        percent: u64,
    },
    /// Arrête tout, file comprise (admins).
    Stop(VoiceChannel),
    /// Vide la file : tout pour un admin, ses éléments pour un membre.
    Clear(VoiceChannel),
}

#[derive(Debug, clap::Args)]
pub(crate) struct VoiceChannel {
    /// Canal vocal : identifiant ou nom.
    #[arg(long)]
    pub(super) channel: String,
}

/// Speed of a video, as an argument.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum SpeedArg {
    /// Normale.
    #[value(name = "1")]
    Normal,
    /// 1,25.
    #[value(name = "1.25", alias = "1,25")]
    Faster,
    /// 1,5.
    #[value(name = "1.5", alias = "1,5")]
    Fast,
    /// 2.
    #[value(name = "2")]
    Double,
}

impl From<SpeedArg> for PlaybackSpeed {
    fn from(speed: SpeedArg) -> Self {
        match speed {
            SpeedArg::Normal => PlaybackSpeed::Normal,
            SpeedArg::Faster => PlaybackSpeed::Faster,
            SpeedArg::Fast => PlaybackSpeed::Fast,
            SpeedArg::Double => PlaybackSpeed::Double,
        }
    }
}
