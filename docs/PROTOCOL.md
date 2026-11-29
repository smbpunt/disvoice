# Disvoice — Protocole client/serveur

Ce document décrit tout ce qui circule entre un client et un serveur Disvoice. Le code de référence est le crate `crates/protocol` : toute évolution du protocole se fait dans ce crate et dans ce fichier, dans le même changement.

Version du protocole : **2** (`PROTOCOL_VERSION`, V1.1). Un client en version 1 reçoit `unsupported_version` : client et serveur se mettent à jour ensemble.

## Transport

- **Signalisation et chat** : un WebSocket sur TLS, sur le port TCP du serveur (7443 par défaut). URL `wss://hôte:port/` ; le chemin est ignoré.
- **Audio** : WebRTC (Opus 48 kHz, trames de 20 ms) sur le port UDP du serveur (7444 par défaut). La négociation SDP passe par le WebSocket (voir « Vocal »).
- **TLS** : certificat auto-signé généré au premier démarrage du serveur. Le client ne vérifie pas d'autorité de certification : il épingle l'empreinte SHA-256 du certificat (64 caractères hexadécimaux, affichée dans les logs du serveur) à la première connexion et refuse toute connexion si elle change, comme SSH. Les signatures de la poignée de main TLS restent vérifiées.
- **Trames** : uniquement des trames texte contenant un objet JSON. Taille maximale d'un message WebSocket : 64 Kio (`MAX_FRAME_BYTES`) ; au-delà, la connexion est fermée. Une trame binaire ou illisible reçoit l'erreur `malformed_message`.
- **Cadence** (anti-inondation) : après `welcome`, une session peut envoyer 40 trames d'affilée, puis 10 par seconde. Au-delà, le serveur traite ses trames en retard, sans erreur ; chaque requête reçoit toujours sa réponse, et les diffusions destinées à cette session attendent pendant ce temps. Côté audio, le serveur relaie au plus 60 trames par seconde d'un participant (rafale de 50) et ignore le surplus.

## Format des trames

Chaque message est un objet JSON typé par son champ `type` (en `snake_case`). Les champs sont en `snake_case`.

Une trame client porte en plus un `request_id` (entier 32 bits choisi par le client) à côté de `type`. Le serveur le recopie dans l'erreur éventuelle, ce qui permet de relier un refus à sa requête :

```json
{"request_id": 12, "type": "join_voice", "channel_id": 4}
```

Après `welcome`, chaque requête reçoit exactement une réponse portant son `request_id` : `ack` si elle est acceptée, `error` sinon. Les événements qu'elle provoque (ex. `message_created`, qui revient aussi à l'auteur) sont diffusés à part et peuvent arriver avant ou après l'`ack`.

```json
{"type": "ack", "request_id": 12}
```

## Types partagés

Toutes les valeurs sont validées à la désérialisation, côté client comme côté serveur. Une valeur hors bornes rend la trame entière invalide (`malformed_message`).

