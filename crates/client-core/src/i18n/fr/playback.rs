//! Music and videos of the voice channels, in French.

use disvoice_protocol::{FeatureState, PlaybackFailure, PlaybackMedia};

use crate::app::{CommandFault, CommandWord, PlaybackRefusal};
use crate::i18n::playback::{NotPlayed, PlaybackLabel, PlaybackText, minutes};
use crate::i18n::{Lang, VersionText};

const UNAVAILABLE: &str = "Fonctionnalité non disponible sur ce serveur";

pub(crate) fn label(label: PlaybackLabel) -> &'static str {
    match label {
        PlaybackLabel::Music => "Musique",
        PlaybackLabel::Video => "Vidéo",
        PlaybackLabel::Bot => "Bot",
        PlaybackLabel::Waiting => "En attente",
        PlaybackLabel::Loading => "Chargement…",
        PlaybackLabel::Paused => "En pause",
        PlaybackLabel::Pause => "Mettre en pause pour tous",
        PlaybackLabel::Resume => "Reprendre pour tous",
        PlaybackLabel::PauseShort => "Pause",
        PlaybackLabel::ResumeShort => "Reprendre",
        PlaybackLabel::Next => "Suivant",
        PlaybackLabel::Speed => "Vitesse pour tous",
        PlaybackLabel::Progress => "Avancement",
        PlaybackLabel::MyVolume => "Volume",
        PlaybackLabel::Queue(PlaybackMedia::Music) => "File de la musique",
        PlaybackLabel::Queue(PlaybackMedia::Video) => "File des vidéos",
        PlaybackLabel::QueueShort => "File",
        PlaybackLabel::QueueEmpty => "Rien n'attend dans la file.",
        PlaybackLabel::Remove => "Retirer",
        PlaybackLabel::ClearQueue => "Vider la file",
        PlaybackLabel::ClearHint => "Retire tout ce qui attend, pour tout le monde",
        PlaybackLabel::ClearMine => "Retirer mes demandes",
        PlaybackLabel::StopAll => "Tout arrêter",
        PlaybackLabel::StopHint => "Arrête la lecture et vide la file, pour tout le monde",
        PlaybackLabel::SeeVideo => "Aller voir la vidéo",
        PlaybackLabel::JoinVideo => "Rejoindre et voir la vidéo",
        PlaybackLabel::InVoiceNow => "En cours dans le salon vocal",
        PlaybackLabel::WatchTogether => "Regarder ensemble",
        PlaybackLabel::Launching => "Lancement en cours…",
        PlaybackLabel::HeldRefused => "YouTube refuse les demandes pour le moment.",
        PlaybackLabel::HeldLost => "Interrompue : le serveur ne reçoit plus la musique.",
        PlaybackLabel::HeldReady => "Interrompue, prête à reprendre.",
    }
}

