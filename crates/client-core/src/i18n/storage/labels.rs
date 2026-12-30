//! Short labels of the storage (F255 to F260), in French and in English.

use disvoice_protocol::Retention;

use super::super::Lang;

/// Short label of the storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageLabel {
    /// Tab of the admin menu.
    Tab,
    /// Button reading the figures again.
    Refresh,
    /// Figures being read.
    Reading,
    /// Size of the database.
    Database,
    /// Size of the files.
    Files,
    /// Size of the GIF library.
    GifLibrary,
    /// The GIF library is already counted in the files.
    GifIncluded,
    /// Size of the profile pictures (F255, F299).
    Photos,
    /// The profile pictures are already counted in the files.
    PhotosIncluded,
    /// The picture of the server is in the files (F369).
    ServerPhotoIncluded,
    /// The server has no picture (F369).
    NoServerPhoto,
    /// The background image of the theme of the server is in the files, and
    /// in no member's quota (F512).
    ServerThemeIncluded,
    /// The theme of the server has no background image, or there is no
    /// theme: nothing in the files (F512).
    NoThemeImage,
    /// The files of the direct messages are in the files (F369).
    DirectIncluded,
    /// Weight of the direct messages (F369).
    DirectMessages,
    /// Size of the picture of the server (F365).
    ServerPhoto,
    /// Size of the background image of the theme of the server (F512).
    ServerTheme,
    /// Size of the pictures of the link previews (F389).
    LinkPreviews,
    /// The pictures of the link previews are in the files, and in no
    /// member's quota (F389).
    PreviewsIncluded,
    /// Disk of the data folder.
    Disk,
    /// Title of the limits, in capitals.
    Limits,
    /// Maximum size of a file.
    MaxFile,
    /// Total quota of the server.
    TotalQuota,
    /// Quota of each member.
    MemberQuota,
    /// An empty quota is none.
    QuotaHint,
    /// Threshold of the alert, in percent (F267).
    AlertPercent,
    /// Total quota set by the environment of the server (F271).
    QuotaLocked,
    /// Button saving the limits.
    Save,
    /// Title of the cleanups, in capitals.
    Cleanups,
    /// Before the days of "files older than".
    OlderThan,
    /// After the days of "files older than".
    Days,
    /// Before the days of "direct messages older than" (F370).
    DirectOlderThan,
    /// After the days of "direct messages older than".
    DirectDays,
    /// Button removing files.
    Remove,
    /// Button emptying a channel.
    Empty,
    /// Button removing the files of a channel.
    RemoveFiles,
    /// Title of the channels, in capitals.
    Channels,
    /// Title of the largest files, in capitals.
    Largest,
    /// No file stored.
    NoFile,
    /// Preview being asked.
    Planning,
    /// Cleanup being made.
    Applying,
    /// Maximum size typed outside its bounds.
    MaxFileRule,
    /// Quota typed wrong.
    QuotaRule,
    /// Days typed outside their bounds.
    DaysRule,
    /// Alert threshold typed outside its bounds (F267).
    AlertRule,
    /// Banner of the alert (F260).
    Alert,
    /// Link of the banner to the tab (F260).
    ViewStorage,
    /// Reason of an answer of another kind than the one awaited.
    Unexpected,
    /// Files kept by a channel (F258).
    KeepFiles,
    /// Messages kept by a channel (F258).
    KeepMessages,
    /// "Forever" twice means no automatic cleanup (F270).
    NoCleanupHint,
    /// A shorter duration is asked while a cleanup is applied (F258).
    CleanupRunning,
    /// One retention choice.
    Retention(Retention),
}

impl StorageLabel {
    /// Text in the requested language.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => french_label(self),
            Lang::En => english_label(self),
        }
    }
}