| Type | JSON | Règle |
| --- | --- | --- |
| `UserId`, `ChannelId`, `CategoryId`, `MessageId` | entier | strictement positif, attribué par le serveur |
| `RequestId` | entier | 0 à 2³²−1, choisi par le client |
| `Nickname` | chaîne | 2 à 32 caractères, une ligne, sans espace au début ni à la fin ; unicité sans tenir compte de la casse |
| `MessageBody` | chaîne | 1 à 2000 caractères (F30), texte brut ; sauts de ligne et tabulations autorisés, autres caractères de contrôle interdits, pas uniquement des blancs |
| `ServerName`, `CategoryName`, `ChannelName` | chaîne | 1 à 64 caractères, une ligne, sans espace au début ni à la fin |
| `ServerPassword` | chaîne | 1 à 128 caractères, une ligne ; transmis en clair dans le TLS |
| `SessionDescription` | chaîne | SDP, 1 à 49 152 caractères (48 Kio : une piste par autre membre du canal, jusqu'à 50 participants) |
| `IceCandidateLine` | chaîne | 1 à 1024 caractères, une ligne |
| `MediaId` | chaîne | `mid` WebRTC, 1 à 32 caractères |
| `PublicKey` | chaîne | clé publique Ed25519, 64 caractères hexadécimaux minuscules |
| `Signature` | chaîne | signature Ed25519, 128 caractères hexadécimaux |
| `Challenge` | chaîne | 32 octets aléatoires, 64 caractères hexadécimaux |
| `AdminToken` | chaîne | 16 octets, 32 caractères hexadécimaux |
| `Bitrate` | entier | débit audio en kbit/s, 32 à 128, 64 par défaut (F26) |
| `Position` | entier | rang d'affichage parmi les voisins, 0 = premier |
| `Timestamp` | entier | millisecondes UTC depuis l'époque Unix |
| `Role` | chaîne | `"member"` ou `"admin"` |
| `ServerAccess` | chaîne | `"public"` ou `"password_protected"` |
| `ChannelType` | chaîne | `"voice"` ou `"text"` (F11) |
| `SpeakingState` | chaîne | `"speaking"` ou `"silent"` (F25) |
| `HistoryState` | chaîne | `"more"` (messages plus anciens disponibles) ou `"complete"` |
| `HistoryMode` | chaîne | `"full"` (historique complet) ou `"since_join"` (depuis l'arrivée, par défaut) (F53) |
| `ChannelAudience` | chaîne | `"everyone"` (par défaut) ou `"admins"` (canal réservé aux admins) (F73) |
| `ConfigText` | chaîne | configuration TOML, 1 à 32 768 octets, sans caractère de contrôle autre que saut de ligne, retour chariot et tabulation (elle tient dans une trame, échappement JSON compris) |
| `ConfigRevision` | chaîne | SHA-256 de l'état configurable, 64 caractères hexadécimaux |
| `ChangeAction` | chaîne | `"create"`, `"modify"`, `"delete"` ou `"restart"` (appliqué au redémarrage) |
| `DeletionPolicy` | chaîne | `"refuse"` ou `"allow"` (F89) |

Types composés :

- **`ChannelKind`** : `{"type": "text"}` ou `{"type": "voice", "bitrate": 64}`.
- **`BanDuration`** (F41) : `{"kind": "permanent"}` ou `{"kind": "temporary", "seconds": 3600}` (1 seconde à 10 ans).
- **`BanExpiry`** : `{"kind": "permanent"}` ou `{"kind": "until", "at": <Timestamp>}`.
- **`DisconnectReason`** : `{"kind": "kicked"}`, `{"kind": "banned", "expiry": <BanExpiry>}`, `{"kind": "session_replaced"}`, `{"kind": "server_shutdown"}`.
- **`CategoryInfo`** : `{"id", "name", "position"}`.
- **`ChannelInfo`** : `{"id", "category_id" (null = hors catégorie), "name", "kind": <ChannelKind>, "position", "history": <HistoryMode>, "audience": <ChannelAudience>}`.
- **`OnlineUser`** : `{"user_id", "nickname", "role"}`.
- **`VoiceState`** : `{"user_id", "channel_id"}` (F12).
- **`UnreadCount`** : `{"channel_id", "count"}` (F35).
- **`ChatMessage`** : `{"id", "channel_id", "author_id", "author_nickname", "body", "created_at", "edited_at" (null = jamais modifié)}` (F31, F33).
- **`ConfigChange`** : `{"action": <ChangeAction>, "summary"}`. `summary` est une phrase en clair d'une ligne, 1 à 512 caractères, par exemple « supprime #général et ses 340 messages » (F88).
- **`ServerSnapshot`** : `{"name", "access", "default_bitrate", "categories", "channels", "users", "voice_states", "unread"}`. Catégories triées par position ; canaux triés hors catégorie d'abord, puis par position de catégorie, puis par position. Il ne contient que ce que la session voit : un canal réservé est absent pour un membre, avec ses présences et ses non-lus.

## Connexion et authentification

Il n'y a pas de compte : l'utilisateur est identifié par une paire de clés Ed25519 générée par le client (F02). Un même utilisateur garde son identifiant, son rôle et son pseudo d'une connexion à l'autre tant qu'il garde sa clé (F03).

1. Le client ouvre le WebSocket TLS.
2. Le serveur envoie `hello` avec un défi aléatoire propre à la connexion.
3. Le client répond par `auth` : sa clé publique, son pseudo, le mot de passe serveur éventuel et la signature du défi. Le contenu signé est `"disvoice-auth-v1:"` (octets ASCII) suivi des 32 octets bruts du défi (`auth_payload`).
4. Le serveur vérifie, dans l'ordre : version de protocole, signature, mot de passe, pseudo (F04), bannissement (F41), nombre maximum d'utilisateurs. En cas de succès il répond `welcome`, sinon `error` puis ferme.

Avant `welcome`, seul `auth` est accepté (sinon `auth_required`). Le client a 10 secondes pour répondre au défi (sinon `handshake_timeout`).

Règles :

- **Pseudo (F04)** : refusé (`nickname_taken`) s'il est déjà lié à une autre identité, connectée ou non, sans tenir compte de la casse. Une identité peut changer de pseudo à la connexion ; l'ancien est alors libéré.
- **Mot de passe** : un serveur protégé exige `password` ; absent, il répond `password_required` (F66) ; faux, `wrong_password`. Le serveur ne garde qu'un haché Argon2.
- **Limite par IP** : 5 échecs (`authentication_failed`, `wrong_password`, `malformed_message`, `auth_required`, `handshake_timeout`) en une minute bloquent l'adresse IP. `password_required` n'en est pas un : ne rien saisir n'est pas une tentative d'intrusion (F67). Chaque `auth` est compté comme un échec avant toute vérification, puis pardonné s'il réussit ou échoue pour une autre raison : des connexions parallèles ne permettent pas plus de 5 essais. Une adresse bloquée reçoit `too_many_attempts` (avec le délai en secondes) dès l'ouverture, avant `hello`, ou en réponse à `auth`.
- **Nombre maximum d'utilisateurs** : au-delà, `server_full`. La limite est relue à chaque connexion : un changement s'applique sans redémarrage, sans déconnecter personne.
- **Session unique** : une nouvelle connexion de la même identité remplace l'ancienne, qui reçoit `disconnected` avec `session_replaced`.
- **Admins** : le rôle vient de la liste des clés admins du serveur, dont le fichier de configuration est le miroir (`admins`). Une clé peut y être déclarée avant la première connexion de son identité, qui est alors admin dès son arrivée.
- **Bannissement** : vérifié par clé publique, avant même la création de l'utilisateur : une identité jamais vue peut être bannie.

### Messages

Client → serveur :

```json
{"request_id": 1, "type": "auth", "protocol_version": 2,
 "public_key": "3d40…660c", "nickname": "alice", "password": null,
 "signature": "9a1f…0b02"}
```

`password` peut être omis pour un serveur public.

Serveur → client :

```json
{"type": "hello", "protocol_version": 2, "server_name": "Chez nous",
 "access": "password_protected", "challenge": "5c0e…77aa"}

{"type": "welcome", "user_id": 7, "role": "member", "server": <ServerSnapshot>}
```

## Jeton admin du premier démarrage (F42)

Au premier démarrage, le serveur génère un jeton à usage unique et l'affiche dans ses logs (il le réaffiche à chaque démarrage tant qu'il n'a pas servi). Le premier utilisateur qui l'envoie devient admin ; le jeton est ensuite invalidé.

| Sens | Message | Champs |
| --- | --- | --- |
| C → S | `redeem_admin_token` | `token: AdminToken` |

Succès : `ack`, `role_changed` diffusé à tous (dont l'auteur), puis `view_refreshed` à l'auteur. Échec : `invalid_admin_token` (jeton faux ou déjà utilisé).

## Droits

Les droits sont vérifiés côté serveur, à un seul endroit (module `rights` du serveur), d'après le tableau des rôles de la spec :

| Action | Membre | Admin |
| --- | --- | --- |
| Rejoindre un canal, parler, écrire, lire l'historique | oui | oui |
| Voir et utiliser un canal réservé aux admins | non | oui |
| Modifier ses messages | oui | oui |
| Modifier le message d'un autre | non | non |
| Supprimer ses messages | oui | oui |
| Supprimer le message d'un autre | non | oui |
| Gérer canaux et catégories, régler le débit, l'historique et l'accès | non | oui |
| Expulser, bannir ou débannir | non | oui |
| Promouvoir ou rétrograder | non | oui |
| Changer le nom ou le mot de passe du serveur | non | oui |
| Lire, planifier et appliquer la configuration | non | oui |

Une action interdite reçoit `forbidden`. Une requête d'un membre sur un canal réservé reçoit `not_found` : le canal n'existe pas pour lui.

## Utilisateurs et serveur

Serveur → client, diffusés à tous les connectés :

| Message | Champs | Quand |
| --- | --- | --- |
| `user_connected` | `user: OnlineUser` | connexion d'un utilisateur ; peut concerner un utilisateur déjà connu (session remplacée) et met alors à jour ses informations |
| `user_disconnected` | `user_id` | déconnexion |
| `role_changed` | `user_id`, `role` | promotion, rétrogradation, jeton admin |
| `server_renamed` | `name` | après `set_server_name` |
| `server_access_changed` | `access` | après `set_server_password` |
| `default_bitrate_changed` | `bitrate` | le débit par défaut des nouveaux canaux vocaux a changé (remplace `default_bitrate` du `welcome`) |

Serveur → client, à une seule session :

| Message | Champs | Quand |
| --- | --- | --- |
| `view_refreshed` | `server: <ServerSnapshot>` | ce que la session a le droit de voir a changé : promotion, rétrogradation, jeton admin, canal réservé rendu à tous. Remplace l'état local du serveur, non-lus et présences compris |

## Catégories et canaux (F10, F11, F13)

Canaux à plat, rangés dans des catégories ou hors catégorie ; pas de sous-canaux. Toutes ces requêtes sont réservées aux admins.

| Message (C → S) | Champs | Effet |
| --- | --- | --- |
| `create_category` | `name` | catégorie ajoutée en dernière position |
| `rename_category` | `category_id`, `name` | |
| `move_category` | `category_id`, `position` | position bornée au nombre de catégories ; les autres se décalent |
| `delete_category` | `category_id` | ses canaux passent hors catégorie |
| `create_channel` | `category_id` (null = hors catégorie), `name`, `channel_type` | canal ajouté en dernière position ; un canal vocal prend le débit par défaut du serveur |
| `rename_channel` | `channel_id`, `name` | |
| `move_channel` | `channel_id`, `category_id`, `position` | déplacement éventuel vers une autre catégorie |
| `delete_channel` | `channel_id` | supprime aussi son historique ; les présents dans un canal vocal supprimé le quittent (`voice_left`) |
| `set_channel_bitrate` | `channel_id`, `bitrate` | canal vocal seulement (sinon `invalid_state`), F26 |
| `set_channel_history` | `channel_id`, `history` | historique complet ou depuis l'arrivée (F53, F57) |
| `set_channel_audience` | `channel_id`, `audience` | réserve le canal aux admins ou le rend à tous (F73) ; voir « Canal réservé aux admins » |

Après chaque changement, le serveur envoie à chaque session la disposition complète, sans les canaux qu'elle ne voit pas :

```json
{"type": "layout_changed", "categories": [<CategoryInfo>…], "channels": [<ChannelInfo>…]}
```

Identifiant inconnu : `not_found`.

## Vocal

Un utilisateur est dans au plus un canal vocal par serveur ; le client garantit qu'il n'y en a qu'un tous serveurs confondus (F07). Les participants d'un canal vocal sont visibles de tous, sans le rejoindre (F12).

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `join_voice` | `channel_id` | rejoint un canal vocal ; quitte le précédent sur ce serveur. Canal texte : `invalid_state` |
| C → S | `leave_voice` | | quitte le canal vocal courant |
| C → S | `sdp_offer` | `sdp` | ouvre la session WebRTC |
| S → C | `sdp_answer` | `sdp` | réponse du serveur |
| S → C | `sdp_offer` | `sdp` | renégociation à l'initiative du serveur (pistes ajoutées ou retirées) |
| C → S | `sdp_answer` | `sdp` | réponse du client à une renégociation |
| C → S, S → C | `ice_candidate` | `candidate` | candidat ICE (facultatif : le serveur annonce ses candidats dans le SDP) |
| S → C | `voice_track` | `user_id`, `mid` | la piste audio `mid` porte la voix de cet utilisateur (volume par utilisateur F24, tampon de gigue par locuteur) |
| C → S | `set_speaking` | `state` | début ou fin de parole détectée par le client (F25) |
| S → C | `voice_joined` | `user_id`, `channel_id` | diffusé à ceux qui voient le canal (F12) |
| S → C | `voice_left` | `user_id`, `channel_id` | diffusé à ceux qui voient le canal (F12) |
| S → C | `speaking_changed` | `user_id`, `channel_id`, `state` | diffusé à ceux qui voient le canal (F25) |

Séquence type :

1. `join_voice` → le serveur diffuse `voice_joined`.
2. Le client envoie `sdp_offer` (une piste audio Opus en envoi) → le serveur répond `sdp_answer`.
3. Le serveur ajoute une piste par autre participant : `sdp_offer` du serveur → `sdp_answer` du client, et un `voice_track` par piste.
4. Le serveur relaie l'audio Opus sans le décoder. Le client encode au débit du canal (`bitrate`) ; en V1, le serveur ne l'impose pas : il borne seulement la taille d'une trame (1275 octets, le maximum d'Opus) et la cadence (voir « Transport »).
5. `leave_voice` (ou déconnexion) → `voice_left` diffusé, session WebRTC fermée.

`sdp_offer`, `sdp_answer`, `ice_candidate` et `set_speaking` hors d'un canal vocal : `invalid_state`.

Précisions :

- Le serveur est ICE-lite et annonce un seul candidat hôte : l'adresse publique de sa configuration (`public_audio_address`, derrière un NAT ou dans Docker) si elle est donnée, sinon son adresse d'écoute, ou, s'il écoute sur toutes les interfaces, l'adresse par laquelle le client l'a joint en TCP.
- Une offre client ne contient que des m-lines audio (sinon `invalid_state`) ; un SDP illisible donne `malformed_message`.
- Les `voice_track` d'une renégociation précèdent l'`sdp_offer` qui ajoute leurs pistes. Une piste retirée peut voir son `mid` réutilisé : le dernier `voice_track` fait foi.
- Chaque `join_voice` (même vers le même canal) ferme la session WebRTC précédente : le client en ouvre une nouvelle par `sdp_offer`. Seule la connexion qui a rejoint le canal peut négocier ou signaler qu'elle parle (`invalid_state` sinon). Au plus 16 `ice_candidate` par session.
- `leave_voice` hors d'un canal vocal est accepté sans effet. La déconnexion, l'expulsion, le bannissement ou la suppression du canal font quitter le canal (`voice_left`).
- Quand le serveur ferme une session WebRTC (départ, nouveau `join_voice`), il envoie la fin DTLS (`close_notify`) : le client voit sa session se fermer aussitôt, sans attendre la perte d'ICE.

## Chat (F30–F35)

Canaux vocaux et texte ont chacun leur chat. Messages en texte brut, 2000 caractères maximum.

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `send_message` | `channel_id`, `body` | envoie un message |
| C → S | `edit_message` | `message_id`, `body` | modifie son message (F33) ; message d'un autre : `forbidden` |
| C → S | `delete_message` | `message_id` | supprime son message, ou n'importe lequel pour un admin (F33, F34) |
| C → S | `fetch_history` | `channel_id`, `before` (null = plus récents) | demande une page de 50 messages plus anciens que `before` (F32) |
| C → S | `mark_read` | `channel_id`, `message_id` | dernier message lu, pour les non-lus (F35) |
| S → C | `message_created` | `message: ChatMessage` | diffusé à ceux qui peuvent le lire, auteur compris (F35) |
| S → C | `message_edited` | `message: ChatMessage` | diffusé à ceux qui peuvent le lire ; `edited_at` renseigné |
| S → C | `message_deleted` | `channel_id`, `message_id` | diffusé à ceux qui pouvaient le lire |
| S → C | `history` | `channel_id`, `messages`, `state` | au plus 50 messages, du plus récent au plus ancien ; `state` = `more` s'il en reste |

Les identifiants de message croissent avec le temps : un client remonte l'historique en passant comme `before` l'identifiant du plus ancien message reçu. Les non-lus de chaque canal sont dans `welcome` (`unread`) ; ensuite le client les tient à jour avec `message_created` et `mark_read`.

### Historique « depuis l'arrivée » (F53–F56)

Chaque utilisateur a un plancher : le dernier message qui existait à sa création. Dans un canal en `since_join` :

- `fetch_history` ne rend que les messages au-dessus du plancher ; `state` vaut `complete` quand il est atteint ;
- `message_edited` et `message_deleted` d'un message sous le plancher ne lui sont pas envoyés ;
- `mark_read`, `edit_message` et `delete_message` sur un tel message répondent `not_found` (admin compris).

Dans tous les canaux, quel que soit le réglage, les messages sous le plancher ne comptent pas dans `unread`. Le plancher se mesure par identifiant de message, pas par date : les identifiants croissent toujours, une horloge peut reculer.

### Canal réservé aux admins (F73–F75)

Pour un membre, un canal en `audience: "admins"` n'existe pas :

- il est absent de `welcome`, `layout_changed` et `view_refreshed` (canaux, `voice_states`, `unread`), tout comme une catégorie qui ne contient que des canaux réservés (une catégorie vide reste visible) ;
- aucun événement de ce canal ne lui est envoyé : `message_created`, `message_edited`, `message_deleted`, `voice_joined`, `voice_left`, `speaking_changed` ;
- `fetch_history`, `send_message`, `edit_message`, `delete_message`, `mark_read` et `join_voice` y répondent `not_found`.

Changements à chaud :

- **Canal qui devient réservé** : chacun reçoit `layout_changed` (les membres sans le canal, ce qui efface aussi ses présences), puis les membres présents dans son vocal le quittent (`voice_left`, reçu par les seuls admins).
- **Canal rendu à tous** : `layout_changed`, puis `view_refreshed` aux membres, qui gagnent le canal avec ses non-lus et ses présences.
- **Promotion** (`set_role`, jeton admin) : `role_changed` diffusé, puis `view_refreshed` à la cible.
- **Rétrogradation** : `role_changed` diffusé ; la cible quitte un vocal réservé (`voice_left`, reçu par les seuls admins), puis reçoit `view_refreshed` sans les canaux réservés.

## Modération et administration (F40, F41, F90)

Réservé aux admins.

| Message (C → S) | Champs | Effet |
| --- | --- | --- |
| `kick` | `user_id` | la cible reçoit `disconnected` (`kicked`) puis est déconnectée ; elle peut revenir |
| `ban` | `user_id`, `duration: BanDuration` | bannit l'identité (pas l'IP) ; si elle est connectée, elle reçoit `disconnected` (`banned`) ; ses connexions suivantes reçoivent `banned` avec la date de fin |
| `unban` | `public_key: PublicKey` | lève le bannissement de cette identité, connue ou non ; elle peut revenir aussitôt. Clé non bannie : `not_found` |
| `set_role` | `user_id`, `role` | promotion ou rétrogradation : la clé de la cible entre dans les admins ou en sort ; `role_changed` diffusé, `view_refreshed` à la cible. Rétrograder le dernier admin : `invalid_state` |
| `set_server_name` | `name` | `server_renamed` diffusé |
| `set_server_password` | `password` (null = serveur public) | `server_access_changed` diffusé ; les sessions ouvertes restent connectées |

Serveur → client :

```json
{"type": "disconnected", "reason": {"kind": "banned", "expiry": {"kind": "permanent"}}}
```

Le serveur ferme la connexion juste après `disconnected`. À l'arrêt du serveur, chaque session reçoit `server_shutdown`.

`ban` vise un `user_id` ; bannir une identité jamais connectée se fait par la configuration.

## Configuration (F83, F84, F87–F89)

Tout l'état administrable du serveur (réglages, réseau, admins, bannissements, catégories et canaux) se lit et s'écrit en TOML, au format du fichier de configuration version 2. L'analyse, la différence et le plan sont faits par le serveur : un client (le MCP, le bot) envoie et reçoit du texte. Réservé aux admins (`forbidden` sinon).

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `get_config` | | demande la configuration courante |
| S → C | `config` | `toml: ConfigText`, `revision: ConfigRevision` | réponse à `get_config` : le fichier commenté ; sans ses commentaires s'il dépasse 32 Kio avec eux (F87) |
| C → S | `plan_config` | `toml`, `base_revision` | demande ce qu'appliquer ce TOML changerait, sans rien modifier |
| S → C | `config_plan` | `revision`, `changes: [<ConfigChange>…]` | réponse à `plan_config` ; `revision` est la révision courante (F88) |
| C → S | `apply_config` | `toml`, `base_revision`, `deletions: <DeletionPolicy>` | applique ce TOML, en entier ou pas du tout |
| S → C | `config_applied` | `revision`, `changes: [<ConfigChange>…]` | réponse à `apply_config` ; `revision` est la nouvelle révision (F89) |

Les réponses `config`, `config_plan` et `config_applied` vont au seul demandeur et précèdent l'`ack` de leur requête.

Règles :

- **Révision** : `base_revision` est la révision reçue dans `config`. Si l'état a changé depuis, `plan_config` et `apply_config` répondent `config_conflict` avec la révision courante, avant toute écriture.
- **TOML refusé** (`invalid_config`, avec la ligne quand elle est connue) : syntaxe, champ inconnu, valeur hors bornes, `config_version` absent ou différent de 2, champ `password`, identifiant inconnu ou en double, type d'un canal existant changé, dernier admin retiré, section `[network]` différente de celle du serveur (elle ne se change que dans le fichier sur le serveur, au redémarrage).
- **Suppressions** (F89) : avec `deletions: "refuse"`, un plan dont un changement est `delete` (canal et son historique, catégorie, admin, bannissement) répond `deletions_not_allowed` et rien n'est appliqué.
- **Absent = supprimé** (F83) : un canal ou une catégorie absent du TOML est supprimé ; un canal supprimé perd son historique. Un élément sans `id` est créé. Garder l'`id` et changer le nom renomme sans perte.
- **Sauvegarde** (F84) : avant une application qui supprime un canal ou une catégorie, le serveur copie la base (`VACUUM INTO`) dans `backups/` de son dossier de données, sous un nom horodaté, garde les 10 copies les plus récentes et l'indique dans ses logs.
- **Tout ou rien** : l'application se fait dans une seule transaction ; un échec n'écrit rien.
- **Effets** : les sessions reçoivent les événements habituels, filtrés comme d'ordinaire : `server_renamed`, `default_bitrate_changed`, `layout_changed` (et `voice_left` pour un canal vocal supprimé ou devenu réservé, `view_refreshed` pour un canal rendu à tous), `role_changed` puis `view_refreshed` pour une clé entrée dans les admins ou sortie, `disconnected` (`banned`) pour une identité bannie connectée. Le maximum d'utilisateurs s'applique aux connexions suivantes, sans déconnecter personne.

## Erreurs

```json
{"type": "error", "request_id": 12, "error": {"code": "forbidden"}}
```

`request_id` vaut `null` quand l'erreur ne répond à aucune requête identifiable (trame illisible, limite par IP).

| `code` | Champs | Sens |
| --- | --- | --- |
| `unsupported_version` | `server_version` | version de protocole différente |
| `malformed_message` | | JSON invalide, type inconnu, valeur hors bornes |
| `auth_required` | | message autre que `auth` avant l'authentification |
| `already_authenticated` | | `auth` reçu après `welcome` |
| `authentication_failed` | | signature ou clé publique invalide |
| `wrong_password` | | mot de passe faux |
| `password_required` | | serveur protégé, aucun mot de passe fourni (F66) ; ne compte pas dans la limite par IP |
| `nickname_taken` | | pseudo lié à une autre identité (F04) |
| `banned` | `expiry: BanExpiry` | identité bannie (F41) |
| `server_full` | | nombre maximum d'utilisateurs atteint |
| `too_many_attempts` | `retry_after_secs` | trop d'échecs depuis cette IP |
| `handshake_timeout` | | pas de réponse au défi dans les 10 s |
| `forbidden` | | action réservée aux admins |
| `not_found` | | canal, catégorie, message ou utilisateur inconnu, canal réservé pour un membre, message antérieur à l'arrivée en « depuis l'arrivée » |
| `invalid_state` | | action impossible dans l'état courant |
| `invalid_admin_token` | | jeton faux ou déjà utilisé (F42) |
| `invalid_config` | `line` (null si inconnue), `message` | TOML refusé, avec la raison en clair |
| `config_conflict` | `revision` | l'état a changé depuis `base_revision` ; `revision` est la révision courante |
| `deletions_not_allowed` | | le plan supprime quelque chose et `deletions` vaut `refuse` |
| `config_too_large` | | la configuration courante dépasse la taille de `ConfigText`, même sans commentaires |
| `internal` | | erreur interne du serveur (détails dans ses logs) |

Pendant l'authentification, toute erreur est suivie de la fermeture de la connexion. Après, une erreur ne ferme pas la session.

## État d'implémentation

Le protocole ci-dessus (version 2, V1.1) est entièrement implémenté par le serveur et par `client-core` : connexion, authentification et jeton admin, catégories et canaux, débit, historique et accès par canal, chat et non-lus, modération, débannissement et administration, configuration en TOML, vocal (présence, relais WebRTC, renégociation, `speaking_changed`), cadence par session. Le MCP et le bot passent par `client-core` et n'ajoutent aucun message.

Chaque requête, chaque message du serveur et chaque code d'erreur a un test d'intégration contre un vrai serveur (`crates/server/tests`, `crates/client-core`), avec deux exceptions : le serveur n'envoie jamais `ice_candidate` (il est ICE-lite et annonce son candidat dans le SDP), et `internal` ne se produit que sur une panne de la base. La table message → test est dans la recette V1.1 de [PLAN.md](PLAN.md).

Historique des versions :

- **V1.1, T7** : version 2, `HistoryMode` et `ChannelAudience`, `set_channel_history`, `set_channel_audience`, `view_refreshed`, `password_required`.
- **V1.1, T11** : `unban`, `default_bitrate_changed`, admins et bannissements par clé publique, dernier admin non rétrogradable, maximum d'utilisateurs relu à chaque connexion.
- **V1.1, T13** : `get_config`, `plan_config`, `apply_config`, leurs réponses (`config`, `config_plan`, `config_applied`) et leurs erreurs (`invalid_config`, `config_conflict`, `deletions_not_allowed`, `config_too_large`).

Limites connues de la V1 :

- `welcome` ne dit pas qui parle déjà : un client qui arrive ne voit un locuteur qu'à sa prochaine prise de parole.
- Un nouveau `ban` remplace le précédent.

Précisions de comportement (T2a) :

- **Non-lus** : ses propres messages ne comptent jamais ; `mark_read` vers un message plus ancien que le dernier lu est sans effet ; un message d'un autre canal donne `not_found`.
- **`kick`** : vise un utilisateur connecté ; hors ligne, `not_found`.
- **`kick` et `ban` de soi-même** : `invalid_state`.
- **`ban`** : une identité connue hors ligne peut être bannie ; un nouveau `ban` remplace le précédent.
- **`set_role` sur un utilisateur hors ligne** : rien n'est diffusé ; il reçoit son rôle dans `welcome`.

## Limites connues (V1.1)

Tous les changements de la V1.1 sont faits et décrits plus haut.

- Un admin reçoit les événements de tous les canaux : le bot ne lit qu'un canal parce qu'il jette lui-même le reste, pas parce que le serveur le lui cache.
- Le MCP et le bot sont des sessions ordinaires : chacun compte dans le nombre maximum d'utilisateurs et apparaît dans la liste des connectés.
- Chaque message du bot affiche « modifié », puisqu'il est édité au fil de la réponse.

## V1.2 — changements prévus

Rien de cette section n'est implémenté. Elle décrit ce que les tâches T23 et T25 de [PLAN.md](PLAN.md) ajouteront, pour les exigences F104 à F125 de [SPEC.md](SPEC.md). Chaque tâche met à jour les sections plus haut dans le même changement, puis retire ici ce qu'elle a fait.

La version du protocole passe à **3** : `ChannelKind`, `ChatMessage`, `VoiceState`, `UnreadCount` et `ServerSnapshot` changent de forme, et la signalisation WebRTC porte un champ de plus. Un client en version 2 reçoit `unsupported_version`.

Le push-to-talk (F99–F103), le lien d'invitation (F104–F107), la réduction de bruit (F126–F128) et l'autocomplétion (F113) ne changent rien au protocole : le lien est fabriqué par le client avec l'adresse et l'empreinte qu'il connaît.

### Types

| Type | JSON | Règle |
| --- | --- | --- |
| `MediaSession` | chaîne | `"voice"` (la session vocale actuelle) ou `"screen"` (partages émis et regardés) |
| `SharePolicy` | chaîne | `"everyone"` (par défaut), `"admins"` ou `"nobody"` (F119) |
| `ShareSource` | chaîne | `"screen"` ou `"window"` |
| `ShareAudio` | chaîne | `"with_audio"` ou `"silent"` (F122) |
| `ServerMute` | chaîne | `"muted"` ou `"unmuted"` (F108) |
| `ShareStopReason` | chaîne | `"stopped"`, `"left_voice"`, `"not_allowed"` ou `"stopped_by_admin"` (F124) |
| `VideoBitrate` | entier | débit maximal d'un partage en kbit/s, 1 000 à 20 000, 8 000 par défaut (F125) |

Types composés, nouveaux ou modifiés :

- **`ChannelKind`** : le canal vocal gagne le droit de partager, `{"type": "voice", "bitrate": 64, "share": "everyone"}`. Un canal texte ne peut pas le porter.
- **`VoiceState`** : `{"user_id", "channel_id", "server_mute": <ServerMute>}`.
- **`MentionSet`** : `{"kind": "users", "users": [<UserId>…]}` (0 à 50 utilisateurs, sans doublon) ou `{"kind": "everyone"}` (F112, F114).
- **`ChatMessage`** gagne `mentions: <MentionSet>`, calculé par le serveur.
- **`UnreadCount`** : `{"channel_id", "count", "mentions"}`. `mentions` compte les messages non lus qui mentionnent la session, `@tous` compris (F115, F116).
- **`ShareInfo`** : `{"user_id", "channel_id", "source": <ShareSource>, "audio": <ShareAudio>}`.
- **`ServerSnapshot`** gagne `shares: [<ShareInfo>…]` et `share_max_bitrate: <VideoBitrate>`. Comme le reste, il ne contient que ce que la session voit.

### Mentions (F112, F114–F116)

`send_message` et `edit_message` ne changent pas : le client envoie du texte brut, le serveur résout.

- Un `@` en début de message ou après un blanc, suivi d'un pseudo connu du serveur, mentionne cet utilisateur. La comparaison ignore la casse et retient le plus long pseudo qui correspond (un pseudo peut contenir des espaces).
- Seuls les utilisateurs qui peuvent lire le message sont retenus, d'après `rights` (canal réservé, plancher d'historique). L'auteur n'est jamais retenu.
- `@tous` donne `{"kind": "everyone"}` si l'auteur est admin. Pour un membre, il ne mentionne personne. `@tous` passe avant un utilisateur dont le pseudo serait « tous ».
- Une modification recalcule les mentions ; `message_edited` porte le nouveau `MentionSet`.
- `mark_read` fait baisser `mentions` comme `count`.

