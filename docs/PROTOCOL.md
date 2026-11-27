# Disvoice — Protocole client/serveur (V1)

Ce document décrit tout ce qui circule entre un client et un serveur Disvoice. Le code de référence est le crate `crates/protocol` : toute évolution du protocole se fait dans ce crate et dans ce fichier, dans le même changement.

Version du protocole : **1** (`PROTOCOL_VERSION`).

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

Types composés :

- **`ChannelKind`** : `{"type": "text"}` ou `{"type": "voice", "bitrate": 64}`.
- **`BanDuration`** (F41) : `{"kind": "permanent"}` ou `{"kind": "temporary", "seconds": 3600}` (1 seconde à 10 ans).
- **`BanExpiry`** : `{"kind": "permanent"}` ou `{"kind": "until", "at": <Timestamp>}`.
- **`DisconnectReason`** : `{"kind": "kicked"}`, `{"kind": "banned", "expiry": <BanExpiry>}`, `{"kind": "session_replaced"}`, `{"kind": "server_shutdown"}`.
- **`CategoryInfo`** : `{"id", "name", "position"}`.
- **`ChannelInfo`** : `{"id", "category_id" (null = hors catégorie), "name", "kind": <ChannelKind>, "position"}`.
- **`OnlineUser`** : `{"user_id", "nickname", "role"}`.
- **`VoiceState`** : `{"user_id", "channel_id"}` (F12).
- **`UnreadCount`** : `{"channel_id", "count"}` (F35).
- **`ChatMessage`** : `{"id", "channel_id", "author_id", "author_nickname", "body", "created_at", "edited_at" (null = jamais modifié)}` (F31, F33).
- **`ServerSnapshot`** : `{"name", "access", "default_bitrate", "categories", "channels", "users", "voice_states", "unread"}`. Catégories triées par position ; canaux triés hors catégorie d'abord, puis par position de catégorie, puis par position.

## Connexion et authentification

Il n'y a pas de compte : l'utilisateur est identifié par une paire de clés Ed25519 générée par le client (F02). Un même utilisateur garde son identifiant, son rôle et son pseudo d'une connexion à l'autre tant qu'il garde sa clé (F03).

1. Le client ouvre le WebSocket TLS.
2. Le serveur envoie `hello` avec un défi aléatoire propre à la connexion.
3. Le client répond par `auth` : sa clé publique, son pseudo, le mot de passe serveur éventuel et la signature du défi. Le contenu signé est `"disvoice-auth-v1:"` (octets ASCII) suivi des 32 octets bruts du défi (`auth_payload`).
4. Le serveur vérifie, dans l'ordre : version de protocole, signature, mot de passe, pseudo (F04), bannissement (F41), nombre maximum d'utilisateurs. En cas de succès il répond `welcome`, sinon `error` puis ferme.

Avant `welcome`, seul `auth` est accepté (sinon `auth_required`). Le client a 10 secondes pour répondre au défi (sinon `handshake_timeout`).

Règles :

- **Pseudo (F04)** : refusé (`nickname_taken`) s'il est déjà lié à une autre identité, connectée ou non, sans tenir compte de la casse. Une identité peut changer de pseudo à la connexion ; l'ancien est alors libéré.
- **Mot de passe** : un serveur protégé exige `password` ; absent ou faux donne `wrong_password`. Le serveur ne garde qu'un haché Argon2.
- **Limite par IP** : 5 échecs (`authentication_failed`, `wrong_password`, `malformed_message`, `auth_required`, `handshake_timeout`) en une minute bloquent l'adresse IP. Chaque `auth` est compté comme un échec avant toute vérification, puis pardonné s'il réussit ou échoue pour une autre raison : des connexions parallèles ne permettent pas plus de 5 essais. Une adresse bloquée reçoit `too_many_attempts` (avec le délai en secondes) dès l'ouverture, avant `hello`, ou en réponse à `auth`.
- **Nombre maximum d'utilisateurs** : au-delà, `server_full`.
- **Session unique** : une nouvelle connexion de la même identité remplace l'ancienne, qui reçoit `disconnected` avec `session_replaced`.
- **Admins** : une clé listée dans `admins` du fichier de configuration est toujours admin. Les autres ont le rôle enregistré en base.

### Messages

Client → serveur :

```json
{"request_id": 1, "type": "auth", "protocol_version": 1,
 "public_key": "3d40…660c", "nickname": "alice", "password": null,
 "signature": "9a1f…0b02"}
```

`password` peut être omis pour un serveur public.

Serveur → client :

```json
{"type": "hello", "protocol_version": 1, "server_name": "Chez nous",
 "access": "password_protected", "challenge": "5c0e…77aa"}

{"type": "welcome", "user_id": 7, "role": "member", "server": <ServerSnapshot>}
```

## Jeton admin du premier démarrage (F42)

Au premier démarrage, le serveur génère un jeton à usage unique et l'affiche dans ses logs (il le réaffiche à chaque démarrage tant qu'il n'a pas servi). Le premier utilisateur qui l'envoie devient admin ; le jeton est ensuite invalidé.

| Sens | Message | Champs |
| --- | --- | --- |
| C → S | `redeem_admin_token` | `token: AdminToken` |

