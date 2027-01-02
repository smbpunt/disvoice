//! State of the music program in the admin menu (F546), in French and in
//! English.

use disvoice_protocol::companion::CompanionFault;

use super::Lang;

/// What an admin reads of the music program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MusicProgramText {
    /// Title of the block.
    Title,
    /// The server has not said yet.
    Reading,
    /// The configuration declares no key.
    NotConfigured,
    /// Declared, but not connected.
    Absent,
    /// Connected.
    Connected,
    /// Version of the program.
    Version(String),
    /// Version of its `yt-dlp`; `None`: it has none yet.
    YtDlp(Option<String>),
    /// What is wrong.
    Fault(CompanionFault),
}

impl MusicProgramText {
    /// Text in this language.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => french(self),
            Lang::En => english(self),
        }
    }
}

fn french(text: &MusicProgramText) -> String {
    use MusicProgramText as T;
    match text {
        T::Title => "Programme de musique",
        T::Reading => "Lecture de l'état…",
        T::NotConfigured => {
            "Non installé : ni musique, ni recherche par titre, ni playlist. Les vidéos se \
             lancent par leur lien."
        }
        T::Absent => {
            "Déclaré, mais pas connecté : ni musique, ni recherche par titre, ni playlist pour \
             l'instant."
        }
        T::Connected => "Connecté",
        T::Version(version) => return format!("Version : {version}"),
        T::YtDlp(Some(version)) => return format!("yt-dlp : {version}"),
        T::YtDlp(None) => "yt-dlp : absent",
        T::Fault(CompanionFault::ExtractorMissing) => {
            "yt-dlp n'est pas là : en cours de téléchargement, ou pas encore réussi"
        }
        T::Fault(CompanionFault::ExtractorBroken) => "yt-dlp n'arrive plus à lire YouTube",
        T::Fault(CompanionFault::YoutubeRefuses { .. }) => {
            "YouTube refuse les demandes de la machine où il est installé"
        }
        T::Fault(CompanionFault::UpdateFailed) => {
            "La dernière mise à jour de yt-dlp a échoué : la version précédente sert encore"
        }
        T::Fault(CompanionFault::DiskFull) => "Plus de place pour les sons",
        T::Fault(CompanionFault::Unknown) => {
            "Votre version de Disvoice ne connaît pas son état : mettez l'application à jour"
        }
    }
    .to_owned()
}

fn english(text: &MusicProgramText) -> String {
    use MusicProgramText as T;
    match text {
        T::Title => "Music program",
        T::Reading => "Reading its state…",
        T::NotConfigured => {
            "Not installed: no music, no search by title, no playlist. Videos are launched by \
             their link."
        }
        T::Absent => {
            "Declared, but not connected: no music, no search by title, no playlist for now."
        }
        T::Connected => "Connected",
        T::Version(version) => return format!("Version: {version}"),
        T::YtDlp(Some(version)) => return format!("yt-dlp: {version}"),
        T::YtDlp(None) => "yt-dlp: none",
        T::Fault(CompanionFault::ExtractorMissing) => {
            "yt-dlp is not there: being downloaded, or not managed yet"
        }
        T::Fault(CompanionFault::ExtractorBroken) => "yt-dlp can no longer read YouTube",
        T::Fault(CompanionFault::YoutubeRefuses { .. }) => {
            "YouTube refuses the requests of the machine it is installed on"
        }
        T::Fault(CompanionFault::UpdateFailed) => {
            "The last update of yt-dlp failed: the previous version is still used"
        }
        T::Fault(CompanionFault::DiskFull) => "No room left for the sounds",
        T::Fault(CompanionFault::Unknown) => {
            "Your version of Disvoice does not know its state: update the app"
        }
    }
    .to_owned()
}