### Modération vocale (F108–F111)

Réservé aux admins (`forbidden` sinon).

| Sens | Message | Champs | Effet |
| --- | --- | --- | --- |
| C → S | `server_mute` | `user_id`, `state: ServerMute` | coupe ou rétablit le micro de cet utilisateur, connecté ou non, en vocal ou non. Conservé par clé publique |
| S → C | `server_mute_changed` | `user_id`, `state` | diffusé à tous les connectés, cible comprise |
| C → S | `move_voice` | `user_id`, `channel_id` | déplace un utilisateur en vocal vers un autre canal vocal. Cible hors vocal ou canal texte : `invalid_state` |
| S → C | `voice_moved` | `channel_id` | envoyé à la cible : sa session WebRTC est fermée, son client en rouvre une par `sdp_offer` |
| C → S | `remove_from_voice` | `user_id` | sort un utilisateur du vocal. Cible hors vocal : `invalid_state` |

Règles :

- **Coupure** : le serveur jette les trames audio de la session vocale d'un utilisateur coupé avant de les relayer, et ignore son `set_speaking` (`invalid_state`). Le son d'un partage n'est pas concerné : un admin arrête le partage à part. `voice_joined` gagne `server_mute`, pour qu'un utilisateur coupé hors vocal arrive avec son icône.
- **Déplacement** : `voice_left` puis `voice_joined` sont diffusés comme pour un départ et une arrivée, à ceux qui voient chaque canal. Un partage en cours de la cible s'arrête (`left_voice`).
- **Invité d'un canal réservé** (F110) : un membre déplacé dans un canal en `audience: "admins"` reçoit `view_refreshed` avec ce canal et ses présences, puis `voice_moved`. Tant qu'il y est, il reçoit ses `voice_joined`, `voice_left`, `speaking_changed` et ses partages ; les requêtes de chat y répondent `forbidden`, et aucun message de ce canal ne lui est envoyé. En le quittant, il reçoit `view_refreshed` sans le canal. `join_voice` vers ce canal lui répond toujours `not_found`.
- **Sortie** : la cible et ceux qui voient le canal reçoivent `voice_left`. Aucun message de plus : un `voice_left` à son propre sujet, sans `leave_voice` de sa part, existe déjà (canal supprimé).

