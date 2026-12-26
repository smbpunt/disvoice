//! Music and videos of the voice channels, in French.

use disvoice_protocol::{PlaybackFailure, PlaybackMedia};

use crate::app::{CommandFault, CommandWord, PlaybackRefusal};
use crate::i18n::playback::{NotPlayed, PlaybackLabel, PlaybackText};

const UNAVAILABLE: &str = "Fonctionnalité non disponible sur ce serveur";

pub(crate) fn label(label: PlaybackLabel) -> &'static str {
    match label {
        PlaybackLabel::Music => "Musique",
        PlaybackLabel::Video => "Vidéo",
        PlaybackLabel::Waiting => "En attente",
        PlaybackLabel::Loading => "Chargement…",
        PlaybackLabel::Paused => "En pause",
        PlaybackLabel::Pause => "Mettre en pause pour tous",
        PlaybackLabel::Resume => "Reprendre pour tous",
        PlaybackLabel::Next => "Suivant",
        PlaybackLabel::Speed => "Vitesse pour tous",
        PlaybackLabel::Progress => "Avancement",
        PlaybackLabel::CommonVolume => "Volume pour tous",
        PlaybackLabel::MyVolume => "Mon volume",
        PlaybackLabel::Queue => "File d'attente",
        PlaybackLabel::QueueEmpty => "Rien n'attend dans la file.",
        PlaybackLabel::Remove => "Retirer",
        PlaybackLabel::WatchTogether => "Regarder ensemble",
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
        PlaybackText::NotPlayed(why) => not_played(*why).to_owned(),
        PlaybackText::NotePrefix(PlaybackMedia::Music) => "Musique : ".to_owned(),
        PlaybackText::NotePrefix(PlaybackMedia::Video) => "Vidéo : ".to_owned(),
        PlaybackText::Help(word) => help(*word).to_owned(),
        PlaybackText::Fault(fault) => self::fault(*fault),
        PlaybackText::Refused(refusal) => refused(*refusal),
        PlaybackText::Queued {
            place,
            added,
            requested,
        } => queued(*place, *added, *requested),
        PlaybackText::Failed(failure) => failed(*failure).to_owned(),
        PlaybackText::LaunchRefused(reason) => format!("Lancement impossible : {reason}"),
        PlaybackText::ActionRefused(reason) => format!("Lecture inchangée : {reason}"),
    }
}

fn not_played(why: NotPlayed) -> &'static str {
    match why {
        NotPlayed::Blocked => "Non lue : YouTube ne permet pas de la lire ici",
        NotPlayed::Live => "Non lue : un direct ne peut pas être lancé",
        NotPlayed::Failed => "Non lue : la musique n'a pas pu être récupérée",
    }
}

fn help(word: CommandWord) -> &'static str {
    match word {
        CommandWord::Play => "écouter une musique ensemble : un lien YouTube",
        CommandWord::Watch => "regarder une vidéo ensemble : un lien YouTube",
        CommandWord::Pause => "mettre en pause pour tous",
        CommandWord::Resume => "reprendre pour tous",
        CommandWord::Seek => "aller à une position : 1:30, +30 ou -10",
        CommandWord::Skip => "passer à la suite",
        CommandWord::Remove => "retirer de la file, par son numéro",
        CommandWord::Speed => "vitesse de la vidéo : 1, 1,25, 1,5 ou 2",
        CommandWord::Volume => "volume pour tous, de 0 à 100",
        CommandWord::Queue => "voir la file d'attente",
        CommandWord::Stop => "tout arrêter",
        CommandWord::Clear => "vider la file ; pour un membre, seulement ses demandes",
    }
}

fn fault(fault: CommandFault) -> String {
    match fault {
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
        CommandFault::Volume => "Volume attendu après !volume : de 0 à 100".to_owned(),
        CommandFault::Alone(word) => format!("{} s'écrit seul", word.written()),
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
        PlaybackRefusal::NothingPlays => "Rien n'est lancé dans votre canal vocal",
        PlaybackRefusal::NoControl => {
            "Seuls un admin et la personne qui l'a demandé peuvent agir dessus"
        }
        PlaybackRefusal::AdminOnly => "Action réservée aux admins",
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
        (0 | 1, 0) => "C'est votre tour : la lecture commence".to_owned(),
        (0 | 1, place) => format!("Ajouté à la file, en position {place}"),
        (requested, 0) => format!("{added} ajoutés sur {requested}"),
        (requested, place) => {
            format!("{added} ajoutés sur {requested}, à partir de la position {place}")
        }
    }
}

fn failed(failure: PlaybackFailure) -> &'static str {
    match failure {
        PlaybackFailure::MusicNotInstalled => UNAVAILABLE,
        PlaybackFailure::MusicUnavailable => "La musique est indisponible pour l'instant",
        PlaybackFailure::NotFound => "Vidéo privée ou introuvable",
        PlaybackFailure::NotPlayable => "Cette vidéo ne se lit que sur YouTube",
        PlaybackFailure::Live => "Un direct ne peut pas être lancé",
        PlaybackFailure::AdultsOnly => "Cette vidéo est réservée aux adultes",
        PlaybackFailure::TooLong => "Trop long : 6 h au plus pour une musique, 12 h pour une vidéo",
        PlaybackFailure::QueueFull => "File pleine : 50 éléments au plus, dont 25 par membre",
        PlaybackFailure::RateLimited => "Trop de demandes en une minute : attendez un peu",
        PlaybackFailure::YoutubeUnavailable => "YouTube ne répond pas : réessayez plus tard",
        PlaybackFailure::NoLongerAllowed => {
            "Rien n'est lancé : vous avez quitté le canal vocal, ou perdu le droit d'y lancer"
        }
    }
}
