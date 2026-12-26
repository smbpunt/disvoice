//! Watching the video of a voice channel, in French.

use crate::i18n::watch::WatchLabel;

pub(crate) fn label(label: WatchLabel) -> &'static str {
    match label {
        WatchLabel::Watch => "Regarder",
        WatchLabel::Stop => "Ne plus regarder",
        WatchLabel::Rejoin => "Rejoindre",
        WatchLabel::Resynchronize => "Resynchroniser",
        WatchLabel::Retry => "Réessayer",
        WatchLabel::HeadsetAdvised => {
            "Casque conseillé : sans lui, votre micro peut renvoyer le son de la vidéo."
        }
        WatchLabel::JoinFirst => "La liaison vocale n'est pas établie.",
        WatchLabel::Loading => "Chargement…",
        WatchLabel::Covered => "En pause chez vous tant que quelque chose est ouvert par-dessus.",
        WatchLabel::NeedsClick => "Cliquez dans la vidéo pour la lancer.",
        WatchLabel::Alone => "En pause chez vous seulement.",
        WatchLabel::Behind => "La vidéo n'arrive pas à suivre les autres.",
        WatchLabel::Refused => "YouTube ne permet pas de lire cette vidéo ici.",
        WatchLabel::Broken => "La vidéo ne marche pas chez vous. Les autres la voient toujours.",
        WatchLabel::NoRoom => {
            "Pas assez de place : agrandissez la fenêtre ou ouvrez la vidéo à part."
        }
        WatchLabel::NoRoomApart => "Pas assez de place : agrandissez la fenêtre.",
        WatchLabel::OpenApart => "Ouvrir à part",
        WatchLabel::ShownApart => "La vidéo est ouverte à part.",
        WatchLabel::ShownFullscreen => "La vidéo est en plein écran.",
        WatchLabel::PausedOutside => "Vidéo en pause chez vous.",
        WatchLabel::ComponentMissing => {
            "Il manque le composant web du système. Installez-le, puis relancez Disvoice."
        }
        WatchLabel::ComponentNotStarting => {
            "Le composant web du système ne démarre pas. Mettez-le à jour, puis relancez Disvoice."
        }
        WatchLabel::ComponentHelp => "Aide",
        WatchLabel::AgreementTitle => "Regarder des vidéos YouTube ?",
        WatchLabel::AgreementAddress => {
            "La vidéo s'ouvre dans le lecteur de YouTube, sur votre poste. YouTube verra votre \
             adresse IP."
        }
        WatchLabel::AgreementCookies => "YouTube peut déposer des cookies.",
        WatchLabel::AgreementKept => {
            "Votre accord est gardé sur ce poste. Vous pouvez le retirer dans les réglages, \
             onglet Apparence."
        }
        WatchLabel::PrivacyPage => "Ce que YouTube apprend et ce que Disvoice garde",
        WatchLabel::YoutubeTerms => "Conditions d'utilisation de YouTube",
        WatchLabel::GooglePrivacy => "Règles de confidentialité de Google",
        WatchLabel::Agree => "Accepter et regarder",
        WatchLabel::SettingsTitle => "Vidéos YouTube",
        WatchLabel::SettingsGiven => {
            "Vous avez accepté que le lecteur contacte YouTube quand vous regardez une vidéo."
        }
        WatchLabel::SettingsNotGiven => {
            "Votre accord sera demandé au premier « Regarder ». D'ici là, rien ne contacte YouTube."
        }
        WatchLabel::Withdraw => "Retirer mon accord",
    }
}