### Partage d'écran (F117–F125)

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `set_channel_share` | `channel_id`, `share: SharePolicy` | droit de partager du canal (admin). Canal texte : `invalid_state` |
| C → S | `start_share` | `source`, `audio` | annonce un partage dans son canal vocal |
| C → S | `stop_share` | `user_id` | arrête son partage, ou celui d'un autre pour un admin |
| C → S | `watch_share` | `user_id` | regarde ce partage ; remplace celui qu'on regardait |
| C → S | `unwatch_share` | | ne regarde plus rien |
| S → C | `share_started` | `share: <ShareInfo>` | diffusé à ceux qui voient le canal |
| S → C | `share_stopped` | `user_id`, `channel_id`, `reason: <ShareStopReason>` | diffusé à ceux qui voient le canal |
| S → C | `share_bitrate_changed` | `max_bitrate: <VideoBitrate>` | le plafond de débit du serveur a changé |

`sdp_offer`, `sdp_answer` et `ice_candidate` gagnent un champ obligatoire `session: <MediaSession>`.

Séquence type :

1. Le partageur envoie `start_share` → `ack`, `share_started` diffusé.
2. Il ouvre la session `screen` par `sdp_offer` : une piste vidéo H.264 en envoi, et une piste Opus stéréo en envoi si `audio` vaut `with_audio`. Le serveur répond `sdp_answer`.
3. Un spectateur envoie `watch_share`. S'il n'a pas de session `screen`, il l'ouvre par `sdp_offer` avec une piste vidéo et une piste audio en réception seule.
4. Le serveur demande une image clé au partageur (au plus une toutes les 500 ms par partage) et relaie à partir de celle-ci.
5. Changer de partage (`watch_share` vers un autre) ne renégocie rien : le serveur change la source des deux pistes de réception et redemande une image clé.
6. `stop_share`, ou toute cause de F124 → `share_stopped` diffusé ; les spectateurs ne reçoivent plus rien sur leurs pistes.

