//! List of tools: name, description and argument schema. A single
//! source for the MCP and the bot: the schema is derived from the structs that
//! [`ToolCall::parse`](super::ToolCall::parse) reads, so it cannot
//! drift from them.

use schemars::JsonSchema;
use serde_json::{Map, Value};

use super::arguments::{
    ApplyArguments, ApplyCleanupArguments, BanArguments, NoArguments, PlanArguments,
    PlanCleanupArguments, UnbanArguments, UserArguments,
};

/// Administration tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolName {
    /// Read the current configuration (F87).
    ReadConfig,
    /// Say what a TOML would change, without modifying anything (F88).
    PlanConfig,
    /// Apply a TOML (F89).
    ApplyConfig,
    /// List connected users (F90).
    ListUsers,
    /// Kick (F90).
    Kick,
    /// Ban (F90).
    Ban,
    /// Unban (F90).
    Unban,
    /// Read the view of the storage (F255, F262).
    ReadStorage,
    /// Say what a cleanup would remove, without removing anything (F256,
    /// F262).
    PlanCleanup,
    /// Perform a cleanup (F256, F262).
    ApplyCleanup,
}

impl ToolName {
    /// All the tools, in presentation order.
    pub const ALL: [ToolName; 10] = [
        ToolName::ReadConfig,
        ToolName::PlanConfig,
        ToolName::ApplyConfig,
        ToolName::ListUsers,
        ToolName::Kick,
        ToolName::Ban,
        ToolName::Unban,
        ToolName::ReadStorage,
        ToolName::PlanCleanup,
        ToolName::ApplyCleanup,
    ];

    /// Name of the tool, as the LLM calls it.
    pub fn as_str(self) -> &'static str {
        match self {
            ToolName::ReadConfig => "read_config",
            ToolName::PlanConfig => "plan_config",
            ToolName::ApplyConfig => "apply_config",
            ToolName::ListUsers => "list_users",
            ToolName::Kick => "kick",
            ToolName::Ban => "ban",
            ToolName::Unban => "unban",
            ToolName::ReadStorage => "read_storage",
            ToolName::PlanCleanup => "plan_cleanup",
            ToolName::ApplyCleanup => "apply_cleanup",
        }
    }

    /// Tool of that name; `None` if it does not exist.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.as_str() == name)
    }

    /// Name, description and argument schema of the tool.
    pub fn spec(self) -> ToolSpec {
        let description = self.description();
        let input_schema = match self {
            ToolName::ReadConfig | ToolName::ListUsers | ToolName::ReadStorage => {
                schema::<NoArguments>()
            }
            ToolName::PlanConfig => schema::<PlanArguments>(),
            ToolName::ApplyConfig => schema::<ApplyArguments>(),
            ToolName::Kick => schema::<UserArguments>(),
            ToolName::Ban => schema::<BanArguments>(),
            ToolName::Unban => schema::<UnbanArguments>(),
            ToolName::PlanCleanup => schema::<PlanCleanupArguments>(),
            ToolName::ApplyCleanup => schema::<ApplyCleanupArguments>(),
        };
        ToolSpec {
            name: self,
            description,
            input_schema,
        }
    }

    fn description(self) -> &'static str {
        match self {
            ToolName::ReadConfig => READ_CONFIG,
            ToolName::PlanConfig => PLAN_CONFIG,
            ToolName::ApplyConfig => APPLY_CONFIG,
            ToolName::ListUsers => LIST_USERS,
            ToolName::Kick => KICK,
            ToolName::Ban => BAN,
            ToolName::Unban => UNBAN,
            ToolName::ReadStorage => READ_STORAGE,
            ToolName::PlanCleanup => PLAN_CLEANUP,
            ToolName::ApplyCleanup => APPLY_CLEANUP,
        }
    }
}

