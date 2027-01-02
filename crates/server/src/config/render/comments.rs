//! Texts of the file comments: the header explains the rules, then
//! each block and each field carries its own explanation (F51 extended).

use disvoice_protocol::{ChannelAction, SettingKey};

/// Header of the file: role of the file and rules to know.
pub(crate) const HEADER: &str = "\
# =============================================================================
# Configuration d'un serveur Disvoice (format version 3)
# =============================================================================
#
# Ce fichier décrit tout l'état administrable du serveur : réglages, réseau,
# admins, rôles, bannissements, catégories et canaux. C'est un miroir vivant :
# - une modification de ce fichier est appliquée à chaud, sans redémarrage,
#   sauf la section [network], lue au démarrage seulement ;
# - une modification faite depuis un client est réécrite ici, commentaires
#   conservés ;
# - un fichier invalide est ignoré (ligne et raison dans les logs du serveur)
#   et n'est jamais écrasé ;
# - une nouvelle version du serveur ajoute ici elle-même ses nouvelles options,
#   avec leur commentaire et la valeur déjà en place ; le reste ne bouge pas.
#   Une option retirée à la main n'est pas remise : elle reprend sa valeur de
#   départ. Si elle est obligatoire, comme celles de [defaults], le fichier est
#   invalide.
#
# Règles à connaître avant de modifier :
# - un élément absent du fichier est SUPPRIMÉ ; un canal supprimé perd tout son
#   historique, un rôle supprimé est retiré à ceux qui l'ont. La base est
#   sauvegardée avant (10 copies gardées) ;
# - chaque rôle, catégorie et canal porte un « id » écrit par le serveur : ne
#   jamais le changer ni le recopier sur un autre bloc. Garder l'id et changer
#   le nom renomme sans rien perdre ; un bloc sans id est créé, et le serveur y
#   écrit son id ;
# - l'ordre des blocs dans le fichier est l'ordre d'affichage ;
# - le mot de passe du serveur n'est pas ici : il se change dans le client, ou
#   vient de la variable d'environnement DISVOICE_INITIAL_PASSWORD au premier
#   démarrage (base vide). Un champ « password » rend le fichier invalide.
#
# Rôles : un bloc [[roles]] chacun, le plus haut d'abord. Clés : id, name, color,
# parent, rights, et kind pour les trois rôles d'office, toujours présents :
# \"admin\" (en premier, peut tout), \"visitor\" (qui n'a reçu aucun rôle) puis
# \"everyone\" (tous, en dernier). Un rôle a aussi les droits de son parent. Les
# listes et « parent » citent un rôle par son nom : le renommer ici demande de
# changer aussi ces lignes. Ce fichier ne dit pas qui a quel rôle, sauf les
# admins.
#
# Blocs répétables :
# - [[bans]] : public_key (obligatoire), expires (date UTC de fin, par exemple
#   2026-12-05T18:00:00Z ; absent : bannissement définitif) ;
# - [[channels]] : canal hors catégorie, affiché avant les catégories ;
# - [[categories]] : id, name ; chaque bloc [[categories.channels]] qui suit
#   ajoute un canal à cette catégorie ;
# - champs d'un canal : id, name, type (\"voice\" ou \"text\").
#
# Réglages des canaux, à trois niveaux : [defaults] vaut pour tous les canaux et
# les a tous ; une catégorie ou un canal peut avoir les siens. Une ligne absente
# suit ce qui est au-dessus (la catégorie, puis [defaults]). Clés :
# - listes de noms de rôles : view (voir et rejoindre), write, react,
#   send_files, mention_everyone, et pour les vocaux speak, share, webcam,
#   launch (lancer musique et vidéos), control (contrôler celles des autres).
#   Un rôle vaut aussi pour ceux qui en descendent. [] : admins seulement, ce
#   n'est pas la même chose qu'une ligne absente ;
# - history (\"since_join\" ou \"full\"), formatting (\"enabled\" ou
#   \"disabled\"), keep_files et keep_messages (\"forever\", 7, 30, 90 ou 365
#   jours), bitrate_kbps (vocaux, 32 à 128). Raccourcir une durée supprime tout
#   de suite ce qui est plus vieux, sauf les messages épinglés.
#
# Syntaxe TOML : « # » commence un commentaire, un texte s'écrit entre
# guillemets, un nombre sans guillemets, une liste entre crochets.