Règles :

- **Session `screen`** : une seconde session WebRTC par participant, sur le même port UDP que la voix. Toutes ses offres viennent du client ; le serveur n'y lance aucune renégociation. Elle porte au plus 4 lignes `m=` (vidéo et audio en envoi, vidéo et audio en réception). Elle se ferme avec le dernier usage, et à tout départ du vocal.
- **Contenu accepté** : dans la session `screen`, H.264 sans images B et Opus seulement. Dans la session `voice`, toujours des lignes audio seulement. Sinon `invalid_state`.
- **Limites** : `start_share` hors vocal ou déjà en partage : `invalid_state`. Droit du canal refusé : `forbidden`. Déjà 3 partages dans le canal : `share_limit_reached`.
- **Regarder** : il faut être dans le canal vocal du partage (`invalid_state` sinon). Partage inconnu ou le sien : `not_found`. Le serveur n'envoie un partage qu'à ceux qui le regardent.
- **Débit** : le serveur ignore ce qui dépasse le plafond (`share_max_bitrate`), comme il borne la cadence audio. Le partageur règle son encodeur sous ce plafond et suit l'estimation de bande passante de sa session.
- **Changement de droit à chaud** : un canal qui passe à `admins` ou `nobody` arrête les partages qui ne sont plus autorisés (`not_allowed`), après `layout_changed`.
- **Canal réservé** : `share_started`, `share_stopped` et `shares` suivent le filtre des présences vocales.

Fichier de configuration : un canal vocal accepte `share = "everyone" | "admins" | "nobody"` (facultatif, `everyone` par défaut), et le fichier accepte `share_max_bitrate_kbps` (facultatif, 8 000 par défaut, appliqué à chaud). `config_version` reste à 2 : les deux champs sont facultatifs. Les coupures de micro ne sont pas dans le fichier.

### Erreurs

| `code` | Champs | Sens |
| --- | --- | --- |
| `share_limit_reached` | | le canal porte déjà 3 partages (F118) |

`forbidden` gagne deux cas : partager dans un canal qui ne le permet pas, et le chat d'un canal réservé pour un membre qui y est invité.

### Points à confirmer par le prototype de relais (T19)

- Des pistes de réception proposées par le client, dont le serveur change la source sans renégocier. Repli : pistes ajoutées par le serveur, avec un message `share_track { user_id, video_mid, audio_mid }` envoyé avant son `sdp_offer`, comme `voice_track`.
- Le mode de str0m pour la vidéo (par trames, comme l'audio). Repli : mode RTP dans la session `screen` seulement.
- La taille du SDP de la session `screen` : moins de 10 Kio attendus, la limite de 48 Kio de `SessionDescription` ne change pas.