pub(crate) fn text(text: &PlaybackText) -> String {
    match text {
        PlaybackText::RequestedBy(name) => format!("Demandé par {name}"),
        PlaybackText::NoteLead(PlaybackMedia::Music, name) => {
            format!("Musique demandée par {name} :")
        }
        PlaybackText::NoteLead(PlaybackMedia::Video, name) => {
            format!("Vidéo demandée par {name} :")
        }
        PlaybackText::PlaylistLead(PlaybackMedia::Music, name) => {
            format!("Playlist de musiques demandée par {name} :")
        }
        PlaybackText::PlaylistLead(PlaybackMedia::Video, name) => {
            format!("Playlist de vidéos demandée par {name} :")
        }
        PlaybackText::PlaylistAdded(1) => "1 élément ajouté à la file".to_owned(),
        PlaybackText::PlaylistAdded(count) => format!("{count} éléments ajoutés à la file"),
        PlaybackText::NotPlayed(why) => not_played(*why).to_owned(),
        PlaybackText::NotePrefix(PlaybackMedia::Music) => "Musique : ".to_owned(),
        PlaybackText::NotePrefix(PlaybackMedia::Video) => "Vidéo : ".to_owned(),
        PlaybackText::Help(word, music) => help(*word, *music).to_owned(),
        PlaybackText::Fault(fault, music) => self::fault(*fault, *music),
        PlaybackText::Refused(refusal) => refused(*refusal),
        PlaybackText::Queued {
            place,
            added,
            requested,
        } => queued(*place, *added, *requested),
        PlaybackText::Failed(failure) => failed(*failure),
        PlaybackText::Searching(title) => format!("Recherche de « {title} »…"),
        PlaybackText::Results(title) => format!("Résultats pour « {title} »"),
        PlaybackText::NothingFound(title) => format!("Aucun résultat pour « {title} »"),
        PlaybackText::ResumeIn(left) => format!("Reprendre dans {left}"),
        PlaybackText::HeldRefusedFor(left) => {
            format!("YouTube refuse les demandes pour le moment. Reprise possible dans {left}.")
        }
        PlaybackText::MusicLost(1) => {
            "La musique s'est arrêtée, le serveur ne la reçoit plus : 1 morceau retiré de la file"
                .to_owned()
        }
        PlaybackText::MusicLost(count) => {
            format!(
                "La musique s'est arrêtée, le serveur ne la reçoit plus : {count} morceaux retirés de la file"
            )
        }
        PlaybackText::LaunchRefused(reason) => format!("Lancement impossible : {reason}"),
        PlaybackText::ActionRefused(reason) => format!("Lecture inchangée : {reason}"),
    }
}

fn not_played(why: NotPlayed) -> &'static str {
    match why {
        NotPlayed::Blocked => "Non lue : YouTube ne permet pas de la lire ici",
        NotPlayed::Live => "Non lue : un direct ne peut pas être lancé",
        NotPlayed::Failed => "Non lue : la musique n'a pas pu être récupérée",
        NotPlayed::Unknown => "Votre version de Disvoice ne sait pas dire si elle a été lue",
    }
}

fn help(word: CommandWord, music: FeatureState) -> &'static str {
    match word {
        CommandWord::Play => "écouter une musique ensemble : un titre ou un lien YouTube",
        CommandWord::Watch => match music {
            FeatureState::Enabled => "regarder une vidéo ensemble : un titre ou un lien YouTube",
            FeatureState::Disabled => "regarder une vidéo ensemble : un lien YouTube",
        },
        CommandWord::Pause => "mettre en pause pour tous",
        CommandWord::Resume => "reprendre pour tous",
        CommandWord::Seek => "aller à une position : 1:30, +30 ou -10",
        CommandWord::Skip => "passer à la suite",
        CommandWord::Remove => "retirer de la file, par son numéro",
        CommandWord::Speed => "vitesse de la vidéo : 1, 1,25, 1,5 ou 2",
        CommandWord::Queue => "voir la file d'attente",
        CommandWord::Stop => "arrêter ce qui joue, avec sa file",
        CommandWord::Clear => {
            "vider la file de ce qui joue ; pour un membre, seulement ses demandes"
        }
    }
}

fn fault(fault: CommandFault, music: FeatureState) -> String {
    match fault {
        CommandFault::NothingToLaunch(word)
            if word == CommandWord::Play || music == FeatureState::Enabled =>
        {
            format!(
                "Ajoutez un titre ou un lien YouTube après {}",
                word.written()
            )
        }
        CommandFault::NothingToLaunch(word) => {
            format!("Ajoutez un lien YouTube après {}", word.written())
        }
        CommandFault::OtherSite => "Seuls les liens YouTube peuvent être lancés".to_owned(),
        CommandFault::NothingToPlay => {
            "Ce lien YouTube ne mène ni à une vidéo ni à une playlist".to_owned()
        }
        CommandFault::Title => "Titre trop long, ou sur plusieurs lignes".to_owned(),
        CommandFault::Position => {
            "Position attendue après !seek : 1:30, 1:02:03, 83, +30 ou -10".to_owned()
        }
        CommandFault::Number => "Numéro de la file attendu après !remove : 1, 2, 3…".to_owned(),
        CommandFault::Speed => "Vitesse attendue après !speed : 1, 1,25, 1,5 ou 2".to_owned(),
        CommandFault::Alone(word) => {
            format!(
                "{} s'écrit seul, ou suivi de musique ou vidéo",
                word.written()
            )
        }
    }
}