";

pub(crate) const VERSION: &str =
    "Version du format de ce fichier, tenue par le serveur : ne pas la changer.";
pub(crate) const NAME: &str = "Nom du serveur, affiché dans les clients. Texte de 1 à 64 caractères, sans\n\
     espace au début ni à la fin.";
pub(crate) const SERVER_PHOTO: &str = "Photo du serveur, choisie par un admin dans le client : true (activée) ou\n\
     false. Désactivée, elle n'est plus affichée ni modifiable, mais elle est\n\
     gardée et revient à la réactivation.";
pub(crate) const MAX_USERS: &str = "Nombre maximum d'utilisateurs connectés en même temps, de 1 à 1000.\n\
     Au-delà, les nouvelles connexions sont refusées.";
pub(crate) const SHARE_MAX_DEFINITION: &str =
    "Définition maximale d'un partage d'écran : \"720p\", \"1080p\" ou \"1440p\".";
pub(crate) const SHARE_MAX_FRAME_RATE: &str =
    "Images par seconde d'un partage d'écran, au plus : 30 ou 60.";
pub(crate) const SHARE_MAX_BITRATE: &str = "Débit maximal d'un partage d'écran, en kbit/s, de 1000 à 20000 : au-delà, le\n\
     serveur ignore le surplus. 8000 permet du 1080p fluide ; à baisser si la\n\
     connexion montante du serveur est faible (chaque spectateur reçoit ce débit).";
pub(crate) const WEBCAMS_PER_CHANNEL: &str = "Nombre maximum de webcams allumées en même temps dans un canal vocal, de 1 à\n\
     16. Le baisser n'éteint aucune webcam : les suivantes sont refusées.";
pub(crate) const WEBCAM_MAX_DEFINITION: &str =
    "Définition maximale d'une webcam : \"480p\", \"720p\" ou \"1080p\".";
pub(crate) const WEBCAM_MAX_BITRATE: &str = "Débit maximal d'une webcam, en kbit/s, de 500 à 6000 : au-delà, le serveur\n\
     ignore le surplus. À baisser si la connexion montante du serveur est faible\n\
     (chaque participant reçoit ce débit pour chaque webcam qu'il affiche).";
pub(crate) const PRIORITY_ATTENUATION: &str = "Atténuation de la parole prioritaire, en pour cent : de 0 à 100, par pas de\n\
     10. Quand quelqu'un prend la parole prioritaire, les autres voix et le son des\n\
     partages sont baissés d'autant chez ceux qui l'écoutent. 0 : aucun effet ;\n\
     100 : les autres sont coupés.";
pub(crate) const ADMINS: &str = "Clés publiques des admins : 64 caractères hexadécimaux chacune, affichées\n\
     dans l'onglet Identité du client (ou par « disvoice-cli identity show »).\n\
     Une clé peut être ajoutée avant la première connexion de son utilisateur.\n\
     Retirer une clé rétrograde cet admin ; retirer le dernier admin est refusé.\n\
     Liste vide : utiliser le jeton admin du premier démarrage.\n\
     Exemple : admins = [\"3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c\"]";

pub(crate) const NETWORK: &str = "Réseau : lu au démarrage du serveur seulement. Une modification faite\n\
     pendant qu'il tourne est signalée dans les logs et prend effet au prochain\n\
     redémarrage. Le serveur ouvre exactement deux ports. Derrière une box ou sous\n\
     Docker, public_audio_address = \"…\" donne l'adresse à annoncer aux clients.";
pub(crate) const BIND_ADDRESS: &str = "Adresse IP d'écoute : « 0.0.0.0 » pour toutes les interfaces IPv4, « :: » en\n\
     IPv6 (et souvent IPv4 aussi).";
