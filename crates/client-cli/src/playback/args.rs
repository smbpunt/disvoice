//! Arguments of `disvoice-cli playback`.

use clap::{Subcommand, ValueEnum};
use disvoice_protocol::{PlaybackMedia, PlaybackSpeed};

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
    /// Affiche la musique et la vidéo en cours, chacune avec sa file.
    Queue(Target),
    /// Met en pause pour tous.
    Pause(Target),
    /// Reprend pour tous.
    Resume(Target),
    /// Va à une position.
    Seek {
        #[command(flatten)]
        target: Target,
        /// Position, en secondes depuis le début.
        seconds: u64,
    },
    /// Passe à l'élément suivant.
    Skip(Target),
    /// Retire un élément en attente.
    Remove {
        #[command(flatten)]
        target: Target,
        /// Numéro dans sa file, tel que `queue` l'affiche.
        number: usize,
    },
    /// Change la vitesse de la vidéo.
    Speed {
        #[command(flatten)]
        channel: VoiceChannel,
        /// Vitesse.
        speed: SpeedArg,
    },
    /// Arrête la musique ou la vidéo, sa file comprise (admins).
    Stop(Target),
    /// Vide la file : tout pour un admin, ses éléments pour un membre.
    Clear(Target),
}

#[derive(Debug, clap::Args)]
pub(crate) struct VoiceChannel {
    /// Canal vocal : identifiant ou nom.
    #[arg(long)]
    pub(super) channel: String,
}

/// The music or the video of a voice channel.
#[derive(Debug, clap::Args)]
pub(crate) struct Target {
    #[command(flatten)]
    pub(super) channel: VoiceChannel,
    /// Musique ou vidéo ; à préciser quand les deux sont en cours.
    #[arg(long)]
    media: Option<MediaArg>,
}

impl Target {
    /// Whatever plays in this channel.
    pub(super) fn of(channel: VoiceChannel) -> Self {
        let media = None;
        Self { channel, media }
    }

    /// The one asked for, if it is said.
    pub(super) fn media(&self) -> Option<PlaybackMedia> {
        self.media.map(PlaybackMedia::from)
    }
}

/// Music or video, as an argument.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum MediaArg {
    /// La musique.
    #[value(alias = "musique")]
    Music,
    /// La vidéo.
    #[value(alias = "vidéo")]
    Video,
}

impl From<MediaArg> for PlaybackMedia {
    fn from(media: MediaArg) -> Self {
        match media {
            MediaArg::Music => PlaybackMedia::Music,
            MediaArg::Video => PlaybackMedia::Video,
        }
    }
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