fn french_label(label: StorageLabel) -> &'static str {
    use StorageLabel as L;
    match label {
        L::Tab => "Stockage",
        L::Refresh => "Actualiser",
        L::Reading => "Lecture…",
        L::Database => "Base de données",
        L::Files => "Fichiers",
        L::GifLibrary => "Banque de GIF",
        L::GifIncluded => "déjà comptée dans les fichiers",
        L::Photos => "Photos de profil",
        L::PhotosIncluded => "déjà comptées dans les fichiers",
        L::ServerPhotoIncluded => "déjà comptée dans les fichiers",
        L::NoServerPhoto => "aucune",
        L::ServerThemeIncluded => "déjà compté dans les fichiers, hors quota des membres",
        L::NoThemeImage => "aucune image",
        L::DirectIncluded => "déjà comptés dans les fichiers",
        L::DirectMessages => "Messages privés",
        L::ServerPhoto => "Photo du serveur",
        L::ServerTheme => "Thème du serveur",
        L::LinkPreviews => "Aperçus de liens",
        L::PreviewsIncluded => "déjà comptés dans les fichiers, hors quota des membres",
        L::Disk => "Disque",
        L::Limits => "Limites",
        L::MaxFile => "Taille maximale d'un fichier",
        L::TotalQuota => "Quota total du serveur",
        L::MemberQuota => "Quota par membre",
        L::QuotaHint => "Vide : aucun quota. Exemples : 500 Mo, 2 Go.",
        L::AlertPercent => "Seuil d'alerte (%)",
        L::QuotaLocked => "défini par l'environnement du serveur",
        L::Save => "Enregistrer",
        L::Cleanups => "Nettoyage",
        L::OlderThan => "Fichiers de plus de",
        L::Days => "jours, sur tout le serveur",
        L::DirectOlderThan => "Messages privés de plus de",
        L::DirectDays => "jours",
        L::Remove => "Supprimer",
        L::Empty => "Vider",
        L::RemoveFiles => "Supprimer les fichiers",
        L::Channels => "Par canal",
        L::Largest => "Les plus gros fichiers",
        L::NoFile => "Aucun fichier.",
        L::Planning => "Calcul de ce qui va partir…",
        L::Applying => "Suppression en cours…",
        L::MaxFileRule => "La taille maximale d'un fichier va de 1 Mo à 1 Go.",
        L::QuotaRule => "Un quota s'écrit comme « 2 Go », ou reste vide pour aucun.",
        L::DaysRule => "Le nombre de jours va de 1 à 3650.",
        L::AlertRule => "Le seuil d'alerte va de 1 à 100 %.",
        L::Alert => "Le stockage du serveur est presque plein.",
        L::ViewStorage => "Voir le stockage",
        L::Unexpected => "réponse inattendue du serveur",
        L::KeepFiles => "Fichiers gardés",
        L::KeepMessages => "Messages gardés",
        L::CleanupRunning => "Une suppression est en cours : réessayez une fois terminée.",
        L::NoCleanupHint => {
            "« toujours » pour les fichiers et pour les messages : aucun nettoyage automatique."
        }
        L::Retention(retention) => french_retention(retention),
    }
}

pub(super) fn french_retention(retention: Retention) -> &'static str {
    match retention {
        Retention::Forever => "toujours",
        Retention::Days7 => "7 jours",
        Retention::Days30 => "30 jours",
        Retention::Days90 => "90 jours",
        Retention::Days365 => "365 jours",
    }
}

fn english_label(label: StorageLabel) -> &'static str {
    use StorageLabel as L;
    match label {
        L::Tab => "Storage",
        L::Refresh => "Refresh",
        L::Reading => "Reading…",
        L::Database => "Database",
        L::Files => "Files",
        L::GifLibrary => "GIF library",
        L::GifIncluded => "already counted in the files",
        L::Photos => "Profile pictures",
        L::PhotosIncluded => "already counted in the files",
        L::ServerPhotoIncluded => "already counted in the files",
        L::NoServerPhoto => "none",
        L::ServerThemeIncluded => "already counted in the files, in no member's quota",
        L::NoThemeImage => "no image",
        L::DirectIncluded => "already counted in the files",
        L::DirectMessages => "Direct messages",
        L::ServerPhoto => "Server picture",
        L::ServerTheme => "Server theme",
        L::LinkPreviews => "Link previews",
        L::PreviewsIncluded => "already counted in the files, in no member's quota",
        L::Disk => "Disk",
        L::Limits => "Limits",
        L::MaxFile => "Maximum size of a file",
        L::TotalQuota => "Total quota of the server",
        L::MemberQuota => "Quota per member",
        L::QuotaHint => "Empty: no quota. Examples: 500 MB, 2 GB.",
        L::AlertPercent => "Alert threshold (%)",
        L::QuotaLocked => "set by the server environment",
        L::Save => "Save",
        L::Cleanups => "Cleanup",
        L::OlderThan => "Files older than",
        L::Days => "days, on the whole server",
        L::DirectOlderThan => "Direct messages older than",
        L::DirectDays => "days",
        L::Remove => "Delete",
        L::Empty => "Empty",
        L::RemoveFiles => "Delete the files",
        L::Channels => "By channel",
        L::Largest => "Largest files",
        L::NoFile => "No file.",
        L::Planning => "Working out what will go…",
        L::Applying => "Deleting…",
        L::MaxFileRule => "The maximum size of a file goes from 1 MB to 1 GB.",
        L::QuotaRule => "A quota is written like “2 GB”, or left empty for none.",
        L::DaysRule => "The number of days goes from 1 to 3650.",
        L::AlertRule => "The alert threshold goes from 1 to 100%.",
        L::Alert => "The server storage is almost full.",
        L::ViewStorage => "View storage",
        L::Unexpected => "unexpected answer from the server",
        L::KeepFiles => "Files kept",
        L::KeepMessages => "Messages kept",
        L::CleanupRunning => "A deletion is under way: try again once it is done.",
        L::NoCleanupHint => "“forever” for both files and messages: no automatic cleanup.",
        L::Retention(retention) => english_retention(retention),
    }
}

pub(super) fn english_retention(retention: Retention) -> &'static str {
    match retention {
        Retention::Forever => "forever",
        Retention::Days7 => "7 days",
        Retention::Days30 => "30 days",
        Retention::Days90 => "90 days",
        Retention::Days365 => "365 days",
    }
}