pub(crate) const WEBSOCKET_PORT: &str = "Port TCP du WebSocket chiffré (TLS) : connexion, canaux, chat. De 1 à 65535,\n\
     à ouvrir dans le pare-feu et à rediriger sur la box. C'est ce port que les\n\
     utilisateurs saisissent dans l'adresse du serveur.";
pub(crate) const AUDIO_PORT: &str = "Port UDP de l'audio (WebRTC), de 1 à 65535, différent du port WebSocket, à\n\
     ouvrir aussi dans le pare-feu et à rediriger sur la box. Sous Docker, changer\n\
     l'un de ces deux ports demande aussi de changer la section « ports » de\n\
     docker-compose.yml.";
pub(crate) const PUBLIC_AUDIO: &str = "Adresse audio annoncée aux clients, à renseigner seulement si le serveur est\n\
     derrière une box (NAT) ou dans un conteneur Docker : une IP (« 203.0.113.7 »)\n\
     ou un nom d'hôte (« vocal.exemple.org », DNS dynamique compris), suivi de\n\
     :port (« 203.0.113.7:7444 ») si le port vu de l'extérieur diffère. Un nom est\n\
     résolu au démarrage puis chaque minute : un changement d'IP de la box est\n\
     suivi sans redémarrer. Il doit pointer directement vers l'IP publique (pas\n\
     de proxy type Cloudflare). Ligne absente : adresse d'écoute. La variable\n\
     d'environnement DISVOICE_PUBLIC_AUDIO_ADDRESS l'emporte sur ce fichier.";

pub(crate) const ROLE: &str = "Rôle.";
pub(crate) const ROLE_KIND: &str =
    "Rôle d'office : se renomme et change de couleur, mais ne se supprime pas.";
pub(crate) const ROLE_NAME: &str = "Nom du rôle, de 1 à 32 caractères, unique.";
pub(crate) const ROLE_COLOR: &str = "Couleur : « white », « blue », « green », « purple », « pink », « orange »,\n\
     « turquoise », « yellow » ou « gray ».";
pub(crate) const ROLE_PARENT: &str =
    "Rôle dont celui-ci a aussi les droits : ni Admin, ni Visiteur, ni un descendant.";
pub(crate) const ROLE_RIGHTS: &str = "Droits sur le serveur, en plus de ceux du parent : « manage_channels »,\n\
     « moderate_messages », « moderate_voice », « manage_members », « give_roles »,\n\
     « manage_gifs », « see_members » (voir les membres et leur écrire).";

pub(crate) const DEFAULTS: &str = "Réglages de tous les canaux : qui peut quoi, historique, mise en forme, durées\n\
     de garde, débit. Un canal les suit, sauf ceux qu'il règle lui-même ou que sa\n\
     catégorie règle. Toutes les lignes sont obligatoires. Appliqué à chaud.\n\
     \n\
     Une liste cite les rôles autorisés par leur nom, celui de leur bloc [[roles]].\n\
     Elle vaut aussi pour les rôles qui en descendent. Les admins peuvent toujours\n\
     tout, et ni leur rôle ni « Visiteur » ne se met dans une liste. Liste vide,\n\
     [] : admins seulement.";

pub(crate) const STORAGE: &str = "Stockage des fichiers des messages. Tailles en Mio (1 Mio = 1 048 576 octets),\n\
     entières ou décimales. Aucun quota au départ : total_quota_mb = … limite la\n\
     place de tous les fichiers, member_quota_mb = … celle des fichiers de chaque\n\
     membre. Appliqué à chaud.";
pub(crate) const MAX_FILE_MB: &str = "Taille maximale d'un fichier envoyé, de 1 à 1024 Mio.";
pub(crate) const TOTAL_QUOTA_MB: &str = "Place totale des fichiers sur le disque, miniatures comprises. Au-delà, les\n\
     envois sont refusés. Ligne absente : aucun quota. La variable d'environnement\n\
     DISVOICE_TOTAL_QUOTA_MB l'emporte sur ce fichier.";