const READ_CONFIG: &str = "Lit la configuration complète du serveur Disvoice : TOML commenté (même \
    texte que son fichier disvoice.toml) et révision. À lire avant tout plan : \
    le TOML voulu se construit en modifiant ce texte, et la révision se passe \
    à plan_config et apply_config. Un bloc [[roles]] par rôle, du plus haut \
    au plus bas, 50 au plus : id (écrit par le serveur, ne pas le changer ; \
    sans id, le rôle est créé), name (unique, 32 caractères au plus), color \
    (white, blue, green, purple, pink, orange, turquoise, yellow ou gray), \
    parent (nom du rôle dont il a aussi les droits, souvent \"Tout le monde\" ; \
    ni celui des admins, ni celui des visiteurs) et rights (droits sur le \
    serveur : manage_channels, moderate_messages, moderate_voice, \
    manage_members, give_roles, manage_gifs, see_members). Les trois rôles \
    d'office ont kind = \"admin\" (en premier, peut tout), \"visitor\" (qui n'a \
    reçu aucun rôle) et \"everyone\" (tous, en dernier) ; ils se renomment \
    mais ne se suppriment pas et n'ont pas de parent. Renommer un rôle demande \
    de changer aussi son nom dans les listes et les lignes parent ; en \
    supprimer un, de l'ôter des listes. Ce TOML ne dit pas qui a quel rôle, \
    sauf les admins (admins, à la racine), et aucun outil ne donne un rôle. \
    [defaults] porte les réglages de \
    tous les canaux, toutes ses lignes obligatoires ; une catégorie ou un \
    canal peut avoir les siens, sinon il suit ce qui est au-dessus, et en \
    retirer la ligne le fait suivre à nouveau. Qui peut : view (voir et \
    rejoindre), write (écrire), react (réagir), send_files (envoyer des \
    fichiers et des GIF), mention_everyone (@tous), et pour les vocaux speak \
    (parler), share (partager son écran), webcam (allumer sa webcam), launch \
    (lancer musique et vidéos), control (contrôler celles des autres) ; \
    chacun est une liste de noms de rôles, qui vaut aussi pour les rôles qui \
    en descendent : [\"Tout le monde\"] ouvre à tous, visiteurs compris, [] \
    réserve aux admins, qui peuvent toujours tout ; les rôles des admins et \
    des visiteurs y sont refusés. Les autres réglages : history (\"since_join\" ou \"full\"), \
    formatting (\"enabled\" ou \"disabled\"), la rétention (keep_files, \
    keep_messages = \"forever\", 7, 30, 90 ou 365 jours) et bitrate_kbps \
    (débit d'un vocal, de 32 à 128). [storage] porte la taille maximale d'un fichier (max_file_mb), \
    les quotas (total_quota_mb, member_quota_mb ; absents : aucun ; \
    total_quota_mb refusé s'il est fixé par la variable DISVOICE_TOTAL_QUOTA_MB \
    du serveur), le seuil de l'alerte de stockage (alert_percent, de 1 à 100) et la \
    banque de GIF (gif_library = \"enabled\" ou \"disabled\"). Le contenu de la \
    banque de GIF ne se gère pas par ces outils. [profile] active ou désactive \
    les parties du profil des membres (photos, links, taglines = true ou \
    false) ; désactiver une partie ne supprime rien et ne demande pas \
    allow_deletions. Aucun outil ne modifie le profil d'un membre. \
    [direct_messages] règle les messages privés : enabled et groups (true ou \
    false, les groupes seuls avec groups), keep (rétention de tous les \
    messages privés : \"forever\", 7, 30, 90 ou 365 jours) ; server_photo \
    (true ou false, à la racine, à côté de name) active ou désactive la photo \
    du serveur. Désactiver les messages privés, les groupes ou la photo ne \
    supprime rien. Aucune conversation n'apparaît dans ce TOML, et aucun \
    outil n'ouvre, ne liste ni ne lit une conversation privée. \
    [link_previews] règle les aperçus de liens : enabled (true ou false ; \
    désactivés, ils sont cachés et rien n'est effacé), allowed_domains \
    (non vide : seuls ces domaines ont un aperçu) et blocked_domains \
    (toujours refusés) ; un domaine vaut aussi pour ses sous-domaines. \
    Chaque liste a 100 domaines au plus, sans doublon, en minuscules, sans \
    point final, un nom accentué écrit en xn-- ; une adresse IP, localhost, \
    un joker (*.exemple.fr) ou une URL sont refusés. Quand les aperçus sont \
    activés, le serveur contacte les sites cités dans les messages, \
    messages privés compris. Ces sites voient l'adresse du serveur, jamais \
    celle des membres. Le serveur, ou le programme de musique qui lui est \
    relié, contacte aussi YouTube quand une musique ou une vidéo est cherchée \
    ou lancée, même si les aperçus sont désactivés ou YouTube bloqué pour eux. \
    Aucun outil ne donne le titre, la description, \
    l'image ni le lien d'un aperçu. \
    priority_attenuation_percent (à la racine, facultatif, entier de 0 à 100 \
    par pas de 10, 70 par défaut, appliqué à chaud) dit de combien les autres \
    voix et le son des partages sont baissés chez les auditeurs pendant la \
    parole prioritaire d'un admin : à 70, les autres sont entendus à 30 % de \
    leur niveau ; 0 n'a aucun effet ; 100 les coupe. \
    Vidéos : à la racine, facultatifs et appliqués à chaud, \
    share_max_definition (\"720p\", \"1080p\" ou \"1440p\", par défaut \
    \"1440p\"), share_max_frame_rate (30 ou 60, par défaut 60), \
    share_max_bitrate_kbps (de 1000 à 20000, par défaut 8000), \
    webcams_per_channel (de 1 à 16, par défaut 8), webcam_max_definition \
    (\"480p\", \"720p\" ou \"1080p\", par défaut \"1080p\") et \
    webcam_max_bitrate_kbps (de 500 à 6000, par défaut 3000). Retirer un \
    rôle de share ou de webcam arrête aussitôt les partages ou les webcams qui ne sont plus \
    permis ; baisser webcams_per_channel n'éteint aucune webcam. \
    Musique et vidéos YouTube, appliqué à chaud : dans [playback], enabled \
    (true ou false, pour tout le serveur ; désactivées, personne n'en lance, \
    admins compris, et les listes launch et control sont gardées) et companion_key (facultatif : clé publique Ed25519 du programme \
    de musique, 64 caractères hexadécimaux, affichée par ce programme ; \
    absente, aucun programme n'est accepté et seules les vidéos par lien \
    marchent). Ne jamais inventer cette clé : la demander à l'utilisateur. \
    Retirer un rôle de launch, ou désactiver, arrête aussitôt ce qui n'est \
    plus permis, lecture en cours et file comprises. \
    Aucun outil ne lance, n'arrête ni ne liste une musique ou une vidéo.";