fn refused(refusal: PlaybackRefusal) -> String {
    match refusal {
        PlaybackRefusal::InConversation => {
            "Les commandes de lecture s'écrivent dans un canal, pas dans un message privé"
        }
        PlaybackRefusal::Offline => "Pas connecté au serveur",
        PlaybackRefusal::NotInVoice => "Rejoignez d'abord un canal vocal de ce serveur",
        PlaybackRefusal::NotAllowed => {
            "Le droit de ce canal vocal ne vous permet pas de lancer une musique ou une vidéo"
        }
        PlaybackRefusal::Disabled | PlaybackRefusal::Unavailable => UNAVAILABLE,
        PlaybackRefusal::NothingPlays(None) => "Rien n'est lancé dans votre canal vocal",
        PlaybackRefusal::NothingPlays(Some(PlaybackMedia::Music)) => {
            "Aucune musique n'est lancée dans votre canal vocal"
        }
        PlaybackRefusal::NothingPlays(Some(PlaybackMedia::Video)) => {
            "Aucune vidéo n'est lancée dans votre canal vocal"
        }
        PlaybackRefusal::WhichOne(word) => {
            let word = word.written();
            return format!(
                "Une musique et une vidéo sont en cours : précisez {word} musique ou {word} vidéo"
            );
        }
        PlaybackRefusal::NoControl => {
            "Seuls la personne qui l'a demandé et ceux qui en ont le droit peuvent agir dessus"
        }
        PlaybackRefusal::AdminOnly => "Vous n'avez pas ce droit",
        PlaybackRefusal::NothingToClear => "Rien à retirer de la file",
        PlaybackRefusal::NoSuchNumber(number) => {
            return format!("Pas de numéro {number} dans la file");
        }
        PlaybackRefusal::MusicSpeed => "La vitesse ne se change que pour une vidéo",
    }
    .to_owned()
}

fn queued(place: u64, added: u64, requested: u64) -> String {
    match (requested, place) {
        (0 | 1, place) => format!("Ajouté à la file, en position {place}"),
        (requested, 0) => format!("{added} ajoutés sur {requested}"),
        (requested, place) => {
            format!("{added} ajoutés sur {requested}, à partir de la position {place}")
        }
    }
}

fn failed(failure: PlaybackFailure) -> String {
    match failure {
        PlaybackFailure::MusicNotInstalled => UNAVAILABLE,
        PlaybackFailure::MusicUnavailable => "La musique est indisponible pour l'instant",
        PlaybackFailure::NotFound => "Vidéo privée ou introuvable",
        PlaybackFailure::NotPlayable => "Cette vidéo ne se lit que sur YouTube",
        PlaybackFailure::Live => "Un direct ne peut pas être lancé",
        PlaybackFailure::AdultsOnly => "Cette vidéo est réservée aux adultes",
        PlaybackFailure::TooLong => "Trop long : 6 h au plus pour une musique, 12 h pour une vidéo",
        PlaybackFailure::QueueFull => "File pleine : 200 éléments au plus, dont 100 par membre",
        PlaybackFailure::RateLimited => "Trop de demandes en une minute : attendez un peu",
        PlaybackFailure::YoutubeRefuses { retry_in_ms } => {
            return match minutes(retry_in_ms) {
                1 => "YouTube refuse les demandes pour le moment. Réessayez dans 1 minute."
                    .to_owned(),
                minutes => format!(
                    "YouTube refuse les demandes pour le moment. Réessayez dans {minutes} minutes."
                ),
            };
        }
        PlaybackFailure::YoutubeUnavailable => "YouTube ne répond pas : réessayez plus tard",
        PlaybackFailure::Unknown => VersionText::UnknownRefusal.text(Lang::Fr),
        PlaybackFailure::NoLongerAllowed => {
            "Rien n'est lancé : vous avez quitté le canal vocal, ou perdu le droit d'y lancer"
        }
    }
    .to_owned()
}