pub(crate) const MEMBER_QUOTA_MB: &str = "Taille totale des fichiers des messages de chaque membre ; les admins n'en ont\n\
     pas. Ligne absente : aucun quota.";
pub(crate) const ALERT_PERCENT: &str = "Seuil de l'alerte de stockage chez les admins, en pourcentage du quota total ou\n\
     du disque, de 1 à 100.";

pub(crate) const GIF_LIBRARY: &str = "Banque de GIF du serveur : \"enabled\" (activée) ou \"disabled\" (désactivée : rien\n\
     n'y entre, son contenu est gardé).";

pub(crate) const PROFILE: &str = "Parties du profil des membres que le serveur autorise. « false » : les membres\n\
     ne peuvent plus changer ni retirer la leur, et ne lisent plus celles des\n\
     autres ; ce qui est enregistré est gardé, et revient avec « true ». Les admins\n\
     lisent et retirent toujours. Appliqué à chaud.";
pub(crate) const PHOTOS: &str = "Photos de profil : true (autorisées) ou false.";
pub(crate) const LINKS: &str =
    "Liens du profil (5 au plus, sites de la liste du client) : true ou false.";
pub(crate) const TAGLINES: &str = "Accroche du profil (texte court) : true ou false.";

pub(crate) const DIRECT_MESSAGES: &str = "Messages privés entre membres et groupes (3 à 10 membres). « false » : ils\n\
     disparaissent des clients et toute requête est refusée ; rien n'est effacé,\n\
     tout revient avec « true ». Appliqué à chaud. Ils ne sont pas chiffrés :\n\
     celui qui héberge le serveur peut les lire sur le disque.";
pub(crate) const DIRECT_ENABLED: &str =
    "Messages privés, groupes compris : true (activés) ou false.";
pub(crate) const DIRECT_GROUPS: &str = "Groupes de messages privés : true (activés) ou false.";
pub(crate) const DIRECT_KEEP: &str = "Durée de garde des messages privés, la même pour toutes les conversations :\n\
     « forever » (toujours) ou 7, 30, 90 ou 365 jours. Les messages plus vieux\n\
     sont supprimés avec leurs fichiers, sauf les épinglés, même quand les\n\
     messages privés sont désactivés.";

pub(crate) const LINK_PREVIEWS: &str = "Aperçus des liens écrits dans le chat (titre, texte et image du site cité).\n\
     Quand les aperçus sont activés, le serveur contacte les sites cités dans les\n\
     messages, messages privés compris. Ces sites voient l'adresse du serveur,\n\
     jamais celle des membres. Le serveur, ou le programme de musique qui lui est\n\
     relié, contacte aussi YouTube quand une musique ou une vidéo est cherchée ou\n\
     lancée, même si les aperçus sont désactivés ou YouTube bloqué pour eux.\n\
     « false » : les aperçus disparaissent des clients et plus aucun n'est chargé ;\n\
     rien n'est effacé, tout revient avec « true ».\n\
     Appliqué à chaud ; une liste changée vaut pour les aperçus chargés ensuite.";
pub(crate) const PREVIEWS_ENABLED: &str = "Aperçus de liens : true (activés) ou false.";
pub(crate) const ALLOWED_DOMAINS: &str = "Domaines autorisés, 100 au plus, par exemple [\"youtube.com\", \"wikipedia.org\"].\n\
     Un domaine couvre aussi ses sous-domaines. Vide : tous les sites ont un\n\
     aperçu ; sinon, seuls les liens de ces domaines en ont un. Un lien écrit\n\
     avec une adresse IP n'appartient à aucun domaine.";
pub(crate) const BLOCKED_DOMAINS: &str = "Domaines bloqués, 100 au plus : jamais contactés, ni pour le lien, ni pour\n\
     une redirection, ni pour une image. Un domaine couvre aussi ses\n\
     sous-domaines ; la liste des bloqués l'emporte sur celle des autorisés.";