const PLAN_CONFIG: &str = "Dit en clair ce qu'appliquer ce TOML changerait (créations, renommages, \
    réglages, suppressions avec le nombre de messages perdus, rétention \
    raccourcie avec ce qu'elle retirerait tout de suite, celle des canaux \
    comme keep de [direct_messages]), sans rien modifier. Activer ou \
    désactiver [direct_messages] (enabled, groups), server_photo, \
    [link_previews] (enabled) ou [playback] (enabled), changer les listes de \
    domaines ou companion_key, est une modification, jamais une suppression. \
    Le TOML est la configuration complète voulue : un rôle, un canal ou une \
    catégorie absent est supprimé. Une ligne [ouverture] par canal que plus \
    de rôles verraient, avec les rôles avant et après : à montrer à \
    l'utilisateur, apply_config ne demande rien. Refusé si la configuration a changé depuis la \
    révision lue.";

const APPLY_CONFIG: &str = "Applique ce TOML (configuration complète voulue), en entier ou pas du \
    tout. Toute suppression (rôle, canal et son historique, catégorie, admin, \
    bannissement, rétention raccourcie qui retire des messages ou des \
    fichiers) est refusée sauf avec allow_deletions à true : ne le mettre \
    qu'après avoir montré le plan à l'utilisateur et obtenu son accord. \
    Refusé si la configuration a changé depuis la révision lue.";