Succès : `ack`, et `role_changed` diffusé à tous (dont l'auteur). Échec : `invalid_admin_token` (jeton faux ou déjà utilisé).

## Droits

Les droits sont vérifiés côté serveur, à un seul endroit (module `rights` du serveur), d'après le tableau des rôles de la spec :

| Action | Membre | Admin |
| --- | --- | --- |
| Rejoindre un canal, parler, écrire, lire l'historique | oui | oui |
| Modifier ses messages | oui | oui |
| Modifier le message d'un autre | non | non |
| Supprimer ses messages | oui | oui |
| Supprimer le message d'un autre | non | oui |
| Gérer canaux et catégories, régler le débit | non | oui |
| Expulser ou bannir | non | oui |
| Promouvoir ou rétrograder | non | oui |
| Changer le nom ou le mot de passe du serveur | non | oui |

Une action interdite reçoit `forbidden`.

## Utilisateurs et serveur

Serveur → client, diffusés à tous les connectés :

| Message | Champs | Quand |
| --- | --- | --- |
| `user_connected` | `user: OnlineUser` | connexion d'un utilisateur ; peut concerner un utilisateur déjà connu (session remplacée) et met alors à jour ses informations |
| `user_disconnected` | `user_id` | déconnexion |
| `role_changed` | `user_id`, `role` | promotion, rétrogradation, jeton admin |
| `server_renamed` | `name` | après `set_server_name` |
| `server_access_changed` | `access` | après `set_server_password` |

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

Après chaque changement, le serveur diffuse à tous la disposition complète :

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
| S → C | `voice_joined` | `user_id`, `channel_id` | diffusé à tous (F12) |
| S → C | `voice_left` | `user_id`, `channel_id` | diffusé à tous (F12) |
| S → C | `speaking_changed` | `user_id`, `channel_id`, `state` | diffusé à tous (F25) |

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
| S → C | `message_created` | `message: ChatMessage` | diffusé à tous, auteur compris (F35) |
| S → C | `message_edited` | `message: ChatMessage` | diffusé à tous ; `edited_at` renseigné |
| S → C | `message_deleted` | `channel_id`, `message_id` | diffusé à tous |
| S → C | `history` | `channel_id`, `messages`, `state` | au plus 50 messages, du plus récent au plus ancien ; `state` = `more` s'il en reste |

Les identifiants de message croissent avec le temps : un client remonte l'historique en passant comme `before` l'identifiant du plus ancien message reçu. Les non-lus de chaque canal sont dans `welcome` (`unread`) ; ensuite le client les tient à jour avec `message_created` et `mark_read`.

## Modération et administration (F40, F41)

Réservé aux admins.

| Message (C → S) | Champs | Effet |
| --- | --- | --- |
| `kick` | `user_id` | la cible reçoit `disconnected` (`kicked`) puis est déconnectée ; elle peut revenir |
| `ban` | `user_id`, `duration: BanDuration` | bannit l'identité (pas l'IP) ; si elle est connectée, elle reçoit `disconnected` (`banned`) ; ses connexions suivantes reçoivent `banned` avec la date de fin |
| `set_role` | `user_id`, `role` | promotion ou rétrogradation ; `role_changed` diffusé. Un admin du fichier de configuration reste admin |
| `set_server_name` | `name` | `server_renamed` diffusé |
| `set_server_password` | `password` (null = serveur public) | `server_access_changed` diffusé ; les sessions ouvertes restent connectées |

Serveur → client :

```json
{"type": "disconnected", "reason": {"kind": "banned", "expiry": {"kind": "permanent"}}}
```

Le serveur ferme la connexion juste après `disconnected`. À l'arrêt du serveur, chaque session reçoit `server_shutdown`.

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
| `wrong_password` | | mot de passe absent ou faux |
| `nickname_taken` | | pseudo lié à une autre identité (F04) |
| `banned` | `expiry: BanExpiry` | identité bannie (F41) |
| `server_full` | | nombre maximum d'utilisateurs atteint |
| `too_many_attempts` | `retry_after_secs` | trop d'échecs depuis cette IP |
| `handshake_timeout` | | pas de réponse au défi dans les 10 s |
| `forbidden` | | action réservée aux admins |
| `not_found` | | canal, catégorie, message ou utilisateur inconnu |
| `invalid_state` | | action impossible dans l'état courant |
| `invalid_admin_token` | | jeton faux ou déjà utilisé (F42) |
| `internal` | | erreur interne du serveur (détails dans ses logs) |

Pendant l'authentification, toute erreur est suivie de la fermeture de la connexion. Après, une erreur ne ferme pas la session.

## État d'implémentation

Le protocole ci-dessus est complet pour la V1 et entièrement implémenté par le serveur et par `client-core` : connexion, authentification et jeton admin, catégories et canaux, débit par canal, chat et non-lus, modération et administration, vocal (présence, relais WebRTC, renégociation, `speaking_changed`), cadence par session. Chaque requête a au moins un test d'intégration contre un vrai serveur (`crates/server/tests`, `crates/client-core`).

Limites connues de la V1 :

- `welcome` ne dit pas qui parle déjà : un client qui arrive ne voit un locuteur qu'à sa prochaine prise de parole.
- Pas de message de débannissement ; un nouveau `ban` remplace le précédent.

Précisions de comportement (T2a) :

- **Non-lus** : ses propres messages ne comptent jamais ; `mark_read` vers un message plus ancien que le dernier lu est sans effet ; un message d'un autre canal donne `not_found`.
- **`kick`** : vise un utilisateur connecté ; hors ligne, `not_found`.
- **`kick` et `ban` de soi-même** : `invalid_state`.
- **`ban`** : une identité connue hors ligne peut être bannie ; un nouveau `ban` remplace le précédent.
- **`set_role` sur un admin du fichier de configuration** : le rôle demandé est enregistré, mais `role_changed` annonce le rôle effectif `admin`. Pour un utilisateur hors ligne, rien n'est diffusé ; il reçoit son rôle dans `welcome`.