pub(crate) const PLAYBACK: &str = "Musique et vidéos YouTube lancées dans les canaux vocaux. Avec un lien, les\n\
     vidéos ne demandent rien de plus : chaque client les affiche dans le lecteur\n\
     de YouTube. La musique, la recherche et les playlists demandent le programme\n\
     de musique, facultatif et installé à part : companion_key = \"…\" déclare sa clé\n\
     publique. Appliqué à chaud.";
pub(crate) const PLAYBACK_ENABLED: &str = "Musique et vidéos : true (activées) ou false. Désactivées, plus personne ne\n\
     peut en lancer, admins compris ; les listes « launch » et « control » sont\n\
     gardées et reviennent avec « true ».";
pub(crate) const COMPANION_KEY: &str = "Clé publique du programme de musique, 64 caractères hexadécimaux : il\n\
     l'affiche à son premier démarrage. Un seul programme par serveur. Ligne\n\
     absente : aucun n'est accepté.";

pub(crate) const BAN: &str = "Clé bannie : elle ne peut plus se connecter.";
pub(crate) const BAN_KEY: &str = "Clé publique bannie, 64 caractères hexadécimaux.";
pub(crate) const BAN_EXPIRES: &str =
    "Fin du bannissement, date UTC. Retirer la ligne : bannissement définitif.";

pub(crate) const ROOT_CHANNEL: &str = "Canal hors catégorie.";
pub(crate) const CATEGORY: &str = "Catégorie de canaux.";
pub(crate) const CATEGORY_CHANNEL: &str = "Canal de la catégorie ci-dessus.";
pub(crate) const ID: &str = "Identifiant écrit par le serveur : ne pas le changer.";
pub(crate) const CHANNEL_NAME: &str = "Nom du canal, de 1 à 64 caractères.";
pub(crate) const CATEGORY_NAME: &str = "Nom de la catégorie, de 1 à 64 caractères.";
pub(crate) const CHANNEL_TYPE: &str =
    "« voice » : canal vocal, avec son chat ; « text » : canal texte seul.";

/// Comment of a setting, the same for `[defaults]`, a category or a channel.
pub(crate) fn setting(key: SettingKey) -> &'static str {
    match key {
        SettingKey::Allowed { action } => match action {
            ChannelAction::View => "Rôles qui voient le canal et peuvent le rejoindre.",
            ChannelAction::Write => "Rôles qui peuvent écrire.",
            ChannelAction::React => "Rôles qui peuvent réagir aux messages.",
            ChannelAction::SendFiles => "Rôles qui peuvent envoyer des fichiers et des GIF.",
            ChannelAction::MentionEveryone => "Rôles qui peuvent mentionner @tous.",
            ChannelAction::Speak => "Vocal : rôles qui peuvent parler ; les autres écoutent.",
            ChannelAction::Share => "Vocal : rôles qui peuvent partager leur écran.",
            ChannelAction::Webcam => "Vocal : rôles qui peuvent allumer leur webcam.",
            ChannelAction::Launch => "Vocal : rôles qui peuvent lancer musique et vidéos.",
            ChannelAction::Control => {
                "Vocal : rôles qui peuvent contrôler la musique et les vidéos des autres."
            }
        },
        SettingKey::History => {
            "« since_join » : chacun ne lit que les messages postés depuis son arrivée ;\n\
             « full » : tout l'historique est lisible."
        }
        SettingKey::Formatting => {
            "« enabled » : messages mis en forme (gras, code, spoiler…) ; « disabled » :\n\
             texte brut, signes compris. Aucun message n'est modifié."
        }
        SettingKey::KeepFiles => {
            "Durée de garde des fichiers : « forever » (toujours) ou 7, 30, 90 ou 365\n\
             jours. Les fichiers des messages plus vieux sont supprimés, sauf ceux des\n\
             messages épinglés."
        }
        SettingKey::KeepMessages => {
            "Durée de garde des messages : « forever » (toujours) ou 7, 30, 90 ou 365\n\
             jours. Les messages plus vieux sont supprimés, sauf les épinglés."
        }
        SettingKey::Bitrate => {
            "Vocal : débit audio, en kbit/s, de 32 à 128. 64 est un bon compromis\n\
             qualité / bande passante."
        }
    }
}