const LIST_USERS: &str = "Liste les utilisateurs connectés au serveur, avec leur profil : \
    identifiant, pseudo, rôle, statut, accroche, liens, photo (présente ou non), \
    date d'arrivée et nombre de messages. Un membre Invisible hors vocal n'y \
    figure pas ; en vocal, il y figure « en ligne ». Ne modifie rien.";

const KICK: &str = "Expulse un utilisateur connecté (identifiant donné par list_users) ; il \
    peut revenir aussitôt.";

const BAN: &str = "Bannit un utilisateur (identifiant donné par list_users), définitivement \
    ou pour une durée, et le déconnecte. Pour débannir : unban avec sa clé \
    publique, lue dans les blocs [[bans]] de read_config.";

const UNBAN: &str = "Lève le bannissement d'une identité, désignée par sa clé publique \
    (champ public_key d'un bloc [[bans]] de read_config).";

const READ_STORAGE: &str = "Lit le stockage du serveur : taille de la base, des fichiers, de la banque \
    de GIF, messages privés (nombre de conversations, de messages, de fichiers \
    et leur poids, rien d'autre ; leurs fichiers comptent aussi dans les \
    fichiers), photo du serveur (aucune, ou son poids), thème du serveur \
    (poids de son image de fond seulement ; aucun outil ne le lit ni ne le \
    change), aperçus de liens (poids de leurs images seulement, comptées dans \
    le quota total, jamais dans celui d'un membre ; aucun aperçu n'est \
    montré), place libre sur le disque, taille maximale d'un fichier et quotas ; par canal, nombre de \
    messages, de fichiers et leur poids (channel_id) ; les 20 plus gros \
    fichiers (file_id). Aucune conversation privée n'est dans la liste par \
    canal ni dans les plus gros fichiers. Ne modifie rien.";

const PLAN_CLEANUP: &str = "Dit ce qu'un nettoyage retirerait (messages, fichiers, octets), sans rien \
    supprimer : vider un canal (channel_messages, tous ses messages, épinglés \
    compris, et leurs fichiers), supprimer les fichiers d'un canal \
    (channel_files, les messages restent), les fichiers de plus de N jours sur \
    tout le serveur (files_older_than), un fichier (file) ou les messages \
    privés de plus de N jours, épinglés épargnés, et leurs fichiers \
    (direct_messages_older_than ; seuls leur nombre et leur poids sont \
    donnés). Les autres nettoyages ne touchent à aucune conversation privée. \
    À montrer à l'utilisateur avant apply_cleanup.";

const APPLY_CLEANUP: &str = "Fait un nettoyage (mêmes arguments que plan_cleanup) et dit ce qui est \
    réellement parti. Refusé sauf avec allow_deletions à true : ne le mettre \
    qu'après avoir montré le plan (plan_cleanup) à l'utilisateur et obtenu son \
    accord. Vider un canal sauvegarde d'abord la base du serveur ; purger les \
    messages privés, non.";

/// Description of a tool, to declare to the LLM.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    /// Tool described.
    pub name: ToolName,
    /// What the tool does and when to use it.
    pub description: &'static str,
    /// JSON schema of the arguments (an object).
    pub input_schema: Map<String, Value>,
}

/// Description of all the tools, in the order of [`ToolName::ALL`].
pub fn tool_specs() -> Vec<ToolSpec> {
    ToolName::ALL.into_iter().map(ToolName::spec).collect()
}

/// JSON schema of an argument struct, without the `$schema` line.
fn schema<T: JsonSchema>() -> Map<String, Value> {
    let mut schema = schemars::schema_for!(T);
    schema.remove("$schema");
    schema.ensure_object().clone()
}

#[cfg(test)]
mod tests;
