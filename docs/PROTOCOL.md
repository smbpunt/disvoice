# Disvoice — Protocole client/serveur

Ce document décrit tout ce qui circule entre un client et un serveur Disvoice. Le code de référence est le crate `crates/protocol` : toute évolution du protocole se fait dans ce crate et dans ce fichier, dans le même changement.

Version du protocole : **18** (`PROTOCOL_VERSION`, V1.17), la plus ancienne acceptée : **18** (`OLDEST_PROTOCOL_VERSION`). Règles d'une version à l'autre : « Compatibilité entre versions ». Ce que chaque version a apporté : « Versions du protocole ».

## Transport

- **Signalisation et chat** : un WebSocket sur TLS, sur le port TCP du serveur (7443 par défaut). URL `wss://hôte:port/` ; le chemin est ignoré, sauf `/music`, réservé au programme de musique (`COMPANION_PATH`, voir « Programme de musique »).
- **Audio** : WebRTC (Opus 48 kHz, trames de 20 ms) sur le port UDP du serveur (7444 par défaut). La négociation SDP passe par le WebSocket (voir « Vocal »). Chaque participant a jusqu'à deux sessions WebRTC sur ce même port : la session `voice` et la session `screen` des partages d'écran (voir « Partage d'écran »).
- **Fichiers** : en HTTPS sur ce même port TCP et la même connexion TLS, jamais dans le WebSocket (voir « Fichiers »). Aucun port n'est ajouté (F229).
- **TLS** : certificat auto-signé généré au premier démarrage du serveur. Le client ne vérifie pas d'autorité de certification : il épingle l'empreinte SHA-256 du certificat (64 caractères hexadécimaux, affichée dans les logs du serveur) à la première connexion et refuse toute connexion si elle change, comme SSH. Les signatures de la poignée de main TLS restent vérifiées.
- **Trames** : uniquement des trames texte contenant un objet JSON. Deux limites de taille, au-delà desquelles la connexion est fermée : ce qu'un client envoie fait 64 Kio au plus (`MAX_FRAME_BYTES`), et un client accepte 128 Kio (`MAX_STATE_FRAME_BYTES`). Seul l'état complet, `welcome` et `view_refreshed`, a le droit de dépasser 64 Kio ; les pages et les autres messages du serveur y tiennent. Une trame binaire ou illisible reçoit l'erreur `malformed_message`, et un `type` que le serveur ne connaît pas `unsupported_request`.
- **Cadence** (anti-inondation) : après `welcome`, une session peut envoyer 40 trames d'affilée, puis 10 par seconde. Au-delà, le serveur traite ses trames en retard, sans erreur ; chaque requête reçoit toujours sa réponse, et les diffusions destinées à cette session attendent pendant ce temps. Côté audio, le serveur relaie au plus 60 trames par seconde d'un participant (rafale de 50) et ignore le surplus.

## Format des trames

Chaque message est un objet JSON typé par son champ `type` (en `snake_case`). Les champs sont en `snake_case`.

Une trame client porte en plus un `request_id` (entier 32 bits choisi par le client) à côté de `type`. Le serveur le recopie dans l'erreur éventuelle, ce qui permet de relier un refus à sa requête :

```json
{"request_id": 12, "type": "join_voice", "channel_id": 4, "self_voice": "open"}
```

Après `welcome`, chaque requête reçoit exactement une réponse portant son `request_id` : `ack` si elle est acceptée, `error` sinon. Les événements qu'elle provoque (ex. `message_created`, qui revient aussi à l'auteur) sont diffusés à part et peuvent arriver avant ou après l'`ack`.

```json
{"type": "ack", "request_id": 12}
```

## Compatibilité entre versions

Depuis la version 18, un client, un bot, un MCP ou un programme de musique parle avec un serveur plus récent, et l'inverse, tant qu'aucun n'est sous le minimum de l'autre.

### Versions acceptées (F623)

- `PROTOCOL_VERSION` augmente à chaque changement du protocole, même quand il ne fait qu'ajouter. `OLDEST_PROTOCOL_VERSION` est la plus ancienne encore acceptée ; elle n'augmente qu'à une rupture.
- Une seule règle des deux côtés (`is_accepted_version`) : chacun refuse ce qui est **sous son minimum**, et jamais une version plus récente que la sienne. Le plus récent des deux sait ce que l'autre comprend ; c'est donc lui qui tranche.
- Le client lit la version du serveur dans `hello`. Trop ancienne : il ferme sans rien signer, et c'est le serveur qu'il faut mettre à jour. Le serveur lit celle du client dans `auth`. Trop ancienne : `unsupported_version`, et c'est le client qu'il faut mettre à jour.
- L'application, le bot et le MCP disent lequel des deux mettre à jour, et n'essaient plus de se connecter tout seuls. Un seul endroit le décide : `Outdated`, dans `client-core::servers`.
- Le programme de musique suit la même règle, avec son `hello`, son `auth` et le refus `unsupported_version`. Sa signature couvre la version qu'il annonce : le serveur la vérifie avec cette version, pas avec la sienne.
- Personne n'essaie de nouveau dans une version plus basse.

### Premières trames, figées

`hello`, `auth` et le refus `unsupported_version` se lisent entre **toutes** les versions à venir, rupture comprise : sans eux, aucun côté ne peut dire à l'autre de se mettre à jour. Leurs champs actuels gardent leur nom, leur forme et leurs bornes ; on peut seulement en ajouter, que l'autre côté ignore. Dans `auth`, un client n'écrit que des valeurs connues de la version lue dans `hello` (un statut ajouté plus tard, par exemple). Cela vaut aussi pour le programme de musique. Le test `the_first_frames_are_read_by_every_version` garde ces trames telles quelles.

### Ce que lit un client (F622)

Un client, et le programme de musique, lisent ce qu'envoie un serveur plus récent sans se déconnecter :

| Ce que le client ne connaît pas | Ce qu'il en fait |
| --- | --- |
| champ | ignoré |
| message (`type`) | ignoré, noté une fois au journal par connexion. Le programme de musique répond en plus `failed` (`internal`) à celui qui porte un `request_id` |
| message sur une chose inconnue : média d'une lecture, emoji d'une réaction, session WebRTC, genre d'une conversation ouverte ou d'un aperçu ajouté | ignoré et noté, comme un type inconnu |
| valeur : code d'erreur, raison, état, statut, couleur, durée, contenu d'un message ou d'une citation… | lue `Unknown`, sans ses champs |
| élément d'une liste : droit, protection, réglage d'action, lien, genre de canal ou de rôle, genre de conversation, lecture, réaction, version ou vue d'une vidéo | retiré de la liste |
| action dans `ChannelActions` | retirée : jamais permise |
| `access` des rôles | aucun droit |
| genre d'un fichier, format d'une image | fichier quelconque, à télécharger |
| format de l'image de fond, genre d'un aperçu porté par un message | comme s'il n'y en avait pas |
| définition inconnue, ou plus grande que les siennes, et cadence inconnue dans `video_limits` | la plus proche qu'il connaît, en dessous |

Un message d'un type connu mais **mal formé** (champ absent, mauvais type JSON, valeur hors bornes) ferme toujours la connexion. Un seul endroit fait la différence : `MessageReader`, dans `crates/protocol`.

Ce qui me concerne et que l'application ne connaît pas est dit quand même, avec un texte à part : message et citation, refus, déconnexion, sortie du vocal, partage ou webcam arrêtés, profil modifié. Le reste prend l'aspect ordinaire (un statut inconnu s'affiche « En ligne »).

### Ce que lit le serveur

Le serveur reste strict : un type ou une valeur inconnus d'un client sont refusés en entier et rien ne change. `Unknown` n'a pas de forme écrite : aucun côté ne peut l'envoyer. Seul un champ inconnu est ignoré. Le client refuse une requête qui porte `Unknown` avant l'envoi (`servers::reserved::sendable`) : écrite, elle couperait la connexion.

- **Requête d'un type inconnu** (F624) : `unsupported_request`. Le client est plus récent : il dit que ce serveur ne connaît pas cette action.
- **Requête connue mais illisible**, valeur inconnue comprise : `malformed_message`.
- Les deux portent le `request_id` dès qu'il se lit (un objet JSON, un entier de 0 à 2³²−1), `null` sinon, et laissent la session ouverte. Elles comptent comme les autres trames pour l'anti-inondation. Un seul endroit les distingue : `read_client_frame`, dans `crates/protocol`.
- **Avant `welcome`**, tout ce qui n'est pas un `auth` lisible reste `malformed_message` ou `auth_required`, avec son `request_id` s'il se lit : connexion fermée, tentative comptée.
- **Programme de musique** : il n'a pas de réponse d'erreur. Un message qu'il envoie et que le serveur ne lit pas ferme sa connexion ; il n'écrit donc que ce que connaît la version lue dans `hello`.

### Réglages changés en partie (F624)

`set_storage_limits`, `set_video_limits` (dans `limits`) et `set_link_preview_settings` changent un groupe de réglages. Un client plus ancien ne connaît pas tous les champs, et peut avoir lu une valeur inconnue rabattue sur une autre : il n'envoie que ce que l'utilisateur a changé, et rien s'il n'a rien changé.

- **Champ absent : inchangé.** `null` n'est pas une absence : c'est une valeur (« aucun quota »), refusée là où elle n'a pas de sens.
- Le serveur lit les réglages actuels et écrit dans le même travail de base : deux admins qui changent deux champs en même temps gardent leurs deux changements.
- Ce qui dépend d'un autre réglage se juge sur le résultat (quota total imposé par l'environnement). Une seule valeur refusée, et rien ne change.
- Une requête sans aucun champ, ou avec les valeurs déjà réglées, répond `ack`, n'écrit rien et n'annonce rien. Le droit est vérifié d'abord, comme pour les autres.
- Une requête qui ne porte qu'un réglage l'exige : sans `password`, `set_server_password` est `malformed_message`, et non « serveur public » ; de même `move_channel` sans `category_id`.
- Une **liste** est un seul réglage, remplacé en entier (domaines, liens du profil, rôles d'une action). Le client ne l'envoie que si l'utilisateur y a touché ; dans celle des rôles d'une action, il garde le numéro d'un rôle dont il ne connaît pas le genre.

### Faire évoluer le protocole

- **Ajout** : un message, un champ avec une valeur par défaut, ou une valeur d'une liste ci-dessus. `PROTOCOL_VERSION` augmente, `OLDEST_PROTOCOL_VERSION` ne bouge pas.
- **Valeurs fermées** : celles qui n'ont que deux états (`FeatureState`, `GifLibraryState`, `PinState`, `ServerMute`, `SpeechRight`, `ShareAudio`, `ChannelFormatting`, parole en cours, page complète ou non…), ainsi que `BanExpiry`, `SettingsScope` et le média d'une note de lecture. Une valeur de plus y serait mal formée pour un ancien client : on ajoute un champ, un type ou un genre de message à côté.
- **Genre de canal ou de conversation** : le client retire le canal ou la conversation de ses listes, mais ne reconnaît pas ce qui s'y passe ensuite (messages, non-lus, `conversation_updated`, qui ne dit pas le genre). Un serveur qui ajoute un genre n'envoie donc rien de ces lieux à un client plus ancien, dont il connaît la version par `auth`.
- **Réglage de plus dans un groupe** : un champ de plus dans `…Edit`, absent par défaut ; les anciens clients ne l'écrasent pas.
- **Élément de liste de plus** (site d'un lien du profil, par exemple) : l'ancien client l'a retiré à la lecture et renvoie la liste sans lui. Le serveur qui l'ajoute garde donc, à l'écriture, les éléments que la version de ce client ne connaît pas.
- **Bornes** : une longueur, un nombre ou une taille de liste au-dessus du maximum connu reste mal formé. Un serveur qui relève un maximum ne l'envoie pas à un client plus ancien, dont il connaît la version par `auth` ; sinon, c'est une rupture.
- **Version de l'autre côté** : rien n'en dépend encore, la session ne la garde donc pas après `auth`. Le premier message à retenir l'ajoute à la session ouverte (`net::handshake::Authenticated`, et `OnlineSession` si le tri dépend du lieu), et au programme accepté (`music::handle::Program`).
- **Fonction absente d'un serveur plus ancien** : aucune n'existe encore. La première ajoute au client un seul endroit, `ServerState` (`client-core::state`), qui garde la version lue dans `hello` et répond si une fonction existe sur ce serveur ; l'interface, le bot et le MCP l'interrogent, et ne comparent jamais une version eux-mêmes. L'interface ne propose pas la fonction, ou explique que le serveur doit être mis à jour. `unsupported_request` reste le filet pour ce qui passerait quand même.
- **Rupture** : retirer ou renommer un message ou un champ, en changer le sens, rendre un champ obligatoire. `OLDEST_PROTOCOL_VERSION` augmente.
- **Programme de musique** : ses règles propres sont dans « Programme de musique », « D'une version à l'autre ».
- **Exemples figés** (F626) : chaque message, chaque valeur et chaque champ facultatif a son exemple dans `crates/protocol/tests/frozen_messages/catalog/`, et chaque stable garde les siens dans `crates/protocol/tests/frozen/`. Un ajout y ajoute le sien, et le test échoue sans lui ; une rupture fait échouer la relecture des anciens. Quand les figer : « Publier », dans `docs/WORKFLOW.md`.

## Types partagés

Toutes les valeurs sont validées à la désérialisation, côté client comme côté serveur. Une valeur hors bornes rend la trame entière invalide : `malformed_message` du serveur, connexion fermée par le client. Une valeur inconnue dans ce qu'envoie le serveur suit « Compatibilité entre versions ».

| Type | JSON | Règle |
| --- | --- | --- |
| `UserId`, `ChannelId`, `CategoryId`, `MessageId` | entier | strictement positif, attribué par le serveur |
| `RequestId` | entier | 0 à 2³²−1, choisi par le client |
| `Nickname` | chaîne | 2 à 32 caractères, une ligne, sans espace au début ni à la fin ; unicité sans tenir compte de la casse |
| `MessageBody` | chaîne | 1 à 2000 caractères (F30), texte tel qu'écrit, signes de mise en forme compris ; sauts de ligne et tabulations autorisés, autres caractères de contrôle interdits, pas uniquement des blancs. La mise en forme (F190, F191), les liens (F201) et les emojis ne sont pas des champs du protocole : ils se lisent dans le texte, par les fonctions de `crates/text`. Le serveur ne modifie jamais un texte |
| `ServerName`, `CategoryName`, `ChannelName` | chaîne | 1 à 64 caractères, une ligne, sans espace au début ni à la fin |
| `ServerPassword` | chaîne | 1 à 128 caractères, une ligne ; transmis en clair dans le TLS |
| `SessionDescription` | chaîne | SDP, 1 à 49 152 caractères (48 Kio : une ligne par autre membre du canal et une pour la musique, jusqu'à 50 participants) |
| `IceCandidateLine` | chaîne | 1 à 1024 caractères, une ligne |
| `MediaId` | chaîne | `mid` WebRTC, 1 à 32 caractères |
| `PublicKey` | chaîne | clé publique Ed25519, 64 caractères hexadécimaux minuscules |
| `Signature` | chaîne | signature Ed25519, 128 caractères hexadécimaux |
| `Challenge` | chaîne | 32 octets aléatoires, 64 caractères hexadécimaux |
| `AdminToken` | chaîne | 16 octets, 32 caractères hexadécimaux |
| `Bitrate` | entier | débit audio en kbit/s, 32 à 128, 64 par défaut (F26) |
| `Position` | entier | rang d'affichage parmi les voisins, 0 = premier |
| `Timestamp` | entier | millisecondes UTC depuis l'époque Unix |
| `RoleId` | entier | numéro d'un rôle, au moins 1 |
| `RoleName` | chaîne | 1 à 32 caractères, une ligne ; unique sur le serveur, sans tenir compte de la casse (F592) |
| `RoleColor` | chaîne | `"white"`, `"blue"`, `"green"`, `"purple"`, `"pink"`, `"orange"`, `"turquoise"`, `"yellow"` ou `"gray"` |
| `RoleKind` | chaîne | `"admin"`, `"visitor"`, `"everyone"` (les trois rôles d'office, F593) ou `"custom"` |
| `ServerRight` | chaîne | `"manage_channels"`, `"moderate_messages"`, `"moderate_voice"`, `"manage_members"`, `"give_roles"`, `"manage_gifs"` ou `"see_members"` (F598) |
| `RightState` | chaîne | `"given"` ou `"not_given"` : le rôle donne ce droit par lui-même, ou non |
| `Protection` | chaîne | `"admin"`, `"manage_members"` ou `"give_roles"` : ce qui protège un membre de qui n'est pas admin (F594, F598) |
| `ServerAccess` | chaîne | `"public"` ou `"password_protected"` |
| `ChannelType` | chaîne | `"voice"` ou `"text"` (F11) |
| `SpeakingState` | chaîne | `"speaking"` ou `"silent"` (F25) |
| `HistoryState` | chaîne | `"more"` (il reste des messages de ce côté de la page) ou `"complete"` |
| `HistoryMode` | chaîne | `"full"` (historique complet) ou `"since_join"` (depuis l'arrivée, par défaut) (F53) |
| `ChannelAction` | chaîne | ce qu'on fait dans un canal (F604) : `"view"` (voir et rejoindre), `"write"`, `"react"`, `"send_files"`, `"mention_everyone"`, puis, dans un canal vocal seulement, `"speak"`, `"share"`, `"webcam"`, `"launch"` (lancer musique et vidéos) et `"control"` (contrôler celles des autres) |
| `ChannelActions` | entier | actions permises, 0 à 1 023 : la somme de 2^n pour chacune, n étant son rang dans la liste de `ChannelAction` (`view` vaut 1, `write` 2, `control` 512). Un client retire les actions qu'il ne connaît pas |
| `OwnSettings` | entier | nombre de réglages qui ont une valeur propre (F611) : 0 à 15 dans cette version ; une version plus récente peut en compter plus |
| `RoleIds` | liste | numéros de rôles sans doublon, 50 au plus |
| `ConfigText` | chaîne | configuration TOML, 1 à 32 768 octets, sans caractère de contrôle autre que saut de ligne, retour chariot et tabulation (elle tient dans une trame, échappement JSON compris) |
| `ImpactId` | chaîne | SHA-256 de ce qu'une demande ferait, 64 caractères hexadécimaux (F596, F609, F614) |
| `ConfigRevision` | chaîne | SHA-256 de l'état configurable, 64 caractères hexadécimaux |
| `ChangeAction` | chaîne | `"create"`, `"modify"`, `"delete"`, `"restart"` (appliqué au redémarrage) ou `"expose"` (un canal que le plan montre à plus de rôles : une conséquence des autres changements, pas un changement de plus) |
| `DeletionPolicy` | chaîne | `"refuse"` ou `"allow"` (F89) |
| `MediaSession` | chaîne | `"voice"` (session vocale) ou `"screen"` (partages émis et regardés) |
| `ServerMute` | chaîne | `"muted"` ou `"unmuted"` : micro coupé ou non par un modérateur (F108) |
| `SelfVoice` | chaîne | `"open"`, `"muted"` ou `"deafened"` : micro et casque choisis par l'utilisateur (F140). `deafened` vaut micro et casque coupés : l'état « casque coupé, micro ouvert » n'existe pas |
| `SpeechRight` | chaîne | `"allowed"` ou `"listen_only"` : sa voix est relayée dans ce canal, ou on y écoute seulement, faute de « Parler » (F605). À part de `ServerMute` : retrouver l'un ne rend pas l'autre |
| `VoiceJoinReason` | chaîne | `"joined"` (`join_voice`) ou `"moved"` (déplacé par un modérateur, `move_voice`) (F136) |
| `VoiceLeaveReason` | chaîne | `"left"` (`leave_voice` ou `join_voice` ailleurs), `"moved"` (déplacé par un modérateur), `"removed"` (`remove_from_voice`), `"kicked"`, `"banned"` (expulsé ou banni du serveur), `"restricted"` (canal qu'on ne voit plus, par sa liste ou par ses rôles, ou invité qui perd l'accès), `"disconnected"` (connexion fermée, perdue ou remplacée) ou `"deleted"` (canal supprimé) (F136) |
| `ShareSource` | chaîne | `"screen"` ou `"window"` |
| `ShareAudio` | chaîne | `"with_audio"` ou `"silent"` (F122) |
| `ShareStopReason` | chaîne | `"stopped"`, `"left_voice"`, `"not_allowed"`, `"stopped_by_admin"` (F124) ou `"source_closed"` (la fenêtre partagée s'est fermée, F555) |
| `ShareEnd` | chaîne | ce que dit un partageur qui arrête : `"requested"` ou `"source_closed"` (F555) |
| `VideoBitrate` | entier | débit maximal d'un partage en kbit/s, 1 000 à 20 000, 8 000 par défaut (F125) |
| `VideoKind` | chaîne | `"share"` (partage) ou `"webcam"` |
| `VideoVersion` | chaîne | `"full"` (version pleine, la qualité choisie par celui qui envoie) ou `"light"` (version légère, envoyée en plus) (F468) |
| `VideoDefinition` | chaîne | `"p480"` (854×480), `"p720"` (1280×720), `"p1080"` (1920×1080) ou `"p1440"` (2560×1440) : une boîte où l'image tient, proportions gardées |
| `ShareDefinition` | chaîne | `VideoDefinition` de `"p720"` à `"p1440"` (F472) |
| `WebcamDefinition` | chaîne | `VideoDefinition` de `"p480"` à `"p1080"` (F471, F473) |
| `FrameRate` | entier | `30` ou `60` images par seconde (F472) |
| `WebcamBitrate` | entier | débit maximal d'une webcam en kbit/s, 500 à 6 000, 3 000 par défaut (F473) |
| `WebcamsPerChannel` | entier | nombre maximal de webcams par canal, 1 à 16, 8 par défaut (F470) |
| `VideoSlot` | entier | emplacement de réception d'un spectateur, 0 à 18 : 0 à 2 avec son, pour les partages ; 3 à 18 sans son, pour les webcams |
| `ViewMark` | entier | numéro de vue, 0 à 255, choisi par le spectateur (« Vidéos ») |
| `ViewVersion` | chaîne | `"full"`, `"light"` ou `"paused"` (rien n'est reçu, la vidéo reste parmi celles qu'on regarde, F465) |
| `ViewAudio` | chaîne | `"on"` ou `"off"` : son de la vue reçu ou non |
| `PriorityAttenuation` | entier | atténuation de la parole prioritaire en pour cent : 0 à 100, multiple de 10, 70 par défaut (F437). À 70, les autres sont entendus à 30 % de leur niveau. Toute autre valeur rend la trame invalide |
| `PriorityState` | chaîne | `"priority"` ou `"normal"` : parole prioritaire en cours ou non (F429) |
| `ChannelFormatting` | chaîne | `"enabled"` (par défaut) ou `"disabled"` : mise en forme du chat (F199) |
| `Emoji` | chaîne | un emoji de la table Unicode de `crates/protocol` (crate `emojis`), dans la forme exacte de la table (forme « pleinement qualifiée », avec U+FE0F quand la table l'a), et rien d'autre : une autre écriture du même emoji rend la trame invalide (F205). La table fait partie de la version 5 : la version de la crate est épinglée exactement (`=0.9.1`), et en changer demande une nouvelle version du protocole. Chaque teinte de peau est un emoji à part. Deux `Emoji` sont le même emoji s'ils sont la même chaîne |
| `SearchQuery` | chaîne | 1 à 100 caractères, une ligne, pas uniquement des blancs (F221) |
| `PinState` | chaîne | `"pinned"` ou `"unpinned"` (F219) |
| `OwnReaction` | chaîne | `"reacted"` ou `"none"` : le demandeur a-t-il mis cet emoji (F206) |
| `ReactionChange` | chaîne | `"added"` ou `"removed"` |
| `ReactionCount` | entier | 0 à 2³²−1 : nombre de personnes sous un emoji. 0 ne se voit que dans `reaction_changed` (la pastille disparaît) et dans `reactors.total` |
| `FileId`, `UploadId` | entier | strictement positif, attribué par le serveur |
| `FileToken` | chaîne | 32 octets aléatoires, 43 caractères base64url sans remplissage ; propre à la session WebSocket (F230) |
| `FileName` | chaîne | 1 à 255 caractères, une ligne, sans `/`, `\`, ni caractère de contrôle, sans espace au début ni à la fin, différent de `.` et `..`. Les séparateurs de ligne (U+2028, U+2029) et les contrôles bidirectionnels (U+202A à U+202E, U+2066 à U+2069) sont aussi refusés : ils permettent un nom trompeur |
| `FileSize` | entier | taille en octets, 1 à 1 073 741 824 (1 Gio) |
| `MaxFileSize` | entier | taille maximale d'un fichier en octets, 1 048 576 (1 Mio) à 1 073 741 824 (1 Gio) (F259) |
| `QuotaBytes` | entier | quota en octets, au moins 1 ; « aucun quota » s'écrit `null`, jamais 0 |
| `ThumbnailSize` | entier | taille en octets, 1 à 262 144 (256 Kio) |
| `PixelSize` | entier | 1 à 32 767 |
| `ImageFormat` | chaîne | `"png"`, `"jpeg"`, `"webp"` ou `"gif"` (F239) |
| `Retention` | chaîne | `"forever"` (par défaut), `"days_7"`, `"days_30"`, `"days_90"` ou `"days_365"` (F258) |
| `GifLibraryState` | chaîne | `"enabled"` (par défaut) ou `"disabled"` (F252) |
| `GifId` | chaîne | identifiant opaque d'un GIF proposé, 1 à 128 caractères parmi `A-Z a-z 0-9 _ -`, propre à sa source ; jamais un `FileId` (F254) |
| `GifCursor` | chaîne | curseur opaque de pagination, 1 à 256 caractères parmi `A-Z a-z 0-9 _ -` |
| `GifName` | chaîne | 1 à 64 caractères, une ligne, sans espace au début ni à la fin |
| `QuotaScope` | chaîne | `"server"` ou `"member"` (F259) |
| `Days` | entier | 1 à 3 650 |
| `Percent` | entier | 0 à 100 |
| `AlertPercent` | entier | seuil de l'alerte de stockage, 1 à 100 ; 80 par défaut (F267) |
| `QuotaSource` | chaîne | `"settings"` (réglé par les admins) ou `"environment"` (fixé par la variable d'environnement `DISVOICE_TOTAL_QUOTA_MB` du serveur, F271) |
| `Status` | chaîne | `"online"`, `"away"`, `"do_not_disturb"` ou `"invisible"` (F284). Une session ne lit `"invisible"` que sur elle-même |
| `Tagline` | chaîne | accroche, 1 à 100 caractères, une ligne, sans espace au début ni à la fin, sans caractère de contrôle ; séparateurs de ligne (U+2028, U+2029) et contrôles bidirectionnels (U+202A à U+202E, U+2066 à U+2069) refusés, comme dans `FileName`. « Pas d'accroche » s'écrit `null` (F293) |
| `LinkSite` | chaîne | `"github"`, `"gitlab"`, `"twitch"`, `"youtube"`, `"x"`, `"bluesky"`, `"instagram"`, `"tiktok"`, `"steam"`, `"reddit"` ou `"linkedin"` (F294) |
| `LinkHandle` | chaîne | identifiant sur le site, 1 à 64 caractères parmi `A-Z a-z 0-9 . _ -`, qui ne commence ni ne finit par un point |
| `AvatarId` | chaîne | identifiant opaque d'une photo de profil, 1 à 128 caractères parmi `A-Z a-z 0-9 _ -` ; il change à chaque nouvelle photo et n'est jamais un `FileId` |
| `AvatarSize` | entier | taille d'une photo en octets, 1 à 262 144 (256 Kio) (F298) |
| `MemberCount` | entier | 0 à 2³²−1 : nombre de membres du serveur (F314) ou de messages d'un membre (F307) |
| `FeatureState` | chaîne | `"enabled"` (par défaut) ou `"disabled"` : partie du profil (F312), messages privés, groupes, photo du serveur (F340, F366) ou aperçus de liens (F399) activés par le serveur |
| `ProfileModeration` | chaîne | `"nickname_changed"`, `"tagline_cleared"`, `"link_removed"` ou `"avatar_removed"` : ce qu'un admin vient de faire à mon profil (F283, F296, F302) |
| `ConversationKind` | chaîne | `"direct"` (message privé à deux) ou `"group"` (F315) |
| `ConversationName` | chaîne | nom d'un groupe, 1 à 64 caractères, une ligne, sans espace au début ni à la fin, mêmes caractères refusés que `Tagline`. « Sans nom » s'écrit `null` (F318) |
| `ConversationState` | chaîne | `"open"`, `"read_only"` (message privé à deux dont l'autre membre est banni, F332) ou `"refused"` (message privé à deux dont l'autre membre refuse les messages privés, pour une session qui n'est pas admin, F339) ; `read_only` l'emporte sur `refused` |
| `DirectPolicy` | chaîne | `"everyone"` (par défaut) ou `"nobody"` : le membre refuse les messages privés, conversations à deux déjà ouvertes comprises (F339) |
| `DirectAvailability` | chaîne | `"available"`, `"refused"` (le membre refuse les messages privés et le demandeur n'est pas admin, qu'ils aient déjà échangé ou non) ou `"banned"` : ce que le demandeur peut faire depuis une fiche (F339, F378). Un blocage ne s'y lit jamais |
| `MemberQuery` | chaîne | recherche d'un membre, 1 à 32 caractères, une ligne, pas uniquement des blancs (F321) |
| `OfflineCursor` | objet | `{"last_seen": <Timestamp> \| null, "user_id"}` : le dernier membre d'une page de `offline_members`, pour demander la suivante |
| `BanCursor` | objet | `{"banned_at": <Timestamp>, "public_key"}` : le dernier bannissement d'une page de `bans` |
| `ConversationCursor` | objet | `{"activity_at": <Timestamp>, "channel_id"}` : la dernière conversation d'une page, pour demander la suivante |
| `PreviewTitle`, `PreviewDescription`, `PreviewLabel` | chaîne | texte d'un aperçu de lien, lu dans une page (F415, F416) : titre 1 à 150 caractères, description 1 à 300, nom du site ou de la chaîne 1 à 64. Aucun caractère de contrôle, aucun caractère de format d'Unicode (catégorie Cf : contrôles du sens d'écriture, U+200B à U+200F, U+2060, U+FEFF, étiquettes U+E0000 à U+E007F…), ni U+2028 ou U+2029 ; l'espace U+0020 est le seul blanc, jamais deux de suite ni au bord ; pas plus de 4 marques combinantes (catégories Mn, Mc, Me) de suite. Le type refuse, il ne nettoie pas : le serveur nettoie le texte d'une page avant de le construire |
| `PreviewUrl` | chaîne | un lien tel qu'écrit dans le message (F201) : `http://` ou `https://` (casse ASCII ignorée) suivi d'au moins un caractère, sans blanc ni caractère de contrôle, 1 à 2 000 caractères |
| `PreviewAddress` | chaîne | forme normalisée d'un lien (F417) : ASCII imprimable seulement (`!` à `~` : ni blanc, ni contrôle, ni caractère invisible ou de sens d'écriture), commence par `http://` ou `https://` en minuscules suivi d'au moins un caractère, 1 à 4 096 caractères, sans `@` avant le premier `/`, `?` ou `#` (aucun nom d'utilisateur). Hôte en ASCII, caractères spéciaux encodés en `%` |
| `PreviewHost` | chaîne | hôte d'un lien (F418), en minuscules ASCII, 1 à 253 caractères : nom d'hôte (parties de 1 à 63 caractères parmi `a-z 0-9 _ -`, ni vide, ni commençant ou finissant par `-`, sans point final ; une dernière partie toute en chiffres en fait une adresse IPv4, qui doit être valide), adresse IPv4, ou adresse IPv6 entre crochets (`[2001:db8::1]`). Un nom accentué s'écrit sous sa forme `xn--` |
| `PreviewDomain` | chaîne | domaine d'une liste des aperçus (F398) : un nom d'hôte de `PreviewHost` en au moins deux parties, jamais une adresse IP ; sans schéma, chemin ni port. Vaut pour lui-même et ses sous-domaines |
| `PreviewPictureId` | chaîne | identifiant opaque d'une image d'aperçu, 1 à 64 caractères parmi `A-Z a-z 0-9 _ -`, tiré au hasard par le serveur ; jamais un `FileId` (F388) |
| `PreviewPixels` | entier | côté d'une image d'aperçu, 1 à 1 600 pixels (F388) |
| `ThemeId` | chaîne | identifiant du thème du serveur, 16 octets tirés au hasard par le serveur, 32 caractères hexadécimaux, écrits en minuscules ; neuf à chaque import, même du même thème |
| `ThemeValues` | chaîne | les valeurs d'un thème : son fichier TOML tel qu'écrit, 1 à 16 384 octets (16 Kio, F499 ; des octets UTF-8, pas des caractères), sans caractère de contrôle autre que saut de ligne, retour chariot et tabulation (il tient dans une trame, échappement JSON compris). Le protocole ne lit pas ce texte : `crates/theme` dit s'il est un thème, chez l'admin, sur le serveur et chez chaque membre (F507) |
| `BackgroundSize` | entier | taille d'une image de fond en octets, 1 à 1 048 576 (1 Mio) (F502) |
| `BackgroundPixels` | entier | côté d'une image de fond, 1 à 2 560 pixels (F502) ; largeur × hauteur ne dépasse pas 3 686 400 pixels, la surface d'un 2 560 × 1 440 |
| `VideoId` | chaîne | identifiant d'une vidéo YouTube, exactement 11 caractères parmi `A-Z a-z 0-9 _ -` (F515). Il peut commencer par `-` : une ligne de commande ne le reçoit que dans une adresse, jamais seul |
| `PlaylistId` | chaîne | identifiant d'une playlist YouTube, 1 à 64 caractères parmi `A-Z a-z 0-9 _ -`. Un « mix » (`RD…`), sans fin et propre à chaque personne, est refusé |
| `PlaybackEntryId` | entier | strictement positif : un élément d'une file, celui en cours compris. Jamais réutilisé tant que le serveur tourne |
| `PlaybackMedia` | chaîne | `"music"` (le son seul, envoyé par le serveur) ou `"video"` (le lecteur officiel, dans chaque client) |
| `PlaybackSpeed` | chaîne | `"1"` (par défaut), `"1.25"`, `"1.5"` ou `"2"` ; toujours `"1"` pour une musique (F523) |
| `PlaybackPosition` | entier | position dans un élément en millisecondes, 0 à 43 200 000 (12 h) ; elle peut dépasser la durée (F523) |
| `PlaybackDuration` | entier | durée d'un élément en millisecondes, 1 à 43 200 000 (12 h) (F519) |
| `PlaybackState` | chaîne | `"waiting"` (vidéo que personne ne regarde, ou musique dont le programme est perdu), `"loading"` (un lecteur est ouvert, ou la musique se charge), `"paused"` ou `"playing"` |
| `PlaybackCount` | entier | nombre d'éléments ajoutés ou retirés, 1 à 200 |
| `QueuePlace` | entier | place d'un nouvel élément dans sa file, 0 à 199 : 0, il est en cours ; 1, le prochain (F519) |
| `PlaybackSearch` | chaîne | titre cherché sur YouTube, 1 à 100 caractères, une ligne, sans espace au début ni à la fin, mêmes caractères refusés que `Tagline` (F517) |
| `RetryDelay` | entier | temps restant avant que YouTube puisse être redemandé, en millisecondes, 1 à 1 800 000 (30 minutes), au moment où le message part (F564) |
| `PlaybackOutcome` | chaîne | `"launched"` (son tour est venu), `"blocked"` (YouTube refuse de la lire), `"live"` (un direct) ou `"failed"` (musique impossible à obtenir) : ce qu'est devenu un élément (F539) |
| `PlaybackFailure` | objet | raison d'un échec de lancement ou de recherche, voir « Musique et vidéos » |
| `PlaybackStopReason` | chaîne | `"music_lost"` : le programme de musique est absent depuis dix minutes (F549) |
| `BackgroundFormat` | chaîne | `"png"` ou `"jpeg"` : ce que le client de l'admin prépare, quel que soit le format d'origine |

Types composés :

- **`ChannelKind`** : `{"type": "text"}` ou `{"type": "voice", "bitrate": 64}`, le débit qui s'y applique.
- **`BanDuration`** (F41) : `{"kind": "permanent"}` ou `{"kind": "temporary", "seconds": 3600}` (1 seconde à 10 ans).
- **`BanExpiry`** : `{"kind": "permanent"}` ou `{"kind": "until", "at": <Timestamp>}`.
- **`DisconnectReason`** : `{"kind": "kicked"}`, `{"kind": "banned", "expiry": <BanExpiry>}`, `{"kind": "session_replaced"}`, `{"kind": "server_shutdown"}`.
- **`CategoryInfo`** : `{"id", "name", "position", "own_settings": <OwnSettings>}`. `own_settings` n'est là que pour un admin.
- **`ChannelInfo`** : `{"id", "category_id" (null = hors catégorie), "name", "kind": <ChannelKind>, "position", "history": <HistoryMode>, "formatting": <ChannelFormatting>, "keep_files": <Retention>, "keep_messages": <Retention>, "can": <ChannelActions>, "own_settings": <OwnSettings>}`. Les réglages sont ceux qui s'appliquent, où qu'ils soient réglés (F611) ; ils valent pour un canal texte comme pour le chat d'un canal vocal. `can` : ce que la session peut y faire, calculé par le serveur ; sans `view`, elle n'est qu'invitée à son vocal (F110). `own_settings` n'est là que pour un admin.
- **`SettingsScope`** : `{"kind": "server"}`, `{"kind": "category", "category_id"}` ou `{"kind": "channel", "channel_id"}`.
- **`SettingKey`** : `{"setting": "allowed", "action": <ChannelAction>}`, ou `{"setting": …}` avec `"history"`, `"formatting"`, `"keep_files"`, `"keep_messages"` ou `"bitrate"`.
- **`SettingValue`** : un `SettingKey` et sa valeur : `{"setting": "allowed", "action": "view", "roles": <RoleIds>}`, `{"setting": "history", "history": "full"}`, et de même `formatting`, `keep_files`, `keep_messages` et `bitrate`. `roles` vide veut dire « Admin seulement ».
- **`Setting<T>`** : `{"state": <SettingState<T>>, "exceptions": <SettingExceptions>}`. `SettingState` : `{"kind": "own", "value", "above": {"value", "from": <SettingsScope>} | null}` (valeur propre, et celle qui s'appliquerait sans elle ; `null` pour le serveur) ou `{"kind": "followed", "value", "from": <SettingsScope>}`. `SettingExceptions` : les canaux d'en dessous qui ne suivent pas, `{"kind": "none"}`, `{"kind": "one", "channel_id"}` ou `{"kind": "several", "count"}`.
- **`ScopeSettings`** : `{"allowed": [{"action", "roles": <Setting<RoleIds>>}…], "history", "formatting", "keep_files", "keep_messages", "bitrate"}`, chaque réglage étant un `Setting`. Pour un canal texte, cinq listes et `bitrate` à `null` ; partout ailleurs, dix listes et un débit.
- **`Standing`** : `{"roles": [<RoleId>…], "protections": [<Protection>…]}`. `roles` : les rôles donnés à ce membre, du plus haut au plus bas, ou le rôle Visiteur seul ; jamais vide, et « Tout le monde » n'y est pas répété. Le premier est le rôle affiché.
- **`RolesView`** : `{"list": [<RoleInfo>…], "access": <Access>}`, les rôles tels que la session les voit, du plus haut au plus bas, 50 au plus (`MAX_ROLES`).
- **`RoleInfo`** : `{"id", "name": <RoleName>, "color": <RoleColor>, "kind": <RoleKind>}`, ce que tous savent d'un rôle.
- **`Access`** : `{"kind": "admin", "settings": [<RoleSettings>…]}` ou `{"kind": "member", "rights": [<ServerRight>…], "may_give": [<RoleId>…]}`. `rights` compte les droits de tous mes rôles et de leurs parents : le client ne recalcule rien. `may_give` : les rôles que je peux donner maintenant (F594).
- **`RoleSettings`** : `{"role_id", "parent_id": <RoleId> | null, "rights": [<ServerRight>…]}`, aux admins seuls. `rights` : ceux que le rôle donne par lui-même. `parent_id` vaut `null` pour un rôle d'office.
- **`MemberStanding`** : `{"user_id", "standing": <Standing>}`.
- **`OnlineUser`** : `{"user_id", "nickname", "standing": <Standing>, "status": <Status>, "avatar": <AvatarId> | null}`. Un utilisateur connecté et visible de la session (« Statut et visibilité ») ; `status` est le statut montré à la session, `avatar` sa photo (F300).
- **`VoiceState`** : `{"user_id", "channel_id", "server_mute": <ServerMute>, "self_voice": <SelfVoice>, "speech": <SpeechRight>}` (F12, F109, F140, F605).
- **`UnreadCount`** : `{"channel_id", "count", "mentions", "everyone_mentions", "replies"}` (F35). Parmi les non-lus, `mentions` compte ceux qui mentionnent la session par `@pseudo` (F115), `everyone_mentions` ceux qui portent `@tous` (F116, F152) et `replies` ceux qui répondent à un message de la session sans la mentionner (F215). Un message compte dans un seul des trois, dans cet ordre de priorité.
- **`MentionSet`** : `{"kind": "users", "users": [<UserId>…]}` (0 à 50 utilisateurs, sans doublon, par identifiant croissant) ou `{"kind": "everyone"}` (F112, F114).
- **`MentionSpan`** (F281) : `{"start", "length", "user_id", "nickname"}`. Dans le texte du message, les `length` caractères à partir du caractère `start` (comptés en points de code Unicode, `@` compris) désignent `user_id`, dont `nickname` est le pseudo actuel. `start` va de 0 à 1 998, `length` de 2 à 2 000. Une plage n'est une mention que si `user_id` est dans `mentions.users` (voir « Plages de mention »).
- **`ChatMessage`** : `{"id", "channel_id", "author_id", "author_role": <RoleId>, "author_nickname", "author_avatar": <AvatarId> | null, "kind", <champs du genre>, "created_at", "edited_at" (null = jamais modifié), "mentions": <MentionSet>, "reply" (null = pas une réponse, sinon <Reply>), "pin": <PinState>, "link_preview": <LinkPreview> | null}` (F31, F33, F112, F211, F219, F281, F300, F381). `kind` vaut `"text"`, avec `"body"`, `"attachments": [<Attachment>…]` et `"mention_spans": [<MentionSpan>…]`, ou `"playback"`, avec les champs d'une `PlaybackNote` : la note de lecture d'un élément ou d'une playlist, sans texte ni fichier (F539, F563). Pour un texte, `body` est un `MessageBody`, ou `null` seulement s'il y a au moins un fichier (F30) ; `attachments` en porte 0 à 5, sans doublon, dans l'ordre d'envoi. Une trame qui porte un message sans texte ni fichier est invalide. `mention_spans` en porte 0 à 100 (`MAX_MENTION_SPANS`), triées par `start`, sans recouvrement, toutes dans `body` ; aucune quand `body` est `null` ; sinon la trame est invalide. `author_avatar` est la photo de l'auteur. `mentions`, `mention_spans` et `reply` sont calculés par le serveur. Il ne porte pas les réactions. `link_preview` est l'aperçu de son premier lien (« Aperçus de liens ») ; `null` : pas d'aperçu, ou pas encore. Un message cité (`Reply`) n'en porte jamais (F383).
- **`Reply`** (F211 à F213) : `{"state": "available", "message_id", "author_id", "author_nickname", "kind", <champs du genre>}` ou `{"state": "unavailable"}`. Avec `"kind": "text"`, les champs sont `"body": <MessageBody> | null, "attachment": <FileName> | null, "mention_spans": [<MentionSpan>…]` ; avec `"kind": "playback"`, ceux d'une `PlaybackNote`, entière. `attachment` est le nom du premier fichier du message cité (F193) ; au moins l'un des deux n'est pas `null`. `mention_spans` sont celles du message cité, aux mêmes règles sur son `body`. `body` est le texte entier du message cité : c'est le client qui en tire l'extrait sur une ligne, pour ne jamais couper un spoiler. `unavailable` : le message cité est supprimé, ou le destinataire ne peut pas le lire.
- **`MessageReaction`** : `{"message_id", "emoji": <Emoji>, "count": <ReactionCount>, "own": <OwnReaction>}`, `count` d'au moins 1. Propre au demandeur : n'existe que dans `history`.
- **`Reactor`** : `{"user_id", "nickname"}`.
- **`HistoryAnchor`** (F214) : `{"kind": "latest"}`, `{"kind": "before", "message_id"}`, `{"kind": "after", "message_id"}` ou `{"kind": "around", "message_id"}`.
- **`SearchScope`** (F220) : `{"kind": "channel", "channel_id"}` ou `{"kind": "server"}`. `channel` accepte une conversation ; `server` n'en parcourt aucune (F316).
- **`ShareInfo`** : `{"user_id", "channel_id", "source": <ShareSource>, "audio": <ShareAudio>}` (F120).
- **`ConfigChange`** : `{"action": <ChangeAction>, "summary"}`. `summary` est une phrase en clair d'une ligne, 1 à 512 caractères, par exemple « supprime #général et ses 340 messages » (F88).
- **`ServerSnapshot`** : `{"roles": <RolesView>, "name", "access", "categories", "channels", "users", "voice_states", "unread", "shares": [<ShareInfo>…], "webcams": [<WebcamInfo>…], "video_limits": <VideoLimits>, "priority_attenuation_percent": <PriorityAttenuation>, "file_limits": <FileLimits>, "gif_library": <GifLibraryState>, "storage_alert": <StorageAlert>, "member_count": <MemberCount> | null, "profile_features": <ProfileFeatures>, "photo": <AvatarId> | null, "features": <ServerFeatures>, "direct_peers": [<DirectPeer>…], "theme": <ThemeId> | null, "playbacks": [<ChannelPlayback>…]}` (`storage_alert` vaut `none` pour un membre ; `member_count` (F314) et `profile_features` (F312) : voir « Parties du profil et nombre de membres » ; `photo` est la photo du serveur, F363, `null` sans photo ou quand elle est désactivée ; `features`, F340, F366 ; `theme` nomme le thème du serveur, `null` sans thème, F506 ; `playbacks` donne les lectures en cours des canaux vocaux que la session voit, musique et vidéo à part, 16 au plus en tout, F543 ; « Musique et vidéos »). Il ne dit pas qui est prioritaire (F440 ; « Parole prioritaire »). `direct_peers` porte les 200 membres avec qui la session a le plus de messages dans leur message privé à deux, les groupes ne comptant pas, par nombre décroissant puis par identifiant (`MAX_DIRECT_PEERS`) ; un message privé à deux sans message n'y figure pas (F373). `unread` porte aussi une entrée par conversation non masquée de la session qui a des non-lus, les 100 d'activité la plus récente au plus (`MAX_UNREAD_CONVERSATIONS`). Messages privés désactivés : `direct_peers` et ces entrées sont vides (groupes seuls désactivés : sans les groupes). `users` ne porte que les utilisateurs connectés visibles de la session, elle-même comprise (« Statut et visibilité »). Catégories triées par position ; canaux triés hors catégorie d'abord, puis par position de catégorie, puis par position. Aucune conversation n'est dans `categories` ni `channels`. Il ne contient que ce que la session voit : un canal qu'elle ne voit pas est absent, avec ses présences, ses partages, ses webcams, sa lecture et ses non-lus (sauf pour un membre qui y est invité, voir « Modération vocale »).
- **`WebcamInfo`** (F478) : `{"user_id": <UserId>, "channel_id": <ChannelId>}`, une webcam allumée.
- **`VideoLimits`** (F125, F470, F472, F473) : `{"share_definition": <ShareDefinition>, "share_frame_rate": <FrameRate>, "share_bitrate": <VideoBitrate>, "webcam_definition": <WebcamDefinition>, "webcam_bitrate": <WebcamBitrate>, "webcams_per_channel": <WebcamsPerChannel>}`, les limites des vidéos pour tout le serveur. Par défaut : `p1440`, 60, 8 000, `p1080`, 3 000, 8.
- **`OfferSession`** : dans `sdp_offer` du client, les champs `"session": "voice"`, ou `"session": "screen", "tracks": [<OfferedTrack>…]` (27 pistes au plus). `tracks` est obligatoire pour `screen` et n'existe pas pour `voice`.
- **`OfferedTrack`** : `{"mid": <MediaId>, "role": …}`, avec `slot: <VideoSlot>` pour `view` et `view_audio`. `role` (`TrackRole`) vaut `share_full`, `share_light`, `share_audio` (ce qu'envoie un partageur), `webcam_full`, `webcam_light` (ce qu'envoie une webcam), `view` ou `view_audio` (ce que reçoit un emplacement).
- **`VideoView`** : `{"slot": <VideoSlot>, "mark": <ViewMark>, "user_id": <UserId>, "kind": <VideoKind>, "version": <ViewVersion>, "audio": <ViewAudio>}`, une vidéo demandée par un spectateur.
- **`ServedView`** (F487) : `{"slot": <VideoSlot>, "mark": <ViewMark>, "version": <ViewVersion>}`, ce que le serveur sert à cette vue quand il la baisse : `light`, ou `paused` si son image est coupée (le son d'un partage peut alors continuer).
- **`FileKind`** : `{"type": "file"}` ou `{"type": "image", "format": <ImageFormat>, "width": <PixelSize>, "height": <PixelSize>}`. Déclaré par le client qui envoie (pour un GIF déposé dans le dossier du serveur, F274 : `240` × `240`, quelle que soit sa vraie taille) ; le serveur le garde et le rend tel quel, sans ouvrir le fichier. Un client ne s'y fie que pour réserver la place d'une miniature.
- **`Attachment`** : `{"id": <FileId>, "name": <FileName>, "size": <FileSize>, "kind": <FileKind>}`. Une image a toujours une miniature, un autre fichier jamais.
- **`UploadTarget`** : `{"kind": "channel", "channel_id"}` (pièce jointe d'un futur message de ce canal), `{"kind": "gif_library"}` (import dans la banque, F251), `{"kind": "avatar"}` (sa photo de profil, F298), `{"kind": "server_photo"}` (la photo du serveur, par un admin, F361) ou `{"kind": "theme_background"}` (l'image de fond du thème du serveur, par un admin, F506). La cible `channel` accepte le `ChannelId` d'une conversation (« Messages privés »).
- **`UploadSpec`** : `{"name": <FileName>, "size": <FileSize>, "kind": <FileKind>, "thumbnail_size": <ThumbnailSize> | null}`. Pour les cibles `channel` et `gif_library`, `thumbnail_size` est donné si et seulement si `kind` est une image. Pour les cibles `avatar` et `server_photo`, et pour elles seules, `kind` est une image `png`, `jpeg` ou `webp`, carrée (`width` égale `height`), de 256 px de côté au plus, et `thumbnail_size` vaut `null` ; le `name` est ignoré. Pour la cible `theme_background`, et pour elle seule, `kind` est une image `png` ou `jpeg` de 1 à 2 560 px de côté et de 3 686 400 pixels au plus, de forme libre, et `thumbnail_size` vaut `null` ; le `name` est ignoré. Le poids n'entre pas dans la forme : une image de plus de 1 Mio reçoit `background_too_large`. Toute autre forme rend la trame invalide.
- **`FileLimits`** : `{"max_file_bytes": <MaxFileSize>}`.
- **`GifItem`** : `{"id": <GifId>, "name": <GifName>, "size": <FileSize>, "width": <PixelSize>, "height": <PixelSize>}`.
- **`StorageAlert`** : `{"kind": "none"}` ou `{"kind": "near_limit", "quota": <Percent> | null, "disk": <Percent> | null, "threshold": <AlertPercent>}` (au moins un des deux à `threshold` ou plus, F260 ; `threshold` est le seuil en vigueur, F267).
- **`ChannelStorage`** : `{"channel_id", "messages", "files", "bytes"}`.
- **`StoredFile`** : `{"file_id", "channel_id", "message_id", "name", "size", "author_nickname", "created_at"}`.
- **`CleanupTarget`** (F256, F258) : `{"kind": "channel_messages", "channel_id"}`, `{"kind": "channel_files", "channel_id"}`, `{"kind": "files_older_than", "days": <Days>}`, `{"kind": "file", "file_id"}` `{"kind": "retention", "channel_id", "keep_files": <Retention>, "keep_messages": <Retention>}` (ce que ces réglages retireraient tout de suite ; seulement pour `plan_cleanup`) ou `{"kind": "direct_messages_older_than", "days": <Days>}` (les messages privés de plus de `days` jours, F370).
- **`CleanupCount`** : `{"messages", "files", "bytes"}`.
- **`ProfileLink`** (F294) : `{"site": <LinkSite>, "handle": <LinkHandle>}`. L'adresse n'est pas dans le protocole : le client la reconstruit d'après le site (voir « Accroche et liens »). Deux liens sont le même s'ils ont le même site et le même identifiant, casse ASCII ignorée.
- **`ProfileFeatures`** (F312) : `{"photos": <FeatureState>, "links": <FeatureState>, "taglines": <FeatureState>}`.
- **`Profile`** (F277, F307) : `{"user_id", "nickname", "standing": <Standing>, "status": <Status> | null, "tagline": <Tagline> | null, "links": [<ProfileLink>…], "avatar": <AvatarId> | null, "member_since": <Timestamp>, "message_count": <MemberCount>, "direct": <DirectAvailability>}`. `status` est le statut montré au demandeur, `null` pour un membre hors ligne ou caché (« Statut et visibilité »). `links` en porte 0 à 5, sans doublon, dans l'ordre choisi par le membre. `member_since` est la première connexion de l'identité ; `message_count` compte ses messages encore présents dans les canaux, jamais ceux des conversations ni les notes de lecture. `direct` (`DirectAvailability`) est calculé pour le demandeur ; `available` sur sa propre fiche (F378).
- **`Participant`** : `{"user_id", "nickname", "avatar": <AvatarId> | null, "joined_at": <Timestamp>, "seen": <MessageId> | null}`. `seen` est le dernier message dont la lecture est publiée (F328), `null` si aucun ; entre deux membres dont l'un a bloqué l'autre, chacun lit `null` pour l'autre. Le pseudo et la photo sont ceux du moment ; `nickname_changed` et `avatar_changed`, déjà diffusés à toutes les sessions, les tiennent à jour.
- **`Conversation`** : `{"channel_id", "kind": <ConversationKind>, "name": <ConversationName> | null, "manager": <UserId> | null, "participants": [<Participant>…], "state": <ConversationState>, "created_at": <Timestamp>, "activity_at": <Timestamp>, "last_message": <ChatMessage> | null, "unread": <UnreadCount>}`. Telle que la session la voit. `direct` : `name` et `manager` valent `null`, deux participants. `group` : `manager` est un participant, 1 à 10 participants (`MAX_CONVERSATION_PARTICIPANTS`, bannis compris : un banni reste participant), triés par `joined_at` puis par identifiant, et `state` vaut `open`. Un membre n'y figure qu'une fois, `last_message` et `unread` portent le `channel_id` de la conversation, `last_message.mentions` ne vaut jamais `everyone` et `unread.everyone_mentions` vaut 0 ; toute autre forme rend la trame invalide. `activity_at` est la date du dernier message envoyé, de la création, ou du dernier ajout d'un participant à un groupe (il ne date ainsi aucun message d'avant l'arrivée de l'ajouté) ; il ne recule pas quand un message est supprimé. `last_message` est le dernier message que la session peut lire (`null` : aucun, ou tous sous son plancher). `unread` suit « Non-lus d'une conversation ».
- **`ConversationChange`** : `{"kind": "joined", "user_id"}`, `{"kind": "left", "user_id"}`, `{"kind": "removed", "user_id"}`, `{"kind": "renamed"}`, `{"kind": "manager_changed"}` ou `{"kind": "state_changed"}` : ce qui vient de changer, pour la ligne discrète de F320.
- **`MemberMatch`** : `{"user_id", "nickname", "avatar": <AvatarId> | null, "direct": <DirectAvailability>}`.
- **`BlockedUser`** : `{"user_id", "nickname", "avatar": <AvatarId> | null}`.
- **`DirectPeer`** : `{"user_id", "messages"}` : nombre de messages présents dans le message privé à deux de la session avec `user_id`, de 1 à 2³²−1 (F373).
- **`ServerFeatures`** : `{"direct_messages": <FeatureState>, "groups": <FeatureState>, "server_photo": <FeatureState>, "link_previews": <FeatureState>, "playback": <FeatureState>, "music": <FeatureState>}` (F340, F366, F399, F542). `playback` : la musique et les vidéos sont activées. `music` : un programme de musique est connecté et `playback` est activé, donc la musique, la recherche et les playlists marchent (F546).
- **`PlaybackClock`** (F534) : `{"state": <PlaybackState>, "position_ms": <PlaybackPosition>, "speed": <PlaybackSpeed>}`. La position est celle du moment où le message part : le client l'ancre sur sa propre horloge à l'arrivée, aucune heure ne voyage. Seul `playing` la fait avancer, à `speed` ; les trois autres états gardent la position et la vitesse, pour que celui qui arrive sache d'où et comment la lecture reprendra.
- **`PlaybackRequester`** (F522) : `{"user_id", "nickname"}`. Le pseudo voyage avec : cette personne peut avoir quitté le serveur.
- **`PlaybackEntry`** : `{"entry_id", "video_id", "title": <PreviewTitle>, "requester": <PlaybackRequester>, "duration_ms": <PlaybackDuration> | null}`. `null` : durée pas encore connue. Musique ou vidéo : c'est le message qui le dit, une fois pour toute la file, qui ne mélange jamais les deux (F519). Le canal texte d'origine n'est donné à personne (F543).
- **`CurrentPlayback`** : les champs d'une `PlaybackEntry`, et `"clock": <PlaybackClock>, "note": <MessageId> | null, "hold": <PlaybackHold> | null`. `note` : le message du chat de cet élément, ou de sa playlist (F539, F563). `hold` : la musique est retenue ; toujours `null` pour une vidéo.
- **`PlaybackHold`** (F549, F564) : `{"kind": "refused", "retry_in_ms": <RetryDelay>}` (YouTube refuse l'adresse du programme de musique), `{"kind": "lost"}` (programme absent) ou `{"kind": "ready"}` (plus rien ne la retient : quelqu'un doit la reprendre). L'horloge est alors `paused`.
- **`PlaybackQueueChange`** (F519, F562) : ce qui change dans une file, 50 éléments au plus par message (`PLAYBACK_PAGE_SIZE`) :
  - `{"kind": "replaced", "entries": [<PlaybackEntry>…]}` : la file repart de ces éléments ; aucun, plus rien n'attend ;
  - `{"kind": "added", "entries": [<PlaybackEntry>…]}` : ils attendent à la fin ;
  - `{"kind": "removed", "entry_ids": [<PlaybackEntryId>…]}` : ils n'attendent plus, partis ou en cours ;
  - `{"kind": "moved", "entry_id", "before": <PlaybackEntryId> | null}` : il passe juste avant `before` ; `null`, à la fin.
- **`ChannelPlayback`** : `{"channel_id", "media": <PlaybackMedia>, "current": <CurrentPlayback>}`. Un canal qui joue une musique et une vidéo en a deux.
- **`PlaybackTarget`** (F515, F518) : `{"kind": "video", "video_id"}`, `{"kind": "playlist", "playlist_id"}` ou `{"kind": "message", "message_id"}` (la vidéo de l'aperçu de ce message, « Regarder ensemble »).
- **`PlaybackAction`** (F523) : `{"kind": "pause", "position_ms"}`, `{"kind": "resume", "position_ms"}`, `{"kind": "seek", "position_ms"}`, `{"kind": "skip"}`, `{"kind": "remove"}` ou `{"kind": "set_speed", "speed"}`.
- **`PlaybackReport`** (F534, F536) : `{"kind": "playing", "duration_ms", "position_ms"}`, `{"kind": "blocked"}` ou `{"kind": "live"}`.
- **`PlaybackResult`** (F517) : `{"video_id", "title": <PreviewTitle>, "channel": <PreviewLabel>, "duration_ms"}`.
- **`PlaybackNote`** (F539, F563) : celle d'un élément, `{"media", "video_id", "title": <PreviewTitle>, "outcome": <PlaybackOutcome>}`, ou celle d'une playlist, `{"media", "playlist_id", "title": <PreviewTitle> | null, "added": <PlaybackCount>}` ; seule la première a un `video_id`, seule la seconde un `playlist_id`. `title` à `null` : la playlist n'a pas de nom connu. Des données seulement : chaque client écrit la phrase dans sa langue.
- **`CompanionState`** (F546) : `{"state": "not_configured"}`, `{"state": "absent"}`, `{"state": "ready", "version": <CompanionVersion>, "yt_dlp": <CompanionVersion>}` ou `{"state": "degraded", "version", "yt_dlp": <CompanionVersion> | null, "reason": <CompanionFault>}` (voir « Programme de musique »).
- **`DirectStorage`** : `{"conversations", "messages", "files", "bytes"}` (F369).
- **`PreviewPicture`** (F388) : `{"id": <PreviewPictureId>, "width": <PreviewPixels>, "height": <PreviewPixels>}`. Image réencodée et servie par le serveur, téléchargée par `GET /previews/<id>`.
- **`PreviewContent`** (F384 à F386) : `{"kind": "page", "site_name": <PreviewLabel> | null, "title": <PreviewTitle>, "description": <PreviewDescription> | null, "thumbnail": <PreviewPicture> | null}`, `{"kind": "video", "title": <PreviewTitle>, "author": <PreviewLabel> | null, "thumbnail": <PreviewPicture> | null}` (YouTube ; `author` est la chaîne) ou `{"kind": "image", "thumbnail": <PreviewPicture>, "picture": <PreviewPicture>}` (lien direct vers une image ; `picture` est la version d'affichage). Une page sans titre n'a pas d'aperçu : `title` n'est jamais absent.
- **`LinkPreview`** (F381, F417, F418) : `{"url": <PreviewUrl>, "address": <PreviewAddress>, "host": <PreviewHost>, "content": <PreviewContent>}`. `url` est le lien tel qu'écrit, pour le retrouver dans le texte ; `address` sa forme normalisée, la seule que le client montre et ouvre ; `host` l'hôte de `address`, affiché sur la carte. La trame est invalide si `host` n'est pas l'hôte de `address` (ce qui suit `http://` ou `https://` commence par `host`, éventuellement suivi de `:` et de chiffres, puis finit ou continue par `/`, `?` ou `#`), ou si une miniature (`thumbnail`) dépasse 400 pixels de côté.
- **`LinkPreviewSettings`** (F398) : `{"state": <FeatureState>, "allowed_domains": [<PreviewDomain>…], "blocked_domains": [<PreviewDomain>…]}`, 0 à 100 domaines par liste, sans doublon.
- **`ThemeBackground`** : `{"size": <BackgroundSize>, "format": <BackgroundFormat>, "width": <BackgroundPixels>, "height": <BackgroundPixels>}`, ce qu'on sait de l'image de fond avant de la télécharger par `GET /themes/<ThemeId>` ; une surface au-dessus de 3 686 400 pixels rend la trame invalide.
- **`ServerTheme`** (F506, F507) : `{"id": <ThemeId>, "values": <ThemeValues>, "background": <ThemeBackground> | null}`.
- **`OfflineMember`** (F584) : `{"user_id", "nickname", "avatar": <AvatarId> | null, "standing": <Standing>, "last_seen": <Timestamp> | null}`. `last_seen` est la date du dernier passage (F586), `null` si elle n'est pas connue.
- **`Ban`** (F584) : `{"public_key", "member": {"user_id", "nickname", "avatar": <AvatarId> | null} | null, "banned_at": <Timestamp>, "expiry": <BanExpiry>}`. `member` à `null` : l'identité n'est jamais venue.

Constantes : `MAX_REACTION_EMOJIS = 5` (F209), `MAX_PINS_PER_CHANNEL = 50` (F217), `SEARCH_PAGE_SIZE = 25` (F222), `MAX_REACTORS = 50` (F208), `MAX_SEARCH_CHARS = 100` (F221), `MAX_PAGE_BYTES = 48 * 1024` (voir « Taille des pages »). Version 6 : `MAX_ATTACHMENTS = 5` (F234), `MAX_FILE_BYTES = 1024 * 1024 * 1024`, `MIN_MAX_FILE_BYTES = 1024 * 1024` (F259), `DEFAULT_MAX_FILE_BYTES = 10 * 1024 * 1024`, `MAX_THUMBNAIL_BYTES = 256 * 1024`, `MAX_PIXEL_SIZE = 32_767`, `MAX_FILE_NAME_CHARS = 255`, `MAX_PENDING_UPLOADS = 10` par session, `UPLOAD_TTL_SECS = 600` (F233), `FILE_TOKEN_BYTES = 32` (F230), `MAX_GIF_ID_CHARS = 128` (F254), `MAX_GIF_CURSOR_CHARS = 256`, `GIF_PAGE_SIZE = 24`, `LARGEST_FILES = 20` (F255), `DEFAULT_STORAGE_ALERT_PERCENT = 80` (F260, F267 : seuil par défaut, réglable), `MAX_STORAGE_CHANNELS = 200`, `MAX_CLEANUP_DAYS = 3_650`. Version 8 : `MAX_TAGLINE_CHARS = 100` (F293), `MAX_PROFILE_LINKS = 5`, `MAX_LINK_HANDLE_CHARS = 64` (F294), `MAX_AVATAR_BYTES = 256 * 1024`, `MAX_AVATAR_PIXELS = 256` (F298), `MAX_AVATAR_ID_CHARS = 128`, `MAX_MENTION_SPANS = 100` (F281). Version 9 : `MAX_CONVERSATION_PARTICIPANTS = 10` (F315), `MAX_GROUPS_PER_MEMBER = 100`, `CONVERSATION_PAGE_SIZE = 50` (F323), `MAX_UNREAD_CONVERSATIONS = 100`, `MAX_DIRECT_PEERS = 200`, `MAX_BLOCKED = 100` (F335), `MEMBER_SEARCH_SIZE = 25`, `MAX_MEMBER_QUERY_CHARS = 32` (F321), `TYPING_TTL_SECS = 6`, `TYPING_INTERVAL_SECS = 3` (F327). Version 10 : `MAX_PREVIEW_TITLE_CHARS = 150`, `MAX_PREVIEW_DESCRIPTION_CHARS = 300`, `MAX_PREVIEW_LABEL_CHARS = 64`, `MAX_PREVIEW_COMBINING_MARKS = 4` (F416), `MAX_PREVIEW_ADDRESS_CHARS = 4_096` (F417), `MAX_PREVIEW_HOST_CHARS = 253` (F418), `MAX_PREVIEW_PICTURE_ID_CHARS = 64`, `MAX_PREVIEW_THUMBNAIL_PIXELS = 400`, `MAX_PREVIEW_PICTURE_PIXELS = 1_600` (F388), `MAX_PREVIEW_DOMAINS = 100` (F398). Version 11 : `MAX_PRIORITY_ATTENUATION_PERCENT = 100`, `PRIORITY_ATTENUATION_STEP_PERCENT = 10`, `DEFAULT_PRIORITY_ATTENUATION_PERCENT = 70` (F437). Version 12 : `MAX_WEBCAMS_PER_CHANNEL = 16`, `DEFAULT_WEBCAMS_PER_CHANNEL = 8` (F470), `MIN_WEBCAM_BITRATE_KBPS = 500`, `MAX_WEBCAM_BITRATE_KBPS = 6_000`, `DEFAULT_WEBCAM_BITRATE_KBPS = 3_000` (F473), `MAX_VIDEO_VIEWS = 19`, `MAX_SCREEN_TRACKS = 27`, `LIGHT_SHARE_SIZE = (960, 540)`, `LIGHT_SHARE_MAX_KBPS = 2_500`, `LIGHT_WEBCAM_SIZE = (640, 360)`, `LIGHT_WEBCAM_MAX_KBPS = 500`, `LIGHT_FRAME_RATE = 15` (F468), `VIEW_MARK_EXTENSION_ID = 5`, `VIEW_MARK_EXTENSION_URI = "urn:disvoice:view-mark"`. Version 13 : `THEME_ID_BYTES = 16`, `MAX_THEME_BYTES = 16 * 1024` (F499), `MAX_THEME_BACKGROUND_BYTES = 1024 * 1024`, `MAX_THEME_BACKGROUND_PIXELS = 2_560`, `MAX_THEME_BACKGROUND_AREA = 3_686_400` (F502). Version 14 : `VIDEO_ID_CHARS = 11`, `MAX_PLAYLIST_ID_CHARS = 64`, `MAX_PLAYBACK_MS = 43_200_000`, `MAX_MUSIC_MS = 21_600_000` (F519), `MAX_PLAYBACK_SEARCH_CHARS = 100`, `PLAYBACK_SEARCH_RESULTS = 5` (F517), `COMPANION_PATH = "/music"`, `MAX_COMPANION_VERSION_CHARS = 64`, `MAX_SOURCE_TEXT_CHARS = 200`, `MUSIC_FRAME_MS = 20`, `MAX_MUSIC_FRAME_BYTES = 1_000`, `MUSIC_BLOCK_FRAMES = 50`, `MAX_MUSIC_FRAMES = 1_080_000` (F547). Version 15 : `MAX_PLAYBACK_QUEUE = 200` (F519), `PLAYBACK_PAGE_SIZE = 50`, `MAX_YOUTUBE_WAIT_MS = 1_800_000` (F564). Version 16 : `MEMBER_PAGE_SIZE = 50` (F584).

Un champ de la version 8 qui peut valoir `null` doit être présent : `avatar` d'`OnlineUser`, `author_avatar`, `status`, `tagline` et `avatar` de `Profile`, `tagline` de `set_tagline`, `avatar` d'`avatar_changed`, `member_count` de `ServerSnapshot` (`null` sans `see_members`, F602).

Listes bornées : une liste trop longue, avec un doublon (même `user_id`, ou même `channel_id` pour `conversations`) ou, quand l'ordre est donné entre parenthèses, hors de cet ordre rend la trame invalide (l'ordre par pseudo n'est pas vérifié) : `user_ids` de `create_group` (2 à 9), `blocked` du `welcome` (identifiants strictement croissants), `direct_peers` (`messages` décroissant, égalités permises), `users` de `blocked_users`, `members` de `members`, `conversations` de `conversations` (`activity_at` décroissant, égalités permises). `conversation_updated` suit les formes de `Conversation`, sans `kind` : `manager` à `null` est la forme d'un message privé à deux, sinon celle d'un groupe ; `change` de kind `joined`, `left`, `removed`, `renamed` ou `manager_changed` n'accompagne qu'un groupe, `state_changed` qu'un message privé à deux, et toute autre combinaison rend la trame invalide.

Un champ de la version 9 qui peut valoir `null` doit être présent : `name`, `manager`, `last_message` de `Conversation`, `seen` et `avatar` de `Participant`, `photo` de `ServerSnapshot`, `name` de `create_group` et de `rename_conversation`, `before` de `fetch_conversations`, `photo` de `server_photo_changed`.

Un champ de la version 10 qui peut valoir `null` doit être présent : `link_preview` de `ChatMessage`, `site_name`, `description`, `thumbnail` et `author` de `PreviewContent`. Listes bornées de la version 10 : `allowed_domains` et `blocked_domains` (0 à 100, sans doublon).

Un champ de la version 13 qui peut valoir `null` doit être présent : `theme` de `ServerSnapshot`, de `server_theme` et de `server_theme_changed`, `background` de `ServerTheme` et de `set_server_theme`.

Un champ de la version 14 qui peut valoir `null` doit être présent : `current` de `playback_changed`, `duration_ms` de `PlaybackEntry`, `yt_dlp` de `CompanionState`. Listes bornées de la version 14 : `results` de `playback_search_results` (0 à 5).

Un champ de la version 15 qui peut valoir `null` doit être présent : `note` et `hold` de `CurrentPlayback`, `title` de la note d'une playlist et de `listed`, `before` de `move_playback_entry` et de `moved`. Listes bornées de la version 15 : `entries` de `replaced` et de `added` (0 à 50, sans doublon d'`entry_id`), `entry_ids` de `removed` (1 à 50, sans doublon), `pins` de `history` (0 à 50, sans doublon), `videos` de `listed` (0 à 50).

Un champ de la version 16 qui peut valoir `null` doit être présent : `query` et `after` de `fetch_offline_members` et de `fetch_bans`, `last_seen` d'`OfflineMember` et d'`OfflineCursor`, `avatar`, `member` de `Ban`. Listes bornées de la version 16, strictement dans l'ordre de la liste : `members` de `offline_members` et `bans` de `bans` (0 à 50).

Un champ de la version 17 qui peut valoir `null` doit être présent, `confirmed` compris. Listes bornées de la version 17 : `channels` de `opened`, `shortened` et `closed` (0 à 50, sans doublon de `channel_id`), `actions` de `access_explained` (0 à 10, sans doublon d'`action`).

Listes bornées de la version 12 : `views` de `set_video_views` (0 à 19) et `tracks` de `sdp_offer` (0 à 27), dont le serveur juge le reste (`invalid_state`, voir « Partage d'écran » et « Vidéos ») ; `views` de `video_views_served` (0 à 19, un état par emplacement, seulement les vues baissées) ; `versions` de `video_versions_wanted` (0 à 2, sans doublon).

## Connexion et authentification

Il n'y a pas de compte : l'utilisateur est identifié par une paire de clés Ed25519 générée par le client (F02). Un même utilisateur garde son identifiant, son rôle et son pseudo d'une connexion à l'autre tant qu'il garde sa clé (F03).

1. Le client ouvre le WebSocket TLS.
2. Le serveur envoie `hello` avec un défi aléatoire propre à la connexion.
3. Le client répond par `auth` : sa clé publique, son pseudo, le mot de passe serveur éventuel, la signature du défi et son statut. Le contenu signé est `"disvoice-auth-v2:"` (octets ASCII), suivi des 32 octets bruts du défi, puis des 32 octets de l'empreinte SHA-256 du certificat que sa connexion TLS a reçu (`auth_payload`, F625).
4. Le serveur vérifie, dans l'ordre : version de protocole, signature, mot de passe, pseudo (F04, identité nouvelle seulement), bannissement (F41), nombre maximum d'utilisateurs. En cas de succès il répond `welcome`, sinon `error` puis ferme.

Avant `welcome`, seul `auth` est accepté (sinon `auth_required`). Le client a 10 secondes pour répondre au défi (sinon `handshake_timeout`).

Règles :

- **Pseudo (F04, F279)** : `auth.nickname` ne sert qu'à la première connexion d'une identité ; il est refusé (`nickname_taken`) s'il est déjà lié à une autre identité, connectée ou non, sans tenir compte de la casse. Pour une identité que le serveur connaît, il est ignoré, même s'il est pris par quelqu'un d'autre : une connexion ne renomme personne, et seul le bannissement est vérifié. On change de pseudo par `set_nickname` (« Pseudo »).
- **Statut (F287)** : `auth.status` est le statut de la session dès son ouverture. Une session ouverte en `invisible` n'est annoncée à personne (« Statut et visibilité »).
- **Certificat signé (F625)** : le serveur vérifie la signature avec l'empreinte de son propre certificat. Un serveur hostile qui relaie le défi d'un autre à un membre obtient une signature faite pour le certificat hostile : l'autre serveur la refuse (`authentication_failed`). **Limite** : un proxy qui termine le TLS devant le serveur avec un autre certificat est refusé de la même façon ; un proxy placé devant doit laisser passer le TLS tel quel (TCP), ou utiliser le certificat et la clé du serveur.
- **Version** : un `auth` sous le minimum qui ne se lit pas dans la version courante (celui de la version 7 n'a pas `status`) reçoit quand même `unsupported_version` avec son `request_id` ; il compte comme un échec dans la limite par IP. Un `auth` plus récent qui ne se lit pas est mal formé.
- **Mot de passe** : un serveur protégé exige `password` ; absent, il répond `password_required` (F66) ; faux, `wrong_password`. Le serveur ne garde qu'un haché Argon2.
- **Limite par IP** : 5 échecs (`authentication_failed`, `wrong_password`, `malformed_message`, `auth_required`, `handshake_timeout`) en une minute bloquent l'adresse IP. `password_required` n'en est pas un : ne rien saisir n'est pas une tentative d'intrusion (F67). Chaque `auth` est compté comme un échec avant toute vérification, puis pardonné s'il réussit ou échoue pour une autre raison : des connexions parallèles ne permettent pas plus de 5 essais. Une adresse bloquée reçoit `too_many_attempts` (avec le délai en secondes) dès l'ouverture, avant `hello`, ou en réponse à `auth`.
- **Nombre maximum d'utilisateurs** : au-delà, `server_full`. La limite est relue à chaque connexion : un changement s'applique sans redémarrage, sans déconnecter personne.
- **Session unique** : une nouvelle connexion de la même identité remplace l'ancienne, qui reçoit `disconnected` avec `session_replaced`.
- **Admins** : le rôle vient de la liste des clés admins du serveur, dont le fichier de configuration est le miroir (`admins`). Une clé peut y être déclarée avant la première connexion de son identité, qui est alors admin dès son arrivée.
- **Bannissement** : vérifié par clé publique, avant même la création de l'utilisateur : une identité jamais vue peut être bannie.

### Messages

Client → serveur :

```json
{"request_id": 1, "type": "auth", "protocol_version": 18,
 "public_key": "3d40…660c", "nickname": "alice", "password": null,
 "signature": "9a1f…0b02", "status": "online"}
```

`password` peut être omis pour un serveur public ; `status` (`Status`) est obligatoire.

Serveur → client :

```json
{"type": "hello", "protocol_version": 18, "server_name": "Chez nous",
 "access": "password_protected", "challenge": "5c0e…77aa"}

{"type": "welcome", "user_id": 7, "nickname": "Alice",
 "server": <ServerSnapshot>, "file_token": "q3Vh…Xw8",
 "direct_policy": "everyone", "blocked": []}
```

`nickname` est le pseudo de l'identité sur ce serveur (F279) : le client le garde à la place de celui qu'il avait envoyé. Une connexion ouverte pendant un renommage ou un changement de photo reçoit dans `welcome` le pseudo et la photo à jour. `file_token` (`FileToken`) est le jeton des requêtes de fichier de cette session (F230, voir « Fichiers »). `direct_policy` (`DirectPolicy`) est le réglage de la session (F339) ; `blocked` les membres qu'elle a bloqués, 100 au plus, par identifiant croissant (F335).

## Jeton admin du premier démarrage (F42)

Au premier démarrage, le serveur génère un jeton à usage unique et l'affiche dans ses logs (il le réaffiche à chaque démarrage tant qu'il n'a pas servi). Le premier utilisateur qui l'envoie devient admin ; le jeton est ensuite invalidé.

| Sens | Message | Champs |
| --- | --- | --- |
| C → S | `redeem_admin_token` | `token: AdminToken` |

Succès : l'auteur reçoit le rôle Admin, comme par `grant_role` (« Rôles »). `ack`, `roles_changed` à l'auteur, `member_roles_changed` à tous, puis `view_refreshed` à l'auteur. Échec : `invalid_admin_token` (jeton faux ou déjà utilisé).

## Droits

Les droits sont vérifiés côté serveur, à un seul endroit (module `rights` du serveur). Un admin a tous ceux de ce tableau. La colonne « Sans être admin » dit ce que peut tout membre, visiteur compris, ou le droit qu'un de ses rôles doit lui donner (« Rôles ») :

| Action | Sans être admin | Admin |
| --- | --- | --- |
| Voir un canal, lire son historique, rejoindre son vocal | liste `view` du canal | oui |
| Écrire, répondre, lancer depuis le chat | voir le canal ; liste `write` | oui |
| Réagir | voir le canal ; liste `react` | oui |
| Parler dans le canal vocal où on est | liste `speak`, ou y avoir été déplacé sans voir le canal (F110) | oui |
| Modifier ses messages | liste `write` du canal | oui |
| Modifier le message d'un autre | non | non |
| Supprimer ses messages | oui | oui |
| Supprimer le message d'un autre | `moderate_messages` | oui |
| Créer, renommer, ranger, supprimer canaux et catégories, parmi ceux qu'on voit, sans ouvrir un canal à plus de monde | `manage_channels` | oui |
| Lire et changer les réglages des canaux, listes de rôles comprises | non | oui |
| Expulser, bannir ou débannir | `manage_members` | oui |
| Lire les membres hors ligne, apprendre qu'ils ont changé | `manage_members` ou `give_roles` | oui |
| Lire les bannissements | `manage_members` | oui |
| Donner ou retirer un rôle | `give_roles`, dans les limites de F594 | oui |
| Créer, régler, ranger, supprimer un rôle | non | oui |
| Changer le nom ou le mot de passe du serveur | non | oui |
| Lire, planifier et appliquer la configuration | non | oui |
| Couper ou rétablir le micro, déplacer, sortir du vocal un autre utilisateur | `moderate_voice`, dans les canaux qu'il voit | oui |
| Couper ou rétablir le micro de quelqu'un hors du vocal | non | oui |
| Se couper ou se rétablir soi-même | non | non |
| Prendre la parole prioritaire dans son canal vocal | `moderate_voice`, et pouvoir y parler | oui |
| Voir qui est prioritaire dans le canal vocal où on est / dans un autre | oui / non | oui / non |
| Régler l'atténuation de la parole prioritaire | non | oui |
| Partager son écran dans le canal vocal où on est | liste `share` | oui |
| Arrêter son partage / celui d'un autre | oui / `moderate_voice` | oui / oui |
| Allumer sa webcam dans le canal vocal où on est | liste `webcam` | oui |
| Éteindre sa webcam / celle d'un autre | oui / `moderate_voice` | oui / oui |
| Voir qui regarde son partage / celui d'un autre | oui / `moderate_voice` | oui / oui |
| Régler les limites des vidéos | non | oui |
| Lancer une musique ou une vidéo dans le canal vocal où on est | liste `launch` | oui |
| Contrôler ce qu'on a lancé, dans le canal où on est | oui | oui |
| Contrôler ce qu'un autre a lancé, s'il est dans le canal / s'il n'y est plus | liste `control`, en y étant / oui, en y étant | oui |
| Vider la file de la musique ou des vidéos, l'arrêter | `moderate_voice` ; sans lui, `clear_playback_queue` retire les siens | oui |
| Voir ce que joue un canal vocal visible | oui | oui |
| Changer l'ordre d'une file (`move_playback_entry`) | liste `control`, en y étant | oui |
| Voir les files d'un canal où on est / où on n'est pas | oui / `moderate_voice` | oui |
| Activer ou couper la musique et les vidéos, voir l'état du programme de musique | non | oui |
| Mentionner tout le monde (`@tous`) | liste `mention_everyone` ; sinon texte ordinaire | oui |
| Retirer sa réaction, voir qui a réagi | oui | oui |
| Retirer un emoji d'un message pour tous (`clear_reaction`) | `moderate_messages` | oui |
| Lire les messages épinglés | oui | oui |
| Épingler, désépingler | `moderate_messages` | oui |
| Chercher dans ce qu'on peut lire | oui | oui |
| Envoyer un fichier ou un GIF | liste `send_files` | oui |
| Télécharger le fichier d'un message qu'on peut lire | oui | oui |
| Retirer un fichier de son message / du message d'un autre | oui / non | oui / non (il supprime le message, ou nettoie) |
| Lire la banque de GIF (F250) | être dans la liste `send_files` d'un canal où l'on écrit, ou `see_members` (messages privés), ou `manage_gifs` | oui |
| Importer, renommer, retirer un GIF | `manage_gifs` | oui |
| Activer la banque de GIF | non | oui |
| Régler les quotas et la taille des fichiers | non | oui |
| Voir le stockage, nettoyer | non | oui |
| Lire le profil d'un membre | `see_members` ; sans lui, le sien, et ceux des admins et des modérateurs (F602) | oui |
| Changer son pseudo, son statut, son accroche, ses liens, sa photo | oui | oui |
| Changer le pseudo d'un autre | `manage_members` | oui |
| Retirer l'accroche, un lien ou la photo d'un autre | `manage_members` | oui |
| Retirer sa propre accroche ou un de ses liens par `clear_tagline`, `remove_link` | non (il a `set_tagline`, `set_links`) | oui |
| Lire l'accroche et les liens quand la partie est désactivée | `manage_members` ; sans lui, lus vides | oui |
| Dépasser le quota par membre avec sa photo | non | oui |
| Ouvrir un message privé, créer un groupe, chercher un membre | `see_members` | oui |
| Lire une conversation dont on est participant, y supprimer ses messages, la quitter | oui | oui |
| Y écrire, réagir, épingler, envoyer un fichier | `see_members` (F603) | oui |
| Toute requête sur une conversation dont on n'est pas participant | non (`not_found`) | non (`not_found`) |
| Ouvrir une conversation avec un membre en `nobody`, ou écrire dans le message privé à deux déjà ouvert avec lui | non | oui |
| Écrire à un membre qui a bloqué l'appelant | non | non |
| Ajouter, retirer, renommer dans un groupe | son gestionnaire, avec `see_members` | son gestionnaire |
| Supprimer le message d'un autre, `clear_reaction`, dans une conversation | non | non |
| Retirer l'aperçu de lien de son message / du message d'un autre dans un canal / dans une conversation | oui / `moderate_messages` / non | oui / oui / non |
| Lire et changer les réglages des aperçus de liens | non | oui |
| Bloquer, débloquer, régler `direct_policy` | oui | oui |
| Choisir, retirer la photo du serveur | non | oui |
| Importer, remplacer, retirer le thème du serveur | non | oui |
| Lire le thème du serveur et son image de fond | oui | oui |
| Purger les anciens messages privés | non | oui |

Une action interdite reçoit `forbidden`. Une requête sur un canal que l'appelant ne voit pas reçoit `not_found` : le canal n'existe pas pour lui ; sur celui où il est invité au vocal, les requêtes de chat qui nomment le canal reçoivent `forbidden`, et celles qui visent un de ses messages par son identifiant `not_found`, comme un identifiant inconnu (sinon la différence lui dirait quels messages existent dans ce chat). Pour `clear_reaction`, `pin_message` et `unpin_message`, le droit de lire le message passe avant celui de modérer : qui ne modère pas les messages reçoit `not_found` pour un message qu'il ne lit pas, `forbidden` pour un message qu'il lit. Pour les requêtes de profil, c'est l'inverse : le droit passe avant l'existence de la cible (`forbidden` à qui ne gère pas les membres et vise un autre, même inconnu). Une partie du profil désactivée par le serveur refuse sa modification à tous, admins compris (`profile_part_disabled`) ; les retraits par un admin sur un autre restent permis (F312). Dans une conversation, aucun rôle ne donne rien : les droits y sont ceux d'un participant (« Messages privés »). Pour `remove_link_preview`, le droit de lire le message passe avant celui de modérer, comme pour `pin_message`.

## Rôles (F592 à F600)

Un rôle a un nom, une couleur et un parent, et tous les droits de son parent en plus des siens. Trois rôles d'office : Admin (tous les droits), Visiteur (qui n'a reçu aucun autre rôle ; il ne se donne ni ne se retire) et Tout le monde (chacun l'a). Un seul rôle existe en plus au départ, « Membre », avec `see_members`. Ce que chacun fait dans les canaux se règle à part (« Réglages des canaux »). À la mise à jour d'un ancien serveur, les admins restent admins et les autres sont visiteurs.

| Sens | Message | Champs | Effet |
| --- | --- | --- | --- |
| C → S | `create_role` | `name`, `color`, `parent_id` | admins : crée un rôle sans droit propre, juste au-dessus de son parent, ou de Visiteur si le parent est Tout le monde (F595) |
| C → S | `rename_role` | `role_id`, `name` | admins ; rôles d'office compris |
| C → S | `set_role_color` | `role_id`, `color` | admins ; rôles d'office compris |
| C → S | `move_role` | `role_id`, `position` | admins : rang parmi les rôles créés, 0 = le plus haut ; au-delà du dernier, il devient le dernier |
| C → S | `set_role_parent` | `role_id`, `parent_id`, `confirmed` | admins : change le parent, sans déplacer le rôle ; se confirme s'il ouvre des canaux (« Changements à confirmer ») |
| C → S | `set_role_right` | `role_id`, `right: <ServerRight>`, `state: <RightState>` | admins : donne un droit au rôle, ou le lui retire |
| C → S | `delete_role` | `role_id`, `confirmed` | admins : supprime le rôle, après confirmation si quelqu'un y perd un canal (« Changements à confirmer ») ; ses enfants passent à son parent, ses porteurs le perdent, il quitte les listes des canaux (une liste vidée reste une liste propre, « Admin seulement ») (F596) |
| C → S | `grant_role` | `user_id`, `role_id` | donne un rôle à un membre, connecté ou non (F594) |
| C → S | `revoke_role` | `user_id`, `role_id` | retire un rôle à un membre, connecté ou non (F594) |
| S → C | `roles_changed` | `roles: <RolesView>` | à chaque session pour qui les rôles ou ses propres droits ont changé : remplace `roles` du `welcome` |
| S → C | `member_roles_changed` | `members: [<MemberStanding>…]` | les nouveaux rôles de ces membres, 40 au plus par message (`MAX_CHANGED_MEMBERS`) ; à tous, sauf ce qu'un visiteur n'apprend pas (« Ce qu'apprend un visiteur ») |

```json
{"type": "grant_role", "request_id": 12, "user_id": 7, "role_id": 4}

{"type": "member_roles_changed",
 "members": [{"user_id": 7, "standing": {"roles": [4], "protections": []}}]}
```

- **Refus d'une modification des rôles** : `forbidden` sans être admin, avant toute autre vérification ; rôle ou parent inconnu, `not_found` ; parent qui descend du rôle, ou le rôle lui-même, `role_cycle` ; nom déjà pris, 51e rôle, parent Admin ou Visiteur, parent, place ou suppression d'un rôle d'office, droit réglé sur Admin ou Visiteur, `invalid_state`.
- **Donner et retirer** (F594) : un admin donne et retire tout rôle, à lui-même aussi. Avec `give_roles` sans être admin, `forbidden` pour Admin, pour un rôle qui a, par lui-même ou par ses parents, un droit que l'appelant n'a pas, pour tout changement sur un admin ou sur soi, et pour retirer un rôle à qui a aussi `give_roles`. Visiteur et Tout le monde ne se donnent ni ne se retirent, et le dernier admin garde son rôle : `invalid_state`. Donner un rôle déjà porté, ou retirer un rôle absent : `ack`, et `member_roles_changed` redit les rôles du membre.
- **On n'agit que sur qui l'on voit** (F602) : sans `see_members`, tout ce qui vise quelqu'un que l'appelant ne voit ni dans la liste ni dans un vocal répond `not_found`, comme pour un utilisateur inconnu.
- **On n'agit pas sur plus haut que soi** (F598) : sans être admin, tout ce qui vise un admin répond `forbidden` (`delete_message`, `remove_link_preview`, `server_mute`, `move_voice`, `remove_from_voice`, `stop_share`, `stop_webcam`, `set_nickname`, `clear_tagline`, `remove_link`, `remove_avatar`, `kick`, `ban`). Ce que donne `manage_members` le répond aussi contre qui a ce droit. La cible est jugée sur ses rôles, avant de regarder où elle est : absente, Invisible ou connectée, la réponse est la même. Arrêter ou vider une lecture ne vise personne.
- **Ordre des vérifications** d'un geste contre quelqu'un : droit de l'appelant, soi-même, cible inconnue ou que l'appelant ne voit pas, rang de la cible, puis sa présence.
- **Dans le vocal** (F600) : `moderate_voice` ne vaut que dans les canaux que l'appelant voit, départ et arrivée d'un déplacement compris. Être invité dans un canal (F110) ne le fait pas voir. Quelqu'un dans un vocal qu'il ne voit pas répond comme quelqu'un hors du vocal (`invalid_state`, ou `not_found` pour un partage ou une webcam), et un canal d'arrivée qu'il ne voit pas, `not_found`. Couper le micro de quelqu'un hors du vocal est réservé aux admins.
- **`manage_channels`** : un canal ou une catégorie que l'appelant ne voit pas répond `not_found`, comme un inconnu. La place demandée à un déplacement se compte parmi ce qu'il voit, et supprimer une catégorie qui contient un canal qu'il ne voit pas répond `holds_hidden_channel`. Un déplacement, une sortie ou une suppression de catégorie qui montrerait un canal à un rôle qui ne le voit pas, porté ou non, répond `channel_would_open` ; créer un canal ou une catégorie qu'il ne verrait pas, `channel_would_be_hidden` (F599).
- **Un changement vaut tout de suite** : le droit est jugé dans la même transaction que l'écriture, sur les rôles de cet instant. Une demande partie avant un changement et écrite après suit le nouveau.
- **Annonces** : `layout_changed` à qui le changement donne ou retire une action ou un canal, puis `roles_changed`, puis `member_roles_changed`. Ce dernier est le même pour un connecté, un absent et un Invisible : il ne dit pas qui est là. Les parents et les droits des rôles ne sont envoyés qu'aux admins ; les autres n'apprennent que le nom, la couleur et la place. Un membre dont les droits changent reçoit ensuite `view_refreshed` si ce qu'il voit change.
- **`see_members`** donne la liste des membres et les conversations privées : voir ci-dessous.

### Ce qu'apprend un visiteur (F602, F603)

Un visiteur, ici, est quiconque n'a pas `see_members`, quels que soient ses rôles. Le serveur ne lui envoie rien sur les autres membres que ce tableau : le client n'a rien à cacher. Une seule décision (`rights::acquaintance`) vaut pour l'état de connexion, les annonces, les réponses et les photos.

| Qui | Ce qu'il en apprend |
| --- | --- |
| lui-même ; les admins et qui a `moderate_messages`, `moderate_voice` ou `manage_members` | tout : `users`, `user_connected`, `user_disconnected`, `status_changed`, `member_roles_changed` entier, `nickname_changed`, `avatar_changed`, `profile_changed`, `fetch_profile` |
| qui est dans un vocal qu'il voit | un `OnlineUser` dont `status` est toujours `online` et `standing` réduit au rôle affiché, sans protection ; pseudo et photo à jour. `user_connected` à l'entrée dans le vocal, avant `voice_joined`, `user_disconnected` après `voice_left` |
| l'auteur d'un message qu'il peut lire, un participant de ses conversations | pseudo, photo et rôle affiché, dans les messages et les conversations ; leurs changements par `nickname_changed`, `avatar_changed` et `member_roles_changed` (rôle affiché seul, sans protection), que la personne soit connectée, absente ou Invisible |
| qui est mentionné, a réagi, ou a demandé une musique ou une vidéo, là où il lit | le pseudo, avec le message, la liste de qui a réagi ou l'élément de lecture ; aucun changement ne lui est annoncé |
| les autres | rien : ni liste, ni arrivée, ni départ, ni statut, ni changement de pseudo, de photo ou de rôle |

- **Nombre de membres** : `member_count` vaut `null`, `member_count_changed` ne lui est pas envoyé.
- **Réponses** : `fetch_profile` de quelqu'un dont il n'apprend pas tout répond `not_found`, comme pour un inconnu ; `block_user` aussi, pour quelqu'un dont il ne connaît pas le pseudo ; `search_members`, `forbidden`. `GET /avatars/…` : `404` pour la photo de quelqu'un dont il ne connaît que le pseudo, ou rien.
- **Mentions** : `@pseudo` ne désigne, dans son message, que quelqu'un dont il connaît le pseudo par ce qu'il voit ou lit ; sinon le texte reste du texte, comme pour un pseudo inconnu.
- **Listes de modération** : avec `give_roles` ou `manage_members` mais sans `see_members`, `offline_members` ne contient que les admins et modérateurs, `total` ne compte qu'eux, et `bans` est entier avec `manage_members`.
- **Conversations privées** (F603) : il reçoit et lit celles qu'on lui écrit. `open_direct`, `create_group`, `add_participant`, `remove_participant`, `rename_conversation` (d'un groupe), `send_message`, `send_gif`, `begin_upload`, `edit_message`, `add_reaction`, `pin_message` et `unpin_message` y répondent `forbidden`, avant de lire quoi que ce soit de la personne visée ou de l'autre participant ; `typing`, `ack` sans rien relayer. Restent permis : lire, chercher, `mark_read`, supprimer ses messages, retirer ses réactions, quitter, masquer, bloquer et débloquer. `state` de la conversation continue de parler de l'autre participant : le client sait par son propre droit `see_members` qu'il ne peut pas écrire.
- **Droit gagné ou perdu** : `view_refreshed` donne ou reprend tout d'un coup. Un canal vocal qui s'ouvre ou se ferme à lui, une invitation dans un vocal (F110), un modérateur nommé ou retiré : `user_connected` et `user_disconnected` un par un.

## Utilisateurs et serveur

Serveur → client, diffusés à tous les connectés (les trois premiers suivent la visibilité, voir « Statut et visibilité », et ce qu'un visiteur apprend, voir « Rôles ») :

| Message | Champs | Quand |
| --- | --- | --- |
| `user_connected` | `user: OnlineUser` | un utilisateur devient visible de la session : connexion, sortie d'`invisible`, Invisible qui rejoint un canal vocal ; peut concerner un utilisateur déjà connu (session remplacée) et met alors à jour ses informations |
| `user_disconnected` | `user_id` | un utilisateur cesse d'être visible : déconnexion, entrée en `invisible` hors vocal, Invisible qui quitte le vocal ; un utilisateur en vocal en est d'abord sorti (`voice_left`) |
| `member_roles_changed` | `members: [<MemberStanding>…]` | des membres, connectés ou non, ont d'autres rôles ou d'autres protections (« Rôles ») |
| `server_renamed` | `name` | après `set_server_name` |
| `server_access_changed` | `access` | après `set_server_password` |
| `video_limits_changed` | `limits: VideoLimits` | les limites des vidéos ont changé (remplace `video_limits` du `welcome`, F125, F470, F472, F473) |
| `priority_attenuation_changed` | `percent: PriorityAttenuation` | l'atténuation de la parole prioritaire a changé (remplace `priority_attenuation_percent` du `welcome`, F438) |
| `server_mute_changed` | `user_id`, `state: ServerMute` | un modérateur a coupé ou rétabli le micro de cet utilisateur, connecté ou non (F108, F109) ; à un visiteur, seulement pour qui il voit |

Serveur → client, à une seule session :

| Message | Champs | Quand |
| --- | --- | --- |
| `view_refreshed` | `server: <ServerSnapshot>` | ce que la session a le droit de voir a changé : rôle donné ou retiré, canal devenu visible. Remplace l'état local du serveur, non-lus et présences compris |

Les messages du profil (pseudo, statut, accroche, liens, photo, nombre de membres) sont dans « Profil » ; ceux des messages privés, de la photo du serveur et des fonctions du serveur (`server_features_changed`), dans « Messages privés » et « Photo du serveur » ; `server_theme_changed`, dans « Thème du serveur ».

## Profil (F277 à F314)

Deux règles traversent cette section :

- **le serveur fait foi pour le pseudo** : un pseudo ne voyage jamais seul, toujours à côté d'un `user_id`, et c'est le pseudo actuel au moment de l'envoi ;
- **un membre Invisible est hors ligne pour les autres** : aucun message, aucune liste et aucune réponse ne dit à une autre session qu'il est connecté, sauf pendant qu'il est dans un canal vocal (« Statut et visibilité »).

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `set_nickname` | `user_id`, `nickname` | change son pseudo, ou celui d'un autre avec `manage_members` (F278, F283) |
| C → S | `set_status` | `status: <Status>` | change le statut de sa session (F284) |
| C → S | `set_tagline` | `tagline: <Tagline> \| null` (obligatoire) | change ou retire sa propre accroche (F293) |
| C → S | `set_links` | `links: [<ProfileLink>…]` | remplace sa propre liste de liens, dans cet ordre (F294) |
| C → S | `clear_tagline` | `user_id` | `manage_members` : retire l'accroche d'un membre (F296) |
| C → S | `remove_link` | `user_id`, `link: <ProfileLink>` | `manage_members` : retire ce lien d'un membre (F296) |
| C → S | `set_avatar` | `upload_id` | fait de cet envoi sa photo de profil ; l'ancienne est effacée (F298) |
| C → S | `remove_avatar` | `user_id` | retire sa photo, ou celle d'un autre avec `manage_members` (F302) |
| C → S | `fetch_profile` | `user_id` | demande le profil d'un membre connu du serveur, connecté ou non (F307) |
| S → C | `nickname_changed` | `user_id`, `nickname` | à toutes les sessions qui connaissent le membre (« Ce qu'apprend un visiteur »), qu'il soit connecté, hors ligne ou Invisible |
| S → C | `status_changed` | `user_id`, `status` | aux autres sessions, quand le statut montré d'un membre visible change ; jamais `invisible` |
| S → C | `profile_changed` | `user_id` | à toutes les sessions qui peuvent lire sa fiche : l'accroche ou les liens de ce membre ont changé ; un client qui affiche sa fiche la redemande |
| S → C | `avatar_changed` | `user_id`, `avatar: <AvatarId> \| null` | à toutes les sessions qui connaissent le membre, lui compris |
| S → C | `profile_moderated` | `action: <ProfileModeration>` | à la cible seule, si elle est connectée et n'est pas l'admin lui-même : un admin vient de toucher à son profil. Rien n'est gardé pour une cible hors ligne |
| S → C | `profile` | `request_id`, `profile: <Profile>` | réponse à `fetch_profile`, au seul demandeur, juste après l'`ack` |
| S → C | `profile_features_changed` | `features: <ProfileFeatures>` | diffusé à tous : remplace `profile_features` du `welcome` (F312) |
| S → C | `member_count_changed` | `count: <MemberCount>` | aux autres sessions qui ont `see_members` : remplace `member_count` du `welcome` (F314) |

Ce qui n'est pas une présence est envoyé pour un Invisible ou un membre hors ligne comme pour un autre : `nickname_changed`, `profile_changed`, `avatar_changed`, ses messages et ses réactions.

### Pseudo (F278 à F283)

- Droits, puis cible, puis unicité : viser un autre sans `manage_members`, ou plus haut que soi (« Rôles »), reçoit `forbidden` ; `user_id` inconnu, `not_found` ; pseudo lié à une autre identité, sans tenir compte de la casse, `nickname_taken` (sans fermer la session).
- Le pseudo qu'on porte déjà, à la casse près : accepté et diffusé ; à l'identique : `ack`, rien n'est diffusé.
- L'ancien pseudo est libre dès l'`ack`. Le contrôle et l'écriture se font dans la même transaction : de deux demandes simultanées du même pseudo, une seule passe.
- À la réception de `nickname_changed`, un client met à jour ce qu'il a chargé : `users`, `author_nickname` des messages et des messages cités, `nickname` des plages de mention, des réacteurs et des fichiers du stockage.
- Quand un admin change le pseudo d'un autre, la cible connectée reçoit `profile_moderated` (`nickname_changed`) après `nickname_changed`. Hors ligne, elle ne reçoit rien : son client compare `welcome.nickname` à celui qu'il gardait (F283). Un admin qui change son propre pseudo ne reçoit pas `profile_moderated`.
- Les renommages sont appliqués dans l'ordre de leur écriture en base : un `nickname_changed` plus ancien que le dernier envoyé pour ce membre n'est pas diffusé (son `profile_moderated` part quand même à la cible).

### Statut et visibilité (F284 à F287)

Le statut est tenu en mémoire, par session ; il n'est pas gardé d'une session à l'autre ni en base. Le serveur ne décide jamais d'un statut : l'absence automatique est l'affaire du client, qui envoie `away` puis `online`.

Un utilisateur connecté est **visible** d'une autre session s'il n'est pas `invisible`, ou s'il est dans un canal vocal. Il est toujours visible de lui-même, avec son vrai statut. Son **statut montré** aux autres est son statut, ou `online` s'il est `invisible` (donc en vocal). Ces deux règles sont une seule fonction du serveur ; un admin y est traité comme un membre.

- `ServerSnapshot.users` (dans `welcome` et `view_refreshed`) ne porte que les utilisateurs visibles de la session, elle-même comprise.
- Un utilisateur qui devient visible des autres leur est annoncé par `user_connected` (avec le statut montré et les rôles à jour) ; un utilisateur qui cesse de l'être, par `user_disconnected`. C'est le cas à la connexion et à la déconnexion (rien pour une session `invisible` hors vocal), à un `set_status` qui entre dans `invisible` ou en sort hors vocal, et quand un Invisible rejoint ou quitte le vocal : `user_connected` part avant son `voice_joined`, `user_disconnected` après son `voice_left` ; un changement de canal ne le fait pas disparaître.
- `status_changed` part aux autres sessions chaque fois que le statut montré change sans que la visibilité change. En vocal : `invisible` → `away` diffuse `away` ; `do_not_disturb` → `invisible` diffuse `online` ; `online` → `invisible` et l'inverse ne diffusent rien.
- Une session qui en remplace une autre est annoncée à partir de ce que les autres voyaient : rien si c'est la même chose, `status_changed` si seul le statut montré change, `user_connected` ou `user_disconnected` si la visibilité change. Un `set_status` d'une session remplacée est ignoré.
- `member_roles_changed` part aux mêmes sessions que le membre soit là, absent ou Invisible : il ne dit rien de sa présence.
- `kick` d'un Invisible hors vocal répond `not_found`, sans effet, comme pour un membre hors ligne : personne ne peut s'en servir pour savoir qui est là. `ban` agit comme d'ordinaire.
- `fetch_profile` d'un Invisible hors vocal, par un autre que lui, rend `status: null`.
- Pour un admin qui lit les membres hors ligne, un Invisible hors vocal en est un comme un autre (« Membres hors ligne et bannissements »).
- Le nombre maximum d'utilisateurs compte les Invisibles. Les droits, les mentions, les non-lus et les messages d'un Invisible ne changent pas.
- `set_status` avec le statut déjà porté : `ack`, rien n'est diffusé.

### Accroche et liens (F293 à F296)

- Une liste de plus de 5 liens ou avec un doublon rend la trame invalide (`malformed_message`).
- `set_tagline` et `set_links` : taglines ou liens désactivés, `profile_part_disabled` ; valeur inchangée, `ack` sans rien diffuser ; sinon `profile_changed` à qui peut lire la fiche.
- `clear_tagline` et `remove_link` : avec `manage_members`, et jamais contre plus haut que soi (« Rôles ») ; sur soi-même, réservés aux admins (`forbidden` sinon) ; permis quelle que soit la partie désactivée. Droits, puis utilisateur inconnu (`not_found`), puis pour `remove_link` lien absent (`not_found` ; même site et même identifiant, casse ASCII ignorée). `clear_tagline` sans accroche : `ack`, rien n'est diffusé. Sinon `profile_changed` à tous, puis `profile_moderated` (`tagline_cleared`, `link_removed`) à la cible connectée si ce n'est pas l'admin lui-même.

Adresse d'un lien, reconstruite par le client :

| `site` | Adresse |
| --- | --- |
| `github` | `https://github.com/{handle}` |
| `gitlab` | `https://gitlab.com/{handle}` |
| `twitch` | `https://www.twitch.tv/{handle}` |
| `youtube` | `https://www.youtube.com/@{handle}` |
| `x` | `https://x.com/{handle}` |
| `bluesky` | `https://bsky.app/profile/{handle}` |
| `instagram` | `https://www.instagram.com/{handle}` |
| `tiktok` | `https://www.tiktok.com/@{handle}` |
| `steam` | `https://steamcommunity.com/id/{handle}` |
| `reddit` | `https://www.reddit.com/user/{handle}` |
| `linkedin` | `https://www.linkedin.com/in/{handle}` |

### Photo de profil (F297 à F303)

La photo passe par le transport de fichiers (« Fichiers ») : ses octets ne sont jamais dans le WebSocket.

1. `begin_upload` avec `target: {"kind": "avatar"}` et un `file` de photo (`UploadSpec`) → `upload_ready`.
2. `PUT /uploads/<UploadId>` : les octets. Il n'y a pas de miniature (`PUT …/thumbnail` : `404`).
3. `set_avatar` attache l'envoi au profil → `avatar_changed` à toutes les sessions qui connaissent le membre.

Règles :

- **`begin_upload`** (cible `avatar`), dans l'ordre : photos désactivées (`profile_part_disabled`), taille au-dessus de 256 Kio (`avatar_too_large`, quelle que soit la taille maximale de fichier réglée par les admins), envois en attente (`too_many_uploads`), quota total (`scope: "server"`), quota par membre (`scope: "member"`). Pour le quota par membre, la photo actuelle du membre n'est pas comptée : elle va être remplacée ; pour le quota total, elle l'est. Un admin n'a pas de quota par membre.
- **`set_avatar`**, dans l'ordre et dans une transaction : envoi inconnu, d'une autre session, d'une autre cible ou expiré (`unknown_upload`), pas encore reçu en entier (`upload_incomplete`), photos désactivées (`profile_part_disabled`), début du fichier qui n'est ni PNG, ni JPEG, ni WebP (`not_an_image` ; l'envoi est effacé). Le serveur ne lit que les douze premiers octets reçus : `89 50 4E 47 0D 0A 1A 0A` (PNG), `FF D8 FF` (JPEG), `RIFF`, quatre octets, `WEBP` (WebP), quel que soit le format annoncé. Il ne décode rien et ne vérifie pas les dimensions annoncées. Chaque photo reçoit un nouvel identifiant tiré au hasard, même pour un contenu déjà vu.
- **`remove_avatar`**, dans l'ordre : droits (`forbidden` sur un autre sans `manage_members`, ou plus haut que soi), photos désactivées pour sa propre photo (`profile_part_disabled`, admin compris), utilisateur inconnu ou sans photo (`not_found`). La photo d'un autre se retire même photos désactivées ; la cible connectée reçoit `profile_moderated` (`avatar_removed`) après `avatar_changed`.
- Les changements de photo suivent l'ordre de leur écriture en base, comme les renommages : un `avatar_changed` plus ancien que le dernier envoyé pour ce membre n'est pas diffusé (son `profile_moderated` part quand même).
- **`GET /avatars/<AvatarId>`** : jeton de session comme pour tout fichier ; une session lit la photo de qui elle connaît, toutes avec `see_members`. `404` pour un identifiant inconnu, la photo de quelqu'un qu'un visiteur ne connaît pas, une photo remplacée ou retirée, et pour toutes les photos, admins compris, quand les photos sont désactivées. Mêmes en-têtes, limites et coupures que `/files/` ; une photo prend l'un des 4 transferts de la session.
- Les identifiants de photo (`OnlineUser.avatar`, `ChatMessage.author_avatar`, `Profile.avatar`) sont donnés même quand les photos sont désactivées : c'est le client qui les ignore alors.
- L'ancienne photo quitte le disque dès que plus rien ne la référence (un même contenu peut servir à une pièce jointe). Un envoi jamais attaché est effacé à 10 minutes ou au redémarrage, comme tout envoi. Aucun nettoyage ni aucune rétention ne touche à une photo ; `storage` donne leur poids dans `avatars_bytes` (« Stockage et nettoyage »).

### Fiche (F277, F307, F309)

`fetch_profile` : `user_id` inconnu, ou fiche qu'un visiteur ne peut pas lire, `not_found`. Un membre banni garde son profil. `status` est celui que le demandeur voit (`null` hors ligne ou caché). Une partie désactivée se lit vide (`tagline: null`, `links: []`), sauf avec `manage_members`, qui les lit toujours pour pouvoir les retirer ; la photo est toujours donnée. `message_count` compte tous les messages du membre encore présents dans les canaux, canaux réservés compris ; ceux des conversations ne comptent pas (« Chat dans une conversation »). `direct` dit au demandeur s'il peut ouvrir un message privé avec ce membre (« Blocage et refus des messages privés »).

### Parties du profil et nombre de membres (F312, F314)

- **Parties** : `profile_features` dit quelles parties (photos, liens, accroches) le serveur active. Une partie désactivée refuse sa modification (`set_tagline`, `set_links`, `begin_upload` de cible `avatar`, `set_avatar`, `remove_avatar` sur soi : `profile_part_disabled`, admin compris), se lit vide pour un membre, reste en base et revient à la réactivation. Elle se règle par le fichier de configuration (section `[profile]`, voir « Configuration ») ; un changement diffuse `profile_features_changed` à tous.
- **Nombre de membres** : `null` sans `see_members` (F602) ; sinon `member_count` compte les identités qui se sont connectées au moins une fois, bannies comprises. `member_count_changed` part aux autres sessions qui ont ce droit quand une connexion est admise et que le nombre a monté depuis le dernier envoyé, jamais plus petit : à la première connexion d'une identité, même ouverte en `invisible` (le nombre monte alors sans que personne n'apparaisse). Le nouveau venu lit le nombre dans son `welcome`. Une connexion refusée (`server_full`) n'annonce rien ; l'identité qu'elle a créée est comptée à la prochaine connexion admise.

## Messages privés (F315 à F340)

Quatre règles traversent cette section :

- **une conversation est un lieu de chat** : elle est désignée par un `ChannelId`, pris dans la même suite que ceux des canaux, et toutes les requêtes et tous les messages du chat (« Chat », « Réactions », « Messages épinglés », « Recherche », « Fichiers ») s'y appliquent sans changer de forme. Elle n'est jamais dans `categories` ni `channels` ;
- **une conversation n'existe que pour ses participants** : pour toute autre session, admin compris, son `ChannelId` répond `not_found`, comme un identifiant inconnu, et aucun message ne la nomme ; il en va de même d'un groupe encore sans message pour ses participants autres que son créateur (F322, « Conversations ») ;
- **une conversation n'est qu'un lieu de chat** : toute requête qui n'est pas du chat ou de cette section (vocal, vidéo, partage d'écran, modération vocale, gestion et réglages d'un canal) répond `not_found` sur son `ChannelId`, participant compris ;
- **le serveur ne dit jamais à quelqu'un qu'il est bloqué** : le refus d'écrire est `direct_unavailable`, le même que pour un membre qui refuse les messages privés, et aucun message n'est envoyé au bloqué.

### Conversations (F315 à F325)

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `open_direct` | `user_id` | ouvre le message privé à deux avec ce membre : l'existant, ou un nouveau (F322) |
| C → S | `create_group` | `user_ids: [<UserId>…]`, `name: <ConversationName> \| null` | crée un groupe avec ces 2 à 9 autres membres ; le demandeur en est le gestionnaire (F318) |
| C → S | `add_participant` | `channel_id`, `user_id` | gestionnaire : ajoute un membre au groupe |
| C → S | `remove_participant` | `channel_id`, `user_id` | gestionnaire : retire un autre participant |
| C → S | `rename_conversation` | `channel_id`, `name: <ConversationName> \| null` | gestionnaire : renomme le groupe, ou retire son nom |
| C → S | `leave_conversation` | `channel_id` | quitte un groupe (F319) |
| C → S | `hide_conversation` | `channel_id` | masque la conversation dans sa liste (F325) |
| C → S | `fetch_conversations` | `before: <ConversationCursor> \| null` | demande une page de ses conversations non masquées, par activité décroissante |
| S → C | `conversation` | `request_id`, `conversation: <Conversation>` | réponse à `open_direct` et à `create_group`, au seul demandeur, juste après l'`ack` |
| S → C | `conversations` | `request_id`, `conversations: [<Conversation>…]`, `state: <HistoryState>` | réponse à `fetch_conversations` : 50 au plus, bornées par `MAX_PAGE_BYTES` ; `more` s'il en reste |
| S → C | `conversation_opened` | `conversation: <Conversation>` | à un participant chez qui la conversation apparaît : premier message d'une conversation, ajout à un groupe qui a déjà un message, message arrivé dans une conversation masquée. Part avant le `message_created` qui la fait apparaître |
| S → C | `conversation_updated` | `channel_id`, `name`, `manager`, `participants`, `state`, `change: <ConversationChange>` | aux participants connectés, sauf celui chez qui elle est masquée ou n'est pas encore apparue : participants, nom, gestionnaire ou état ont changé |
| S → C | `conversation_closed` | `channel_id` | au participant chez qui elle disparaît : il a quitté, il a été retiré, il l'a masquée ; jamais à un participant chez qui elle n'est pas encore apparue |

Règles :

- **Ordre des vérifications** de `open_direct` : demandeur sans `see_members` (`forbidden`, F603) ; messages privés désactivés (`direct_messages_disabled`) ; `user_id` égal au demandeur (`invalid_state`) ; membre inconnu (`not_found`) ; puis, s'il existe déjà une conversation entre les deux où un message a déjà été envoyé, elle est rendue telle quelle, masquage levé pour le demandeur, quels que soient le blocage, le refus ou un bannissement (elle est alors `read_only` ou `refused`, et l'écriture y est refusée) ; sinon, cible bannie, cible qui a bloqué le demandeur, ou cible en `nobody` alors que le demandeur n'est pas admin : `direct_unavailable` ; sinon la conversation est créée, ou la conversation existante où rien n'a jamais été envoyé est rendue. Deux `open_direct` simultanés de la même paire rendent la même conversation : l'unicité est tenue par la base, dans la transaction qui crée.
- **Conversation neuve** : un message privé à deux est masqué chez l'autre membre jusqu'au premier message (F322). `conversation_opened` lui arrive alors, puis `message_created`. `conversation_opened` porte déjà le message qui la fait apparaître (`last_message`, `unread`) : le client ne compte pas une seconde fois le `message_created` qui suit. Il en va de même quand une conversation masquée réapparaît.
- **Groupe sans message** (F322) : tant qu'aucun message n'y a été envoyé, un groupe n'existe que pour son créateur, qui en est le gestionnaire et le seul à pouvoir y écrire. Pour ses autres participants, il n'existe pas : rien ne leur en est envoyé (ni `conversation_opened`, ni `conversation_updated`, ni `conversation_closed`, ni `typing`), il n'est ni dans leurs pages de `fetch_conversations` ni dans `unread`, et toute requête qui le vise (chat, `typing`, `hide_conversation`, `leave_conversation`, `/files/`…) répond comme pour un identifiant inconnu. Ils comptent pourtant dans ses 10 participants, et lui dans leurs 100 groupes. Au premier message, chacun reçoit `conversation_opened` puis `message_created`, comme une conversation masquée qui réapparaît (sauf un participant qui a bloqué le créateur entre-temps : le groupe lui reste masqué, F325, F337). Un groupe sans message ne change jamais de gestionnaire : un bannissement de son créateur ne le donne à personne, et le créateur qui le quitte le supprime.
- **`create_group`** : une liste de moins de 2 ou de plus de 9 membres, avec un doublon ou avec le demandeur rend la trame invalide. Dans l'ordre : demandeur sans `see_members` (`forbidden`, F603), messages privés désactivés (`direct_messages_disabled`), groupes désactivés (`groups_disabled`), membre inconnu (`not_found`), puis pour chaque cible la règle de `open_direct` sans conversation existante (`direct_unavailable`, sans dire quelle cible), puis la limite de 100 groupes du demandeur ou d'une cible (`conversation_limit_reached`). Seul le demandeur reçoit le groupe (`conversation`) ; les autres participants le reçoivent à son premier message (« Groupe sans message »).
- **`add_participant`** : dans l'ordre, conversation inconnue, dont le demandeur n'est pas participant, ou à deux (`not_found`) ; groupes désactivés (`groups_disabled`) ; demandeur qui n'est pas le gestionnaire (`forbidden`) ; membre inconnu (`not_found`) ; déjà participant (`ack`, rien n'est diffusé) ; cible indisponible (`direct_unavailable`, mêmes règles) ; 10 participants (`conversation_full`), limite de la cible (`conversation_limit_reached`). L'ajout se fait dans la transaction qui vérifie : de deux ajouts simultanés du dixième, un seul passe. L'ajouté reçoit `conversation_opened` si le groupe a déjà un message, sinon au premier message ; les autres qui l'ont dans leur liste, `conversation_updated` (`joined`). Son **plancher** est le dernier message qui existait à son ajout : il ne lit rien d'avant, selon les règles de « Historique "depuis l'arrivée" », avec ce plancher à la place de celui de l'utilisateur.
- **`remove_participant`** : mêmes premières vérifications ; se viser soi-même : `invalid_state` (on quitte par `leave_conversation`) ; cible qui n'est pas participante : `not_found`. Le retiré reçoit `conversation_closed` (rien si le groupe ne lui était pas encore apparu), les autres `conversation_updated` (`removed`).
- **`leave_conversation`** : conversation à deux : `invalid_state`. Le partant reçoit `conversation_closed`, les autres `conversation_updated` (`left`, et le nouveau `manager` si c'était lui : le plus ancien participant non banni, par `joined_at` puis par identifiant, de préférence parmi ceux qui ont `see_members`, sans quoi il ne gérerait rien (F603) ; s'il ne reste que des bannis, le plus ancien d'entre eux). Le dernier participant qui part supprime le groupe, ses messages et ses fichiers ; le créateur qui quitte un groupe encore sans message le supprime aussi, sans rien envoyer aux autres. Un participant retiré ou parti perd tout de suite la lecture : ses envois en attente vers la conversation sont effacés, et toute requête ou tout `GET /files/` qui suit répond comme pour une conversation inconnue (voir « Limites connues (V1.8) » pour un téléchargement déjà commencé).
- **`rename_conversation`** : nom identique : `ack`, rien n'est diffusé ; sinon `conversation_updated` (`renamed`).
- **`hide_conversation`** : `ack`, puis `conversation_closed` au demandeur seul. Le masquage tombe au premier `send_message` ou `send_gif` qui y arrive, le sien compris (F325), sauf celui d'un participant que la session a bloqué, ou à un `open_direct` du demandeur ; un groupe masqué se retrouve au message suivant.
- **`fetch_conversations`** : messages privés désactivés : page vide, `complete`. Groupes désactivés : la page ne porte aucun groupe. `before` n'est qu'une borne.
- **Membre banni** (F332) : au bannissement et au débannissement d'un membre, les participants connectés de ses conversations reçoivent `conversation_updated` (`state_changed` pour une conversation à deux, au bannissement et au débannissement ; `manager_changed` pour un groupe dont il était gestionnaire, au bannissement : débanni, il ne le redevient pas ; un groupe sans message garde son créateur). Au débannissement d'un participant d'un groupe dont le gestionnaire est banni, le plus ancien participant non banni (lui le cas échéant) devient gestionnaire, `manager_changed` : un groupe qui a un participant non banni a toujours un gestionnaire non banni. La fin d'un bannissement temporaire n'envoie rien : l'état est relu à chaque `fetch_conversations`, `open_direct` et `send_message`.

### Chat dans une conversation (F316, F317, F326)

Les requêtes du chat prennent le `ChannelId` d'une conversation. Ce qui diffère d'un canal :

- **Droit** : il faut être participant. Sinon `not_found`, pour toute requête et pour un `message_id` de la conversation. Aucun rôle ne donne de droit en plus : `delete_message` sur le message d'un autre, `forbidden` pour tous ; `clear_reaction`, `forbidden` pour tous ; `pin_message` et `unpin_message`, permis à tout participant qui a `see_members`.
- **Écriture** (`send_message`, `send_gif`, `edit_message`, `begin_upload`, `add_reaction`, `pin_message`) : sans `see_members`, `forbidden` (F603) ; messages privés désactivés, `direct_messages_disabled` (et `groups_disabled` pour un groupe) ; conversation à deux `read_only`, `conversation_read_only` ; conversation à deux dont l'un a bloqué l'autre, dans un sens ou dans l'autre, `direct_unavailable` ; conversation à deux dont l'autre membre est en `nobody`, écrite ou non, `direct_unavailable`, sauf pour un admin d'après son rôle au moment de la requête (F339). `delete_message` de son propre message, `remove_reaction` et `unpin_message` restent permis dans ces trois derniers cas (`read_only`, blocage, refus) ; fonction désactivée, tout est refusé.
- **Lecture** : `fetch_history`, `fetch_pins`, `search_messages` (portée `channel`), `fetch_reactors` et les téléchargements restent permis en `read_only`, en `refused` et entre deux membres bloqués ; ils répondent `direct_messages_disabled` ou `groups_disabled` quand la fonction est désactivée, et `/files/` répond alors `404`. `/files/` répond aussi `404` à un non-participant, admin compris, à un participant pour un fichier sous son plancher, et à un participant parti ou retiré.
- **Diffusion** : `message_created`, `message_edited`, `message_deleted`, `reaction_changed`, `reaction_cleared`, `message_pinned`, `message_unpinned` et `history_reset` vont aux participants connectés qui peuvent lire le message (plancher), et à eux seuls. Rien d'une conversation n'est diffusé vers un participant chez qui elle est masquée, sauf ce qui la fait réapparaître (`conversation_opened`, puis le message) : ni message d'un auteur bloqué, ni modification, ni réaction, ni épinglé, ni `read_receipt`, ni `conversation_updated`.
- **Mentions** : seuls les participants qui peuvent lire le message sont retenus et reçoivent une plage ; `@tous` n'est jamais retenu, quel que soit le rôle.
- **Réglages** : `formatting` vaut `enabled`, les fichiers sont permis à tout participant (`files_not_allowed` ne s'y produit pas), l'historique est complet au-dessus du plancher du participant. Les réglages des canaux sur une conversation : `not_found`.
- **Fichiers** : taille maximale et quotas comme dans un canal (`member` : l'auteur ; `server`). Un GIF envoyé n'entre pas dans la banque (F317).
- **Recherche** : portée `server` : aucune conversation.
- **Types** : `ChatMessage`, `UnreadCount`, `history`, `pins` et `search_results` gardent leur forme ; leur `channel_id` peut être celui d'une conversation, et `mentions` n'y vaut jamais `everyone`.
- **Compteurs** : le nombre de messages d'une fiche (`Profile`, `list_users`) et les comptes de messages du plan de configuration ne comptent que les messages des canaux, pour qu'un compteur qui monte ne trahisse pas une activité privée.

### Non-lus d'une conversation (F324)

`UnreadCount` d'une conversation : `count` compte les messages des autres au-dessus du dernier lu et du plancher du participant, sauf ceux d'un auteur que la session a bloqué (F337) ; `mentions` et `replies` suivent leurs règles ordinaires, avec la même exception ; `everyone_mentions` vaut 0. Le client traite tout `count` d'une conversation comme personnel. `mark_read` le fait baisser. Une conversation masquée n'a pas d'entrée : le masquage tombe au premier message.

### « écrit… » et accusé de lecture (F327, F328)

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `typing` | `channel_id` | la session écrit dans cette conversation |
| S → C | `typing` | `channel_id`, `user_id` | aux autres participants connectés chez qui la conversation n'est pas masquée : ce membre écrit |
| S → C | `read_receipt` | `channel_id`, `user_id`, `message_id` | aux autres participants connectés : ce membre a lu jusqu'à ce message |

- `typing` : tout ce qui n'est pas une conversation dont on est participant, canal visible compris, `not_found`, comme un identifiant inconnu (F74) ; fonction désactivée : `direct_messages_disabled` ou `groups_disabled`, comme toute requête (« Fonctionnalités et désactivation ») ; autres cas où l'écriture est refusée (ci-dessus : sans `see_members`, `read_only`, blocage, refus) : `ack`, rien n'est relayé. Le client en envoie un au plus toutes les 3 secondes tant que la saisie change (`TYPING_INTERVAL_SECS`) ; le serveur ignore les autres avant toute vérification : un `typing` ignoré (moins de 3 s après le précédent de la session au même identifiant, ou session `invisible` hors vocal) reçoit `ack`, quel que soit l'identifiant. Le destinataire efface l'indicateur 6 secondes après le dernier reçu (`TYPING_TTL_SECS`), ou à `message_created` de ce membre. Rien n'est gardé.
- Accusé : dans une conversation, un `mark_read` qui avance le dernier lu publie la lecture : `read_receipt` aux autres participants, et `seen` du participant dans `Conversation`. Un `mark_read` sans effet ne publie rien. Comme le message, une lecture sous le plancher du destinataire ne lui est pas montrée : `seen` vaut alors `null` pour lui.
- **Invisible** : une session `invisible` hors vocal ne relaie pas `typing`, et ses `mark_read` avancent ses non-lus sans publier ; la lecture est publiée à son retour à un statut visible, à sa connexion suivante sous un statut visible, ou à son entrée en vocal (« Statut et visibilité ») : un `read_receipt` par conversation où elle a avancé.
- **Blocage** : entre un membre et celui qu'il a bloqué, `typing` et `read_receipt` ne sont relayés dans aucun sens, et `seen` vaut `null` de l'un pour l'autre ; dans un groupe, les autres participants les reçoivent.

### Blocage et refus des messages privés (F335 à F339)

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `block_user` | `user_id` | bloque ce membre |
| C → S | `unblock_user` | `user_id` | le débloque |
| C → S | `fetch_blocked` | | demande la liste de ses bloqués |
| S → C | `blocked_users` | `request_id`, `users: [<BlockedUser>…]` | réponse, au seul demandeur : 100 au plus, par pseudo |
| C → S | `set_direct_policy` | `policy: <DirectPolicy>` | accepte ou refuse les messages privés |
| C → S | `search_members` | `query: <MemberQuery>` | cherche un membre du serveur par son pseudo |
| S → C | `members` | `request_id`, `members: [<MemberMatch>…]` | réponse : 25 au plus, par pseudo |

- `block_user` : soi-même, `invalid_state` ; déjà bloqué, `ack` ; membre inconnu, ou dont un visiteur ne connaît pas le pseudo, `not_found` ; 100 bloqués, `block_limit_reached`. `unblock_user` d'un membre non bloqué : `ack`. Ces requêtes restent permises quand les messages privés sont désactivés. Rien n'est envoyé au bloqué ni à personne d'autre : la session tient sa liste à jour par l'`ack`.
- Le blocage ne joue que sur les messages privés (« Conversations », « Chat dans une conversation », « Non-lus », « écrit… »). Dans les canaux, rien ne change (F338) ; `fetch_profile` rend au bloqué le même profil qu'avant, et `direct` n'y dit rien du blocage.
- `set_direct_policy` : valeur inchangée, `ack` ; sinon `profile_changed` à toutes les sessions qui peuvent lire la fiche, pour que les fiches ouvertes relisent `direct`, puis `conversation_updated` (`state_changed`) à l'autre membre de chacun de ses messages privés à deux qui l'a dans sa liste : `refused` (ou `open` pour un admin) en passant à `nobody`, `open` en revenant à `everyone` (sauf `read_only`). `nobody` ferme l'écriture des messages privés à deux déjà ouverts, mais pas celle des groupes ; celui qui refuse y écrit toujours ; un admin n'y est jamais soumis, d'après son rôle au moment de la requête (l'état `refused` montré à une session suit son rôle lu au moment où l'état est envoyé : un changement de rôle ne renvoie pas `conversation_updated`).
- `search_members` : sans `see_members`, `forbidden` (F602) ; messages privés désactivés, `direct_messages_disabled`. La correspondance est celle de `text::matches` sur le pseudo (F221) ; une requête sans mot d'au moins deux caractères cherche par préfixe du pseudo plié (F321). La réponse ne porte ni le demandeur ni les bannis, et ne dit rien de la présence : un membre connecté, hors ligne ou Invisible y figure de la même façon.

### Fonctionnalités et désactivation (F340, F366, F367)

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| S → C | `server_features_changed` | `features: <ServerFeatures>` | diffusé à tous : remplace `features` du `welcome` |

- `features` du `welcome` dit ce que le serveur active. Un changement, par le fichier de configuration (« Configuration »), diffuse `server_features_changed` à tous ; le client vide ou redemande alors sa liste.
- **Désactivation** : rien n'est effacé. Les requêtes de « Conversations » (sauf `fetch_conversations`, qui rend une page vide) et l'écriture répondent `direct_messages_disabled` ou `groups_disabled` ; aucun événement de conversation n'est diffusé ; `unread` et `direct_peers` du `welcome` sont vides (pour les groupes seuls : sans les groupes). `block_user`, `unblock_user`, `fetch_blocked` et `set_direct_policy` restent servis.

### Ce qui ne passe pas par le protocole

Les niveaux de notification (F342), les notifications du système, l'icône, la pastille, le lancement au démarrage, les interrupteurs des sons et « Amis en ligne » sont l'affaire du client : ils ne s'appuient que sur les messages existants (`message_created`, `users`, `voice_states`) et sur `direct_peers`.

## Photo du serveur (F361 à F366)

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `set_server_photo` | `upload_id` | admin : fait de cet envoi la photo du serveur ; l'ancienne est effacée |
| C → S | `remove_server_photo` | | admin : retire la photo du serveur |
| S → C | `server_photo_changed` | `photo: <AvatarId> \| null` | diffusé à toutes les sessions : remplace `photo` du `welcome` |

- Le transport est celui de la photo de profil : `begin_upload` avec `target: {"kind": "server_photo"}`, `PUT /uploads/<UploadId>`, puis `set_server_photo`.
- **`begin_upload`** (cible `server_photo`), dans l'ordre : droits (`forbidden` pour un membre), photo du serveur désactivée (`server_photo_disabled`), taille (`avatar_too_large`), envois en attente (`too_many_uploads`), quota total (`scope: "server"`). Aucun quota de membre.
- **`set_server_photo`** : droits, envoi inconnu, d'une autre session ou d'une autre cible (`unknown_upload`), incomplet (`upload_incomplete`), désactivée (`server_photo_disabled`), signature (`not_an_image`, envoi effacé), comme `set_avatar`. Chaque photo reçoit un nouvel `AvatarId`.
- **`remove_server_photo`** : droits, désactivée (`server_photo_disabled`), pas de photo (`not_found`).
- **Téléchargement** : `GET /avatars/<AvatarId>`, la route des photos de profil, sert aussi la photo du serveur, avec le jeton de session ; `404` quand elle est désactivée, remplacée ou retirée. L'état des photos de profil (`profile_features.photos`) ne joue pas sur elle, et l'inverse non plus.
- Photo désactivée : `photo` vaut `null` dans `ServerSnapshot`, et le changement du réglage diffuse `server_photo_changed` avec `null`, ou avec la photo gardée à la réactivation. Aucun nettoyage ni aucune rétention ne la touche ; `storage` donne son poids dans `server_photo_bytes`. Elle compte dans le quota total seulement.

## Thème du serveur (F506, F507, F512)

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `set_server_theme` | `values: <ThemeValues>`, `background: <UploadId> \| null` | admin : donne ce thème au serveur ; l'ancien est effacé, image comprise |
| C → S | `remove_server_theme` | | admin : retire le thème du serveur |
| C → S | `fetch_server_theme` | | demande le thème du serveur |
| S → C | `server_theme` | `request_id`, `theme: <ServerTheme> \| null` | réponse au demandeur, juste après l'`ack` ; `null` : pas de thème, ce n'est pas un refus |
| S → C | `server_theme_changed` | `theme: <ThemeId> \| null` | diffusé à toutes les sessions : remplace `theme` du `welcome` |

```json
{"request_id": 40, "type": "set_server_theme", "values": "format = 1\nname = \"Braise\"\n…", "background": 12}
{"type": "server_theme_changed", "theme": "00112233445566778899aabbccddeeff"}
{"request_id": 41, "type": "fetch_server_theme"}
{"type": "server_theme", "request_id": 41, "theme": {"id": "00112233445566778899aabbccddeeff", "values": "format = 1\n…",
 "background": {"size": 812345, "format": "jpeg", "width": 2560, "height": 1440}}}
```

- **Annonce, puis demande** : `welcome`, `view_refreshed` et `server_theme_changed` ne portent que le `ThemeId`. Un client qui a déjà ce `ThemeId` en copie ne demande rien (F509). Le `ThemeId` change à chaque import : une copie n'est jamais périmée sous le même identifiant.
- **Image** : `begin_upload` avec `target: {"kind": "theme_background"}`, `PUT /uploads/<UploadId>`, puis `set_server_theme` avec cet `upload_id`. Un thème sans image s'envoie avec `background: null`, sans envoi.
- **`begin_upload`** (cible `theme_background`) : `forbidden` pour un membre, `background_too_large` au-dessus de 1 Mio, `too_many_uploads`, puis `storage_quota_reached` (`scope: "server"` ; aucun quota de membre, F512). L'image en place compte jusqu'à son remplacement : sur un serveur presque plein, il faut retirer le thème avant d'en importer un autre.
- **`set_server_theme`** : `forbidden` pour un membre ; `invalid_theme` si `crates/theme` refuse les valeurs, si elles nomment une image alors que `background` vaut `null`, ou l'inverse ; `unknown_upload` pour un envoi inconnu, d'une autre session ou d'une autre cible ; `upload_incomplete` ; `not_an_image` si le fichier reçu n'est pas une image du format et des dimensions annoncés ; `storage_quota_reached` si le quota total est dépassé, l'image reçue y comptant déjà. Les refus sont dits dans cet ordre. Un refus garde l'ancien thème (F507). `not_an_image` efface l'envoi ; après tout autre refus, il reste utilisable jusqu'à son expiration.
- **Ce que le serveur vérifie de l'image** : sa signature et son en-tête (format, largeur, hauteur), sans décoder les pixels. Une image coupée après son en-tête est acceptée : c'est le client qui la décode, et s'il n'y arrive pas il applique le thème sans image.
- **`fetch_server_theme`** : la réponse n'est jamais plus ancienne que le dernier `server_theme_changed` reçu avant elle. Un thème enregistré dans un format plus ancien est rendu tel quel (F513).
- **`remove_server_theme`** : `forbidden` pour un membre, `not_found` sans thème.
- **Téléchargement** : `GET /themes/<ThemeId>` rend l'image de fond, avec le jeton de session ; `404` si le thème est inconnu, remplacé, retiré ou sans image.
- **Ne jamais croire l'autre côté** : le serveur vérifie les valeurs avec le code du client ; chaque client revérifie ce qu'il reçoit, ignore des valeurs invalides, et applique sans image un thème dont l'image est invalide (F507).
- L'image du thème compte dans le quota total seulement ; `storage` donne son poids dans `server_theme_bytes`. Les valeurs, 16 Kio au plus, sont dans `database_bytes`. Ni la rétention ni les nettoyages n'y touchent, et le fichier de configuration ne le mentionne pas (F512).
- **Format et version** : ajouter, retirer ou changer une clé du format d'un thème change son numéro de format (`crates/theme`) et `PROTOCOL_VERSION` (F513). `crates/server/tests/theme_format.rs` le vérifie.

## Aperçus de liens (F381 à F428)

Sous un message, la carte ou l'image de son premier lien, obtenue par le serveur. Le client ne contacte jamais l'adresse d'un lien : il ne reçoit que l'aperçu et ses images, servies par le serveur.

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| S → C | `link_preview_added` | `channel_id`, `message_id`, `preview: <LinkPreview>` | à ceux qui lisent le message : l'aperçu vient d'être obtenu (F391) |
| S → C | `link_preview_removed` | `channel_id`, `message_id` | à ceux qui lisent le message : l'aperçu est retiré, par l'auteur ou un modérateur, ou le premier lien a changé (F394, F395, F397) |
| S → C | `link_preview_moderated` | `channel_id`, `message_id` | à l'auteur seul, s'il est connecté : un modérateur a retiré l'aperçu de son message, pour le bandeau (F395) ; jamais quand l'auteur l'a retiré lui-même, admin compris (F394 : rien n'est annoncé) |
| C → S | `remove_link_preview` | `message_id` | retire l'aperçu du message pour tous : son auteur, ou, dans un canal, qui a `moderate_messages` et peut le lire (F394, F395) |
| C → S | `get_link_preview_settings` | | admin : demande les réglages |
| C → S | `set_link_preview_settings` | `state`, `allowed_domains`, `blocked_domains` | admin : change les réglages présents (F398 ; « Réglages changés en partie ») |
| S → C | `link_preview_settings` | `state: <FeatureState>`, `allowed_domains`, `blocked_domains` (`LinkPreviewSettings`) | aux admins : réponse à `get_link_preview_settings`, juste après son `ack`, et diffusion après chaque changement |

- **Premier lien** (F382) : celui que rend `text::first_link`, la même fonction côté serveur et côté client, sur le document de `text::parse` (canal avec mise en forme) ou de `text::plain` (sans mise en forme : un lien entre accents graves compte, et il n'y a pas de spoiler). Elle rend aussi le rang du spoiler qui contient le lien, compté comme le client compte les spoilers à révéler ; le serveur ne le transmet pas : le client décide seul du masquage (F393).
- **Arrivée** : le message part sans attendre (`message_created` porte `link_preview: null`) ; l'aperçu arrive par `link_preview_added`, puis voyage avec le message (`history`, `pins`, `message_edited`, `search_results`, `last_message`). Il n'entre jamais dans `Reply` (F383).
- **Aucun message d'échec** (F424) : un chargement en cours, un échec et sa cause ne se voient dans aucun message du serveur. Un aperçu arrive entier, ou rien n'arrive, à personne, auteur compris.
- **Fonctionnalité** : `features.link_previews` (`ServerFeatures`) dit si les aperçus sont activés ; un changement diffuse `server_features_changed`.
- **Téléchargement** : `GET /previews/<PreviewPictureId>`, avec le jeton de session ; le droit de lire le message est relu à chaque requête, `404` sinon (F428).
- **Téléchargement sans jeton** : `GET /previews/…` sans jeton valide répond `404`, pas `401` : la réponse ne dit jamais si une image d'aperçu existe (F428).
- **`remove_link_preview`**, dans l'ordre : message que l'on ne lit pas, ou inconnu, `not_found` (un admin qui n'est pas participant d'une conversation y compris, F330) ; aperçu d'un autre sans `moderate_messages`, ou d'un admin sans l'être, `forbidden` ; dans une conversation, aperçu d'un autre, `forbidden` à tous, admins compris (F395). Aucun aperçu à retirer (le message n'en a pas, pas encore, n'en aura pas, déjà retiré, ou aperçus désactivés) : `ack` sans effet, rien n'est diffusé ; la réponse ne dit rien d'un chargement (F424). Sinon `ack`, l'aperçu est retiré pour de bon (seuls le lien et l'état restent, ses images sont effacées du disque, `GET /previews/…` répond `404`), `link_preview_removed` à ceux qui lisent le message, puis, si c'est un admin qui a retiré l'aperçu d'un autre, `link_preview_moderated` à l'auteur s'il est connecté (rien n'est gardé pour plus tard). Le message ne change pas et ne passe pas « modifié » ; un aperçu retiré ne revient pas pour le même lien.
- **Modification du message** (F397) : `edit_message` compare le premier lien de l'ancien texte et celui du nouveau. Même lien : rien ne bouge (l'aperçu reste, un aperçu retiré le reste, un échec n'est pas retenté, aucun site n'est contacté). Lien changé : après `message_edited`, `link_preview_removed` aux lecteurs si un aperçu était montré, ses images sont effacées, et le nouveau lien est chargé comme celui d'un nouveau message (`link_preview_added` ensuite, débit du membre compté). Plus de lien : l'aperçu disparaît de même. Un chargement en cours pour l'ancien lien n'est jamais écrit. Aperçus désactivés, l'ancien aperçu part de même mais rien n'est annoncé (aucun `link_preview_removed`) ; réactivés, le message n'a plus que l'aperçu de son nouveau lien.
- **Réglages** (F398, F399) : `get_link_preview_settings` et `set_link_preview_settings` sont réservés aux admins (`forbidden` pour un membre, rien ne change). `set_link_preview_settings` change les réglages présents, chaque liste en entier ; un domaine que le serveur ne garderait pas tel quel (étiquette `xn--` qui ne se décode pas, par exemple) est refusé `malformed_message`, comme un domaine que le type refuse (le client affiche « Domaine invalide. »). Après chaque changement, d'un client ou de la configuration, `link_preview_settings`, relu à son tour d'annonce, va aux admins connectés, celui qui a changé compris ; si l'état a changé, `server_features_changed` va à tous. Désactivés : aucun aperçu n'est chargé, écrit ni envoyé (`link_preview` à `null` partout), `GET /previews/…` répond `404`, rien n'est effacé ; réactivés, ils reviennent. Une liste changée vaut pour les chargements suivants, les aperçus déjà là restent.
- **Domaines** (F398) : un domaine couvre lui-même et ses sous-domaines, comparé étiquette par étiquette, le point final d'un nom retiré. Liste autorisée non vide : seuls les liens de ses domaines ont un aperçu ; un lien écrit avec une adresse IP n'appartient à aucun domaine. La liste bloquée l'emporte toujours, et vaut pour chaque requête d'un chargement : le lien, chaque redirection, l'image. Les listes s'ajoutent aux adresses refusées (F405), jamais à leur place.

## Catégories et canaux (F10, F11, F13)

Canaux à plat, rangés dans des catégories ou hors catégorie ; pas de sous-canaux. Ces requêtes sont aux admins et à qui a `manage_channels`, dans les limites de « Rôles » (F599).

| Message (C → S) | Champs | Effet |
| --- | --- | --- |
| `create_category` | `name` | catégorie ajoutée en dernière position |
| `rename_category` | `category_id`, `name` | |
| `move_category` | `category_id`, `position` | position bornée au nombre de catégories ; les autres se décalent |
| `delete_category` | `category_id`, `confirmed` | ses canaux passent hors catégorie ; ce qu'ils suivaient vient alors du serveur (F613) |
| `create_channel` | `category_id` (null = hors catégorie), `name`, `channel_type` | canal ajouté en dernière position ; il suit tous les réglages de sa catégorie, ou du serveur (F611) |
| `rename_channel` | `channel_id`, `name` | |
| `move_channel` | `channel_id`, `category_id` (null = hors catégorie ; obligatoire), `position`, `confirmed` | déplacement éventuel vers une autre catégorie : le canal garde ses valeurs propres et prend, pour le reste, celles du nouvel endroit (F613) |
| `delete_channel` | `channel_id` | supprime aussi son historique et ses fichiers ; les présents dans un canal vocal supprimé le quittent (`voice_left`, `deleted`) |

Après un changement, le serveur envoie la disposition complète, sans les canaux qu'elle ne voit pas, à chaque session pour qui quelque chose y change :

```json
{"type": "layout_changed", "categories": [<CategoryInfo>…], "channels": [<ChannelInfo>…]}
```

Identifiant inconnu : `not_found`. `delete_category` et `move_channel` se confirment s'ils ouvrent un canal ou raccourcissent une garde (« Changements à confirmer »).

### Réglages des canaux (F604, F611 à F613)

Quinze réglages : dix listes de rôles (« Qui peut ? », une par `ChannelAction`), l'historique, la mise en forme, la garde des fichiers, celle des messages et le débit. Chacun se règle pour tout le serveur, pour une catégorie ou pour un canal ; la valeur la plus précise l'emporte, et ce qui n'a pas de valeur propre suit la catégorie, puis le serveur. Une catégorie a aussi les réglages vocaux, même sans canal vocal. Réservé aux admins (`forbidden` sinon, avant toute autre vérification).

| Sens | Message | Champs | Effet |
| --- | --- | --- | --- |
| C → S | `fetch_settings` | `scope: <SettingsScope>` | demande tous les réglages de cet endroit |
| S → C | `settings` | `scope`, `settings: <ScopeSettings>` | réponse, au seul demandeur |
| C → S | `set_setting` | `scope`, les champs d'un `SettingValue`, `confirmed` | donne une valeur propre |
| C → S | `reset_setting` | `scope`, les champs d'un `SettingKey`, `confirmed` | suit de nouveau ce qui est au-dessus |
| C → S | `reset_settings` | `scope`, `confirmed` | de même pour tous les réglages de l'endroit |
| S → C | `settings_changed` | | aux admins, quand un réglage a changé, même par le fichier ou par la suppression d'un rôle ; sans contenu : le client relit ce qu'il montre |

```json
{"type": "set_setting", "request_id": 12, "scope": {"kind": "channel", "channel_id": 5},
 "setting": "allowed", "action": "view", "roles": [4], "confirmed": null}
```

- **Une liste** donne l'action aux rôles cités et à leurs descendants ; un admin fait tout, qu'il y soit ou non. Vide, elle veut dire « Admin seulement » : c'est une valeur propre, pas « suit ». Elle ne cite ni Admin ni Visiteur (`invalid_state`), ni un rôle inconnu (`not_found`).
- **Refus** : endroit inconnu, `not_found` ; réglage vocal sur un canal texte, `reset_setting` et `reset_settings` sur le serveur, `invalid_state`.
- **Ce que chacun reçoit** : `layout_changed`, avec `can` et les réglages qui s'appliquent, s'ils changent pour lui. Les listes de rôles, la provenance d'une valeur et `own_settings` ne vont qu'aux admins. `view_refreshed` suit pour qui gagne un canal.
- **Un changement vaut tout de suite** (F607), quelle qu'en soit la cause (liste, rôle, parent d'un rôle, canal rangé ailleurs, catégorie supprimée, fichier), avant la réponse à qui l'a demandé. `view` perdu : `voice_left` (`restricted`) et tout ce qui suit. `speak` : la voix n'est plus relayée, `speaking_changed` (`silent`), fin de la parole prioritaire, puis `speech_right_changed`. `share`, `webcam` : `share_stopped`, `webcam_stopped` (`not_allowed`). `launch` : ce qu'on a lancé dans ce canal quitte ses files, lecture en cours comprise. `write`, `send_files` : un envoi pas encore reçu en entier est coupé (voir « Fichiers »). Perdre `write` n'arrête pas ce qui joue.
- **Il faut voir un canal pour y agir** (F605) : sans `view`, les autres listes ne donnent rien, et le canal répond `not_found`. Un fichier, un GIF, `@tous` et un lancement depuis le chat demandent aussi `write`, comme modifier son message. Supprimer son message et retirer sa réaction ne demandent rien.
- **Conversations** : aucune de ces listes ne s'y applique (F316).
- **Au départ** : Membre pour huit listes, « Admin seulement » pour `mention_everyone` et `control`, historique depuis l'arrivée, mise en forme activée, tout est gardé, 64 kbit/s. Le canal « accueil » du fichier fourni est ouvert à Tout le monde pour `view` et `write` (F597).
- **Mise en forme** (F199) : le réglage ne touche aucun message et ne change rien à ce que le serveur accepte : c'est le client qui affiche le texte brut ou mis en forme (F200).

### Changements à confirmer (F596, F609, F614)

Une demande qui ouvrirait des canaux à plus de rôles, garderait un canal moins longtemps ou retirerait un canal à quelqu'un en supprimant un rôle est refusée une première fois, sans rien écrire : `confirmation_required`, avec ce qu'elle ferait (`impact`). La même demande, renvoyée avec `confirmed: <impact.id>`, s'applique.

```json
{"type": "error", "request_id": 12, "error": {"code": "confirmation_required", "impact": {
  "id": <ImpactId>, "kind": "channels",
  "opened": {"channels": [{"channel_id": 5, "before": [4], "after": [4, 7]}], "total": 1},
  "shortened": {"channels": [{"channel_id": 6,
    "before": {"keep_files": "forever", "keep_messages": "forever"},
    "after": {"keep_files": "days_7", "keep_messages": "forever"}}], "total": 1},
  "leaving": {"messages": 0, "files": 2, "bytes": 1000}}}}

{"id": <ImpactId>, "kind": "role_deleted", "role_id": 7, "holders": 3,
 "closed": {"channels": [{"channel_id": 5, "before": [7], "after": []}], "total": 1}}
```

| Demande | Se confirme si |
| --- | --- |
| `move_channel`, `delete_category`, `reset_setting`, `reset_settings`, `set_setting` sur une catégorie ou le serveur | un canal s'ouvre à un rôle qui ne le voyait pas, porté ou non, ou est gardé moins longtemps |
| `set_setting` sur un canal | le canal est gardé moins longtemps ; choisir qui le voit ne demande rien (X212) |
| `set_role_parent` | un canal s'ouvre à un rôle qui ne le voyait pas |
| `delete_role` | un membre, connecté ou non, perd un canal |

- **`confirmed`** : `null` ou un `ImpactId`, toujours présent. Il n'est accepté que si la demande ferait encore exactement ce qu'il désigne, ce qui se vérifie dans la transaction qui écrit. Si l'état a changé entre-temps, rien n'est écrit et `confirmation_required` revient avec les valeurs du moment. S'il n'y a plus rien à confirmer, la demande s'applique.
- **`before`, `after`** : pour une liste, les rôles qui voient le canal, descendants compris, du plus haut au plus bas et sans Admin ; vide, les admins seuls. Pour une garde, les deux durées du canal. Un canal qui a sa propre valeur n'est pas concerné.
- **Listes** : 50 canaux au plus dans chacune (`MAX_IMPACT_CHANNELS`), `total` les compte tous, et l'identifiant les couvre tous.
- **`leaving`** : ce que le premier nettoyage effacerait, additionné sur tous les canaux raccourcis. Il change à chaque seconde : il n'est pas dans l'identifiant.
- **`holders`** : combien de membres ont reçu le rôle ; `closed`, les canaux qu'au moins un membre ne verrait plus.
- **Sans être admin** : ce qui ouvre un canal répond `channel_would_open`, avec ou sans `confirmed` (F599). Ce qui raccourcit seulement se confirme comme pour un admin, avec les durées et les nombres, sans aucun rôle.
- **Le fichier de configuration** ne demande rien ici : il a son plan (X212).

### Voir comme (F610)

Ce qu'un rôle ou un membre peut faire dans un canal, et pourquoi. Réservé aux admins (`forbidden` sinon) ; canal, rôle ou membre inconnu, `not_found`. Rien n'est changé ni annoncé.

| Sens | Message | Champs | Effet |
| --- | --- | --- | --- |
| C → S | `explain_access` | `channel_id`, `subject` | `subject` : `{"kind": "role", "role_id"}`, comme si c'était son seul rôle, ou `{"kind": "member", "user_id"}`, connecté ou non |
| S → C | `access_explained` | `channel_id`, `subject`, `actions` | réponse, au seul demandeur : une entrée par action qui existe dans ce canal |

```json
{"type": "access_explained", "channel_id": 5, "subject": {"kind": "member", "user_id": 7},
 "actions": [
  {"action": "view", "answer": "yes",
   "why": {"kind": "role", "role_id": 4, "from": {"kind": "category", "category_id": 2}}},
  {"action": "share", "answer": "no",
   "why": {"kind": "roles", "roles": [7], "from": {"kind": "server"}}}]}
```

- **Oui** (`why.kind`) : `admin` ; `role`, grâce à ce rôle, le plus haut de ceux qui le permettent, par la liste réglée à `from` ; `moved`, parle parce qu'un modérateur l'y a déplacé (F110).
- **Non** : `roles`, il faut un de ces rôles, ceux que cite la liste réglée à `from` (vide, « Admin seulement ») ; `hidden`, il ne voit pas le canal, avec la liste de `view` ; `switched_off`, la musique et les vidéos sont désactivées (F542), pour `launch` et `control`.
- La réponse et sa raison viennent de la décision que rencontrent les vraies demandes, pour les dix actions.

## Vocal

Un utilisateur est dans au plus un canal vocal par serveur ; le client garantit qu'il n'y en a qu'un tous serveurs confondus (F07). Les participants d'un canal vocal sont visibles de tous, sans le rejoindre (F12).

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `join_voice` | `channel_id`, `self_voice: SelfVoice` | rejoint un canal vocal avec son état micro/casque ; quitte le précédent sur ce serveur. Canal texte : `invalid_state` |
| C → S | `leave_voice` | | quitte le canal vocal courant |
| C → S | `set_self_voice` | `state: SelfVoice` | change son état micro/casque pendant qu'on est en vocal (F140). Hors vocal : `invalid_state` |
| C → S | `sdp_offer` | `session: OfferSession`, `sdp` | ouvre la session WebRTC |
| S → C | `sdp_answer` | `session`, `sdp` | réponse du serveur |
| S → C | `sdp_offer` | `session`, `sdp` | renégociation à l'initiative du serveur (pistes ajoutées ou retirées) |
| C → S | `sdp_answer` | `session`, `sdp` | réponse du client à une renégociation |
| C → S, S → C | `ice_candidate` | `session`, `candidate` | candidat ICE (facultatif : le serveur annonce ses candidats dans le SDP) |
| S → C | `voice_track` | `source`, `mid`, et `user_id` pour un membre | ce que porte la piste audio `mid` de la session `voice` (`TrackSource`) : `"source": "member"`, la voix de `user_id` (volume par utilisateur F24, tampon de gigue par locuteur) ; `"source": "music"`, la musique du canal, sans `user_id` (F544) |
| C → S | `set_speaking` | `state` | début ou fin de parole détectée par le client (F25). Sans « Parler » dans ce canal : `forbidden` (F605) |
| S → C | `voice_joined` | `user_id`, `channel_id`, `server_mute`, `self_voice`, `speech: SpeechRight`, `reason: VoiceJoinReason` | diffusé à ceux qui voient le canal (F12) ; `server_mute` dit si son micro est coupé par un modérateur (F109), `self_voice` son état micro/casque (F140), `speech` s'il écoute seulement (F605), `reason` pourquoi il arrive (F136) |
| S → C | `voice_left` | `user_id`, `channel_id`, `reason: VoiceLeaveReason` | diffusé à ceux qui voient le canal (F12) ; `reason` dit pourquoi il part (F136) |
| S → C | `self_voice_changed` | `user_id`, `channel_id`, `state: SelfVoice` | diffusé à ceux qui voient le canal (F140) |
| S → C | `speech_right_changed` | `user_id`, `channel_id`, `state: SpeechRight` | diffusé à ceux qui voient le canal, et à l'invité qui y est : il a perdu ou retrouvé « Parler » sans changer de place (F605) |
| S → C | `speaking_changed` | `user_id`, `channel_id`, `state` | aux sessions présentes dans le canal, et à elles seules, admins compris (F25, F171) ; ceux qui parlent déjà sont dits à qui arrive, juste après son `voice_joined`, et après `view_refreshed` à qui est en vocal. Un état déjà annoncé n'est pas répété. Quitter le canal, en changer ou se déconnecter finit la parole sans message : `voice_left`, `voice_joined` et `user_disconnected` suffisent. Couper son micro ou son casque, ou perdre sa liaison audio, l'annonce `silent` |

Séquence type :

1. `join_voice` → le serveur diffuse `voice_joined` (`joined`).
2. Le client envoie `sdp_offer` (une piste audio Opus en envoi) → le serveur répond `sdp_answer`.
3. Le serveur ajoute une piste par autre participant : `sdp_offer` du serveur → `sdp_answer` du client, et un `voice_track` par piste.
4. Le serveur relaie l'audio Opus sans le décoder. Le client encode au débit du canal (`bitrate`) ; en V1, le serveur ne l'impose pas : il borne seulement la taille d'une trame (1275 octets, le maximum d'Opus) et la cadence (voir « Transport »).
5. `leave_voice` (ou déconnexion) → `voice_left` diffusé (`left`, ou `disconnected`), session WebRTC fermée.

`sdp_offer`, `sdp_answer`, `ice_candidate`, `set_speaking` et `set_self_voice` hors d'un canal vocal : `invalid_state`.

Le champ `session` (`MediaSession`) est obligatoire dans `sdp_offer`, `sdp_answer` et `ice_candidate`, dans les deux sens : `"voice"` pour la session vocale décrite ici, `"screen"` pour la session des partages d'écran (voir « Partage d'écran ») ; un `sdp_offer` du client pour `"screen"` porte en plus `tracks`, le rôle de ses lignes.

Précisions :

- Le serveur est ICE-lite et annonce un seul candidat hôte : l'adresse publique de sa configuration (`public_audio_address`, derrière un NAT ou dans Docker ; un nom d'hôte y est résolu au démarrage puis chaque minute, la dernière adresse connue restant annoncée si le DNS ne répond pas) si elle est connue, sinon son adresse d'écoute, ou, s'il écoute sur toutes les interfaces, l'adresse par laquelle le client l'a joint en TCP.
- Une offre client de la session `voice` ne contient que des m-lines audio (sinon `invalid_state`) ; un SDP illisible donne `malformed_message`.
- La signalisation d'une session `voice` quittée peut encore arriver après l'offre de la suivante. Le serveur répond toujours à l'offre d'un client avant de lui en faire une : tant que cette réponse manque, le client ignore les `sdp_offer` reçus, et toute réponse qui ne nomme pas le `mid` de sa piste.
- Les `voice_track` d'une renégociation précèdent l'`sdp_offer` qui ouvre leurs pistes.
- **Lignes réutilisées** (F591) : un départ passe la ligne à `inactive`, sans la retirer de l'offre ; une arrivée la rouvre (`sendonly`), avec le même `mid`. Le dernier `voice_track` fait foi : le nom de flux du SDP (`a=msid`) ne désigne personne. Une ligne se tait au moins 1 seconde avant de porter une autre voix. Le serveur ouvre 50 lignes au plus par session, en plus de celle du client (49 autres et une musique) : à ce nombre, la ligne libre depuis le plus longtemps sert sans attendre, et sans ligne libre l'arrivée reçoit sa piste au départ suivant.
- Chaque `join_voice` (même vers le même canal) ferme la session WebRTC précédente : le client en ouvre une nouvelle par `sdp_offer`. Seule la connexion qui a rejoint le canal peut négocier ou signaler qu'elle parle (`invalid_state` sinon). Au plus 16 `ice_candidate` par session.
- `leave_voice` hors d'un canal vocal est accepté sans effet. La déconnexion, l'expulsion, le bannissement, la sortie par un admin ou la suppression du canal font quitter le canal (`voice_left`).
- **État micro/casque** (F140) : `self_voice` n'est qu'un affichage, le serveur ne coupe rien (le client cesse déjà d'envoyer sa voix, F21). Il est gardé pour la place vocale et oublié à la sortie du vocal ; le client le renvoie dans chaque `join_voice`, reconnexion comprise. Un déplacement le garde. Il ne remplace pas `server_mute`, qui reste à part. Seule la connexion qui a rejoint le canal peut le changer ; `set_self_voice` vers l'état déjà connu est accepté sans rien diffuser. Tous les rôles peuvent le changer.
- **Raisons** (F136) : chaque `voice_joined` et chaque `voice_left` porte sa raison (types partagés). Le serveur ne dit jamais qui a agi. Expulsion et bannissement : le `voice_left` (`kicked`, `banned`) part avant `disconnected` à la cible et avant `user_disconnected` aux autres ; de même, la fin normale d'une session fait partir `voice_left` (`disconnected`) avant `user_disconnected`. Ces ordres ne valent que pour l'expulsion, le bannissement et la fin normale d'une session : une session que le serveur retire lui-même parce que sa file d'envoi est pleine ou fermée reçoit `user_disconnected` aussitôt, et son `voice_left` (`disconnected`) suit. À l'arrêt du serveur, aucun `voice_left` n'est envoyé : chaque session reçoit `disconnected` (`server_shutdown`) puis la connexion se ferme. Qui quitte le vocal reçoit son propre `voice_left` une seule fois, même s'il ne voit plus le canal (`restricted`), tant que sa session est ouverte. Courses connues : une cible expulsée qui renvoie `join_voice` entre sa sortie du vocal et sa déconnexion en ressort avec un `voice_left` (`disconnected`) qui suit `user_disconnected` ; une session remplacée dont la nouvelle session rejoint le vocal avant que l'ancienne ne se ferme quitte sa place avec `left`.
- **Écoute seule** (F605) : sans la liste `speak` du canal, on y entre et on y écoute ; le serveur jette ses trames avant de les relayer, et `set_speaking` lui répond `forbidden`, pour les deux états. `speech` le dit dans `VoiceState` et `voice_joined`, `speech_right_changed` ensuite. Un micro coupé par un modérateur reste à part : la voix n'est relayée qu'avec le droit et sans coupure.
- Un utilisateur dont le micro est coupé par un modérateur : le serveur jette ses trames avant de les relayer, et `set_speaking` lui répond `invalid_state` (voir « Modération vocale »).
- Quand le serveur ferme une session WebRTC (départ, nouveau `join_voice`), il envoie la fin DTLS (`close_notify`) : le client voit sa session se fermer aussitôt, sans attendre la perte d'ICE.

## Chat (F30–F35)

Canaux vocaux et texte ont chacun leur chat. Messages de 2000 caractères au plus, gardés et envoyés tels qu'écrits ; la mise en forme est un affichage du client (F190 à F200).

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `send_message` | `channel_id`, `body` (`null` ou omis s'il y a des fichiers), `reply_to` (`MessageId` ou `null`, omis = `null`), `attachments` (`[<UploadId>…]`, omis = aucun) | envoie un message, en réponse à `reply_to` s'il est donné (F211), avec les fichiers déjà envoyés (voir « Fichiers ») |
| C → S | `edit_message` | `message_id`, `body` (obligatoire, `null` compris), `remove_attachments` (`[<FileId>…]`, omis = aucun) | modifie son message (F33) et peut en retirer des fichiers (F238) ; message d'un autre : `forbidden` ; sa propre note de lecture : `invalid_state` (F540). Une réponse modifiée répond toujours au même message |
| C → S | `delete_message` | `message_id` | supprime son message, ou celui d'un autre avec `moderate_messages` (F33, F34) ; ses réactions, son épingle et ses fichiers partent avec lui |
| C → S | `fetch_history` | `channel_id`, `anchor: HistoryAnchor` | demande une page de 50 messages au plus, placée par son ancre (F32, F214, voir « Historique autour d'un message ») |
| C → S | `mark_read` | `channel_id`, `message_id` | dernier message lu, pour les non-lus (F35) |
| S → C | `message_created` | `message: ChatMessage` | diffusé à ceux qui peuvent le lire, auteur compris (F35) |
| S → C | `message_edited` | `message: ChatMessage` | diffusé à ceux qui peuvent le lire ; `edited_at` date la dernière modification par son auteur : le serveur n'y touche pas quand il corrige une note de lecture (F539) ou retire des fichiers ; ne porte pas les réactions (le client garde celles qu'il connaît) |
| S → C | `message_deleted` | `channel_id`, `message_id` | diffusé à ceux qui pouvaient le lire ; vaut aussi pour ses réactions et son épingle |
| S → C | `history` | `channel_id`, `messages`, `older: HistoryState`, `newer: HistoryState`, `reactions: [<MessageReaction>…]`, `pins: [<MessageId>…]` | au plus 50 messages (voir « Taille des pages »), du plus récent au plus ancien ; `older` et `newer` disent s'il en reste de chaque côté ; `reactions` porte celles des messages de la page, et pour un message, les emojis sont rangés par la plus ancienne réaction encore présente ; `pins` nomme les épinglés du canal ou de la conversation que ce lecteur peut lire, 50 au plus, dans la page ou non (F218) : un épinglé illisible n'est ni nommé ni compté (F55) |

Les identifiants de message croissent avec le temps : un client remonte l'historique par `before` avec le plus ancien message reçu, et redescend par `after` avec le plus récent. Les non-lus de chaque canal sont dans `welcome` (`unread`) ; ensuite le client les tient à jour avec `message_created` et `mark_read`.

### Taille des pages

`history`, `pins` et `search_results` portent des messages entiers. Une page s'arrête avant que sa trame, une fois en JSON, dépasse `MAX_PAGE_BYTES` (48 Kio) ; elle contient toujours au moins un message, et son état dit qu'il en reste (`more`). Les textes cités, les plages de mention, les réactions de la page et les épinglés que nomme `history` comptent dans ce budget ; un message qui dépasse seul `MAX_PAGE_BYTES` (2 000 caractères et une citation du même genre, avec leurs plages) part seul dans sa page. Pour l'ancre `around`, la page contient toujours le message visé : le serveur retire d'abord les messages les plus éloignés de lui, le côté le plus long d'abord, le côté récent à égalité. Un message avec le texte qu'il cite tient toujours dans une trame de 64 Kio (version 8, pire message réel mesuré sur un vrai serveur, plages, fichiers et réactions compris : 58 254 octets dans `history`). Une page coupée garde les messages les plus proches de la borne : les plus récents pour `latest` et `before` (et pour `pins` et `search_results`), ceux qui suivent immédiatement l'ancre pour `after`. (En version 4, une page de 50 longs messages pouvait dépasser 64 Kio : limite relevée par le calcul en préparant la V1.5, pas par un essai.)

### Historique autour d'un message (F214, F32)

| Ancre | Page rendue |
| --- | --- |
| `latest` | les messages les plus récents |
| `before` | ceux qui précèdent immédiatement ce message |
| `after` | ceux qui suivent immédiatement ce message (pas les plus récents du canal) |
| `around` | ce message, les 25 d'avant et les 24 d'après au plus |

`around` sur un message inconnu, supprimé, d'un autre canal ou sous le plancher : `not_found`. `before` et `after` ne sont que des bornes : l'identifiant n'a pas besoin d'exister encore (un message supprimé entre deux pages ne bloque pas la suite), seul le canal est vérifié. Pour `before X`, `newer` dit s'il reste un message lisible après le plus récent de la page (ou dans le canal si la page est vide) ; `after` suit la même règle en sens inverse. Le plancher de F54 borne `older`.

### Réponses (F211 à F215)

- Le message visé par `reply_to` doit être dans le même canal et lisible par l'auteur de la réponse : sinon `not_found` (autre canal, supprimé, inconnu, sous son plancher). Répondre à son propre message est permis.
- `ChatMessage.reply` est calculé par le serveur à chaque envoi du message (`message_created`, `message_edited`, `history`, `pins`, `search_results`), **pour chaque destinataire** : `unavailable` si le message cité est supprimé, ou s'il est sous le plancher du destinataire dans un canal en `since_join` (F55). Le serveur choisit donc entre deux variantes du même message ; la règle est une fonction pure de `rights`.
- Rien n'est envoyé aux clients quand un message cité est modifié ou supprimé, au-delà de `message_edited` et `message_deleted` : le client met à jour lui-même les réponses qu'il a chargées.
- **Prévenir** : une réponse à un message d'un autre utilisateur compte pour lui dans `unread.replies` (hors ligne compris), s'il peut lire la réponse d'après `rights` (comme une mention, F116) et tant que le message cité existe : une fois le message cité supprimé, la réponse ne compte plus, dans `welcome` comme dans `view_refreshed`, et le client, qui la reçoit `unavailable`, ne la surligne plus. Elle ne compte pas non plus si elle le mentionne déjà (`mentions`, `everyone_mentions`). Jamais pour sa propre réponse. `mark_read` le fait baisser comme les autres compteurs. La case « Me prévenir… » (F216) est un réglage du client : le serveur compte toujours.

### Mentions (F112, F114–F116, F198)

`send_message` et `edit_message` portent du texte : le serveur résout les mentions et les envoie dans `ChatMessage.mentions`.

- La résolution saute les plages de code du texte (`text::code_ranges` : code en ligne et blocs de code), à l'envoi comme à la modification, quel que soit le réglage `formatting` du canal (F198). Le client applique la même fonction pour la mise en évidence.
- Un `@` en début de message ou après un blanc, suivi d'un pseudo connu du serveur (connecté ou non), mentionne cet utilisateur. La comparaison ignore la casse et retient le plus long pseudo qui correspond (un pseudo peut contenir des espaces) ; le pseudo doit être suivi de la fin du texte ou d'un caractère qui n'est ni une lettre ni un chiffre (`@alice,` mentionne alice, `@alicex` personne).
- Seuls les utilisateurs qui peuvent lire le message sont retenus, d'après `rights` (canal réservé, plancher d'historique). L'auteur n'est jamais retenu. Au-delà de 50 utilisateurs, les pseudos suivants restent du texte.
- `@tous` donne `{"kind": "everyone"}` si l'auteur est dans la liste `mention_everyone` du canal, ou admin. Sinon, il ne mentionne personne. `@tous` passe avant un utilisateur dont le pseudo serait « tous » (mais pas avant un pseudo plus long, « tous les jours »).
- Une modification recalcule les mentions, avec le rôle de l'auteur au moment de la modification ; `message_edited` porte le nouveau `MentionSet`. Un message antérieur à l'accès d'un utilisateur au canal, en « depuis l'arrivée », ne le mentionne jamais.
- `unread.mentions` compte les messages non lus qui mentionnent la session par `@pseudo`, `unread.everyone_mentions` ceux qui portent `@tous` (F152), dans `welcome` comme dans `view_refreshed` ; `mark_read` les fait baisser comme `count`. Un utilisateur hors ligne retrouve ses mentions dans `welcome`.
- Le texte se lit de gauche à droite : un `@` placé dans la plage d'un pseudo déjà trouvé (un pseudo peut contenir `@` et des espaces) n'est pas examiné. Avec les pseudos « ab @cd » et « cd », `@ab @cd` ne mentionne que « ab @cd ». Seuls les 100 premiers `@` examinables d'un message sont examinés ; au-delà, ni mention ni plage. Une fois 50 utilisateurs mentionnés ou `@tous` retenu, plus aucune mention n'est retenue : seules les plages continuent.

### Plages de mention (F281, F282)

Le texte d'un message reste tel qu'écrit, `@pseudo` compris : le serveur ne le réécrit jamais. `ChatMessage.mention_spans` dit où chaque `@pseudo` est écrit et quelle identité il désigne.

- À l'envoi et à la modification, la résolution des mentions retient aussi la place de chaque `@pseudo` d'un utilisateur connu du serveur, hors des plages de code, dans la transaction du message : toutes les occurrences, y compris celles qui ne comptent pas comme une mention (l'auteur lui-même, quelqu'un qui ne peut pas lire le message, au-delà de 50 mentionnés, après un `@tous` retenu). `@tous` n'a pas de plage. `mentions` ne change pas de sens. Les plages ne se recouvrent jamais.
- Une plage désigne une identité, jamais un pseudo : à chaque lecture (`message_created`, `message_edited`, `history`, `pins`, `search_results`, message cité), le serveur donne chaque plage avec le pseudo actuel de son identité. Un pseudo repris par quelqu'un d'autre ne déplace aucune mention (F282).
- Le client affiche `@` suivi de `nickname` à la place des caractères de la plage, et met en évidence les plages dont l'utilisateur est dans `mentions.users` ; il ne cherche plus les pseudos dans le texte. `@tous` reste trouvé par le client dans le texte.
- Pour modifier un message, le client part du texte affiché (plages remplacées) ; le serveur résout de nouveau les mentions de ce texte. Un texte affiché plus long que `MessageBody` ne peut pas être renvoyé tel quel : la limite ordinaire s'applique.
- Les plages comptent dans `MAX_PAGE_BYTES`. La recherche porte toujours sur le texte tel qu'écrit.
- Messages antérieurs au protocole 8 : la migration `0014` ne calcule de plages que pour les mentions déjà retenues (`message_mentions`), en cherchant dans le texte, parmi tous les pseudos du moment de la migration (le plus long l'emporte), celui de chaque utilisateur retenu. Une mention retenue dont le pseudo a changé depuis reste une mention sans plage : elle compte, et son texte s'affiche tel qu'écrit, sans mise en évidence. Aucune plage n'est donnée à quelqu'un que le message ne mentionnait pas, ni à l'auteur.

### Historique « depuis l'arrivée » (F53–F56, F608)

Chaque utilisateur a un plancher par canal qu'il voit : le dernier message qui existait quand il a eu l'accès, connecté ou non. Le serveur le retient et le change avec les droits, dans la même transaction (rôle donné, retiré ou supprimé, parent changé, liste changée à un niveau, canal créé ou déplacé, catégorie supprimée, configuration appliquée, première connexion, bannissement) :

- Accès perdu puis retrouvé : le plancher repart du retour. Un changement qui laisse l'accès ne le déplace pas.
- Un bannissement retire l'accès. Il revient au débannissement ou, pour un bannissement arrivé à son terme, à la connexion suivante.
- Sans accès, rien n'est lisible, même en historique complet.

Dans un canal en `since_join` :

- `fetch_history` ne rend que les messages au-dessus du plancher ; `older` vaut `complete` quand il est atteint ; `fetch_pins` et `search_messages` non plus ne rendent rien sous le plancher ;
- `message_edited`, `message_deleted`, `reaction_changed`, `reaction_cleared`, `message_pinned` et `message_unpinned` d'un message sous le plancher ne lui sont pas envoyés, et un message sous le plancher lui est cité `unavailable` ;
- `mark_read`, `edit_message`, `delete_message`, `fetch_history` (`around`), `send_message` (`reply_to`) et les requêtes de réactions et d'épingles sur un tel message répondent `not_found` (admin compris).

Dans tous les canaux, quel que soit le réglage, les messages sous le plancher ne comptent pas dans `unread`. Le plancher se mesure par identifiant de message, pas par date : les identifiants croissent toujours, une horloge peut reculer.

### Canal qu'on ne voit pas (F73–F75, F604)

Pour qui n'est pas dans sa liste `view`, un canal n'existe pas :

- il est absent de `welcome`, `layout_changed` et `view_refreshed` (canaux, `voice_states`, `unread`), tout comme une catégorie qui ne contient que des canaux qu'il ne voit pas (une catégorie vide est vue de qui est dans sa liste `view`) ;
- aucun événement de ce canal ne lui est envoyé : `message_created`, `message_edited`, `message_deleted`, `reaction_changed`, `reaction_cleared`, `message_pinned`, `message_unpinned`, `voice_joined`, `voice_left`, `self_voice_changed`, `speech_right_changed`, `speaking_changed`, `share_started`, `share_stopped`, `priority_speaker_changed` (sauf son propre départ quand il perd l'accès, voir ci-dessous) ;
- `fetch_history`, `send_message`, `edit_message`, `delete_message`, `mark_read`, `fetch_pins`, `search_messages` (portée `channel`), les requêtes de réactions et d'épingles et `join_voice` y répondent `not_found` ; la recherche « tout le serveur » ne le parcourt pas.

Un membre déplacé dans un canal qu'il ne voit pas y est invité pour le vocal seulement : voir « Modération vocale ».

Changements à chaud :

- **Canal fermé à certains** : ils reçoivent `layout_changed` sans le canal, ce qui efface aussi ses présences, puis ceux qui sont dans son vocal le quittent (`voice_left`, `restricted`, reçu par ceux qui voient encore le canal et par chaque partant, pour son seul départ).
- **Canal ouvert à d'autres** : `layout_changed`, puis `view_refreshed` à ceux qui gagnent le canal, avec ses non-lus et ses présences.
- **Rôle reçu** (`grant_role`, configuration, jeton admin) : `layout_changed` s'il change quelque chose, `roles_changed` à la cible, `member_roles_changed` diffusé, puis `view_refreshed` à la cible si ce qu'elle voit change.
- **Rôle perdu** : `layout_changed` s'il change quelque chose, `roles_changed` à la cible, `member_roles_changed` diffusé ; la cible quitte un vocal qu'elle ne voit plus (`voice_left`, `restricted`, reçu par ceux qui le voient et par elle), puis reçoit `view_refreshed` sans les canaux perdus.

## Réactions (F206 à F210)

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `add_reaction` | `message_id`, `emoji` | ajoute sa réaction ; déjà mise : accepté sans effet |
| C → S | `remove_reaction` | `message_id`, `emoji` | retire sa réaction ; absente : accepté sans effet |
| C → S | `clear_reaction` | `message_id`, `emoji` | avec `moderate_messages` : retire cet emoji du message, pour tous (F210) ; absent : accepté sans effet |
| C → S | `fetch_reactors` | `message_id`, `emoji` | demande qui a réagi (F208) |
| S → C | `reaction_changed` | `channel_id`, `message_id`, `emoji`, `user_id`, `change: ReactionChange`, `count` | diffusé à ceux qui peuvent lire le message, auteur de la réaction compris ; `count` est le nouveau nombre (0 : la pastille disparaît) |
| S → C | `reaction_cleared` | `channel_id`, `message_id`, `emoji` | diffusé à ceux qui peuvent lire le message |
| S → C | `reactors` | `message_id`, `emoji`, `users: [<Reactor>…]`, `total: ReactionCount` | réponse à `fetch_reactors`, juste après son `ack` : les 50 premiers à avoir réagi (0 à 50), et le nombre total ; emoji que le message ne porte pas : liste vide et `total` à 0 |

Règles :

- **Droit** : il faut pouvoir lire le message. Message inconnu, canal réservé pour un membre, message sous le plancher, message du chat du canal réservé où l'on est invité : `not_found`. `clear_reaction` par un membre : `forbidden` pour un message qu'il lit.
- **Limite** (F209) : `add_reaction` d'un emoji que le message ne porte pas encore, alors qu'il en porte déjà 5 différents : `reaction_limit_reached`. Un emoji déjà porté est toujours accepté. La vérification et l'écriture se font dans la même transaction : de deux sixièmes emojis envoyés en même temps, un seul passe. Un emoji qui n'a plus personne ne compte plus.
- **Une par personne et par emoji** ; une personne peut mettre plusieurs emojis différents.
- **Requête sans effet** (réaction déjà mise ou absente, emoji absent pour `clear_reaction`) : `ack`, rien n'est diffusé.
- **Ordre des pastilles** : au rechargement, par la plus ancienne réaction encore présente. En direct, le client place un emoji nouveau à la fin et ne déplace rien quand quelqu'un se retire : après le retrait du premier à avoir réagi, l'ordre en direct et l'ordre au rechargement peuvent différer (limite connue).
- **Effets de bord** : aucune réaction n'est un non-lu, une mention ou une modification du message (`edited_at` ne bouge pas). `message_deleted` vaut pour les réactions du message : rien d'autre n'est envoyé.
- **Message modifié** : `message_edited` ne porte pas les réactions ; le client garde celles qu'il connaît.

## Messages épinglés (F217 à F219)

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `pin_message` | `message_id` | avec `moderate_messages` ; déjà épinglé : accepté sans effet (même quand le canal en a 50) |
| C → S | `unpin_message` | `message_id` | avec `moderate_messages` ; pas épinglé : accepté sans effet |
| C → S | `fetch_pins` | `channel_id`, `before` (`null` = plus récents) | demande une page de 50 messages épinglés du canal au plus (voir « Taille des pages ») |
| S → C | `message_pinned` | `channel_id`, `message_id` | diffusé à ceux qui peuvent lire le message |
| S → C | `message_unpinned` | `channel_id`, `message_id` | diffusé à ceux qui peuvent lire le message |
| S → C | `pins` | `channel_id`, `messages`, `state: HistoryState` | réponse à `fetch_pins`, juste après son `ack` : messages épinglés lisibles par le demandeur, du plus récent au plus ancien (par identifiant de message) |

Règles :

- **Droit** : `pin_message` et `unpin_message` par un membre : `forbidden` pour un message qu'il lit. Message inconnu ou illisible (sous le plancher, canal réservé, chat du canal réservé où l'on est invité) : `not_found`, comme pour les réactions. `fetch_pins` suit les règles de `fetch_history` : canal inconnu ou réservé pour un membre, `not_found` ; l'invité reçoit `forbidden`, car il connaît déjà le canal.
- **Limite** (F217) : 50 épinglés par canal, tous lecteurs confondus (même ceux qu'un lecteur ne voit pas) ; le 51ᵉ : `pin_limit_reached`, vérifié dans la transaction qui écrit.
- **Requête sans effet** : `ack`, rien n'est diffusé.
- `before` n'est qu'une borne. Le serveur ne dit pas quel admin a épinglé, ni quand. `message_deleted` vaut pour l'épingle.
- **Bouton de la liste** (F218) : le client le montre quand `history.pins` nomme au moins un message, puis suit `message_pinned`, `message_unpinned` et `message_deleted`, sans demande de plus. Ce qui a été annoncé l'emporte sur une page, qui a pu être lue avant. Après `history_reset`, `view_refreshed` ou un changement du réglage d'historique du canal, il attend la page suivante.
- La ligne « Un message a été épinglé. » (F219) est affichée par le client à la réception de `message_pinned` : elle n'est pas un message du canal.

## Recherche (F220 à F224)

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `search_messages` | `scope: <SearchScope>`, `query: SearchQuery`, `before` (`null` = plus récents) | cherche dans un canal ou dans tout ce que la session peut lire sur ce serveur |
| S → C | `search_results` | `messages`, `state: HistoryState` | réponse, juste après l'`ack` : au plus 25 messages, du plus récent au plus ancien ; `more` s'il en reste |

Règles :

- **Correspondance** (F221) : celle de `text::matches`. La requête et le texte sont pliés (minuscules, sans accents) et découpés en mots (suites de lettres et de chiffres) ; un message correspond si chaque mot de la requête est le début d'un de ses mots. Les mots d'un seul caractère de la requête sont ignorés ; une requête sans mot d'au moins deux caractères rend une page vide, `complete`. Emojis, ponctuation et signes de mise en forme ne sont pas des mots.
- **Droits** (F223) : ils passent avant tout le reste, requête vide comprise. `scope` `channel` suit `fetch_history` (`not_found` pour un canal inconnu ou réservé, `forbidden` pour l'invité). `scope` `server` ne parcourt que les canaux que la session voit, sans celui où elle n'est qu'invitée. Dans un canal en `since_join`, seuls les messages au-dessus du plancher. Le filtre est dans la requête, avant la limite de 25.
- **Index** : table FTS5 `message_words` des mots pliés (`text::index_text`), tenue à jour dans la transaction qui crée ou modifie un message, et retirée par un trigger à la suppression du message ou de son canal. Un message supprimé n'est plus rendu ; un message modifié correspond par son nouveau texte. Chaque résultat est revérifié par la règle pure avant l'envoi.
- **Suite** : `before` prend l'identifiant du plus ancien message reçu ; il n'est qu'une borne et n'a pas besoin d'exister. Rien n'est gardé côté serveur entre deux pages : les droits sont relus à chaque page.
- **Conversations** : `scope` `channel` sur une conversation suit ses droits (« Chat dans une conversation ») ; `scope` `server` n'en parcourt aucune (F316).
- La recherche ne diffuse rien et ne marque rien comme lu.

## Fichiers (F229 à F247)

Deux règles valent pour tous les fichiers :

- les octets d'un fichier ne passent jamais par le WebSocket : il porte les demandes, typées et vérifiées comme les autres, et le HTTP ne porte que des octets ;
- toute réponse des versions 6 à 8 faite au seul demandeur porte le `request_id` de sa demande (leçon de `pins` et `search_results`, « Limites connues (V1.5) »).

### Transport HTTP (F229, F230)

Sur le port TCP du serveur, après la poignée de main TLS, le serveur lit chaque requête de la connexion : une demande de passage en WebSocket ouvre la session décrite plus haut, toute autre requête est une requête de fichier. Une connexion peut porter plusieurs requêtes de fichier ; un refus la ferme (`Connection: close`) ; sans requête pendant 10 s, elle est fermée. HTTP/1.1 seulement.

| Requête | Corps | Réponse |
| --- | --- | --- |
| `PUT /uploads/<UploadId>` | les octets du fichier, `Content-Length` obligatoire et égal à la taille annoncée | `204` |
| `PUT /uploads/<UploadId>/thumbnail` | les octets de la miniature, `Content-Length` égal à `thumbnail_size` | `204` |
| `GET /files/<FileId>` | | `200`, les octets du fichier |
| `GET /files/<FileId>/thumbnail` | | `200`, les octets de la miniature |
| `GET /gifs/<GifId>` | | `200`, les octets du GIF |
| `GET /gifs/<GifId>/thumbnail` | | `200`, les octets de sa miniature |
| `GET /avatars/<AvatarId>` | | `200`, les octets de la photo de profil (F303, voir « Photo de profil ») ou de la photo du serveur (F365, voir « Photo du serveur ») |
| `GET /previews/<PreviewPictureId>` | | `200`, les octets d'une image d'aperçu (F388, voir « Aperçus de liens ») ; sans jeton valide : `404` |
| `GET /themes/<ThemeId>` | | `200`, les octets de l'image de fond du thème du serveur (F506, voir « Thème du serveur ») |

Règles :

- **Jeton** : chaque requête porte `Authorization: Bearer <FileToken>`. Jeton absent, inconnu ou d'une session fermée : `401`. Le jeton ne se met jamais dans l'adresse. Une requête au jeton refusé compte comme un échec dans la limite par IP.
- **Droits** : relus à chaque requête, par `rights`, pour l'utilisateur de la session. `GET /files/…` : `404` pour un fichier inconnu comme pour le fichier d'un message que la session ne peut pas lire (F232). `PUT /uploads/…` : `404` si l'envoi n'est pas celui de cette session. `GET /gifs/…` : `404` si la banque est désactivée ou le GIF inconnu. `GET /avatars/…` : une session lit la photo du serveur et celle de qui elle connaît (« Ce qu'apprend un visiteur ») ; `404` si les photos sont désactivées ou l'identifiant inconnu, remplacé ou retiré.
- **Réponses** : `Content-Length`, `Content-Type: application/octet-stream`, `Content-Disposition: attachment`, `X-Content-Type-Options: nosniff`, `Cache-Control: no-store`, quel que soit le fichier : un navigateur ne l'afficherait pas. Pas de requêtes partielles (`Range` ignoré).
- **Refus** : `400` requête illisible, ou demande de passage en WebSocket qui n'est pas un `GET`, sans `Sec-WebSocket-Key` ou sans version 13 ; `404` chemin inconnu ; `405` autre méthode ; `409` partie déjà reçue ; `411` sans `Content-Length` ; `413` longueur différente de la taille annoncée ; `429` adresse bloquée par la limite par IP ; `431` en-tête de plus de 8 Kio ou de plus de 32 lignes ; `503` trop de transferts à la fois pour cette session (4). Le corps d'un refus est vide, et un refus ferme la connexion : la raison d'un refus d'envoyer a déjà été donnée sur le WebSocket par `begin_upload`.
- **Délais** : 10 s pour l'en-tête, 30 s sans un octet de corps ; au-delà la connexion est fermée et un envoi en cours est abandonné (ce qui a été reçu est effacé, la partie peut être renvoyée).
- **Au fil de l'eau** : le serveur écrit le corps sur le disque à mesure qu'il arrive, en calculant son SHA-256, et ne garde jamais un fichier entier en mémoire. Les six premiers octets servent à reconnaître un GIF (`GIF87a`, `GIF89a`) ; rien d'autre n'est lu.

Précisions :

- une adresse bloquée par la limite par IP reçoit `429` (corps vide) à une requête de fichier, et toujours `too_many_attempts` sur son WebSocket ;
- un corps coupé (connexion fermée, 30 s sans octet, `cancel_upload`, droit perdu, session fermée) ferme la connexion sans réponse, ou répond `404` si tout le corps était déjà arrivé ; ce qui a été reçu est effacé et la partie peut être renvoyée ;
- un téléchargement est coupé (connexion fermée) quand sa session se ferme ou quand le client ne prend aucun octet pendant 30 s ;
- un corps plus long que son `Content-Length` ne se voit pas comme tel : les octets en trop sont lus comme la requête suivante (`400` le plus souvent) ; la partie reçue garde exactement la taille annoncée ;
- `PUT` d'une partie en cours de réception par une autre connexion : `409`, comme une partie déjà reçue ; `PUT /uploads/<id>/thumbnail` d'un envoi qui n'est pas une image : `404` ;
- ordre des vérifications : passage en WebSocket (servi même pour une adresse bloquée, qui reçoit alors `too_many_attempts`), adresse bloquée (`429`), chemin (`404`, `405`), jeton (`401`, compté comme un échec pour la limite par IP), place parmi les 4 transferts (`503`), puis pour un `PUT` : `Content-Length` (`411`), envoi de la session et non expiré (`404`), partie déjà reçue ou en cours (`409`), longueur annoncée (`413`).

### Envoi d'un fichier (F233 à F239)

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `begin_upload` | `target: <UploadTarget>`, `file: <UploadSpec>` | demande à envoyer un fichier |
| S → C | `upload_ready` | `request_id`, `upload_id` | réponse, juste après l'`ack` : le client peut envoyer les octets par HTTP |
| C → S | `cancel_upload` | `upload_id` | abandonne un envoi ; ce qui a été reçu est effacé. Envoi inconnu : accepté sans effet |
| C → S | `send_message` | `attachments: [<UploadId>…]` (0 à 5, sans doublon, omis = aucun) ; `body` peut être `null` s'il y en a | les envois deviennent les fichiers du message, dans cet ordre (voir « Chat ») |
| C → S | `edit_message` | `remove_attachments: [<FileId>…]` (0 à 5, sans doublon, omis = aucun) ; `body` peut être `null` | retire des fichiers du message (F238) |

Règles :

- **`begin_upload`** vérifie, dans l'ordre : le droit (`target` `channel` : canal visible, sinon `not_found` ; invité du vocal d'un canal qu'il ne voit pas, qui ne lit pas son chat, `forbidden` ; liste `write`, sinon `forbidden` ; liste `send_files`, sinon `files_not_allowed` ; `gif_library` : `manage_gifs`, sinon `forbidden`, banque activée, sinon `gif_library_disabled`, image de format `gif`, sinon `not_a_gif` ; `avatar` : voir « Photo de profil » ; `server_photo` : voir « Photo du serveur » ; `theme_background` : voir « Thème du serveur »), la taille (`file_too_large`), le nombre d'envois en attente de la session (`too_many_uploads`), les quotas (`storage_quota_reached`). Les envois en attente comptent dans les quotas : deux envois simultanés ne passent pas tous deux sous un quota qui n'en accepte qu'un.
- **Un envoi est complet** quand le fichier, et sa miniature s'il en a une, sont reçus à la bonne longueur. Il est effacé s'il n'est joint à rien dans les 10 minutes, si la session se ferme, ou par `cancel_upload`. Pas encore reçu en entier, il est aussi effacé dès que son auteur ne voit plus le canal, n'y écrit plus ou n'y envoie plus de fichier, ou que le canal est supprimé (F607) ; dans une conversation, dès qu'il n'a plus `see_members` (F603) : la réception en cours est coupée, l'envoi est inconnu (`404`, `unknown_upload`). Reçu en entier, il attend, et `send_message` relit les droits. Un téléchargement commencé va au bout. Les 10 minutes comptent depuis son `begin_upload` et sont relues à l'usage : passé ce délai, l'envoi est inconnu (`unknown_upload`, `404` pour un `PUT`), qu'il ait été balayé ou non ; les envois expirés sont effacés à chaque `begin_upload` et toutes les minutes ; aucun envoi ne survit à un arrêt du serveur.
- **`send_message`** avec `attachments` vérifie dans l'ordre le canal (`not_found`), le droit d'y écrire (`forbidden`), le message cité (`not_found`), le droit d'envoyer des fichiers, relu (`files_not_allowed`), puis chaque envoi : complet, de cette session et de ce canal (`unknown_upload`, `upload_incomplete`). Le message et ses fichiers sont écrits dans une seule transaction. Un message sans texte ni fichier : `malformed_message`. Dans `send_message`, `body` omis vaut `null` ; dans `edit_message`, le champ `body` est obligatoire, même à `null`.
- **`edit_message`** : un fichier qui n'est pas de ce message : `not_found`. Retirer tous les fichiers d'un message dont le texte est ou devient `null` : `invalid_state`. Les fichiers retirés sont effacés du disque avant la réponse. `message_edited` porte les fichiers restants.
- **GIF** (F249) : un envoi annoncé comme une image `gif` et dont le fichier commence par la signature d'un GIF, joint à un message d'un canal dont la liste `view` contient tous ceux de celle du serveur, ou Tout le monde (jamais d'une conversation, F317), entre dans la banque si elle est activée, s'il n'y est pas déjà et s'il n'en a pas été retiré (voir « Banque de GIF »).
- **Recherche** (F245) : les noms des fichiers d'un message sont indexés avec son texte ; `text::matches` s'applique au texte suivi des noms.
- `message_created`, `message_edited`, `history`, `pins` et `search_results` portent `attachments`. `message_deleted` vaut pour les fichiers du message.
- Un fichier connu de la base mais absent du disque répond `404`, avec une ligne d'erreur dans les journaux du serveur.

### Réglages des fichiers et du stockage (F236, F252, F258, F259, F267, F270, F271)

Réservés aux admins (`forbidden` sinon).

| Sens | Message | Champs | Effet |
| --- | --- | --- | --- |
| C → S | `set_storage_limits` | `max_file_bytes: <MaxFileSize>`, `total_quota_bytes: <QuotaBytes> | null`, `member_quota_bytes: <QuotaBytes> | null`, `alert_percent: <AlertPercent>`, chacun facultatif | change les limites présentes (« Réglages changés en partie ») ; `file_limits_changed` diffusé à tous si une limite a changé |
| C → S | `set_gif_library` | `state: <GifLibraryState>` | `gif_library_changed` diffusé à tous |
| S → C | `file_limits_changed` | `limits: <FileLimits>` | remplace `file_limits` du `welcome` |
| S → C | `gif_library_changed` | `state` | remplace `gif_library` du `welcome` |

`max_file_bytes` va de 1 Mio à 1 Gio. Les quotas et le seuil d'alerte ne sont envoyés qu'aux admins, dans `storage`. Quand le quota total est fixé par l'environnement (`total_quota_source: "environment"` dans `storage`), `set_storage_limits` répond `total_quota_locked` si `total_quota_bytes` diffère de sa valeur (`null` compris) ; absent ou avec la même valeur, les autres champs s'appliquent (F271). L'ordre des vérifications : droits (`forbidden`), quota verrouillé (`total_quota_locked`), puis valeurs que la base porte (`malformed_message`). Un quota au-delà de 2^63 − 1 octets (ce que la base porte) est refusé : `set_storage_limits` répond `malformed_message`, le fichier une erreur de validation sur `total_quota_mb` ou `member_quota_mb` (8 796 093 022 207 Mio au plus).

Fichier de configuration : `keep_files` et `keep_messages = "forever" | 7 | 30 | 90 | 365` sont des réglages des canaux (« Configuration ») ; une section `[storage]`, facultative, avec `max_file_mb` (10 par défaut), `total_quota_mb` et `member_quota_mb` (absents = aucun ; en Mio, entiers ou décimaux exacts), `alert_percent` (seuil de l'alerte, entier de 1 à 100, 80 par défaut, toujours présent dans un fichier rendu, F267), `gif_library = "enabled" | "disabled"` (toujours présent dans un fichier rendu). Un canal dont `keep_files` et `keep_messages` valent tous deux `"forever"` n'est jamais nettoyé automatiquement (F270) : c'est le réglage « aucun nettoyage automatique », par défaut ; il n'y a pas d'autre réglage pour cela. Dans un plan, une rétention raccourcie qui retirerait quelque chose tout de suite est un `ConfigChange` `delete` (« garde les messages de #général 30 jours : supprime 1 240 messages et 85 fichiers ») : `apply_config` la refuse avec `deletions: "refuse"`.

Quota total fixé par l'environnement (F271) : si la variable `DISVOICE_TOTAL_QUOTA_MB` (ou l'option `--total-quota-mb`) est définie au démarrage, en Mio comme `total_quota_mb` (entier ou décimal exact), sa valeur est écrite dans les réglages du serveur et dans le fichier miroir, à la place de ce qu'ils avaient ; une valeur invalide (texte, 0, négatif, fraction d'octet, au-delà de 2^63 − 1 octets) empêche le serveur de démarrer, avec le nom de la variable dans l'erreur. Tant qu'elle est définie, une configuration (`plan_config`, `apply_config`, fichier miroir modifié à chaud) qui change `total_quota_mb` est refusée (`invalid_config`, qui nomme la variable ; un fichier refusé n'est pas appliqué), les autres réglages se changent normalement. Un fichier modifié pendant l'arrêt du serveur est appliqué au démarrage, puis la valeur de l'environnement remplace son `total_quota_mb` et le fichier est réécrit. Variable retirée : le quota garde sa dernière valeur, de nouveau réglable.

## Banque de GIF (F248 à F254)

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `fetch_gifs` | `query: <SearchQuery> | null`, `cursor: <GifCursor> | null` | une page de GIF : les plus envoyés si `query` est `null`, sinon ceux dont le nom correspond (règle de `text::matches`) ; `forbidden` à qui ne peut envoyer de fichier nulle part, et `/gifs/` lui répond `404` |
| S → C | `gifs` | `request_id`, `items: [<GifItem>…]`, `next: <GifCursor> | null` | réponse, juste après l'`ack` : 24 GIF au plus ; `next` à `null` quand il n'y en a plus |
| C → S | `send_gif` | `channel_id`, `gif_id`, `reply_to` (`MessageId` ou `null`) | envoie ce GIF dans le canal : un message sans texte, dont le GIF est la pièce jointe (F250) |
| C → S | `import_gif` | `upload_id`, `name: <GifName>` | avec `manage_gifs` : fait entrer dans la banque un envoi complet de cible `gif_library` (F251) |
| C → S | `rename_gif` | `gif_id`, `name` | avec `manage_gifs` |
| C → S | `remove_gif` | `gif_id` | avec `manage_gifs` ; les messages déjà envoyés gardent leur fichier |

Règles :

- Banque désactivée : `fetch_gifs`, `send_gif` et `import_gif` répondent `gif_library_disabled` ; `rename_gif` et `remove_gif` restent permis.
- `send_gif` suit `send_message` : mêmes droits (`files_not_allowed`), mêmes quotas (le GIF compte dans le quota du membre), même `message_created`. GIF inconnu : `not_found`. Le message porte un `Attachment` ordinaire, avec son propre `FileId` : rien n'y dit qu'il vient de la banque. Chaque envoi d'un GIF de la banque dans un canal qui l'alimente compte pour « les plus envoyés ».
- `GifId` et `GifCursor` sont opaques : le client les renvoie tels quels et n'en déduit rien. Un curseur périmé ou illisible : `malformed_message`.
- `import_gif` d'un fichier déjà dans la banque : accepté, le GIF existant garde son nom. Un GIF importé après avoir été retiré y rentre.
- Rien n'est diffusé quand le contenu de la banque change : le client redemande une page à l'ouverture de l'onglet.

Précisions :

- un fichier entre seul dans la banque quand il est envoyé dans un canal qui l'alimente (« Fichiers »), banque activée, annoncé comme une image `gif` (miniature et dimensions comprises) et que ses six premiers octets sont `GIF87a` ou `GIF89a` ; le serveur ne lit rien d'autre du fichier. Un vrai GIF annoncé comme `file` ou comme une autre image n'entre pas ; un faux GIF annoncé `gif` est accepté dans le message mais n'entre pas. Son nom est celui du fichier sans la dernière extension (`.gif` seul reste `.gif`), coupé à la longueur d'un nom ;
- « les plus envoyés » : chaque GIF envoyé dans un canal qui alimente la banque (« Fichiers »), banque activée, compte un envoi, qu'il vienne d'un envoi de fichier ou de `send_gif` ; un même GIF plusieurs fois dans un message compte une fois ; rien de ce qui part dans un autre canal ne compte ; le premier envoi d'un contenu nouveau compte 1, un import compte 0. Un GIF retiré ne compte plus et ne rentre pas seul ; réimporté, il reprend son identifiant et son compte, avec le nouveau nom. Les recherches sont triées de la même façon. Égalité : ordre de l'identifiant ;
- dossier de dépôt (F274) : le serveur fait entrer seul dans la banque les GIF déposés dans `<données>/gifs/`, sous-dossiers compris, sous le nom du fichier sans extension précédé de ses sous-dossiers (`memes/chat-qui-danse`), avec une miniature fixe et des dimensions de `240` × `240`, aux règles d'un import (signature, taille maximale, quota total, banque activée) ; un GIF retiré ne rentre pas par le dossier. Rien ne change dans le protocole ;
- les pages se suivent par la place du dernier GIF rendu : un GIF ajouté ou retiré entre deux pages ne fait ni doublon ni trou ; un GIF dont le compte monte entre deux pages peut être sauté. Le curseur d'une liste (les plus envoyés, ou une recherche donnée) ne vaut que pour elle : ailleurs, `malformed_message`, comme un curseur forgé dont le compte dépasse 2^63 − 1. Une recherche sans mot utilisable rend une page vide ;
- `GifId` : 32 caractères hexadécimaux tirés au hasard à l'entrée du GIF ; rien n'y dépend du contenu, de son `FileId` ni de son rang ;
- `send_gif` : banque activée (`gif_library_disabled`), puis GIF de la banque (`not_found`), puis les vérifications de `send_message` (canal, droit de fichiers, réponse) ; l'état de la banque et la présence du GIF sont relus dans la transaction de l'envoi : un `send_gif` qui suit un `set_gif_library` ou un `remove_gif` validé est refusé. Le fichier est déjà sur le disque : ni taille maximale ni envois en attente ; le quota total ne le refuse que si le disque le dépasse déjà, le quota par membre compte sa taille. La pièce jointe s'appelle `<nom>.gif` (pour un nom avec `/`, sa dernière partie : `memes/chat` part en `chat.gif`) ;
- `begin_upload` de cible `gif_library` : droits (`forbidden`), banque activée (`gif_library_disabled`), image annoncée `gif` (`not_a_gif`), puis taille, envois en attente et quota total ; il ne compte pas dans le quota par membre. Il n'est utilisable que par `import_gif`, qui vérifie dans l'ordre droits, banque activée, envoi (`unknown_upload`, `upload_incomplete`), puis signature (`not_a_gif`, l'envoi reste en attente) ;
- `rename_gif` et `remove_gif` d'un GIF inconnu ou retiré : `not_found`. `set_gif_library` (admin) diffuse `gif_library_changed` à tous, même sans changement ;
- routes `/gifs/` : mêmes règles que `/files/` (jeton, limite par IP, 4 transferts, coupure) ; `404` pour un GIF inconnu, retiré, ou toute la banque quand elle est désactivée.

## Stockage et nettoyage (F255 à F260, F368 à F370)

Réservé aux admins (`forbidden` sinon).

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `fetch_storage` | | demande la vue du stockage |
| S → C | `storage` | `request_id`, `database_bytes`, `files_bytes`, `gif_library_bytes`, `avatars_bytes`, `server_photo_bytes`, `server_theme_bytes`, `link_previews_bytes`, `direct_messages: <DirectStorage>`, `disk_free_bytes`, `disk_total_bytes`, `max_file_bytes`, `total_quota_bytes`, `member_quota_bytes`, `alert_percent: <AlertPercent>`, `total_quota_source: <QuotaSource>`, `channels: [<ChannelStorage>…]`, `largest: [<StoredFile>…]` | réponse : les 200 canaux les plus lourds au plus, les 20 plus gros fichiers |
| C → S | `plan_cleanup` | `target: <CleanupTarget>` | demande ce que ce nettoyage retirerait, sans rien toucher |
| S → C | `cleanup_plan` | `request_id`, `target`, `count: <CleanupCount>` | réponse |
| C → S | `apply_cleanup` | `target`, `deletions: <DeletionPolicy>` | fait le nettoyage ; `deletions: "refuse"` : `deletions_not_allowed` ; cible `retention` : `malformed_message` |
| S → C | `cleanup_applied` | `request_id`, `target`, `count` | réponse : ce qui est réellement parti |
| S → C | `history_reset` | `channel_id` | à ceux qui voient le canal : des messages ou des fichiers en ont été retirés en nombre ; le client recharge ce qu'il affiche du canal, épinglés et résultats compris |
| S → C | `storage_alert` | `alert: <StorageAlert>` | aux admins connectés, quand l'alerte change (F260) |

Règles :

- **Ce qui part** : `channel_messages` retire tous les messages du canal, épinglés compris, et leurs fichiers, après une sauvegarde de la base (F257). `channel_files`, `files_older_than` et `file` retirent des fichiers et laissent les messages, sauf un message sans texte qui perd son dernier fichier (F247). L'âge d'un fichier est celui de son message.
- **Diffusion** : un seul message touché donne `message_edited` (sans changer `edited_at`) ou `message_deleted` ; plusieurs dans un canal donnent un `history_reset` pour ce canal. À la fin, chaque session connectée qui lit un canal d'où des messages sont partis reçoit `view_refreshed` avec ses non-lus recalculés (les fichiers seuls retirés n'en envoient pas).
- **Rétention** (F258) : au démarrage, puis toutes les heures, et aussitôt après un changement de réglage, le serveur retire d'un canal les messages plus vieux que `keep_messages` et les fichiers des messages plus vieux que `keep_files`. Un message épinglé et ses fichiers sont épargnés. Mêmes diffusions qu'un nettoyage. Une ligne dans les journaux par passe qui retire quelque chose.
- **Quotas** (F259, F299) : `storage_quota_reached` porte `scope`. Le quota total compte les octets sur le disque (fichiers, miniatures, banque, photos de profil, photo du serveur, image de fond de son thème) ; le quota par membre compte la taille des fichiers de ses messages, que le disque les partage ou non, sa photo de profil et ses envois en attente. Un admin n'a pas de quota par membre.
- **Alerte** (F260, F267) : à partir du seuil `alert_percent` (80 % par défaut) du quota total ou du disque. Calculée après chaque écriture ou suppression de fichier, après un `set_storage_limits` ou une configuration qui change les limites, et à chaque passe de rétention. `disk` est la part occupée du disque qui porte le dossier de données. L'alerte porte le seuil en vigueur : un changement de seuil pendant une alerte la diffuse de nouveau.
- Le contenu de la banque de GIF n'est touché par aucun nettoyage (F253), une photo de profil (F299), la photo du serveur (F365) et le thème du serveur (F512) non plus.
- **Rétention des messages privés** (F368) : la passe de rétention des canaux traite aussi les conversations, comme un nettoyage `direct_messages_older_than` de `keep` jours, avec `keep` pour toutes : les messages plus vieux partent avec leurs fichiers, épinglés épargnés, que les messages privés soient activés ou non. Diffusion comme pour un canal (`message_deleted` ou `history_reset`, aux participants qui pouvaient lire un des messages retirés : pas à celui arrivé après), `view_refreshed` exclu : le client recharge la conversation. Pendant la désactivation du genre de la conversation (messages privés, ou groupes), la passe retire sans rien diffuser, comme le reste.
- **Purge des messages privés** (F370) : `plan_cleanup` et `apply_cleanup` avec `direct_messages_older_than` comptent et retirent ce qu'une rétention de `days` jours retirerait, par la même fonction ; `cleanup_plan` et `cleanup_applied` ne portent que `count` (`CleanupCount` : messages, fichiers, octets). Pas de sauvegarde de la base avant. Les cibles `files_older_than` et `file` ne touchent à aucune conversation ; `channel_messages`, `channel_files` et `retention` sur une conversation : `not_found`.
- **Stockage des messages privés** (F369) : `direct_messages` compte les conversations qui existent, leurs messages, leurs fichiers et leur poids ; `files_bytes` les compte aussi. `channels` et `largest` ne portent aucune conversation ni aucun de leurs fichiers (F330) ; `server_photo_bytes` est le poids de la photo du serveur.
- **Aperçus de liens** (F389) : `link_previews_bytes` est le poids des images d'aperçu sur le disque ; elles comptent dans le quota total, dans aucun quota de membre. Un contenu tenu par plusieurs aperçus compte une fois.

Précisions :

- ordre des vérifications d'un `begin_upload` : taille maximale (`file_too_large`), envois en attente (`too_many_uploads`), quota total (`scope: "server"`, fichier et miniature), quota par membre (`scope: "member"`, fichier seul) ; une limite atteinte exactement est acceptée. Les envois en attente comptent : pour le quota total, ce qui n'en est pas encore reçu ; pour le quota par membre, leur taille annoncée. Le contrôle se fait dans la transaction qui réserve l'envoi : deux envois simultanés ne dépassent pas un quota ;
- `apply_cleanup` : droits (`forbidden`), puis `deletions: "refuse"` (`deletions_not_allowed`, quel que soit ce que la cible retirerait), puis existence de la cible (`not_found`). Le serveur recalcule ce qui part au moment de l'appliquer : `cleanup_applied` dit ce qui est réellement parti, qui peut différer d'un `cleanup_plan` plus ancien (le protocole n'a pas de jeton de plan) ;
- la sauvegarde de la base n'est faite que si `channel_messages` retire réellement au moins un message ; une rétention raccourcie par le fichier qui retire des messages ou des fichiers est une suppression du plan (`deletions_not_allowed` sans `allow`) et passe par la même sauvegarde ;
- un message retiré par un nettoyage (rétention comprise) envoie `view_refreshed` à toute session qui lit le canal, même si son compte de non-lus ne change pas ;
- `storage_alert` part aux admins connectés à chaque changement de sa valeur (une part qui passe de 80 à 81 % compte ; la ligne des journaux, elle, n'est écrite que quand le seuil est franchi, dans un sens ou dans l'autre), et dans `welcome` (`none` pour un membre). La part est arrondie à l'entier inférieur et plafonnée à 100. Sur un système où la place du disque ne se lit pas, `disk_free_bytes` et `disk_total_bytes` valent `0` et `disk` est absent de l'alerte ;
- `storage` : canaux triés par octets puis par messages décroissants ; `gif_library_bytes` compte le contenu et la miniature des GIF de la banque, même partagés avec des messages ; `files_bytes` les compte aussi. `avatars_bytes` compte une fois chaque contenu tenu par une photo de profil ; un contenu partagé avec une pièce jointe compte aussi dans `files_bytes`. Un contenu partagé par la banque, des messages ou des photos ne quitte le disque qu'avec sa dernière référence ;
- les passes de rétention tournent une à la fois dans une seule tâche ; `set_setting`, `reset_setting`, `reset_settings`, un déplacement, une suppression de catégorie et une configuration qui changent une garde demandent une passe, lancée avant l'`ack` : ses diffusions (`history_reset`, `message_deleted`…) peuvent arriver avant ou après lui (les demandes arrivées pendant une passe n'en font qu'une). Une passe travaille par pages de 100 messages, une transaction chacune, avec une courte pause entre deux ; « vider un canal » reste une seule transaction, après sa sauvegarde. L'arrêt du serveur attend la passe en cours ;
- une diffusion qui échoue après le nettoyage est journalisée, les autres partent, et `cleanup_applied` dit ce qui est parti.

## Modération vocale (F108–F111)

Avec `moderate_voice` (`forbidden` sinon), dans les canaux que l'on voit et jamais contre plus haut que soi (« Rôles »). Personne ne se vise soi-même (`forbidden`) : une cible coupée ne lève pas sa coupure, même admin.

| Sens | Message | Champs | Effet |
| --- | --- | --- | --- |
| C → S | `server_mute` | `user_id`, `state: ServerMute` | coupe ou rétablit le micro de cet utilisateur, connecté ou non, en vocal ou non pour un admin, dans un vocal qu'il voit pour les autres (`invalid_state` sinon) ; utilisateur inconnu : `not_found` pour un admin, `invalid_state` pour les autres. Conservé par clé publique |
| S → C | `server_mute_changed` | `user_id`, `state` | à tous les connectés, cible comprise ; à un visiteur, seulement pour qui il voit |
| C → S | `move_voice` | `user_id`, `channel_id` | déplace un utilisateur en vocal vers un autre canal vocal, réservé compris. Canal inconnu, ou que l'on ne voit pas : `not_found` ; canal texte, cible hors vocal ou déjà dans ce canal : `invalid_state` |
| S → C | `voice_moved` | `channel_id` | envoyé à la cible, avant son `voice_left` (`moved`) : sa session WebRTC vocale est fermée, son client en rouvre une par `sdp_offer`, sans `join_voice` |
| C → S | `remove_from_voice` | `user_id` | sort un utilisateur du vocal (`voice_left`, `removed`) ; il reste connecté. Cible hors vocal : `invalid_state` |

Règles :

- **Coupure** (F108, F109) : le serveur jette les trames audio de la session `voice` d'un utilisateur coupé avant de les relayer, et refuse son `set_speaking` (`invalid_state`) ; coupé pendant qu'il parle, il est annoncé silencieux aux présents (`speaking_changed`, `silent`). Chaque coupure est numérotée dans l'ordre de son écriture en base, et le relais ignore un ordre plus ancien que le dernier appliqué : deux modérateurs qui agissent en même temps laissent base et relais dans le même état, et `server_mute_changed` n'annonce que l'ordre appliqué. La coupure est conservée par clé publique, hors du fichier de configuration : ni une reconnexion ni un redémarrage du serveur ne la lèvent. `voice_joined` et `VoiceState` portent `server_mute`. Le son d'un partage n'est pas concerné : un admin arrête le partage à part.
- **Déplacement** (F110) : `voice_moved` à la cible, puis `voice_left` (`moved`) et `voice_joined` (`moved`, état micro/casque gardé) diffusés comme pour un départ et une arrivée, à ceux qui voient chaque canal. Un partage en cours de la cible s'arrête (`left_voice`).
- **Invité d'un canal** (F110) : un membre déplacé dans un canal qu'il ne voit pas y est invité seulement si le déplacement réussit : il reçoit `voice_moved`, les présences du déplacement (son `voice_joined` dans ce canal compris), puis `view_refreshed` avec ce canal, ses présences et ses partages (sans ses non-lus). Un déplacement refusé ne lui montre rien du canal. Tant qu'il y est, il reçoit ses `voice_joined`, `voice_left`, `self_voice_changed`, `speech_right_changed`, `speaking_changed`, `share_started` et `share_stopped` ; `send_message`, `fetch_history`, `mark_read`, `fetch_pins` et `search_messages` (portée `channel`) dans ce canal lui répondent `forbidden` ; les requêtes de réactions et d'épingles qui visent un message de ce chat par son identifiant lui répondent `not_found`, comme un identifiant inconnu ; aucun message de son chat ni aucun de ses événements de réaction ou d'épingle ne lui est envoyé, et la recherche « tout le serveur » ne le parcourt pas. En le quittant (départ, déplacement, sortie, déconnexion), il reçoit `layout_changed` sans le canal, comme un membre qui cesse de le voir. `join_voice` vers ce canal lui répond toujours `not_found`. Il y parle tant qu'il y est, quoi que dise la liste `speak` et même s'il vient à voir le canal, sauf micro coupé ; il partage, allume sa webcam et lance comme ses rôles le permettent. Avec `moderate_voice`, il n'y modère rien : ni les présents, ni la lecture des autres, ni les spectateurs d'un partage. Ce qu'il a lancé là part avec lui.
- **Sortie** (F111) : la cible et ceux qui voient le canal reçoivent `voice_left` (`removed`). Aucun message de plus.

## Parole prioritaire (F429 à F441)

Un membre qui a `moderate_voice` et tient sa touche de parole prioritaire fait baisser les autres voix et le son des partages chez les auditeurs de son canal vocal. Le serveur tient l'état et l'annonce ; chaque auditeur baisse chez lui : le serveur ne décode ni ne baisse aucun son.

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `set_priority_speaker` | `state: PriorityState` | avec `moderate_voice`, dans un canal vocal : prend ou rend la parole prioritaire (F429, F430) |
| S → C | `priority_speaker_changed` | `user_id`, `channel_id`, `state: PriorityState` | aux seules sessions présentes dans ce canal vocal, et à une session qui y arrive, après son `voice_joined`, pour chaque prioritaire en cours (F440) |
| C → S | `set_priority_attenuation` | `percent: PriorityAttenuation` | admin : règle l'atténuation du serveur (F438) |
| S → C | `priority_attenuation_changed` | `percent: PriorityAttenuation` | à tous : l'atténuation a changé (F438) |

- **Refus** : `forbidden` à `set_priority_speaker` sans `moderate_voice` ou sans pouvoir parler dans ce canal, et à `set_priority_attenuation` sans être admin. `set_priority_speaker` répond `invalid_state` hors d'un canal vocal et, pour `priority` seulement, micro ou casque déclaré coupé, ou micro coupé par un modérateur (F441) : rendre la parole prioritaire est accepté micro coupé. Une atténuation hors des onze valeurs : `malformed_message` (F437).
- **Sans changement** : une demande qui ne change rien répond `ack` et ne diffuse rien.
- **Configuration** (F438) : le fichier accepte `priority_attenuation_percent` à la racine (facultatif ; 0 à 100, par pas de 10 ; 70 par défaut), tenu à jour par la requête et appliqué à chaud. Toute autre valeur est refusée avec sa ligne (`invalid_config` par le protocole).
- **Visible dans le canal seulement** (F440) : l'état prioritaire n'est ni dans `ServerSnapshot`, ni dans `VoiceState`, ni dans `voice_joined`, qui vont à tous ceux qui voient le canal. Hors du canal, on ne sait pas non plus qu'il parle (`speaking_changed`). Le client envoie `set_speaking` pendant l'appui, comme en push-to-talk.
- **`view_refreshed`** ne dit pas qui est prioritaire : un client resté dans le même canal vocal garde les prioritaires qu'il connaissait, sauf ceux que le nouvel état montre ailleurs ou coupés par un admin. Un invité d'un canal réservé peut recevoir `priority_speaker_changed` avant le `view_refreshed` qui lui montre les présents.
- **Fin** (F441) : le serveur met fin de lui-même à la parole prioritaire et l'annonce (`normal`) aux présents quand il se déclare micro ou casque coupé, est coupé par un autre, quitte le canal, est déplacé ou sorti du vocal, se déconnecte, perd sa liaison audio ou perd ce droit.
- **Alerte micro coupé** (F442 à F447) : aucun message ni aucun champ ne la concerne ; le serveur ne peut pas savoir qu'elle a eu lieu.

## Partage d'écran (F117–F125)

Signalisation, état des partages et relais de la session `screen`.

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `start_share` | `source: ShareSource`, `audio: ShareAudio` | annonce un partage dans son canal vocal |
| C → S | `stop_share` | `user_id`, `reason: ShareEnd` | arrête son partage, ou celui d'un autre avec `moderate_voice` |
| C → S | `set_video_views` | `views: [<VideoView>…]` | tout ce qu'on regarde ; remplace la liste précédente. Vide : on ne regarde plus rien |
| S → C | `share_started` | `share: ShareInfo` | diffusé à ceux qui voient le canal |
| S → C | `share_stopped` | `user_id`, `channel_id`, `reason: ShareStopReason` | diffusé à ceux qui voient le canal |

Règles :

- **Limites** (F118) : `start_share` hors vocal ou déjà en partage : `invalid_state`. Droit du canal refusé : `forbidden`. Déjà 3 partages dans le canal : `share_limit_reached`.
- **Droit du canal** (F119, F604) : la liste `share` du canal. Un changement à chaud (réglage, configuration, rôle perdu) arrête les partages qui ne sont plus autorisés (`not_allowed`), après `layout_changed`.
- **Arrêts** (F124) : `stop_share` par le partageur (`stopped`), par qui a `moderate_voice` (`stopped_by_admin`), d'un autre sans ce droit, ou d'un admin sans l'être (`forbidden`) ; partage inconnu, ou dans un canal que l'on ne voit pas : `not_found`. `source_closed` n'est repris que du partageur, pour une fenêtre : d'un écran il devient `stopped`, d'un autre `stopped_by_admin`, sans refuser l'arrêt ; une webcam ne l'a jamais. Quitter le vocal, être déplacé, sorti ou déconnecté arrête le partage (`left_voice`), avant le `voice_left` correspondant.
- **Regarder** (F120) : `set_video_views` porte la liste complète des vues. Une liste vide est toujours acceptée, même hors vocal. Refus, tous `invalid_state` : liste non vide hors vocal ; vue sur sa propre vidéo ; emplacement ou vidéo en double ; `audio: "on"` sur une webcam ou sur une vue en pause ; partage sur un emplacement de webcam (3 à 18) ou webcam sur un emplacement de partage (0 à 2). Une liste refusée ne change rien à ce qu'on regardait. Une vue sur une vidéo absente du canal vocal du spectateur (inconnue, arrêtée entre-temps ou d'un autre canal) est ignorée sans refus : la liste est acceptée et remplace la précédente, sans cette vidéo. Une vue sur un emplacement dont la piste n'est pas encore négociée est acceptée, et servie dès que la piste s'ouvre. Un partage arrêté n'a plus de spectateurs ; quitter le vocal fait cesser de regarder. Une vue qui garde son emplacement, son `mark` et sa vidéo continue sans coupure quand la liste change ; toute autre repart d'une image clé. Une vue en pause (`paused`) ne reçoit ni image ni son, mais compte toujours comme regardée (F465) ; sa reprise repart d'une image clé (F466). Une vue sur une webcam se demande et se sert comme celle d'un partage, sur un emplacement de webcam et sans son. `client-core` n'a qu'une `set_video_views` en vol : la dernière liste voulue part à la réponse. Il renvoie la liste, même inchangée, quand sa session `screen` se rouvre et chaque fois qu'une vidéo d'un autre démarre ou s'arrête dans son canal.
- **Canal réservé** : `share_started`, `share_stopped` et `shares` suivent le filtre des présences vocales (invité compris).
- **Débit** (F125) : le plafond (`video_limits.share_bitrate`) est un réglage du serveur, dans le fichier de configuration (`share_max_bitrate_kbps`, 8 000 par défaut, appliqué à chaud) ; un changement est diffusé par `video_limits_changed`. Chaque version a le sien : ce plafond pour la pleine, 2 500 kbit/s pour la légère, ou ce plafond s'il est plus bas. Le serveur ignore les images d'un partage au-delà, comme il borne la cadence audio : une image n'est relayée que si elle tient, avec la dette des précédentes, dans une seconde de plafond (la rafale) ; en moyenne, le plafond. Le son du partage compte dans cette dette (une seule fois : celle de la version pleine si quelqu'un la reçoit ou attend, après un trou, sa prochaine image clé, sinon celle de la légère) mais n'est jamais ignoré à ce titre (il est borné à part, voir « Son du partage ») : c'est l'image qui cède. Seul ce qui est relayé compte : une image qu'aucun spectateur ne peut recevoir n'use pas le plafond. Une image ignorée n'est pas renvoyée : les spectateurs de cette version ne reçoivent plus que l'image clé suivante, que le serveur demande. **Une image plus grosse qu'une seconde de plafond n'est jamais relayée** (1 Mo à 8 000 kbit/s, 125 Ko au minimum de 1 000 kbit/s), et une image clé proche de cette taille ne passe que si les images précédentes n'ont laissé aucune dette : le partageur borne ses images clés à une demi-seconde de plafond, règle son encodeur sous ce plafond et suit l'estimation de bande passante de sa session. Un nouveau plafond s'applique tout de suite à chaque partage en cours, avec une rafale pleine.
- **Contrôle des images** (F474) : le serveur lit chaque image avant de la relayer et ne croit pas ce que le partageur annonce. Une image refusée est un trou comme un autre : les spectateurs de cette version attendent l'image clé suivante, que le serveur demande et contrôle à son tour ; l'envoi n'est pas arrêté et le partageur ne reçoit pas d'erreur. Chaque version est contrôlée à part. Seul ce qui est sur le point d'être relayé est contrôlé et compté.
  - **Taille** : lue dans chaque SPS, où qu'il soit et même en plusieurs exemplaires (le plus grand compte, jusqu'à l'image clé suivante). La taille affichée, recadrage compris, tient dans la définition permise (`share_definition` ; 960×540 pour la version légère), en largeur et en hauteur ; la taille codée tient dans cette définition arrondie aux 16 pixels suivants. Est refusée une image trop grande, une image dont un SPS, un PPS ou un début de tranche est illisible (matrices de quantification comprises), une image de plus de 64 unités (NAL) ou qui en contient d'un type autre que 1 et 5 à 14, et une image clé sans SPS quand le serveur n'en a encore relayé aucun. **Un client met donc un SPS et un PPS devant chaque image clé**, 1 000 octets au plus à eux deux : sans eux, ou si le relais n'en transmet qu'une partie (seuls le dernier SPS et le dernier PPS d'une suite partent), elle est jugée sur la plus grande taille déjà relayée, et reste refusée si cette taille n'est plus permise.
  - **Rythme** : 33 images par seconde pour `share_frame_rate` à 30, 66 pour 60, 17 pour la version légère. Ces 10 % de marge sont pour les images clés demandées, qui s'ajoutent au rythme normal. Comme le débit, il est tenu en moyenne avec une seconde d'avance au plus : sur n secondes, jamais plus de n + 1 secondes de rythme. Deux images dans une même trame comptent pour deux.
  - **Limite baissée** : l'ancienne taille et l'ancien rythme restent tolérés 2 secondes, le temps que le partageur se règle ; ensuite, plus rien ne passe au-delà. Le plafond de débit, lui, s'applique tout de suite.

### Session `screen`

Une seconde session WebRTC par participant, sur le même port UDP que la voix, pour les partages et les webcams émis et regardés. Le serveur ne décode rien : il relaie les trames, chiffrées comme la voix (DTLS-SRTP).

Séquence :

1. Le partageur envoie `start_share` → `ack`, `share_started` diffusé.
2. Il ouvre la session `screen` par `sdp_offer` : une piste vidéo H.264 en envoi par version qu'il peut envoyer (`share_full`, `share_light`), et une piste Opus stéréo en envoi (`share_audio`), que le partage ait du son ou non : changer de version, de source ou de son ne renégocie alors rien. Le serveur répond `sdp_answer` (`session: "screen"`), qui peut arriver avant ou après l'`ack` de l'offre, comme tout événement.
3. Un spectateur envoie `set_video_views`, avant son offre. S'il n'a pas de session `screen`, il l'ouvre par `sdp_offer` avec une piste vidéo et une piste audio en réception seule, de rôles `view` et `view_audio`, par emplacement voulu.
4. Le serveur demande une image clé au partageur (PLI), pour une version, quand une vue commence à l'attendre (ajoutée, reprise, passée à cette version, session établie ou rouverte après une perte d'ICE, piste de réception ajoutée par une renégociation), après un trou dans le flux (image refusée par le contrôle des images, ou trou dans ce qu'envoie le partageur), et tant qu'une vue prête l'attend encore, au plus une toutes les 500 ms par version. Il relaie au spectateur à partir de cette image clé, et après chaque trou il ne lui relaie plus rien avant la suivante (de même quand la session du partageur est rouverte après une perte d'ICE : son flux repart de zéro). Le son du partage suit la vue, pas l'image : il n'est relayé qu'après la première image clé de la vue, puis ni un trou dans l'image ni un changement de version ne le coupe. Une demande que la session du partageur ne peut pas recevoir (pas établie, ou perdue) est abandonnée ; la prochaine image du partageur la refait si un spectateur attend encore.
   Un spectateur qui a perdu une image le dit par un PLI ou un FIR sur sa piste. Ses pertes n'obtiennent qu'une image clé toutes les 2 secondes par vidéo, pour ne pas peser sur les autres spectateurs ; une demande faite trop tôt attend la fin du délai, elle n'est pas oubliée.
5. Changer de partage (`set_video_views` avec un autre, sur le même emplacement et avec un nouveau `mark`) ou de version (`version` de la même vue, même `mark`) ne renégocie rien : le serveur change la source des pistes de réception et demande une image clé. Au changement de version, il continue à relayer l'ancienne jusqu'à l'image clé de la nouvelle.
6. `set_video_views` vide, `stop_share` ou toute cause de F124 → les spectateurs ne reçoivent plus rien sur leurs pistes ; la session reste ouverte.

Règles :

- **Ouverture** : seule la connexion qui a rejoint le canal vocal, et qui envoie une vidéo (partage ou webcam) ou en regarde une à ce moment, peut ouvrir la session (`invalid_state` sinon). Une offre suivante sur une session ouverte la renégocie (par exemple un partageur qui se met à regarder) ; les mêmes conditions s'appliquent. Une offre dont l'empreinte DTLS (`a=fingerprint:`) diffère de celle de la session ouverte vient d'une nouvelle session du client, rouverte après une perte : le serveur ferme l'ancienne et en ouvre une neuve, aux mêmes conditions. Toutes les offres viennent du client : le serveur n'en fait jamais dans cette session, et `sdp_answer` avec `session: "screen"` répond `invalid_state`. `ice_candidate` sans session `screen` ouverte : `invalid_state` ; au plus 16 par session.
- **Fermeture** : à tout départ du vocal (`leave_voice`, nouveau `join_voice`, déplacement, sortie, déconnexion), avec la fin DTLS (`close_notify`) comme la session vocale, ou à la perte d'ICE. Ne plus rien envoyer ni regarder ne la ferme pas : ses pistes restent muettes jusqu'au prochain usage.
- **Rôle des pistes** : `tracks` donne le rôle de chaque ligne `m=` active de l'offre (`sendonly` ou `recvonly`), désignée par son `mid` ; une offre de renégociation les répète toutes, lignes déjà négociées comprises. Une entrée par ligne active, une ligne par entrée, aucun rôle en double, aucune entrée pour une ligne `inactive`. Le genre et le sens de la ligne doivent aller avec le rôle : `share_full`, `share_light`, `webcam_full` et `webcam_light` sont des vidéos en envoi, `share_audio` un audio en envoi, `view` une vidéo en réception, `view_audio` un audio en réception. Sinon `invalid_state`, et la session déjà ouverte n'est pas touchée. `view_audio` n'existe que sur un emplacement de partage (0 à 2). Une piste de webcam est acceptée dans l'offre même webcam éteinte ; ce qu'elle porte n'est relayé que webcam allumée.
- **Contenu accepté** : au plus 27 lignes `m=` (`MAX_SCREEN_TRACKS` : 5 en envoi, 19 images et 3 sons en réception), vidéo ou audio, en envoi (`sendonly`) ou en réception (`recvonly`), une seule par rôle ; `sendrecv` est refusé, une ligne `inactive` (piste arrêtée) est tolérée. Vidéo : un seul type de charge H.264 sans images B (108, `H264/90000`, `profile-level-id=42e01f`, `packetization-mode=1`), et son RTX (109), valeurs partagées par le client et le serveur (`H264_PAYLOAD_TYPE`, `H264_RTX_PAYLOAD_TYPE`, `H264_PROFILE_LEVEL_ID` de `crates/protocol`) ; audio : Opus. Dans la session `voice`, toujours des lignes audio seulement. Sinon `invalid_state` ; un SDP illisible donne `malformed_message`.
- **Routage UDP** : un paquet STUN est routé par le nom d'utilisateur ICE du serveur (`ufrag` de la réponse SDP). L'adresse source n'est mémorisée pour DTLS et SRTP qu'après que la session a vérifié l'intégrité du STUN (mot de passe ICE) ; une adresse déjà mémorisée pour une session ouverte n'est jamais donnée à une autre, et une session retient au plus 16 adresses (autant que de candidats ICE ; la moins récemment vérifiée est oubliée). Le client ouvre donc une socket UDP par session.
- **Son du partage** : trames Opus de 1 275 octets au plus et 60 par seconde au plus (rafale de 50), comme la voix ; il n'est pas concerné par la coupure du micro (F108).
- **Tailles** : SDP d'un spectateur 2,5 Ko, d'un partageur 4,8 Ko (mesure de T19) ; la limite de 48 Kio de `SessionDescription` ne change pas.

Fichier de configuration : la liste `share` est un réglage des canaux (« Configuration »), et le fichier accepte `share_max_bitrate_kbps` (facultatif, 1 000 à 20 000, 8 000 par défaut). Le droit de webcam et les autres limites : voir « Vidéos ». Les coupures de micro ne sont pas dans le fichier.

## Vidéos (F456 à F487)

Messages de la version 12, en plus de `set_video_views` (« Partage d'écran »). Leurs types et leurs formes sont définitifs. Le serveur sert toutes les requêtes et envoie tous les messages.

| Sens | Message | Champs | Rôle | Servi par |
| --- | --- | --- | --- | --- |
| C → S | `update_share` | `source: ShareSource`, `audio: ShareAudio` | mon partage change de source ou de son sans s'arrêter ; ni ses spectateurs ni sa place parmi les 3 du canal ne changent (F456) | T168 |
| C → S | `start_webcam` | | allume ma webcam dans mon canal vocal (F470) | T170 |
| C → S | `stop_webcam` | `user_id` | éteint la mienne, ou celle d'un autre avec `moderate_voice` (F477) | T170 |
| C → S | `set_video_limits` | `limits: VideoLimits` | change les limites présentes dans `limits`, admins (F470, F472, F473 ; « Réglages changés en partie ») | T172 |
| S → C | `share_updated` | `share: ShareInfo` | le partage tel qu'il est maintenant ; à ceux qui voient le canal (F456) | T168 |
| S → C | `webcam_started` | `user_id`, `channel_id` | à ceux qui voient le canal | T170 |
| S → C | `webcam_stopped` | `user_id`, `channel_id`, `reason: ShareStopReason` | à ceux qui voient le canal (F476, F477) | T170 |
| S → C | `video_versions_wanted` | `kind: VideoKind`, `versions: [<VideoVersion>…]` | à celui qui envoie la vidéo, seulement : les versions que quelqu'un reçoit, donc à encoder. Vide : rien à envoyer, son compris (F468) | T168 |
| S → C | `video_views_served` | `views: [<ServedView>…]` | à un spectateur dont le serveur baisse ou remonte les vidéos, à lui seul : la liste entière de ses vues servies en moins que demandé (F487, « Connexion lente »). Une vue absente de la liste est servie comme demandé ; vide : tout l'est. Un état dont le `mark` n'est plus celui de l'emplacement est périmé, le client l'ignore | T184 |
| S → C | `share_watchers` | `user_id`, `watchers: [<UserId>…]` | qui regarde le partage de `user_id`, vues en pause comprises ; au partageur et à qui a `moderate_voice` et voit le canal, à personne d'autre (F460) | T170 |
| S → C | `video_limits_changed` | `limits: VideoLimits` | à tous, après chaque changement | T172 |

Refus prévus : `forbidden` (droit), `webcam_limit_reached` (le canal porte déjà son maximum de webcams), `invalid_state` (hors vocal, vidéo déjà allumée), `not_found` (`update_share` ou `stop_webcam` sans vidéo).

- **Allumer sa webcam** (F470) : `start_webcam` → `ack`, `webcam_started` diffusé. Une par personne, en plus de son partage s'il y en a un : l'un s'arrête sans toucher à l'autre (F457). Dans l'ordre : hors vocal, `invalid_state` ; droit refusé, `forbidden` ; déjà allumée, `invalid_state` ; canal qui porte déjà `webcams_per_channel` webcams, `webcam_limit_reached` (les partages ne comptent pas). Baisser ce nombre n'éteint rien : seules les suivantes sont refusées.
- **Droit de webcam d'un canal** (F469, F604) : la liste `webcam` du canal, à part de celle du partage. Un changement à chaud (réglage, configuration, rôle perdu) éteint les webcams qui ne sont plus autorisées (`not_allowed`), sans toucher aux partages.
- **Régler les limites** (F470, F472, F473, F475) : `set_video_limits` porte celles des six limites qui changent → `ack`. Un changement, par la requête, par le fichier ou par `apply_config`, est donné au relais puis annoncé à tous par `video_limits_changed`, dans le même tour : la dernière limite annoncée est celle que le relais applique, et personne ne reçoit une limite plus ancienne que celle de son `welcome` ou de son `view_refreshed`. Les limites déjà réglées répondent `ack` sans rien diffuser. Une valeur hors bornes : `malformed_message`.
- **Éteindre une webcam** (F476, F477) : `stop_webcam` par son propriétaire (`stopped`) ou par qui a `moderate_voice` (`stopped_by_admin`), ce qui n'empêche pas de la rallumer ; celle d'un autre sans ce droit, ou d'un admin sans l'être : `forbidden` ; webcam éteinte : `not_found`. Perdre le droit l'éteint (`not_allowed`). Tout départ du canal, quelle qu'en soit la cause, arrête d'abord le partage puis la webcam (`left_voice`), puis envoie le `voice_left`. Le serveur ne rallume jamais une webcam et n'en garde rien en base. La perte de la seule session `screen` ne l'éteint pas : l'envoi reprend avec la session suivante. Comme pour un partage, celui qui ne voit plus le canal, réservé ou supprimé, ne reçoit pas `webcam_stopped` : il l'oublie avec le canal, au `layout_changed`.
- **Contrôle d'une webcam** (F473, F474) : celui des partages (« Contrôle des images »), avec ses propres limites. Version pleine : `webcam_definition`, 33 images par seconde (30 et 10 % de marge, rythme fixe `WEBCAM_FRAME_RATE`), `webcam_bitrate`. Version légère : 640×360, 17 images par seconde, 500 kbit/s. Définition baissée : 2 secondes de délai ; débit baissé : tout de suite.
- **Qui regarde un partage** (F460) : `share_watchers` porte la liste entière, par identifiant croissant, et part à chaque changement de cette liste. Un partage qui démarre n'a personne, sans message ; à `share_stopped`, le client oublie la liste, sans message non plus. Une liste vide dit que la dernière personne est partie. Changer de version ou mettre en pause n'envoie rien. Le serveur filtre à l'envoi : le partageur, et qui a `moderate_voice` et voit le canal, en vocal ou non (F600). Les listes non vides qu'une session a le droit de voir suivent son `welcome` et chaque `view_refreshed` : le client repart alors de zéro. Qui gagne ce droit les reçoit donc aussitôt ; qui le perd n'en reçoit plus et oublie celles qu'il avait à son `view_refreshed`. Une webcam n'a pas de liste.
- **Version légère** (F468) : une seconde vidéo H.264, envoyée en plus de la pleine quand un spectateur la reçoit. Sa taille, son rythme et son débit sont fixes : 960×540 et 2 500 kbit/s au plus pour un partage, 640×360 et 500 kbit/s au plus pour une webcam, 15 images par seconde au plus.
- **Changer de source** (F456) : `update_share` garde le partage, sa session, ses pistes et ses spectateurs, à qui le serveur ne demande rien ; il diffuse `share_updated`, sauf si rien ne change. Le son n'est relayé que si le partage est annoncé `with_audio`, à partir de ce moment. Refus : `invalid_state` hors vocal, `not_found` sans partage en cours.
- **Versions voulues** (F468) : celui qui envoie part de rien à envoyer, son compris, jusqu'au premier `video_versions_wanted`, et suit chaque liste dès qu'il la reçoit. Une version est voulue dès qu'une vue la demande (une vue en pause n'en demande aucune ; une vue baissée pour une connexion lente demande la version servie, et la légère si seul le son de son partage continue) et l'est encore 2 secondes après la dernière : le délai est tenu par le serveur, le client n'en ajoute pas. Rien n'est envoyé quand la liste ne change pas, ni quand la vidéo s'arrête. `client-core` suit la liste pour les deux versions et pour le son : il n'encode que les versions voulues, et ferme l'encodeur d'une version dès qu'elle ne l'est plus.
- **Connexion lente** (F487) : le serveur estime le débit que permet la connexion de chaque spectateur (TWCC sur sa session `screen`) et envoie ses images étalées à ce rythme ; les sons partent sans attendre. Quand ce qu'il sert dépasse 90 % de cette estimation, il baisse pour lui seul, dans cet ordre : les webcams en version légère, la dernière allumée d'abord ; les partages en version légère, le dernier démarré d'abord ; les webcams coupées, puis l'image des partages, puis leur son, dans le même ordre. Les voix passent par une autre session et ne sont jamais touchées. Une vue demandée en `light` n'est pas baissée tant qu'elle n'est pas coupée ; une vue en pause ne compte pas.
  - Une estimation basse ne compte qu'après 2 secondes sans meilleure mesure, puis une demi-seconde de dépassement : un simple à-coup ne baisse rien. Remontée au plus haut palier qui tient, après 4 secondes où il aurait tenu ; ce délai double, jusqu'à 32 secondes, après chaque remontée suivie d'une baisse en moins de 10 secondes. Sous le débit voulu, le serveur sonde la connexion toutes les 2 secondes, toutes les 500 ms quand l'estimation vient de tomber ou de monter nettement ; toutes les 15 secondes si tout ce qui est demandé passe et qu'il ne manque que de quoi agrandir une vue en `light`. Quand toutes les vidéos sont coupées, plus rien ne part et le spectateur ne signale plus rien : après deux sondes sans nouvelle estimation, elle repart de sa dernière valeur. S'il reçoit encore quelque chose (un son seul en dit trop peu), c'est après huit sondes. Le poids de chaque version est mesuré sur ce que le partageur envoie ; celui d'une version qui n'est plus envoyée revient peu à peu vers son débit habituel.
  - La vue garde son `mark`. Un changement de version attend l'image clé de la nouvelle, l'ancienne continue jusque-là ; une image coupée s'arrête aussitôt et reprend par une image clé.
  - `video_views_served` part à chaque changement de cette liste, dans l'ordre. Une vue donnée à une autre vidéo pendant une baisse commence baissée : la liste avec son nouveau `mark` suit `set_video_views`.
- **Numéro de vue** : le spectateur donne un nouveau `mark` à un emplacement chaque fois qu'il y change de vidéo (0 suit 255). Le serveur l'écrit sur chaque paquet d'image et de son qu'il relaie à cet emplacement, dans une extension d'en-tête RTP : identifiant 5, URI `urn:disvoice:view-mark`, un octet, la valeur du `mark`. Le client jette ce qui ne porte pas le numéro attendu : une image de la vidéo précédente, encore en route, n'est jamais montrée sous le nom de la nouvelle. Le client suit sa nouvelle liste dès qu'il la demande, sans attendre l'`ack` ; à un refus, il reprend la précédente.

Fichier de configuration (F475), tous facultatifs, tenus à jour par les requêtes et appliqués à chaud ; une valeur hors bornes est refusée avec sa ligne :

| Champ | Place | Valeurs | Défaut |
| --- | --- | --- | --- |
| `share_max_definition` | racine | `"720p"`, `"1080p"`, `"1440p"` | `"1440p"` |
| `share_max_frame_rate` | racine | 30, 60 | 60 |
| `share_max_bitrate_kbps` | racine | 1 000 à 20 000 | 8 000 |
| `webcams_per_channel` | racine | 1 à 16 | 8 |
| `webcam_max_definition` | racine | `"480p"`, `"720p"`, `"1080p"` | `"1080p"` |
| `webcam_max_bitrate_kbps` | racine | 500 à 6 000 | 3 000 |

## Musique et vidéos (F514 à F564)

Ce qu'un canal vocal joue : une musique, dont le serveur envoie le son, ou une vidéo YouTube, que chaque client affiche dans le lecteur officiel. Un canal a deux files, une pour la musique et une pour les vidéos, de 200 éléments au plus chacune, dont 100 par membre, celui en cours compris ; `media` dit de laquelle parle un message. Le client lit les commandes (`!play`…) et envoie des demandes typées : le serveur n'interprète aucun texte de message.

Les types et les formes de cette section sont définitifs, et le serveur sert tout.

`features.playback` suit l'interrupteur du serveur (T205) ; `features.music` suit en plus la présence du programme de musique (T220).

| Sens | Message | Champs | Rôle | Servi par |
| --- | --- | --- | --- | --- |
| C → S | `start_playback` | `text_channel_id`, `media: PlaybackMedia`, `target: PlaybackTarget` | lance un élément dans le canal vocal de la session ; son message ira dans `text_channel_id` (F539) | vidéo et message : T211 ; musique et playlist : T220 |
| C → S | `search_playback` | `text: PlaybackSearch` | cherche un titre (F517) | échec : T211 ; résultats : T220 |
| C → S | `control_playback` | `entry_id`, `action: PlaybackAction` | agit sur un élément (F522, F523) | T209 |
| C → S | `move_playback_entry` | `entry_id`, `before: PlaybackEntryId \| null` | place un élément juste avant `before`, ou à la fin (`null`) ; liste `control` du canal, en y étant, ou admin (F562, F606) | T245 |
| C → S | `clear_playback_queue` | `channel_id`, `media` | retire les éléments en attente de cette file : tous avec `moderate_voice`, les siens sinon (F524) | T209 |
| C → S | `stop_playback` | `channel_id`, `media` | arrête la musique ou la vidéo, sa file comprise, avec `moderate_voice` (F524) | T209 |
| C → S | `watch_playback` | `entry_id` | mon lecteur montre vraiment cette vidéo (F534) | T209 |
| C → S | `unwatch_playback` | `entry_id` | mon lecteur est retiré | T209 |
| C → S | `report_playback` | `entry_id`, `report: PlaybackReport` | ce que mon lecteur constate (F534, F536) | `playing` : T209 ; `blocked` et `live` : T211 |
| C → S | `fetch_playback` | `channel_id` | demande l'état et les files, musique et vidéos, d'un canal où l'on est, ou de tout canal visible avec `moderate_voice` | T209 |
| C → S | `set_playback_enabled` | `state: FeatureState` | active ou coupe la musique et les vidéos pour tout le serveur, admins (F542) | T205 |
| C → S | `get_playback_status` | | demande `playback_status`, admins (F546) ; il arrive après l'`ack` | T205 |
| S → C | `playback_changed` | `channel_id`, `media`, `current: <CurrentPlayback> \| null` | à ceux qui voient le canal vocal ; à celui qui y arrive ; en réponse à `fetch_playback`. `null` : plus rien de ce genre ne joue, ce qui ne dit rien de l'autre | T209 |
| S → C | `playback_queue_changed` | `channel_id`, `media`, `change: PlaybackQueueChange` | aux présents, et à qui voit le canal avec `moderate_voice` (F543) ; à celui qui arrive ; en réponse à `fetch_playback`. Ce qui attend, dans l'ordre, sans l'élément en cours | T209 |
| S → C | `playback_stopped` | `channel_id`, `reason: PlaybackStopReason`, `removed: PlaybackCount` | aux présents, une fois : des musiques sont parties sans que personne ne le demande (F549) | T235 |
| S → C | `playback_queued` | `request_id`, `position: QueuePlace`, `added: PlaybackCount`, `requested` | à la session qui l'a demandé : lancement réussi, sa place, et combien d'éléments ajoutés sur combien (« 100 ajoutés sur 180 », F519) ; `requested`, la longueur de la playlist, peut dépasser 200 | T211 |
| S → C | `playback_failed` | `request_id`, `reason: PlaybackFailure` | à la session qui l'a demandé : lancement ou recherche en échec (F520) | T211 |
| S → C | `playback_search_results` | `request_id`, `results: [<PlaybackResult>…]` | au demandeur : 5 résultats au plus, le meilleur d'abord ; vide : rien trouvé | T220 |
| S → C | `playback_status` | `state: FeatureState`, `companion: CompanionState` | aux admins : réponse à `get_playback_status`, puis à chaque changement (F546), par un client, par le fichier ou par le programme de musique | T205, T220 |

```json
{"request_id": 50, "type": "start_playback", "text_channel_id": 3, "media": "video", "target": {"kind": "video", "video_id": "dQw4w9WgXcQ"}}
{"type": "ack", "request_id": 50}
{"type": "playback_queued", "request_id": 50, "position": 0, "added": 1, "requested": 1}
{"type": "playback_changed", "channel_id": 4, "media": "video", "current": {"entry_id": 7, "video_id": "dQw4w9WgXcQ", "title": "Un titre",
 "requester": {"user_id": 1, "nickname": "alice"}, "duration_ms": 212000, "clock": {"state": "playing", "position_ms": 61000, "speed": "1.25"}, "note": null, "hold": null}}
{"type": "playback_queue_changed", "channel_id": 4, "media": "video", "change": {"kind": "removed", "entry_ids": [7]}}
{"request_id": 51, "type": "control_playback", "entry_id": 7, "action": {"kind": "pause", "position_ms": 63400}}
```

- **Liens** (F515) : `YoutubeLink::parse` (`crates/protocol`), la même fonction côté client et côté serveur, rend un identifiant de vidéo ou de playlist ; aucun lien ne voyage ni n'est appelé tel que reçu. Sont lus `watch?v=`, `shorts/`, `live/`, `embed/` et `playlist?list=` sur `youtube.com`, `www.`, `m.` et `music.youtube.com`, et `youtu.be/<id>` ; en `http`, en `https` ou sans schéma. Une vidéo qui porte aussi une playlist ou un mix donne la vidéo seule ; un lien vers un mix seul ne donne rien à lancer. L'instant de départ est ignoré. L'hôte est comparé en entier : un port ou un nom d'utilisateur le fait refuser.
- **Accusé, puis résultat** : `start_playback` et `search_playback` répondent `ack` tout de suite, puis `playback_queued`, `playback_search_results` ou `playback_failed`, avec le `request_id` de la demande. Ce résultat ne va qu'à la session qui a fait la demande : fermée entre-temps, il est perdu, et la session suivante du même membre ne le reçoit pas.
- **Lancement refusé avant l'`ack`** (F516, F518, F541, F542), dans cet ordre : canal texte inconnu ou caché, ou conversation d'autres membres, `not_found` ; conversation à soi, `invalid_state` ; canal vocal où l'on n'est qu'invité, `forbidden` ; hors vocal, `invalid_state` ; fonction coupée, `invalid_state` ; hors de la liste `launch` du canal vocal, `forbidden` ; puis, pour `"message"`, message inconnu, illisible ou d'un autre canal, `not_found`, et message sans aperçu affiché d'une vidéo YouTube, `invalid_state`. La discussion d'un canal vocal convient. `search_playback` n'est refusé que si la fonction est coupée, `invalid_state`. Rien n'est demandé à YouTube.
- **Titre** (F515, F381) : après l'`ack`, le serveur demande à YouTube l'oEmbed de la vidéo, à une adresse écrite par lui où seul l'identifiant change ; le titre reçu est nettoyé et tronqué comme celui d'un aperçu. Ni l'interrupteur ni les domaines des aperçus de liens ne comptent. 10 secondes au plus, 64 Kio au plus, aucune redirection suivie, 4 appels à la fois pour tout le serveur, l'attente comprise dans les 10 secondes. L'oEmbed ne donne pas la durée : elle reste `null` sans le programme de musique.
- **Avec le programme de musique** (F519, F520) : une vidéo lui est décrite (`describe`) en même temps que l'oEmbed ; sa durée est alors connue dès le lancement, et `not_found`, `live`, `adults_only` et `too_long` la refusent. Le reste (`not_playable`, `unsupported_audio`, `youtube_unavailable`, `internal`, programme parti ou sans réponse après 15 secondes) dit seulement qu'il n'a rien à en dire : la vidéo est lancée comme sans lui. Une musique ne passe que par lui : titre nettoyé, durée, 6 h au plus.
- **File** (F519, F562) : la file entière, à l'arrivée et sur `fetch_playback`, est un `replaced` suivi d'autant d'`added` qu'il en faut, remis d'un bloc à la session ; chaque message pris seul laisse une file juste. Ensuite, seul ce qui change est envoyé, dans l'ordre où c'est arrivé, 50 éléments au plus par message : ajouts et retraits qui se suivent voyagent ensemble. Un `replaced` vide dit aussi qu'une file commence ou finit. Celui qui arrive pendant un changement en reçoit d'abord les différences, sans effet chez lui, puis la file entière, qui les comprend. Un pseudo changé n'est pas un changement de file : `nickname_changed` suffit, et le client renomme les éléments qu'il tient. Un changement sur une file jamais reçue est ignoré, comme celui d'un élément qui n'y est pas ou qui y est déjà. Qui sort du canal oublie ses files, sauf qui a `moderate_voice` et les a demandées.
- **Ordre** (F562) : `move_playback_entry` ne déplace qu'un élément en attente, dans sa file. Élément parti ou en cours, voisin parti, en cours, dans une autre file, ou l'élément lui-même : `ack`, sans effet ; déjà à cette place, de même. Un membre reçoit `forbidden`, que l'élément existe ou non.
- **Playlist** (F519) : le serveur demande au programme les 200 premières vidéos, reçues par paquets de 50, et n'ajoute rien avant la dernière ; il ajoute alors, d'un coup, celles que la file et la part du membre acceptent. Une vidéo sans durée (privée ou supprimée) et une musique de plus de 6 h sont laissées de côté. `requested` est la longueur de la playlist, tout compris. Rien à lancer : `too_long` si une vidéo au moins était trop longue, sinon `not_found` ; aucune place : `queue_full`.
- **Après la réponse de YouTube ou du programme** : droit de lancer, droit d'écrire, présence dans le même canal vocal et place dans la file sont relus au moment d'ajouter ; perdus, `no_longer_allowed` ou `queue_full`. Dans une file, les éléments entrent dans l'ordre des demandes, même si les réponses arrivent dans un autre ; un lancement prêt attend les précédents de la même file 15 secondes au plus, jamais ceux de l'autre ; un échec est dit tout de suite.
- **Limites** (F519) : 10 lancements (une playlist en est un) et, à part, 10 recherches par minute et par membre, toutes ses sessions comprises, ratés compris ; au-delà, `rate_limited`, sans appel à YouTube ni au programme. Une demande qui échoue parce que le programme n'est pas là, ou parce que YouTube refuse son adresse, ne compte pas.
- **Demande en retard** : chaque demande porte l'`entry_id` de l'élément visé. Si ce n'est plus le bon (fini, passé, retiré, jamais connu), elle répond `ack` sans effet : deux « suivant » en même temps ne passent qu'un élément (F523). Il en va de même d'une pause déjà posée ou d'une reprise déjà faite, et d'un élément en attente, où seul `remove` agit.
- **Refus** (F522, F524) : `control_playback` répond `forbidden` à qui ne contrôle pas l'élément visé ; `clear_playback_queue` et `fetch_playback`, à qui n'est pas dans le canal et n'a pas `moderate_voice`, que ce canal existe ou non ; `stop_playback`, à qui n'a pas `moderate_voice` ou n'est qu'invité dans ce canal (F110) ; `move_playback_entry`, à qui n'est ni admin, ni dans le canal et dans sa liste `control`. `watch_playback` et `report_playback` répondent `invalid_state` à qui n'est pas dans le canal de l'élément, admin compris, et `report_playback`, quel que soit le constat, à qui ne le regarde pas ; `unwatch_playback` n'est jamais refusé. `set_speed`, `watch_playback` et `report_playback` sur une musique : `invalid_state`. Un admin agit de n'importe où, et qui a `moderate_voice` dans tout canal qu'il voit ; pour eux, un canal inconnu ou caché répond `not_found`, un canal texte `invalid_state`. Sans lecture en cours, ou seulement de l'autre genre, `clear_playback_queue` et `stop_playback` répondent `ack` sans effet.
- **Pause, reprise, position** : les trois portent la position du demandeur au moment où il agit. Un geste fait dans le lecteur n'est reconnu qu'une demi-seconde à une seconde et quart plus tard : la position de l'horloge du serveur serait alors en avance. Un bouton ou une commande envoie la position affichée. Une position au-delà de la durée passe à l'élément suivant. Sur une musique retenue, voir « Musique retenue ».
- **États d'une vidéo** (F534) : `waiting` tant que personne ne la regarde (`watch_playback`), sans limite de temps ; `loading` dès qu'une personne la regarde ; `playing` dès que le lecteur de l'une d'elles a dit que ça joue ; `waiting` de nouveau, à la même position, quand la dernière cesse de regarder ou quitte le canal ; `loading`, s'il reste des personnes dont le lecteur n'a pas encore joué. `paused` l'emporte sur les trois, même si tout le monde part. Une seule horloge par lecture, tenue par le serveur ; un nouvel élément repart de zéro : chacun redit `watch_playback`.
- **« Ça joue »** : `report_playback` `playing` part quand la position du lecteur avance depuis une seconde, puis si la durée change. Il porte la durée et la position : la première vidéo démarre là où en est vraiment le premier lecteur, à 10 secondes au plus de la position tenue par le serveur ; plus loin, ou une fois la vidéo en lecture, la position est ignorée. Une vidéo de plus de 12 h annonce 12 h. Le client le renvoie, à la même condition, quand l'horloge du serveur repasse à `waiting` ou à `loading`.
- **Vidéo refusée** (F520, F536) : `report_playback` `blocked` (le lecteur refuse la vidéo) ou `live` (c'est un direct). La file passe à la suite si celui qui le constate est le demandeur ou peut contrôler celles des autres (F606), ou si tous ceux qui regardent la vidéo le constatent ; sinon rien ne change pour les autres, et la règle est relue à chaque départ (`unwatch_playback`, sortie du canal, déconnexion). Une personne chez qui la vidéo a joué compte tant qu'elle est dans le canal, même son lecteur caché : la vidéo l'attend alors à sa position, en `waiting`. Celui dont le lecteur refuse compte toujours parmi ceux qui regardent, sans jouer ; un `playing` plus tard efface son refus. La note de l'élément est alors corrigée pour dire pourquoi (`blocked`, ou `live` si tous disent que c'est un direct), sauf si la vidéo a vraiment joué chez quelqu'un : elle a été vue, sa note reste `launched`.
- **Son d'une musique** (F544) : une piste stéréo de plus dans la session `voice`, annoncée par `voice_track` `"source": "music"` à ceux qui sont dans le canal, sans clic ni demande ; une trame Opus de 20 ms par paquet, telle que le programme l'a donnée. L'horodatage RTP suit le temps réel du canal, silences compris : il saute après une pause, il ne ralentit ni n'accélère jamais. La piste reste d'un morceau au suivant, et après le dernier : la musique lancée ensuite y revient, sans nouveau `voice_track`. `loading` tant que le son n'est pas là, `playing` à partir de la première trame envoyée ; si le son manque en route, `loading` à la même position, puis reprise. Le morceau finit où le programme le dit, pas à la durée annoncée ; le suivant, préparé 30 secondes avant, prend la trame d'après. Après un élément passé, retiré ou en échec, rien n'est demandé au programme avant une seconde ; de même quand la file change pendant que le suivant se prépare.
- **Musique qui ne vient pas** (F544) : un échec (`stream_failed`), un morceau sans aucune trame, ou 5 minutes 30 de `loading` (le programme abandonne de lui-même à 5 minutes), et la file passe au suivant ; la note dit `failed` si rien n'a été entendu. Exceptions, où le morceau garde sa place et sa position, sans note : `address_refused`, et le troisième échec de suite qui ne tient pas au morceau (`unsupported_audio`, `youtube_unavailable`, `internal`, aucune trame, délai dépassé). `not_found`, `not_playable`, `live`, `adults_only` et `too_long` tiennent au morceau : ils n'ajoutent rien à ce compte et ne le remettent pas à zéro. Il revient à zéro dès qu'un morceau joue ; d'ici là, le morceau qui échoue après le troisième garde aussi sa place.
- **Musique retenue** (F549, F564) : `hold` dit ce qui arrête le morceau en cours sans que personne l'ait demandé, l'horloge étant `paused` à la position atteinte. Chaque passage est un `playback_changed`, sans autre message, sauf la dernière ligne :

  | Situation | `hold` |
  | --- | --- |
  | YouTube refuse l'adresse au chargement, ou le tour d'une musique qui n'est pas prête arrive pendant l'attente | `refused`, `retry_in_ms` étant ce qui reste quand le message part |
  | fin de l'attente | `ready` : rien ne reprend seul |
  | programme parti | rien tant que l'avance (10 s) joue ; vide, ou si le morceau chargeait, `lost` |
  | programme revenu moins d'une minute après sa perte | `null`, `loading` puis `playing`, à la même position, si c'est la perte qui avait arrêté la musique ; `ready` si elle était déjà retenue avant |
  | programme revenu plus tard | `ready` |
  | programme revenu, ou remplacé par un autre, dont YouTube refuse l'adresse | `refused` |
  | troisième échec de suite | `ready` |
  | 10 minutes sans programme | toutes les musiques de tous les canaux sont retirées : `playback_changed` `null` et la file vide, puis un seul `playback_stopped` `music_lost` aux présents de chaque canal |

  - **Demandes** : `resume` pendant `ready` recharge le morceau à la même position ; `seek` la déplace et laisse `ready`. `pause`, `seek` et `resume` pendant `refused` ou `lost`, et `pause` pendant `ready`, répondent `ack` sans effet. `skip` passe au morceau suivant, qui suit le même tableau : il peut être `loading` un court instant avant d'être retenu.
  - **En pause avant** : une musique mise en pause par quelqu'un garde `hold` à `null`, quoi qu'il arrive au programme, jusqu'aux 10 minutes. La reprendre sans programme, ou pendant l'attente, la retient alors.
  - **Lancer pendant l'attente** : `start_playback` d'une musique ou d'une playlist et `search_playback` répondent `ack`, puis aussitôt `playback_failed` `youtube_refuses`, sans rien demander au programme. Une vidéo se lance par son lien.
  - **Le reste ne change pas** : canal vide 30 secondes, droit retiré, `stop_playback` et redémarrage du serveur arrêtent une musique retenue comme une autre. Une vidéo n'est jamais retenue.
- **Durée et fin** : la durée d'une vidéo est la médiane de ce que disent les lecteurs, le dernier mot de chacun ; à deux, la plus longue. L'élément finit quand l'horloge du serveur l'atteint : le suivant prend sa place, ou `current` devient `null`. La musique et la vidéo d'un canal ne s'attendent pas (F521) : le `null` de l'une ne fait rien démarrer de l'autre. Le client ne demande rien à la fin d'une vidéo.
- **Canal vide** (F525) : la musique et la vidéo passent à `waiting`, sauf celle qui est en pause ; chacune garde sa position et sa file 30 secondes, puis tout est retiré.
- **Ce qui n'est plus permis** (F541, F542) : après un changement de droit d'un canal, de rôle ou d'interrupteur, par un client ou par le fichier, et à la suppression d'un canal, le serveur retire aussitôt les éléments que leur demandeur ne pourrait plus lancer, celui en cours compris, demandeur déconnecté compris. Seuls comptent le droit du canal, l'interrupteur et le rôle : un demandeur parti, banni ou qui ne voit plus le canal garde ses éléments, contrôlés par ceux qui y sont (F522). `playback_changed` et `playback_queue_changed` le disent, sans autre message.
- **Horloge** : `playback_changed` porte la position au moment de l'envoi, à chaque changement ; elle n'est jamais envoyée en continu.
- **À l'arrivée dans le canal** : `playback_changed` et `playback_queue_changed`, pour la musique et pour les vidéos, même si rien ne joue.
- **Dans `welcome` et `view_refreshed`** : `playbacks` porte 16 lectures au plus (`MAX_SNAPSHOT_PLAYBACKS`), pour que l'état tienne dans une trame, celles du canal vocal où se trouve le destinataire d'abord. Le `playback_changed` de chaque lecture en cours, ou que portait cet état, suit toujours `view_refreshed` ; celui de chaque lecture en cours suit `welcome` quand ces 16 sont atteintes : rien ne manque, et rien de plus ancien ne reste affiché.
- **Échecs** (`PlaybackFailure`), `{"kind": "not_found"}` ou `{"kind": "youtube_refuses", "retry_in_ms": <RetryDelay>}`, seul à porter un champ : `music_not_installed` (demande le programme de musique, que le serveur n'a pas), `music_unavailable` (déclaré, mais absent, parti avant de répondre ou en panne), `not_found` (privée ou inconnue), `not_playable` (interdite hors de YouTube), `live`, `adults_only`, `too_long` (musique de plus de 6 h, vidéo de plus de 12 h), `queue_full` (file pleine, ou part du membre), `rate_limited` (trop de demandes en une minute), `youtube_refuses` (YouTube refuse l'adresse du programme de musique ; `retry_in_ms` dit quand redemander, F564), `youtube_unavailable` (YouTube ne répond pas, trop tard, ou autre chose qu'un titre ; aussi une erreur interne du serveur, qui la journalise), `no_longer_allowed` (permis à l'`ack`, plus une fois la réponse de YouTube arrivée : le demandeur a quitté le canal vocal, a perdu le droit de lancer ou d'écrire, ou un des deux canaux n'existe plus). Avant l'`ack`, les droits et l'état ont les codes d'erreur existants. Sans le programme de musique, `live`, `adults_only` et `too_long` ne sont pas donnés : ils ne se voient que dans le lecteur (F520).
- **Note de lecture** (F539, F540, F563) : un message `"kind": "playback"` part dans le canal texte, au nom du demandeur, dès que c'est le tour d'une vidéo, même si personne ne la regarde ; quand une musique joue vraiment, ou est abandonnée (`failed`) ; dès qu'une playlist est ajoutée. Il se cite, s'épingle, se supprime et se trouve par son titre comme un autre message ; il ne se modifie pas, ne compte pas comme non lu, ne mentionne personne et n'a pas d'aperçu de lien. Il ne nomme jamais le canal vocal. Un seul par élément lancé seul, un seul par playlist : ses éléments n'en laissent pas, même refusés, et `added` compte ce que la file a vraiment pris.
  - **Numéro** : une fois la note écrite, `playback_changed` repart avec son numéro dans `note`, à ceux qui voient le canal vocal ; tous les éléments d'une playlist portent celui de la même note. `note` vaut `null` avant, et le reste si aucune note n'a pu être écrite. Il est sans effet pour qui ne lit pas le canal texte ; il ne change pas si le message est supprimé, ce qui n'arrête rien.
  - **Refus après coup** : la même note est corrigée et repart par `message_edited`, `edited_at` restant `null`. Le serveur écrit les notes une à une, dans l'ordre : `message_created` précède toujours sa correction, et la note de l'élément suivant la suit. Un message supprimé entre-temps n'est pas recréé.
  - **Droit** : celui d'écrire dans ce canal, relu quand la note part. Pas de note si le demandeur est banni ou ne voit plus le canal, ni si le canal est supprimé ; un demandeur seulement déconnecté laisse la sienne. Jamais dans une conversation.
  - **Lecture** : `message_created`, `history`, `pins`, `search_messages` et `reply` la portent entière. Elle n'entre ni dans `unread` (`welcome`, `view_refreshed`), même quand elle est le dernier message du canal, ni dans `message_count` d'un profil. `mark_read` l'accepte. Une réponse à une note compte dans `unread.replies` du demandeur, comme une réponse à un de ses messages.
  - **Modification** : `edit_message` répond `invalid_state` au demandeur, `forbidden` aux autres, admins compris. `delete_message` est permis au demandeur, et à qui a `moderate_messages` (F598).
  - **Ménage** : elle suit la durée de garde des messages du canal, pas celle des fichiers ; épinglée, elle reste.
- **Tailles** : 50 éléments, titres et pseudos les plus longs compris, tiennent dans une trame de 64 Kio ; une file pleine, non.

- **Réglages** (F541, F542, F606) : qui lance et qui contrôle ce que les autres ont lancé sont les listes `launch` et `control` du canal ; `set_playback_enabled` diffuse `server_features_changed` à tous et `playback_status` aux admins. L'interrupteur déjà dans l'état demandé répond `ack` sans rien diffuser. Fonction coupée, les droits des canaux sont gardés.

Fichier de configuration (F542, F545), tous facultatifs, appliqués à chaud ; une valeur refusée l'est avec sa ligne :

| Champ | Place | Valeurs | Défaut |
| --- | --- | --- | --- |
| `enabled` | `[playback]` | `true`, `false` | `true` |
| `companion_key` | `[playback]` | clé publique Ed25519 du programme de musique, 64 caractères hexadécimaux | absente : aucun programme n'est accepté |

`enabled` est tenu à jour par les requêtes ; `companion_key` ne se change que par le fichier ou `apply_config`.

## Programme de musique (F545 à F551, F564)

Une seconde connexion, à part de celle des membres : un programme facultatif qui lance `yt-dlp` pour tous les canaux. WebSocket sur le même port TCP et le même TLS, au chemin `/music`, avec ses propres messages (`crates/protocol/src/companion`) : un membre ne peut en envoyer aucun, ni l'inverse. Il ne reçoit ni message, ni pseudo, ni nom de canal : des identifiants de vidéos et de playlists, et des textes de recherche. Servi par T220, et T222 pour les morceaux (`open`, `read`, `close` et leurs réponses) ; écrit par T219.

Textes en JSON, typés par `type`, sans `request_id` commun ; trames de 64 Kio au plus. Les trames de musique sont les seuls messages binaires.

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| S → P | `hello` | `protocol_version`, `challenge` | premier message : le défi à signer |
| P → S | `auth` | `protocol_version`, `public_key`, `signature`, `version: CompanionVersion` | qui se connecte, et la preuve de sa clé |
| S → P | `accepted` | | la clé est la bonne : le programme envoie `status`, puis attend |
| S → P | `refused` | `reason: CompanionRefusal` | refusé, ou clé retirée à chaud ; la connexion se ferme |
| S → P | `replaced` | | un autre programme avec la même clé a pris la place ; la connexion se ferme et celui-ci reste inactif jusqu'à son redémarrage |
| P → S | `status` | `"state": "ready", "yt_dlp": <CompanionVersion>`, ou `"state": "degraded", "yt_dlp": <CompanionVersion> \| null, "reason": <CompanionFault>` | après `accepted`, puis à chaque changement (F546). `youtube_refuses` est dit au début d'une attente, pas pendant qu'elle s'écoule ; sa fin est un changement |
| S → P | `describe` | `request_id`, `video_id` | titre et durée d'une vidéo ; réponse `described` ou `failed` |
| S → P | `search` | `request_id`, `text: PlaybackSearch` | réponse `found` ou `failed` |
| S → P | `list` | `request_id`, `playlist_id`, `limit: PlaybackCount` | les premières vidéos d'une playlist, `limit` au plus ; réponse en un ou plusieurs `listed`, ou `failed` |
| P → S | `described` | `request_id`, `title: SourceText`, `duration_ms` | |
| P → S | `found` | `request_id`, `results: [{"video_id", "title": <SourceText>, "channel": <SourceText>, "duration_ms"}…]` | 5 au plus, sans les directs ni les vidéos de plus de 12 h |
| P → S | `listed` | `request_id`, `title: SourceText \| null`, `videos: [{"video_id", "title": <SourceText>, "duration_ms": … \| null}…]`, `total`, `last` | 50 au plus par message, dans l'ordre, suite des précédents ; `last` : c'est le dernier. `title`, le nom de la playlist, et `total` sont les mêmes dans tous, et seul le dernier peut être vide ; sinon, ou au-delà de ce qui est demandé, le `list` échoue. Vidéos privées ou supprimées comprises : leur `duration_ms` est `null`. Une vidéo de plus de 12 h ou un direct n'y est pas. `total` : la longueur de la playlist, tout compris |
| P → S | `failed` | `request_id`, `reason: CompanionFailure` | `describe`, `search` ou `list` a échoué |
| S → P | `open` | `stream: StreamId`, `video_id` | prépare un morceau ; réponse `opened` ou `stream_failed` |
| P → S | `opened` | `stream`, `duration_ms` | ses trames peuvent être demandées |
| S → P | `read` | `stream`, `from: MusicFrameIndex`, `count: BlockLength` | demande des trames, envoyées en un ou plusieurs blocs, dans l'ordre |
| P → S | *(binaire)* | voir « Bloc de musique » | |
| P → S | `end` | `stream`, `frames: MusicFrameIndex` | un `read` a atteint la fin du morceau, qui a `frames` trames ; part après les dernières |
| P → S | `stream_failed` | `stream`, `reason: CompanionFailure` | `open` a échoué, ou le morceau s'est cassé en route : plus rien n'est envoyé |
| S → P | `close` | `stream` | le serveur n'a plus besoin du morceau |

| Type | JSON | Règle |
| --- | --- | --- |
| `CompanionVersion` | chaîne | 1 à 64 caractères parmi `A-Z a-z 0-9 . _ -`, sans point au début ni à la fin : version du programme ou de `yt-dlp` |
| `SourceText` | chaîne | 1 à 200 caractères sur une ligne, sans caractère de contrôle, pas uniquement des blancs : un titre ou un nom de chaîne tel que YouTube le donne. Le serveur le nettoie comme les textes d'un aperçu de lien avant de le montrer |
| `StreamId` | entier | 0 à 2³²−1, choisi par le serveur, jamais réutilisé sur une connexion |
| `MusicFrameIndex` | entier | rang d'une trame dans son morceau, 0 à 1 080 000 (6 h, 50 par seconde) |
| `BlockLength` | entier | 1 à 50 trames : une seconde au plus |
| `CompanionFailure` | objet | `{"kind": …}` : `"not_found"`, `"not_playable"`, `"live"`, `"adults_only"`, `"too_long"`, `"unsupported_audio"` (aucun son, ou pas d'Opus en trames de 20 ms), `"address_refused"` avec `"retry_in_ms": <RetryDelay>` (YouTube refuse l'adresse de cette machine, F564 : aucune demande ne part avant ce délai), `"youtube_unavailable"` ou `"internal"` |
| `CompanionFault` | objet | `{"kind": …}` : `"extractor_missing"`, `"extractor_broken"`, `"youtube_refuses"` avec `"retry_in_ms": <RetryDelay>` (ce qui reste à attendre quand le message part), `"update_failed"` ou `"disk_full"` : ce qui ne va pas, pour l'admin |
| `CompanionRefusal` | chaîne | `"unsupported_version"` (version du programme sous le minimum du serveur : c'est le programme qu'il faut mettre à jour), `"unknown_key"`, `"invalid_signature"` ou `"too_many_attempts"` |

Un champ qui peut valoir `null` doit être présent.

- **Preuve de la clé** : la signature Ed25519 porte sur `disvoice-music-auth-v1:`, le défi (32 octets), l'empreinte SHA-256 du certificat TLS que le programme a vu (32 octets), la version du protocole (4 octets, gros-boutiste), puis la version du programme. Le serveur y met sa propre empreinte : une connexion interceptée est refusée. Ce préfixe n'est pas celui d'un membre : aucune signature ne sert des deux côtés.
- **Le serveur demande, le programme répond** : une réponse à un `request_id` que le serveur n'a pas demandé est ignorée. Pour un morceau, ce qui n'a pas été demandé ferme la connexion : numéro jamais ouvert, trame hors des `read` en cours, second `opened`, `end` qui change ou dépasse ce qui a été demandé (F547) ; ce qui arrive d'un morceau fermé entre-temps est ignoré. Un message illisible ou hors des règles ci-dessus ferme la connexion.
- **YouTube refuse l'adresse** (F564) : le programme ne lui demande plus rien pendant 10 minutes, puis 30 si le refus suivant arrive sans une réussite entre les deux. Tout ce qui le demanderait échoue aussitôt en `address_refused` ; un morceau déjà récupéré se lit toujours. Le délai est calculé au moment où le message part, et survit à un redémarrage du programme. Un refus appris après la fin de l'attente porte 1 ms : on peut redemander tout de suite.
- **Entrée** : 10 secondes pour `auth`, puis 10 secondes pour le premier `status`, après lequel le programme prend la place, celle d'un autre comprise. 10 essais par minute et par adresse, réussis compris, puis `too_many_attempts` ; ils sont comptés à part de ceux des membres : un programme mal réglé ne bloque pas son adresse, ni l'inverse. Partir avant `auth` ne compte pas.
- **Limites** : 64 demandes en cours, un `list` comptant pour une seule quel que soit le nombre de `listed` ; 65 secondes pour y répondre (le programme abandonne à 60) ; 30 secondes sans aucun message, `ping` compris, et la connexion est perdue. Les demandes en cours échouent avec elle (`music_unavailable`).
- **Clé** : `companion_key` changée ou retirée, le programme reçoit aussitôt `refused` (`unknown_key`). Fonction coupée (F542), il reste connecté et ne reçoit plus de demande. Il n'est dans aucune liste et n'occupe aucune des places du serveur.
- **Bloc de musique** (`MusicBlock`), nombres gros-boutistes : `stream` (4 octets), rang de la première trame (4 octets), puis, pour chaque trame, sa taille (2 octets) et ses octets. De 1 à 50 trames, qui se suivent, chacune de 1 à 1 000 octets et de 20 ms exactement d'après son en-tête Opus (`opus_duration`) : le serveur la relaie telle quelle, dans un seul paquet. Tout le reste rend le bloc entier invalide.

## Modération et administration (F40, F41, F90)

`kick`, `ban` et `unban` demandent `manage_members`, et les deux premiers ne visent pas plus haut que soi (« Rôles ») ; le reste est réservé aux admins.

| Message (C → S) | Champs | Effet |
| --- | --- | --- |
| `kick` | `user_id` | la cible quitte le vocal (`voice_left`, `kicked`), reçoit `disconnected` (`kicked`) puis est déconnectée ; elle peut revenir. Cible hors ligne, ou Invisible hors vocal : `not_found`, sans effet |
| `ban` | `user_id`, `duration: BanDuration` | bannit l'identité (pas l'IP) ; si elle est connectée, elle quitte le vocal (`voice_left`, `banned`) et reçoit `disconnected` (`banned`) ; ses connexions suivantes reçoivent `banned` avec la date de fin |
| `unban` | `public_key: PublicKey` | lève le bannissement de cette identité, connue ou non ; elle peut revenir aussitôt. Clé non bannie : `not_found` |
| `set_server_name` | `name` | `server_renamed` diffusé |
| `set_server_password` | `password` (null = serveur public ; obligatoire) | `server_access_changed` diffusé ; les sessions ouvertes restent connectées |

Serveur → client :

```json
{"type": "disconnected", "reason": {"kind": "banned", "expiry": {"kind": "permanent"}}}
```

Le serveur ferme la connexion juste après `disconnected`. À l'arrêt du serveur, chaque session reçoit `server_shutdown`.

`ban` vise un `user_id` ; bannir une identité jamais connectée se fait par la configuration.

### Membres hors ligne et bannissements (F584, F586)

Les membres hors ligne demandent `manage_members` ou `give_roles`, les bannissements `manage_members` : `forbidden` sinon, d'après les droits du moment. Ces demandes marchent même quand les messages privés sont désactivés.

| Sens | Message | Champs | Effet |
| --- | --- | --- | --- |
| C → S | `fetch_offline_members` | `query: <MemberQuery>` (`null` = tous), `filter: <MemberFilter>`, `after: <OfflineCursor>` (`null` = les premiers) | demande une page de membres hors ligne |
| S → C | `offline_members` | `request_id`, `members: [<OfflineMember>…]`, `total: <MemberCount>`, `state: <HistoryState>` | après l'`ack`, au demandeur seul : au plus 50 membres |
| C → S | `fetch_bans` | `query: <MemberQuery>` (`null` = tous), `after: <BanCursor>` (`null` = les premiers) | demande une page de bannissements |
| S → C | `bans` | `request_id`, `bans: [<Ban>…]`, `total: <MemberCount>`, `state: <HistoryState>` | après l'`ack`, au demandeur seul : au plus 50 bannissements |
| S → C | `members_changed` | aucun | à qui peut lire les membres hors ligne : ces listes ont pu changer, à redemander si elles sont affichées ; sans `see_members`, seulement pour qui y figure |

```json
{"type": "fetch_offline_members", "request_id": 8, "query": null, "filter": {"kind": "everyone"}, "after": {"last_seen": 1767100000000, "user_id": 12}}
```

- **Membres hors ligne** : tous les membres connus du serveur, sauf ceux que le demandeur voit connectés, lui-même et les bannis. Du dernier parti au plus ancien, ceux sans date à la fin, puis par `user_id`. `filter` (`MemberFilter`) : `{"kind": "everyone"}`, tous ; `{"kind": "visitors"}`, seulement ceux qui n'ont reçu aucun rôle ; `{"kind": "role", "role_id"}`, ceux qui ont reçu ce rôle (`not_found` s'il n'existe pas). Il se combine avec la recherche.
- **Bannissements** : ceux en cours, identités jamais venues comprises, du plus récent au plus ancien, puis par clé. Un bannissement expiré n'y est plus, et son membre redevient hors ligne ; rien ne l'annonce.
- **Recherche** : sur le pseudo, par la règle de `search_members` (F321). Le bannissement d'une identité jamais venue se trouve par le début de sa clé publique en hexadécimal.
- **Pages** : `after` est la dernière ligne reçue, et la page donne ce qui la suit dans l'ordre, qu'elle soit encore dans la liste ou non : une liste qui bouge entre deux pages ne fait ni trou ni doublon. `state` dit s'il en reste (`more`), `total` compte toute la liste, ou tous les résultats de la recherche. La pire page fait 25 Kio, sous `MAX_PAGE_BYTES`.
- **`members_changed`** part quand les autres cessent de voir un membre, après `user_disconnected` et une fois la date écrite ; et à la fin d'un bannissement, de sa levée ou d'un changement de rôle, d'où qu'il vienne (requête, configuration, fichier, jeton admin), que la personne soit là ou non. Un bannissement d'un membre visible en envoie donc deux. Une date que la base refuse est écrite, et annoncée, avec la suivante. Pseudo et photo ont déjà leur annonce à tous.
- **Date du dernier passage** (F586) : écrite quand un membre visible par son statut arrive, se déconnecte ou passe en `invisible`, et à l'arrêt du serveur. Une session `invisible` n'en écrit aucune.
- **Un Invisible hors vocal ne se distingue pas d'un membre parti** : mêmes messages dans le même ordre, mêmes réponses, mêmes refus, même place dans la liste. Se connecter ou se déconnecter en `invisible` n'envoie rien. En vocal, tout le monde le voit : il n'est pas dans la liste ; à sa sortie, `user_disconnected` puis `members_changed` partent comme pour un départ, mais sa date reste celle de son passage en `invisible`.

## Configuration (F83, F84, F87–F89)

Tout l'état administrable du serveur (réglages, réseau, admins, rôles, bannissements, catégories, canaux et leurs réglages) se lit et s'écrit en TOML, au format du fichier de configuration version 3. L'analyse, la différence et le plan sont faits par le serveur : un client (le MCP, le bot) envoie et reçoit du texte. Réservé aux admins (`forbidden` sinon).

| Sens | Message | Champs | Rôle |
| --- | --- | --- | --- |
| C → S | `get_config` | | demande la configuration courante |
| S → C | `config` | `toml: ConfigText`, `revision: ConfigRevision` | réponse à `get_config` : le fichier commenté ; sans ses commentaires s'il dépasse 32 Kio avec eux (F87) |
| C → S | `plan_config` | `toml`, `base_revision` | demande ce qu'appliquer ce TOML changerait, sans rien modifier |
| S → C | `config_plan` | `revision`, `changes: [<ConfigChange>…]` | réponse à `plan_config` ; `revision` est la révision courante (F88) |
| C → S | `apply_config` | `toml`, `base_revision`, `deletions: <DeletionPolicy>` | applique ce TOML, en entier ou pas du tout |
| S → C | `config_applied` | `revision`, `changes: [<ConfigChange>…]` | réponse à `apply_config` ; `revision` est la nouvelle révision (F89) |

Les réponses `config`, `config_plan` et `config_applied` vont au seul demandeur et arrivent juste après l'`ack` de leur requête.

Règles :

- **Révision** : `base_revision` est la révision reçue dans `config`. Si l'état a changé depuis, `plan_config` et `apply_config` répondent `config_conflict` avec la révision courante, avant toute écriture.
- **TOML refusé** (`invalid_config`, avec la ligne quand elle est connue) : syntaxe, champ inconnu, valeur hors bornes, `config_version` absent ou différent de 3, champ `password`, identifiant inconnu ou en double, type d'un canal existant changé, dernier admin retiré, rôles incohérents (« Rôles du fichier »), section `[network]` différente de celle du serveur (elle ne se change que dans le fichier sur le serveur, au redémarrage).
- **Suppressions** (F89) : avec `deletions: "refuse"`, un plan dont un changement est `delete` (rôle, canal et son historique, catégorie, admin, bannissement) répond `deletions_not_allowed` et rien n'est appliqué.
- **Absent = supprimé** (F83) : un canal ou une catégorie absent du TOML est supprimé ; un canal supprimé perd son historique et ses fichiers. La sauvegarde de F84 copie la base, pas les fichiers. Un élément sans `id` est créé. Garder l'`id` et changer le nom renomme sans perte.
- **Sauvegarde** (F84) : avant une application qui supprime un rôle, un canal ou une catégorie, le serveur copie la base (`VACUUM INTO`) dans `backups/` de son dossier de données, sous un nom horodaté, garde les 10 copies les plus récentes et l'indique dans ses logs.
- **Tout ou rien** : l'application se fait dans une seule transaction ; un échec n'écrit rien.
- **Réglages des canaux** (F611) : la section `[defaults]` porte ceux du serveur, et les quinze champs y sont obligatoires ; un bloc de catégorie ou de canal ne porte que ses valeurs propres, et un champ absent y veut dire « suit ». Dix listes de noms de rôles, sans tenir compte de la casse (`view`, `write`, `react`, `send_files`, `mention_everyone`, `speak`, `share`, `webcam`, `launch`, `control` ; `[]` pour « Admin seulement »), puis `history`, `formatting`, `keep_files`, `keep_messages` et `bitrate_kbps`. Un réglage vocal est refusé sur un canal texte, comme un rôle inconnu, Admin ou Visiteur dans une liste.
- **Rôles du fichier** (F618) : un bloc `[[roles]]` par rôle, dans l'ordre affiché, 50 au plus. Champs `id`, `name`, `color` (les mots de `RoleColor`), `parent` (nom d'un rôle) et `rights` (liste de mots de `ServerRight`). Les rôles d'office portent `kind` (`"admin"`, `"visitor"` ou `"everyone"`) et n'ont pas de `parent` ; Admin et Visiteur n'ont pas non plus de `rights`. Hors `id` et `kind`, tout champ qu'un rôle a est obligatoire.
  - Refusés en entier, avec la ligne : nom ou `id` en double, rôle d'office absent, en double ou hors de sa place (Admin en premier ; Visiteur puis Tout le monde en dernier), parent inconnu, Admin ou Visiteur comme parent, cycle, 51e rôle, liste qui cite un rôle inconnu, Admin ou Visiteur, `id` inconnu du serveur, rôle dont le `kind` change.
  - Un bloc sans `id` est le rôle d'office de ce `kind`, ou le rôle de ce nom s'il existe : ses porteurs le gardent. Sinon il est créé.
  - Un rôle est cité par son nom, sans tenir compte de la casse. Renommé par un client, il est réécrit partout dans le fichier ; renommé dans le TOML, il l'est aussi dans les listes et les `parent` qui le citent. Un rôle absent du TOML est supprimé ; un `id` gardé avec un autre nom renomme.
  - Le TOML ne dit pas qui a quel rôle, sauf `admins`.
- **Canaux montrés à plus de rôles** (X212, F618) : un changement par le TOML ne demande pas d'accord (`confirmation_required`). Le plan le dit, après ses changements : un `ConfigChange` `expose` par canal que plus de rôles verraient, avec ces rôles avant et après, qu'il vienne d'une liste, de la catégorie, du serveur ou du parent d'un rôle. 50 canaux au plus, puis une ligne dit combien d'autres s'ouvrent. Un rôle sans porteur compte. Un canal créé n'y est pas ; un rôle créé compte comme le rôle dont il descend. Le serveur le note aussi dans ses logs à l'application.
- **Fichier d'une version précédente** : sur une base existante, il est mis de côté (`disvoice.toml.v2`, ou `.v1`) et réécrit d'après la base, son réseau gardé ; sur une base vide, le serveur refuse de démarrer.
- **Options nouvelles du fichier** (F627 à F629) : au démarrage, une option que le serveur connaît, et que ni le fichier ni la dernière version synchronisée n'ont, est ajoutée au fichier avec son commentaire et la valeur de la base ; le reste ne change pas d'un octet et `config_version` ne bouge pas. Sans version synchronisée lisible, et au premier démarrage, tout ce qui manque est ajouté.
  - Retirée par l'admin (absente du fichier seul), une option facultative reprend sa valeur de départ et n'est pas remise, même plus tard ; une ligne de `[defaults]` rend le fichier invalide.
  - Une option sans valeur (quotas, clé du programme de musique, adresse annoncée) n'est pas écrite. L'adresse d'écoute et les deux ports ne se devinent pas : absents, ils sont refusés.
  - Tant que le fichier ne peut pas être écrit, la première ligne de `disvoice.synced.toml` garde les options qu'il attend (`options`), et toujours celles que l'admin a retirées (`left_out`).
- **Fichier d'un serveur plus récent** (F630) : un `config_version` plus grand que celui du serveur arrête le démarrage avant l'ouverture de la base : rien n'est écrit, copié ni migré. Pendant que le serveur tourne, il est ignoré comme un fichier invalide.
- **Changer `config_version`** : ajouter une option ne le change jamais ; seulement la renommer, la retirer ou en changer le sens. Ce jour-là :
  - le fichier est copié (`disvoice.toml.v3`), puis **converti dans son texte**, sans le régénérer : réglages, commentaires et ordre restent ;
  - la version synchronisée est convertie de la même façon, avant d'être comparée, pour qu'une modification faite pendant l'arrêt soit appliquée ;
  - la conversion ne refuse pas une ligne qui manque : elle passe avant l'ajout des options nouvelles, qui la complète ;
  - un fichier annoté de l'ancien format entre dans les tests.
  - Le passage de 2 à 3, d'avant la `0.17.0`, ne suit pas cette règle : réglages repris de la base, commentaires dans la copie seulement.
- **Parties du profil** (F312) : section `[profile]`, champs `photos`, `links`, `taglines` (booléens, `true` si absents ; toujours écrits dans un fichier rendu). Un changement est un seul `ConfigChange` `modify`, jamais un `delete`.
- **Messages privés et photo du serveur** (F367) : section `[direct_messages]`, champs `enabled`, `groups` (booléens, `true` si absents) et `keep` (`"forever"` si absent, ou `7`, `30`, `90`, `365`, comme `keep_messages` d'un canal) ; champ `server_photo` (booléen, `true` si absent) à côté de `name`. Toujours écrits dans un fichier rendu. Un changement de `enabled`, `groups` ou `server_photo` est un `ConfigChange` `modify`, jamais un `delete`. Un `keep` raccourci qui retirerait tout de suite des messages est un `delete` (`deletions_not_allowed` sans `allow`), comme la rétention d'un canal. Aucune conversation n'apparaît dans le fichier.
- **Aperçus de liens** (F398 à F400) : section `[link_previews]`, champs `enabled` (booléen, `true` si absent), `allowed_domains` et `blocked_domains` (listes de chaînes, vides si absentes, 100 domaines au plus chacune, sans doublon). Un domaine s'écrit sans schéma, chemin ni port, en deux parties au moins ; il est gardé en minuscules ASCII, sans point final, un nom accentué converti en `xn--` (`"Bücher.Example."` devient `"xn--bcher-kva.example"`) ; une entrée qui n'est pas un domaine (adresse IP, `localhost`, `*.example.com`, URL) rend le fichier invalide. Toujours écrite dans un fichier rendu, avec le commentaire qui dit que le serveur contacte les sites cités, messages privés compris, et que ces sites voient l'adresse du serveur, jamais celle des membres (F400). Un changement d'`enabled` ou d'une liste est un `ConfigChange` `modify`, jamais un `delete` ; il s'applique à chaud.
- **Musique et vidéos** (F542, F545) : section `[playback]`, champs `enabled` et `companion_key` (« Musique et vidéos »). `enabled` est toujours écrit dans un fichier rendu, `companion_key` seulement quand une clé est déclarée. Un changement est un `ConfigChange` `modify`, jamais un `delete`.
- **Effets** : les sessions reçoivent les événements habituels, filtrés comme d'ordinaire : `server_renamed`, `video_limits_changed`, `profile_features_changed`, `server_features_changed`, `playback_status` (admins), `server_photo_changed`, `layout_changed` (réglages compris ; et `voice_left` pour un canal vocal supprimé ou qu'on ne voit plus, `deleted` ou `restricted`, `view_refreshed` à qui gagne un canal, `share_stopped` pour un partage que la nouvelle liste ne permet plus), `settings_changed` (admins), `roles_changed`, `member_roles_changed` et `view_refreshed` quand les rôles changent, comme pour les demandes de « Rôles », ou pour une clé entrée dans les admins ou sortie, `voice_left` (`banned`) puis `disconnected` (`banned`) pour une identité bannie connectée. Le maximum d'utilisateurs s'applique aux connexions suivantes, sans déconnecter personne.

## Erreurs

```json
{"type": "error", "request_id": 12, "error": {"code": "forbidden"}}
```

`request_id` vaut `null` quand l'erreur ne répond à aucune requête identifiable (trame illisible, limite par IP).

| `code` | Champs | Sens |
| --- | --- | --- |
| `unsupported_version` | `server_version` | version du client sous le minimum du serveur : c'est le client qu'il faut mettre à jour |
| `malformed_message` | | JSON invalide, champ absent, valeur inconnue ou hors bornes |
| `unsupported_request` | | type de requête que ce serveur ne connaît pas : le client est plus récent (F624) |
| `auth_required` | | message autre que `auth` avant l'authentification |
| `already_authenticated` | | `auth` reçu après `welcome` |
| `authentication_failed` | | signature ou clé publique invalide |
| `wrong_password` | | mot de passe faux |
| `password_required` | | serveur protégé, aucun mot de passe fourni (F66) ; ne compte pas dans la limite par IP |
| `nickname_taken` | | pseudo lié à une autre identité, sans tenir compte de la casse : à la première connexion d'une identité (F04), ou à `set_nickname`, sans fermer la session (F278) |
| `banned` | `expiry: BanExpiry` | identité bannie (F41) |
| `server_full` | | nombre maximum d'utilisateurs atteint |
| `too_many_attempts` | `retry_after_secs` | trop d'échecs depuis cette IP |
| `handshake_timeout` | | pas de réponse au défi dans les 10 s |
| `forbidden` | | action refusée par les droits, sur une cible que l'appelant voit : action dont l'appelant n'a pas le droit, ou qui vise plus haut que lui (canaux et catégories ; réglages des canaux ; `set_server_name`, `set_server_password` ; configuration ; rôles ; `kick`, `ban`, `unban` ; supprimer le message d'un autre ; couper, déplacer ou sortir un autre du vocal ; arrêter le partage ou éteindre la webcam d'un autre ; `clear_reaction`, `pin_message`, `unpin_message` sur un message qu'il lit ; `set_nickname` ou `remove_avatar` sur un autre ; `clear_tagline`, `remove_link`, sur lui-même aussi sans être admin) ; modifier le message d'un autre, admin compris ; se couper, se déplacer ou se sortir soi-même du vocal ; partage d'écran ou webcam refusé par le réglage du canal ; écrire, modifier, réagir, parler ou lancer sans la liste du canal ; requête qui nomme le chat du canal réservé où l'on est invité. Une cible invisible répond `not_found` |
| `not_found` | | canal, catégorie, message ou utilisateur inconnu, canal réservé pour un membre, message antérieur à l'accès en « depuis l'arrivée » ; message visé par une réponse, une réaction, une épingle ou un saut (`around`) quand il est inconnu ou illisible ; lien absent (`remove_link`), membre sans photo (`remove_avatar`) ; `kick` d'un membre hors ligne ou Invisible hors vocal |
| `invalid_state` | | action impossible dans l'état courant |
| `channel_would_open` | | sans être admin, ce changement montrerait un canal à des rôles qui ne le voient pas (F599) |
| `holds_hidden_channel` | | la catégorie à supprimer contient un canal que l'appelant ne voit pas (F599) |
| `channel_would_be_hidden` | | l'appelant ne verrait pas ce qu'il crée à cet endroit (F599) |
| `confirmation_required` | `impact` | rien n'est changé : ce que ferait la demande, à confirmer (« Changements à confirmer ») |
| `role_cycle` | | parent d'un rôle qui est ce rôle ou en descend (F592) |
| `invalid_admin_token` | | jeton faux ou déjà utilisé (F42) |
| `invalid_config` | `line` (null si inconnue), `message` | TOML refusé, avec la raison en clair |
| `config_conflict` | `revision` | l'état a changé depuis `base_revision` ; `revision` est la révision courante |
| `deletions_not_allowed` | | le plan supprime quelque chose et `deletions` vaut `refuse` |
| `config_too_large` | | la configuration courante dépasse la taille de `ConfigText`, même sans commentaires |
| `share_limit_reached` | | le canal porte déjà 3 partages d'écran (F118) |
| `webcam_limit_reached` | | le canal porte déjà son maximum de webcams, `webcams_per_channel` (F470) |
| `reaction_limit_reached` | | le message porte déjà 5 emojis différents (F209) |
| `pin_limit_reached` | | le canal porte déjà 50 messages épinglés (F217) |
| `files_not_allowed` | | le canal n'accepte pas de fichier de cet utilisateur (F236) |
| `file_too_large` | `max_bytes: <MaxFileSize>` | fichier au-dessus de la taille maximale (F234) |
| `storage_quota_reached` | `scope: <QuotaScope>` | quota total ou quota du membre atteint (F259) |
| `too_many_uploads` | | 10 envois déjà en attente pour cette session |
| `unknown_upload` | | envoi inconnu, d'une autre session, d'une autre cible, ou déjà effacé |
| `upload_incomplete` | | le fichier ou sa miniature n'est pas encore reçu en entier |
| `gif_library_disabled` | | la banque de GIF est désactivée (F252) |
| `not_a_gif` | | le fichier importé n'est pas un GIF (F251) |
| `total_quota_locked` | | le quota total est fixé par l'environnement du serveur : `set_storage_limits` ne peut pas le changer (F271) |
| `profile_part_disabled` | | la partie du profil visée est désactivée par le serveur (F312) |
| `avatar_too_large` | `max_bytes: <AvatarSize>` | photo de profil au-dessus de 256 Kio (F298) |
| `not_an_image` | | le fichier reçu n'est ni un PNG, ni un JPEG, ni un WebP (F298), ou, pour une image de fond, n'est pas l'image annoncée (F507) ; l'envoi est effacé |
| `direct_unavailable` | | message privé impossible avec ce membre : il a bloqué l'appelant, l'appelant l'a bloqué, il refuse les messages privés, ou il est banni (F336, F337, F339). Le code ne dit pas lequel |
| `conversation_read_only` | | message privé à deux dont l'autre membre est banni (F332) |
| `direct_messages_disabled` | | les messages privés sont désactivés par le serveur (F340) |
| `groups_disabled` | | les groupes sont désactivés par le serveur (F340) |
| `conversation_full` | | le groupe a déjà 10 participants (F318) |
| `conversation_limit_reached` | | un membre participerait à plus de 100 groupes (F318) |
| `block_limit_reached` | | 100 membres déjà bloqués (F335) |
| `server_photo_disabled` | | la photo du serveur est désactivée (F366) |
| `invalid_theme` | | les valeurs ne font pas un thème, ou nomment une image sans `background`, ou l'inverse (F507) ; le détail se lit chez l'admin, avant l'envoi |
| `background_too_large` | | image de fond de plus de 1 Mio, borne fixe connue des deux côtés (F502) |
| `internal` | | erreur interne du serveur (détails dans ses logs) |

Version 9 : `forbidden` vaut aussi pour gérer un groupe sans en être le gestionnaire ; supprimer le message d'un autre ou `clear_reaction` dans une conversation ; `set_server_photo`, `remove_server_photo` et la cible `server_photo` par un membre. `not_found` vaut aussi pour une conversation dont on n'est pas participant. `invalid_state` vaut aussi pour `open_direct` ou `block_user` sur soi-même, `leave_conversation` d'une conversation à deux, `remove_participant` de soi-même.

Version 13 : `forbidden` vaut aussi pour `set_server_theme`, `remove_server_theme` et la cible `theme_background` par un membre ; `not_found`, pour `remove_server_theme` sans thème.

Version 14 : aucun code de plus. `forbidden` vaut aussi pour `set_playback_enabled` et `get_playback_status` par un membre. Pour les autres demandes de « Musique et vidéos », voir « Lancement refusé avant l'`ack` » et « Refus » dans cette section ; l'échec d'un lancement n'est pas une erreur mais un `playback_failed`.

Version 15 : aucun code de plus. `forbidden` vaut aussi pour `move_playback_entry` hors de la liste `control`.

Version 16 : aucun code de plus. `forbidden` vaut aussi pour `fetch_offline_members` et `fetch_bans` sans le droit de les lire.

Version 17 : `role_cycle`, `channel_would_open`, `holds_hidden_channel`, `channel_would_be_hidden`, `confirmation_required`.

Version 18 : `unsupported_request`.

Pendant l'authentification, toute erreur est suivie de la fermeture de la connexion. Après, une erreur ne ferme pas la session.

### D'une version à l'autre (F622, F623)

Chaque côté connaît la version de l'autre, par `hello` et `auth`. Le plus récent n'envoie que ce que l'autre connaît. Ajouter un champ ne demande rien : l'autre côté l'ignore. C'est la première solution à chercher.

**Serveur plus récent que le programme**

- Il n'envoie pas à un programme plus ancien un message, une valeur, une borne ou une trame binaire que celui-ci ne connaît pas. Il se sert pour cela de la version lue dans `auth`, que le code ne retient pas encore après l'entrée (voir « Faire évoluer le protocole », « Version de l'autre côté »). Le tri se fera là où les demandes sont écrites : `Pending::ask` et `Streams::ask`, dans `crates/server/src/music`.
- Un message inconnu reçu malgré tout ne coupe rien, ni la connexion ni les morceaux en cours. S'il porte un `request_id`, le programme répond aussitôt `failed` avec `internal` : la demande échoue tout de suite, au lieu d'attendre 65 secondes. Un nouveau message qui attend une réponse porte donc toujours un `request_id`.
- Un nouveau message sur un morceau (`stream`) est ignoré sans réponse, et le serveur n'a aucun délai d'attente pour un morceau : rien ne doit en dépendre. Un morceau s'ouvre toujours par `open`, avec un champ de plus s'il le faut.

**Programme plus récent que le serveur**

- Le serveur lit strictement : un type ou une valeur qu'il ne connaît pas ferme la connexion, et coupe la musique.
- Une raison d'échec nouvelle part en `internal`. Une panne nouvelle de `status` part sous la panne connue la plus proche, choisie et écrite ici en l'ajoutant, jamais `youtube_refuses`, qui arrête les demandes. Un message nouveau ne part pas.
- Ce tri se fera à un seul endroit, `Connection::send` (`crates/music/src/link/connection.rs`), par où passent tous les messages texte, avec la version lue dans `hello`. Il n'existe pas encore : la version 18 est la plus ancienne acceptée, il n'y a rien à trier. Le premier ajout de valeur ou de message le crée, avec son test.

**Bloc de musique**

- Son en-tête n'a ni version ni place libre, et le serveur refuse tout octet de trop : il ne change pas dans une même version, même pour ajouter.
- Il peut changer sans rupture d'une version à l'autre : le format est celui de la plus basse des deux versions, `hello` et `auth`. Le programme écrit l'ancien format pour un serveur plus ancien, le serveur lit l'ancien format d'un programme plus ancien. Chaque côté garde un format tant que `OLDEST_PROTOCOL_VERSION` l'accepte.
- Une information sur un morceau passe de préférence par un champ de `opened` ou de `end`. Les bornes (50 trames, 1 000 octets, 20 ms) suivent la même règle que le format.

**Journal** : le programme dit une fois quel côté mettre à jour, puis réessaie seul, après 30 secondes puis de moins en moins souvent, jusqu'à 5 minutes. Il le redit après une connexion réussie, une coupure, ou si c'est l'autre côté qui est en retard. Le serveur écrit qu'un programme est trop ancien une fois par jour au plus, tant qu'aucun n'entre.

## Versions du protocole

- **18** : ajoute la compatibilité entre versions (F622, F623 ; « Compatibilité entre versions ») et lie la signature d'un membre au certificat du serveur (F625). Aucun message n'est ajouté ni retiré. Une requête illisible est refusée avec son `request_id`, et `unsupported_request` s'ajoute (F624) ; dans `set_storage_limits`, `set_video_limits` et `set_link_preview_settings`, un champ absent laisse le réglage tel quel. C'est aussi la version la plus ancienne acceptée : tout ce qui est en version 17 ou moins reçoit `unsupported_version`.
- **17** : remplace « membre ou admin » par des rôles : leur liste, leurs droits, qui les porte (F592 à F600 ; « Rôles »). Elle retire `set_role`, `role_changed` et le champ `role`.
- **16** : a ajouté pour les admins les membres hors ligne, avec la date de leur dernier passage, et les bannissements (F584, F586 ; « Membres hors ligne et bannissements »).
- **15** : a séparé la musique et les vidéos d'un canal vocal, chacune avec sa file de 200 éléments, annoncé les files par différences, retiré le volume commun et préparé la musique retenue, la note d'une playlist et les refus de YouTube (F514 à F564 ; « Musique et vidéos », « Programme de musique ») ; `history` nomme aussi les épinglés.
- **14** : a ajouté la musique et les vidéos YouTube dans un canal vocal (F514 à F549) et la connexion du programme de musique ; depuis, un message du chat dit son genre, texte ou note de lecture, et une piste vocale dit si elle porte un membre ou la musique.
- **13** : a ajouté le thème du serveur, avec son image de fond (F506 à F513 ; « Thème du serveur »).
- **12** : a ajouté de quoi recevoir plusieurs vidéos à la fois : liste des vues, rôle de chaque piste, version légère, webcams, spectateurs d'un partage et limites des vidéos (F456 à F487 ; « Partage d'écran », « Vidéos »). Elle a retiré `watch_share`, `unwatch_share`, `share_bitrate_changed` et `share_max_bitrate`.
- **11** : a ajouté la parole prioritaire d'un admin et son atténuation (F429 à F441 ; « Parole prioritaire »).
- **10** : a ajouté les aperçus de liens : l'aperçu porté par un message, son ajout et son retrait en direct, et leurs réglages (F381 à F428 ; « Aperçus de liens »).
- **9** : a ajouté les messages privés et les groupes, le blocage et le refus des messages privés, la recherche de membres, la photo du serveur et la désactivation de ces fonctions par le serveur (F315 à F378 ; « Messages privés », « Photo du serveur »).
- **8** : a ajouté le profil des membres : pseudo modifiable, statut et visibilité, accroche, liens, photo de profil, fiche, nombre de membres, et les plages de mention qui suivent les renommages (F277 à F314 ; « Profil », « Plages de mention »).
- **7** : a ajouté le seuil réglable de l'alerte de stockage et le quota total fixé par l'environnement (F267, F271 ; « Réglages des fichiers et du stockage », « Stockage et nettoyage »).
- **6** : a ajouté les fichiers, la banque de GIF et le stockage (F229 à F262 ; « Fichiers », « Banque de GIF », « Stockage et nettoyage »).
- **5** : a ajouté la mise en forme par canal, les réponses, l'historique autour d'un message, les réactions, les messages épinglés et la recherche (F190 à F224).

Le détail par tâche est dans « État d'implémentation ».

## État d'implémentation

La version 18 (V1.17) a sa règle de versions, sa lecture tolérante et sa signature des deux côtés (T283).

La version 17 (V1.16) sert les rôles et leurs droits sur le serveur (T267). `see_members` a son effet (T277).

La version 15 (V1.14) a ses types et ses messages (T237) ; ce qu'elle annonce sans le servir encore est au début de « Musique et vidéos ».

La version 14 (V1.14) a ses types et ses messages ; le droit de lancer de chaque canal, l'interrupteur et `playback_status` (T205, requêtes et fichier, migration `0026`), la file, le contrôle et l'horloge (T209), le lancement d'une vidéo et la vidéo refusée (T211), le programme de musique, la recherche et les playlists (T220) sont servis ; le reste suit la colonne « Servi par » de « Musique et vidéos ».

La version 13 (V1.13) est servie en entier : thème du serveur et image de fond (« Thème du serveur »).

La version 12 (V1.12) est servie pour ce qui existait déjà : partage annoncé, arrêté, changé par `update_share`, regardé par `set_video_views` (jusqu'à trois à la fois, pleins, légers ou en pause), `video_versions_wanted`, `video_views_served`, offre `screen` avec ses rôles, numéro de vue écrit sur les images et les sons, contrôle de la taille, du rythme et du débit de chaque version d'un partage ; et pour les webcams, `share_watchers`, le droit de webcam de chaque canal et `video_limits` (requêtes et fichier, migration `0024`). Le protocole de la version 11 (V1.10) est servi en entier par le serveur, atténuation de la parole prioritaire comprise (`priority_attenuation_percent`, migration `0023`) ; la version 10 (V1.9) l'est en entier, aperçus de liens compris (retrait, modification, réglages, `[link_previews]`, migrations `0021` et `0022`) ; celui de la version 9 (V1.8) est implémenté : messages privés et groupes, « écrit… » et accusés, blocage et refus, recherche de membres, membre banni, rétention, purge et stockage des messages privés, photo du serveur, `[direct_messages]` et `server_photo` (migrations `0017` à `0020`) ; profil des membres (pseudo, fiche, nombre de membres, statut et visibilité, accroche, liens, parties du profil, photo de profil et route `/avatars/`, migrations `0013`, `0015` et `0016`), plages de mention (migration `0014`) ; fichiers (transport HTTP, envois, pièces jointes, téléchargements), banque de GIF, stockage, nettoyages, rétention, quotas et alerte (migrations `0009` à `0012`) ; connexion, authentification et jeton admin, catégories et canaux, débit, historique (ancré, pages bornées en octets), accès, droit de partager et mise en forme par canal, chat, réponses, réactions, messages épinglés, recherche (index FTS5, migration `0008`), non-lus, mentions (hors du code) et réponses comptées à part, modération, débannissement et administration, modération vocale (coupure, déplacement, sortie, invité d'un canal réservé), état micro/casque de chacun, raisons des arrivées et départs du vocal, mentions `@pseudo` et `@tous` comptées à part, configuration en TOML, vocal (présence, relais WebRTC, renégociation, `speaking_changed`), partages d'écran (annonce, arrêts, spectateurs, limites, relais de la session `screen` et plafond de débit), cadence par session. `client-core` implémente tout, dont la session `screen` et la chaîne de partage (T27), et l'interface s'en sert (T31). En V1.3, `client-core` garde `self_voice` et les deux compteurs de mentions dans l'état connu (T34) ; il envoie l'état micro/casque choisi dans chaque `join_voice`, reconnexion comprise, et `set_self_voice` à chaque bascule en vocal, jusqu'à ce que l'état annoncé par le serveur soit celui choisi ; l'interface le montre par des icônes à côté de chaque participant (T38). `VoiceSession::join` (ligne de commande, test de charge) envoie toujours `"open"`. En V1.5, `client-core` envoie toutes les requêtes du protocole 5 et suit tous ses messages (T65 à T69) ; il n'a qu'une recherche en route à la fois, tous serveurs confondus, et tient ses demandes d'épinglés en file par connexion, parce que `search_results` et `pins` ne disent pas à quelle demande ils répondent. En V1.6, `client-core` envoie toutes les requêtes du protocole 6 et suit tous ses messages (T81, T83 à T85), et ses transferts de fichiers sont derrière sa feature `files` ; il envoie et lit aussi les champs du protocole 7 (`alert_percent`, `threshold`, `total_quota_source`) et montre `total_quota_locked` (T91). En V1.7, `client-core` envoie toutes les requêtes du protocole 8 et suit tous ses messages : pseudo et `welcome.nickname` (T105), texte affiché par les plages de mention (T107), statut dans `auth` et par `set_status`, absence automatique (T103, T109), page de profil avec accroche, liens et envoi de la photo (T110), fiche d'un membre avec `fetch_profile` et les retraits d'un admin (T111, T112), `member_count` (T112), photos téléchargées par `GET /avatars/…` et `avatar_changed` (T114). Le MCP, le bot et la ligne de commande passent par `client-core`, n'ajoutent aucun message, ne demandent que les ancres `latest` et `before`, envoient `reply_to` à `null` et n'envoient ni réaction, ni épingle, ni recherche ; ils ne transfèrent aucun fichier, photos comprises. Le MCP et le bot envoient `fetch_storage`, `plan_cleanup` et `apply_cleanup` (T86) ; le bot lit les noms des fichiers d'un message. En V1.7, le MCP et le bot s'annoncent `online` ; `list_users` du MCP envoie un `fetch_profile` par connecté visible ; le bot lit les messages par leurs plages avec les pseudos du moment ; la ligne de commande envoie `set_nickname` et choisit le statut de connexion, sans `invisible` (T113). En V1.8, `client-core` envoie toutes les requêtes du protocole 9 et suit tous ses messages : conversations, chat, non-lus et masquage (T125), groupes, choix des membres, « écrit… » et « Vu » (T127), blocage, refus, lecture seule et désactivation (T129), photo du serveur et purge des messages privés (T132), `direct_peers` pour « Amis en ligne » (T133). Le MCP et le bot lisent `direct_messages` et `server_photo_bytes` de `storage` et purgent par `direct_messages_older_than` ; ni eux ni la ligne de commande n'envoient de requête de conversation, et ils ignorent les messages et événements des conversations (T131).

Chaque requête, chaque message du serveur et chaque code d'erreur a un test d'intégration contre un vrai serveur (`crates/server/tests`, `crates/client-core`), avec trois exceptions : le serveur n'envoie jamais `ice_candidate` (il est ICE-lite et annonce son candidat dans le SDP), il n'envoie jamais `sdp_offer` dans la session `screen` (c'est toujours le client qui offre), et `internal` ne se produit que sur une panne de la base. La table message → test est dans les recettes V1.1, V1.2, V1.3, V1.5, V1.6, V1.7 et V1.8 de [ACCEPTANCE.md](ACCEPTANCE.md) (la V1.4 ne change pas le protocole). Pour les versions 6 et 7, ce qui n'a pas de test contre un vrai serveur est listé dans la recette V1.6 ; pour la version 8, dans la recette V1.7 ; pour la version 9, dans la recette V1.8.

Historique des versions :

- **V1.1, T7** : version 2, `HistoryMode` et `ChannelAudience`, `set_channel_history`, `set_channel_audience`, `view_refreshed`, `password_required`.
- **V1.1, T11** : `unban`, `default_bitrate_changed`, admins et bannissements par clé publique, dernier admin non rétrogradable, maximum d'utilisateurs relu à chaque connexion.
- **V1.1, T13** : `get_config`, `plan_config`, `apply_config`, leurs réponses (`config`, `config_plan`, `config_applied`) et leurs erreurs (`invalid_config`, `config_conflict`, `deletions_not_allowed`, `config_too_large`).
- **V1.2, T27** : pas de nouveau message ; constantes H.264 de la session `screen` déplacées dans `crates/protocol`.
- **V1.2, T25** : relais de la session `screen` (pas de nouveau message) : `sdp_offer`, `sdp_answer` et `ice_candidate` avec `session: "screen"` ne répondent plus systématiquement `invalid_state` (voir « Session `screen` »).
- **V1.2, T23** : version 3 ; types `MediaSession`, `ServerMute`, `SharePolicy`, `ShareSource`, `ShareAudio`, `ShareStopReason`, `VideoBitrate`, `MentionSet`, `ShareInfo` ; champs ajoutés à `ChannelKind` (`share`), `VoiceState` et `voice_joined` (`server_mute`), `ChatMessage` (`mentions`), `UnreadCount` (`mentions`), `ServerSnapshot` (`shares`, `share_max_bitrate`) ; champ `session` de la signalisation ; `server_mute`, `move_voice`, `remove_from_voice`, `set_channel_share`, `start_share`, `stop_share`, `watch_share`, `unwatch_share` ; `server_mute_changed`, `voice_moved`, `share_started`, `share_stopped`, `share_bitrate_changed` ; `share_limit_reached`.
- **V1.3, T34** : version 4 ; types `SelfVoice`, `VoiceJoinReason`, `VoiceLeaveReason` ; champs ajoutés à `join_voice` (`self_voice`), `voice_joined` (`self_voice`, `reason`), `voice_left` (`reason`), `VoiceState` (`self_voice`), `UnreadCount` (`everyone_mentions` ; `mentions` ne compte plus `@tous`) ; `set_self_voice`, `self_voice_changed`.
- **V1.5, T59** : version 5 ; tous les types et messages de « V1.5 — prévu (protocole 5) » sont dans `crates/protocol`. Le serveur sert l'historique ancré (`anchor`, `older`, `newer`, `reactions` toujours vide), les pages bornées par `MAX_PAGE_BYTES` et `set_channel_formatting` (avec le champ `formatting` du fichier) ; le reste répond `invalid_state` (voir « Ordre de livraison »). `client-core`, le bot, le MCP et la ligne de commande ne demandent que `latest` et `before`, et ignorent les nouveaux messages du serveur.
- **V1.5, T60** : le serveur sert les réponses (`send_message.reply_to`, `ChatMessage.reply` choisi pour chaque destinataire dans `message_created`, `message_edited` et `history`, texte cité compté dans la taille des pages), `UnreadCount.replies` et les mentions hors du code. `client-core`, le bot, le MCP et la ligne de commande n'envoient pas encore de réponse (`reply_to` toujours `null`).
- **V1.5, T62** : le serveur sert les réactions (`add_reaction`, `remove_reaction`, `clear_reaction`, `fetch_reactors`, `reaction_changed`, `reaction_cleared`, `reactors`, `reaction_limit_reached`, `history.reactions` compté dans la taille des pages) et les épinglés (`pin_message`, `unpin_message`, `fetch_pins`, `message_pinned`, `message_unpinned`, `pins`, `pin_limit_reached`, `ChatMessage.pin`), migration `0007`. `client-core`, le bot, le MCP et la ligne de commande n'envoient encore aucune de ces requêtes et ignorent ces messages.
- **V1.5, T64** : le serveur sert la recherche (`search_messages`, `search_results`, pages de 25 bornées par `MAX_PAGE_BYTES`), migration `0008` (index FTS5 des mots pliés, construit au démarrage pour les messages existants). Plus aucune requête ne répond `invalid_state` en attendant sa tâche. `client-core`, le bot, le MCP et la ligne de commande n'envoient pas encore de recherche et ignorent `search_results`.
- **V1.5, T65** : `client-core` demande les quatre ancres (`after` et `around` pour le saut, F214) et lit `older` et `newer` ; le bot, le MCP et la ligne de commande ne demandent toujours que `latest` et `before`.
- **V1.5, T66** : `client-core` envoie `add_reaction`, `remove_reaction`, `clear_reaction` et `fetch_reactors`, et suit `reaction_changed`, `reaction_cleared`, `reactors`, `reaction_limit_reached` et `history.reactions`.
- **V1.5, T67** : `client-core` envoie `pin_message`, `unpin_message` et `fetch_pins`, et suit `message_pinned`, `message_unpinned`, `pins` et `ChatMessage.pin` ; le bot, le MCP et la ligne de commande ignorent toujours les épinglés.
- **V1.5, T68** : `client-core` envoie `send_message.reply_to`, suit `ChatMessage.reply` (la ligne du message cité suit `message_edited` et `message_deleted` du message cité pour les messages chargés ; au rechargement, la variante envoyée par le serveur fait foi) et `UnreadCount.replies` ; le bot, le MCP et la ligne de commande envoient toujours `reply_to` à `null`.
- **V1.5, T69** : `client-core` envoie `search_messages` (une seule à la fois, `search_results` ne portant pas de numéro de demande) et suit `search_results` ; le bot, le MCP et la ligne de commande n'envoient toujours pas de recherche.
- **V1.5, T70** : la section « V1.5 — prévu (protocole 5) » est fondue dans le corps du document, sans changement de sens ; ses limites connues sont dans « Limites connues (V1.5) ».
- **V1.6, T77** : version 6 ; tous les types, messages et erreurs des fichiers, de la banque de GIF et du stockage sont dans `crates/protocol`. Le serveur rend `file_token`, `file_limits`, `gif_library` (`enabled`), `storage_alert` (`none`), `attachments` (toujours vide) et les champs de `ChannelInfo` à leur valeur par défaut ; toutes les requêtes nouvelles répondent `invalid_state`. À ce stade, les clients ignorent les nouveaux messages du serveur et n'envoient aucune requête nouvelle.
- **V1.6, T78** : transport HTTP, `begin_upload` (cible `channel`), `cancel_upload`, pièces jointes de `send_message` et `edit_message`, téléchargements, `set_channel_files` (avec le champ `files` du fichier), taille maximale par défaut (10 Mio, pas encore réglable), noms de fichiers dans la recherche, migration `0009`.
- **V1.6, T80** : `set_channel_retention`, `set_storage_limits`, quotas, `fetch_storage`, nettoyages, rétention, alerte, migration `0010`, champs `keep_files` et `keep_messages` des canaux et section `[storage]` du fichier.
- **V1.6, T82** : banque de GIF (`fetch_gifs`, `send_gif`, `import_gif`, `rename_gif`, `remove_gif`, `set_gif_library`, cible `gif_library` de `begin_upload`, routes `/gifs/`, `gif_library_bytes` de `storage`, clé `gif_library` de `[storage]`), migration `0011`. Plus aucune requête ne répond `invalid_state` en attendant sa tâche.
- **V1.6, T81, T83 à T86** : `client-core` envoie et suit tout le protocole 6 (T81 envois et téléchargements, T83 miniatures et visionneuse, T84 banque de GIF, T85 stockage) ; le MCP et le bot, le stockage et les nettoyages (T86).
- **V1.6, T88** : la section « V1.6 — prévu (protocole 6) » est fondue dans le corps du document ; corrections faites à cette occasion d'après le code (exemples en version 6, lecture de chaque requête d'une connexion, refus `429` et `431`, ordre des vérifications HTTP et de `send_message`, refus de l'invité par `begin_upload`, entrée d'un GIF annoncé `gif`, alerte recalculée après `set_storage_limits`, passe de rétention lancée avant l'`ack`) ; ses limites connues sont dans « Limites connues (V1.6) ».
- **V1.6, T89** (retours du 15/12/2026) : version 7 ; seuil d'alerte réglable (`alert_percent` de `set_storage_limits`, de `storage` et de `[storage]`, `threshold` de `StorageAlert`, migration `0012`), quota total fixé par l'environnement (`DISVOICE_TOTAL_QUOTA_MB`, `total_quota_source` de `storage`, erreur `total_quota_locked`).
- **V1.7, T101** : version 8 ; types `Status`, `Tagline`, `LinkSite`, `LinkHandle`, `AvatarId`, `AvatarSize`, `MemberCount`, `FeatureState`, `ProfileModeration`, `ProfileLink`, `ProfileFeatures`, `Profile`, `MentionSpan` ; champs ajoutés à `auth` (`status`), `welcome` (`nickname`), `OnlineUser` (`status`, `avatar`), `ChatMessage` (`author_avatar`, `mention_spans`), `Reply` (`mention_spans`), `ServerSnapshot` (`member_count`, `profile_features`), `storage` (`avatars_bytes`) ; cible `avatar` de `UploadTarget` ; requêtes `set_nickname`, `set_status`, `set_tagline`, `set_links`, `clear_tagline`, `remove_link`, `set_avatar`, `remove_avatar`, `fetch_profile` ; messages `nickname_changed`, `status_changed`, `profile_changed`, `profile_moderated`, `avatar_changed`, `profile`, `profile_features_changed`, `member_count_changed` ; erreurs `profile_part_disabled`, `avatar_too_large`, `not_an_image`. Le serveur rendait les valeurs par défaut et répondait `invalid_state` aux requêtes nouvelles, servies ensuite par T102 à T108.
- **V1.7, T102** : le serveur sert le pseudo (`set_nickname`, `nickname_changed`, `profile_moderated` pour un pseudo changé par un admin, `welcome.nickname`, `auth.nickname` ignoré pour une identité connue), `fetch_profile` et `profile` sans statut ni accroche, liens ou photo, `member_count` et `member_count_changed` ; migration `0013` (index `messages_by_author`).
- **V1.7, T104** : le serveur sert les plages de mention (`mention_spans` du message et du message cité, pseudo actuel joint à chaque lecture) ; migration `0014` (table `mention_spans`, plages des mentions déjà retenues).
- **V1.7, T106** : le serveur sert le statut et la visibilité (`auth.status`, `set_status`, `status_changed`, Invisible absent hors vocal et `online` en vocal), l'accroche et les liens (`set_tagline`, `set_links`, `clear_tagline`, `remove_link`, `profile_changed`, `profile_moderated`), la section `[profile]` et `profile_features_changed` ; migration `0015` (accroche, liens, parties du profil).
- **V1.7, T108** : le serveur sert la photo de profil (`begin_upload` de cible `avatar`, `set_avatar`, `remove_avatar`, `avatar_changed`, `profile_moderated` pour une photo retirée par un admin, `GET /avatars/<AvatarId>`, `avatar` de `users` et de `profile`, `author_avatar`, `avatars_bytes`) ; migration `0016` (photo des utilisateurs, cible des envois).
- **V1.7, T103, T105, T107, T109 à T114** : `client-core` envoie et suit tout le protocole 8 (T105 pseudo, T107 plages de mention, T103 et T109 statut, T110 page de profil, T111 et T112 fiche et nombre de membres, T114 photos) ; le MCP, le bot et la ligne de commande (T113).
- **V1.7, T115** : la section « V1.7 — prévu (protocole 8) » est fondue dans le corps du document (section « Profil », « Plages de mention ») ; corrections faites à cette occasion d'après le code ; ses limites connues sont dans « Limites connues (V1.7) ».
- **V1.8, T119** : version 9 ; tous les types, messages et erreurs de la version 9 sont dans `crates/protocol`, servis avec leurs valeurs par défaut (`photo` à `null`, `features` tout activé, `direct_peers` et `blocked` vides, `direct_policy` à `everyone`, `direct` à `available`, `direct_messages` et `server_photo_bytes` à zéro) ; le serveur répond `invalid_state` aux requêtes nouvelles, à `begin_upload` de cible `server_photo` et au nettoyage `direct_messages_older_than`, et n'envoie aucun des messages nouveaux.
- **V1.8, T120** : le serveur sert les messages privés à deux : `open_direct` (soi-même : `invalid_state` ; membre inconnu : `not_found`), `hide_conversation`, `fetch_conversations` et leurs réponses, `conversation_opened` avant le premier message ou le message qui fait réapparaître, le chat dans une conversation (droits, diffusion aux seuls participants qui l'ont dans leur liste, mentions, fichiers, GIF hors banque) et les non-lus des conversations dans `unread` ; une conversation n'apparaît dans aucun outil d'admin ; migration `0017` (`channels.place`, `conversations`, `conversation_members`).
- **V1.8, T122** : le serveur sert les groupes : `create_group` (demandeur dans la liste : `malformed_message` ; membre inconnu : `not_found` ; 100 groupes : `conversation_limit_reached`), `add_participant` (plancher au dernier message existant, 10 participants : `conversation_full`), `remove_participant`, `rename_conversation`, `leave_conversation` (gestionnaire suivant : le plus ancien participant non banni ; le dernier parti supprime le groupe, ses messages et ses fichiers) et `conversation_updated` ; `typing` relayé aux autres participants qui ont la conversation dans leur liste, un par conversation toutes les 3 s, rien d'écrit ; `read_receipt` et `seen` publiés par `mark_read`, retenus pour une session `invisible` hors vocal et publiés à son retour visible, à sa connexion visible ou à son entrée en vocal. Pas de migration : `0017` portait déjà les colonnes.
- **V1.8, T124** : le serveur sert le blocage, le refus des messages privés, la recherche de membres, le membre banni et `[direct_messages]` (`enabled`, `groups`) tels que décrits dans « Messages privés » : ordres de vérification de `open_direct`, `create_group` et `add_participant`, écriture refusée (`direct_unavailable`, `conversation_read_only`, `direct_messages_disabled`, `groups_disabled`), lecture et retrait permis en `read_only` et entre bloqués, `typing` et `read_receipt` coupés entre bloqués, `seen` à `null`, non-lus et masquage insensibles aux messages d'un bloqué, `state_changed` au bannissement et à la levée, `manager_changed` quand un gestionnaire est banni (sans retour à la levée) ou quand la levée rend un participant non banni à un groupe géré par un banni, `profile_changed` à chaque changement de `direct_policy`, `server_features_changed` à chaque changement de la section. Un `typing` répété moins de 3 s après le précédent reçoit `ack` avant toute vérification, même fonction désactivée. Migration `0018` (`blocks`, `users.direct_policy`, `settings.direct_messages` et `direct_groups`, `conversations.written` : un message y a déjà été envoyé, gardé même si ses messages disparaissent, F339).
- **V1.8, T126** : le serveur sert la rétention des conversations (`keep` de `[direct_messages]`, passe par lots de 100 avec une pause entre deux), `direct_messages` de `storage`, le nettoyage `direct_messages_older_than` et `direct_peers` du `welcome` et de `view_refreshed`. Migration `0019` (`settings.direct_keep`).
- **V1.8, T128** : le serveur sert la photo du serveur : cible `server_photo` de `begin_upload` (droits, désactivée, taille, envois en attente, quota total seul), `set_server_photo` et `remove_server_photo` dans l'ordre de vérification décrit, `server_photo_changed` à tous (la photo affichée, relue en base), `photo` du `welcome`, `server_photo` de `features` et du fichier (modification à chaud, `null` diffusé quand elle est désactivée, photo gardée), `server_photo_bytes` de `storage`, service par `GET /avatars/` avec le jeton, ancienne photo effacée du disque si rien d'autre ne tient son contenu ; aucun nettoyage ni aucune rétention n'y touche. Migration `0020` (`settings.server_photo`, `photo`, `photo_id`, `photo_size` ; cible `server_photo` de `uploads`).
- **V1.8, T125, T127, T129 à T133** : `client-core` envoie et suit tout le protocole 9 (T125 messages privés à deux, T127 groupes, « écrit… » et accusés, T129 blocage, refus et désactivation, T130 notifications sans changement de protocole, T132 photo du serveur et purge, T133 `direct_peers`) ; le MCP, le bot et la ligne de commande (T131).
- **V1.8, T134** : la section « V1.8 — prévu (protocole 9) » est fondue dans le corps du document (sections « Messages privés » et « Photo du serveur », types, droits, erreurs, configuration, stockage) ; ses limites connues sont dans « Limites connues (V1.8) ».
- **V1.8, T135** (passe de fixes, version toujours 9) : un groupe sans message n'existe que pour son créateur et apparaît aux autres à son premier message (« Groupe sans message ») ; le créateur qui le quitte le supprime ; `nobody` ferme aussi l'écriture des messages privés à deux déjà ouverts, sauf pour un admin, avec l'état `refused` de `ConversationState`, envoyé à chaud par `conversation_updated` (`state_changed`) ; `direct` d'une fiche ne tient plus compte d'un échange passé. Pas de migration.
- **V1.9, T141** : version 10 ; tous les types et messages des aperçus de liens sont dans `crates/protocol` (`LinkPreview` et ses types bornés, `ChatMessage.link_preview`, `link_preview_added`, `link_preview_removed`, `link_preview_moderated`, `link_preview_settings`, `remove_link_preview`, `get_link_preview_settings`, `set_link_preview_settings`, `ServerFeatures.link_previews`, `StorageReport.link_previews_bytes`), et `text::first_link` dans `crates/text`. Le serveur n'envoie aucun aperçu (`link_preview` à `null`, `link_previews` à `disabled`, `link_previews_bytes` à 0) et répond `invalid_state` aux trois requêtes ; `client-core`, le bot, le MCP et la ligne de commande ignorent les messages de la version 10.
- **V1.9, T146** : le serveur sert les aperçus dans le chat : chargement après l'envoi du message, `link_preview_added` aux seuls lecteurs, `link_preview` rempli partout où le message est rendu (jamais dans `Reply`), réutilisation 24 h, `GET /previews/<PreviewPictureId>` (droit de lire relu à chaque requête, `404` sinon, sans jeton compris), `link_previews_bytes` de `storage`, `features.link_previews` à `enabled`. Un aperçu qui ferait dépasser au message la taille d'une trame moins 1 Kio n'est pas écrit, ni joint. Migration `0021` (`link_previews`). Les trois requêtes répondent toujours `invalid_state` (T148).
- **V1.9, T148** : le serveur sert `remove_link_preview` (`not_found` pour un message que l'on ne lit pas, `forbidden` pour un membre sur l'aperçu d'un autre, `ack` sans effet quand il n'y a rien à retirer), `link_preview_removed` et `link_preview_moderated`, le suivi du premier lien à la modification d'un message, `get_link_preview_settings` et `set_link_preview_settings` (admins ; `malformed_message` pour un domaine refusé) et `link_preview_settings` aux admins après chaque changement, `features.link_previews` selon le réglage. Configuration : section `[link_previews]`. Migration `0022` (`settings.link_previews`, table `link_preview_domains`).
- **V1.10, T153** : version 11 ; `PriorityAttenuation`, `PriorityState`, `ServerSnapshot.priority_attenuation_percent`, `set_priority_speaker`, `set_priority_attenuation`, `priority_speaker_changed` et `priority_attenuation_changed` sont dans `crates/protocol`. Le serveur annonce toujours 70 et répond `invalid_state` aux deux requêtes, quel que soit le rôle (T154, T155) ; `client-core` range l'état reçu sans rien en montrer ; le bot, le MCP et la ligne de commande l'ignorent.
- **V1.10, T154** : le serveur sert `set_priority_speaker` et `priority_speaker_changed` tels que décrits dans « Parole prioritaire » : droit relu au registre avant et après le début, refus, fins de F441, état donné à l'arrivée. `set_priority_attenuation` répondait encore `invalid_state` et l'instantané annonçait toujours 70 (jusqu'à T155). Pas de migration : l'état n'est pas écrit en base.
- **V1.10, T155** : le serveur sert `set_priority_attenuation` (admins) et envoie `priority_attenuation_changed` à tous après chaque changement, par la requête, par le fichier ou par `apply_config` ; la valeur déjà réglée répond `ack` sans rien diffuser. `ServerSnapshot.priority_attenuation_percent` porte la valeur du serveur. Configuration : `priority_attenuation_percent` à la racine. Migration `0023` (`settings.priority_attenuation_percent`, 70 par défaut, les onze valeurs seulement).
- **V1.12, T166** : version 12 ; tous les types et messages de « Vidéos » sont dans `crates/protocol`, avec `set_video_views`, `OfferSession`, `WebcamInfo`, `ServerSnapshot.webcams`, `ServerSnapshot.video_limits` et `webcam_limit_reached`. `watch_share`, `unwatch_share`, `share_bitrate_changed` et `share_max_bitrate` sont retirés. Le serveur contrôle les rôles d'une offre `screen` et sert une seule vue pleine ; `update_share`, `start_webcam`, `stop_webcam` et `set_video_limits` répondent `invalid_state`, `webcams` est vide, les limites autres que `share_bitrate` valent leur défaut. `client-core` regarde toujours un seul partage, avec un `mark` neuf à chaque demande. Aucun comportement ne change, sauf une course : passer d'un partage à un autre qui s'arrête au même moment répond `ack` au lieu de `not_found`, et on ne regarde alors plus rien, au lieu de reprendre le précédent (jusqu'aux vues multiples, où il reste dans la liste). Le droit de webcam d'un canal (`webcam` de `ChannelKind`, `set_channel_webcam`) arrive avec T172. Pas de migration.
- **V1.12, T168 (a)** : le serveur sert plusieurs vues par spectateur, les versions pleine et légère et les vues en pause, `update_share`, `share_updated` et `video_versions_wanted`, une session `screen` de 27 lignes, et écrit le numéro de vue. Le son d'un partage n'est plus coupé par un trou dans l'image, et les pertes d'un spectateur n'obtiennent plus qu'une image clé toutes les 2 secondes. `client-core` regarde toujours un seul partage et envoie toujours la version pleine. Pas de migration.
- **V1.12, T168 (b)** : le serveur contrôle la taille, le rythme et le débit de chaque version d'un partage (« Contrôle des images ») ; une image clé sans SPS connu n'est plus relayée. La définition et le rythme valent leur défaut (1440p, 60 images par seconde) tant que `set_video_limits` n'est pas servi (T172). Aucun message ne change. Pas de migration.
- **V1.12, T170** : le serveur sert les webcams (`start_webcam`, `stop_webcam`, `webcam_started`, `webcam_stopped`, `webcams` de l'instantané, `webcam_limit_reached`), les relaie et les contrôle comme les partages, et envoie `share_watchers`. Le droit de webcam est « tout le monde » dans tous les canaux et les limites valent leur défaut (T172). Pas de migration.
- **V1.12, T171** : aucun message ne change. `client-core` envoie les deux versions d'un partage selon `video_versions_wanted`, change de source ou de qualité en direct après l'`ack` de `update_share` (mêmes pistes, sans nouvelle offre) et, quand la session `screen` du partageur se perd sans qu'il quitte le vocal, la rouvre par une nouvelle offre au lieu d'arrêter le partage : trois essais, puis `stop_share`.
- **V1.12, T172** : le serveur sert `set_channel_webcam` et `set_video_limits` (admins) ; `ChannelKind` porte `webcam`. Configuration : `webcam` par canal vocal, `share_max_definition`, `share_max_frame_rate`, `webcams_per_channel`, `webcam_max_definition` et `webcam_max_bitrate_kbps` à la racine, à côté de `share_max_bitrate_kbps`, que la requête règle maintenant aussi. Au premier démarrage, tous les réglages d'un fichier déjà rempli sont repris, ceux des versions précédentes compris ; un fichier refusé sur une base vide donne sa ligne. Le `welcome` est lu dans le même tour que les annonces. Migration `0024` (cinq colonnes de `settings` et `channels.webcam`, à leur défaut dans une base existante).
- **V1.12, T173** : aucun message ne change. `client-core` peut recevoir les 19 vues et vérifie le numéro de vue de chaque image et de chaque son. Son offre part juste après `set_video_views`, sans attendre l'`ack`.
- **V1.12, T186** : aucun message ne change. `client-core` envoie la webcam (`start_webcam` au clic sur « Partager », jamais avant ; `stop_webcam` quand elle s'éteint de son côté) en deux versions selon `video_versions_wanted`, à côté d'un partage sur la même session `screen`, et la reprend comme lui quand cette session se perd. Il suit `video_limits_changed` à l'image suivante, pour le partage et la webcam, et garde les webcams du canal et les spectateurs de chaque partage (`share_watchers`). Les vraies caméras sont branchées depuis T174, le lanceur depuis T176 et le changement pendant le partage depuis T178 ; les webcams dans l'appel (T179) restent à faire.
- **V1.12, T184** : le serveur envoie `video_views_served` et baisse les vidéos d'un spectateur dont la connexion est trop lente. Aucune requête ne change ; pas de migration.
- **V1.12, T175** : aucun message ne change. L'interface regarde plusieurs partages à la fois : `set_video_views` porte tous ceux du canal qu'elle regarde, la version et le son de chacun étant choisis par une seule règle (`client-core`, `video_plan`) d'après ce qui est affiché et à quelle taille. « Connexion lente » s'affiche sur chaque vidéo citée par `video_views_served`.
- **V1.12, T176** : aucun message ne change. Le lanceur (« Partager ») ouvre la source et la montre à soi seul : `start_share`, `start_webcam` et l'offre `screen` ne partent qu'au clic sur « Partager » de l'étape des réglages. Le client borne la qualité choisie par `video_limits` et grise l'onglet d'une vidéo que les droits du canal ne permettent pas ; le serveur les vérifie toujours, et lui seul compte les webcams du canal (`webcam_limit_reached`, dit dans la fenêtre principale). L'image envoyée d'une webcam n'est jamais en miroir.
- **V1.12, T178** : aucun message ne change. L'interface change la source, la qualité ou le son d'un partage en cours : `update_share` ne part qu'au clic sur « Partager », la nouvelle source remplace l'ancienne après l'`ack`. Si elle s'est arrêtée entre-temps, un second `update_share` annonce de nouveau l'ancienne, qui continue. `share_watchers` s'affiche sur l'en-tête du partage et sur sa ligne de la liste des canaux. L'image de son propre partage est prise sur place, rien n'est demandé au serveur.
- **V1.13, T197** : version 13 ; tous les types et messages de « Thème du serveur » sont dans `crates/protocol` : `ThemeId`, `ThemeValues`, `ServerTheme`, la cible `theme_background`, `ServerSnapshot.theme`, `server_theme_bytes` de `storage`, `set_server_theme`, `remove_server_theme`, `fetch_server_theme`, `server_theme`, `server_theme_changed`, `invalid_theme` et `background_too_large`. Le serveur répond `invalid_state` aux trois requêtes et à un `begin_upload` de cette cible, sans rien écrire ni annoncer. Pas de migration.
- **V1.13, T198** : le thème du serveur est servi : `set_server_theme`, `remove_server_theme`, `fetch_server_theme`, `server_theme_changed`, l'envoi `theme_background`, `GET /themes/<ThemeId>`, `theme` de l'état du serveur et `server_theme_bytes`. Migration `0025`.
- **V1.14, T204** : version 14 ; tous les types et messages de « Musique et vidéos » et de « Programme de musique » sont dans `crates/protocol`. `ChatMessage` et `Reply` portent `kind` (texte ou note de lecture), `voice_track` porte `source`, `ChannelKind` `playback`, `ServerSnapshot` `playbacks`, `ServerFeatures` `playback` et `music`. Le serveur répond `invalid_state` à toutes les demandes nouvelles, quel que soit le rôle, annonce le droit `everyone` partout, `playbacks` vide, `playback` et `music` à `disabled`, et n'a pas encore `/music`. Les clients n'affichent rien de neuf : une note se lit par son titre. Pas de migration.
- **V1.14, T205** : le serveur sert `set_channel_playback`, `set_playback_enabled` et `get_playback_status` (admins) ; `ChannelKind` porte le `playback` enregistré, `features.playback` suit l'interrupteur, `playback_status` part aux admins à chaque changement (`not_configured` ou `absent`). Configuration : `playback` par canal vocal, section `[playback]` (`enabled`, `companion_key`). `server_features_changed` est relu dans le tour des annonces : deux interrupteurs changés en même temps ne laissent plus les clients sur l'état le plus ancien. Migration `0026` (`channels.playback`, `settings.playback_enabled`, `settings.companion_key`, table `playback_notes`, pas encore lue ni écrite).
- **V1.14, T207** : le serveur sait écrire une note de lecture (`playback_notes`) et la sert partout où un message est lu, sans non-lu. Rien ne la déclenche encore : `start_playback` répond toujours `invalid_state`. Pas de migration.
- **V1.14, T209** : le serveur tient la file et l'horloge de chaque canal vocal, sert `control_playback`, `set_playback_volume`, `clear_playback_queue`, `stop_playback`, `watch_playback`, `unwatch_playback`, `report_playback` (`playing`) et `fetch_playback`, remplit `playbacks`, retire ce qui n'est plus permis et laisse la note d'un élément quand il joue vraiment. Rien ne se lance encore : `start_playback` répond `invalid_state` jusqu'à T211. Rien n'est écrit en base : un redémarrage vide les files. Pas de migration.
- **V1.14, T211** : le serveur sert `start_playback` pour une vidéo et pour celle d'un aperçu (« Regarder ensemble »), avec `playback_queued` et `playback_failed`, et `report_playback` `blocked` et `live`. Une musique, une playlist et `search_playback` répondent `music_not_installed`, ou `music_unavailable` si une clé est déclarée, jusqu'à T220. Raison de plus dans `PlaybackFailure` : `no_longer_allowed`. Pas de migration.
- **V1.14, T219** : le programme de musique existe (`crates/music`, binaire `disvoice-music`). Il prouve sa clé, envoie `status`, répond à `describe`, `search` et `list`, et attend après `refused` ou `replaced`. `open` répond `stream_failed` (`internal`) jusqu'à T221. Aucun message ne change.
- **V1.14, T220** : le serveur accepte le programme de musique sur `/music` : preuve de la clé, un seul programme, `features.music` et `playback_status` à chaque changement. `start_playback` sert la musique et les playlists, `search_playback` répond `playback_search_results`, et une vidéo a sa durée dès le lancement. `list` demande toujours 50 vidéos. Le son vient avec T222. Aucun message ne change, pas de migration.
- **V1.14, T221** : le programme de musique sert `open`, `read` et `close` : `opened`, trames en binaire, `end`, `stream_failed`. Les blocs peuvent arriver dans un autre ordre que les lectures : c'est l'index de départ du bloc qui compte. Un numéro encore ouvert et réutilisé ferme la connexion. Le serveur n'en ouvre aucun jusqu'à T222. Aucun message ne change.
- **V1.14, T228** : `stop_share` porte `reason` (`ShareEnd`), et `share_stopped` peut dire `source_closed` : la fenêtre partagée s'est fermée (F555). Pas de migration.
- **V1.14, T237** : version 15 ; tous ses types et messages, programme de musique compris, sont dans `crates/protocol`. `set_playback_volume` et le volume commun n'existent plus. Le serveur annonce la musique et les vidéos à part, mais les garde dans une seule file jusqu'à T234 : `clear_playback_queue` et `stop_playback` n'agissent que sur le genre demandé, et l'autre reste. `playback_queue_changed` ne porte que `replaced` et `added` ; `note` et `hold` valent `null`, `pins` est vide, `move_playback_entry` répond `invalid_state`. Une file tient 200 éléments, 25 par membre jusqu'à T245. Le serveur demande 50 vidéos au plus d'une playlist et n'accepte qu'un seul `listed`, avec `last`. Le client applique déjà les quatre changements d'une file et montre une seule lecture. Migration `0027` : `playback_notes` porte la note d'un élément ou d'une playlist, les notes existantes sont recopiées.
- **V1.14, T232** : `speaking_changed` ne part plus qu'aux présents du canal vocal ; le serveur retient qui parle et le dit à qui arrive et après `view_refreshed`. `history.pins` nomme les épinglés lisibles. Le client oublie qui parle dès qu'il quitte le canal ou perd la connexion, et ne montre le bouton des épinglés que s'il y en a. Aucun message ne change de forme, pas de migration.
- **V1.14, T234** : aucun message ne change. Le serveur garde deux files par canal, une pour la musique et une pour les vidéos, chacune avec son horloge, sa fin et son ordre de lancement : les deux jouent en même temps, et ce qui arrive à l'une ne change rien à l'autre. Il n'annonce que celle qui a changé.
- **V1.14, T245** : aucun message ne change. Le serveur envoie les quatre changements d'une file, et la file entière seulement à l'arrivée et sur `fetch_playback`. Un membre a 100 éléments par file, `move_playback_entry` est servi aux admins, et une playlist est lue jusqu'à 200 vidéos, en plusieurs `listed`. Le client renomme les éléments sur `nickname_changed`.
- **V1.14, T238** : aucun message ne change de forme. `CurrentPlayback.note` porte le numéro de la note. Une vidéo laisse la sienne dès son tour, corrigée par `message_edited` si elle est refusée ensuite ; une playlist n'en laisse qu'une. `playbacks` commence par le canal vocal du destinataire. Pas de migration.
- **V1.14, T240** : aucun message ne change. Le programme de musique tient l'attente après un refus de l'adresse : `address_refused` et `youtube_refuses` portent le temps qui reste vraiment, et la fin de l'attente est annoncée par un `status`. Le serveur ne retient pas encore la musique : c'est T235.
- **V1.14, T222** : le serveur demande les morceaux au programme (`open`, `read`, `close`) et envoie leur son dans la session `voice`, sur une piste annoncée par `voice_track` `"source": "music"`. Les blocs demandés ne comptent pas dans la limite de messages du programme ; un son non demandé ferme sa connexion. Une musique passe donc à `playing`, et finit quand son dernier son est parti. Aucun message ne change, pas de migration.
- **V1.14, T235** : le serveur retient la musique : `hold` dit `refused`, `lost` ou `ready`, et `playback_stopped` part après 10 minutes sans programme. Pendant l'attente de YouTube, lancer une musique ou une playlist et chercher répondent `youtube_refuses` sans demander au programme. Le chargement d'une musique dure 5 minutes 30 au plus. Le programme dit `unsupported_audio`, et non plus `not_playable`, d'une vidéo où il ne trouve aucun son. Aucun message ne change de forme, pas de migration.
- **V1.14, T224** : les clients jouent la musique de leur canal, avec 100 à 200 ms d'avance et à leur propre volume ; la ligne de commande la reçoit sans la compter parmi les locuteurs. Après un changement de canal, un client ignore la signalisation de la session `voice` quittée. Aucun message ne change.
- **V1.15, T255** : aucun message ne change. Le serveur écrit la date du dernier passage de chaque membre.
- **V1.15, T257** : version 16 ; `fetch_offline_members`, `fetch_bans`, `offline_members`, `bans` et `members_changed` sont servis. Pas de migration.
- **V1.15, T262** : l'onglet « Membres » du client demande ces listes, et les relit à chaque `members_changed`. Aucun message ne change.
- **V1.16, T267** : version 17 ; les messages de « Rôles », `standing` à la place de `role`, `author_role`, `ServerSnapshot.roles`, `filter` de `fetch_offline_members` et `role_cycle`. `set_role` et `role_changed` sont retirés. Migration `0029` (rôles, droits, porteurs ; `admin_keys` y est recopiée).
- **V1.16, T269** : toujours version 17 ; les messages de « Réglages des canaux », `can` et `own_settings` des canaux, les trois refus de F599 et la limite de 128 Kio de l'état complet. `set_channel_bitrate`, `set_channel_history`, `set_channel_audience`, `set_channel_share`, `set_channel_webcam`, `set_channel_playback`, `set_channel_formatting`, `set_channel_files`, `set_channel_retention`, `default_bitrate_changed` et `default_bitrate` sont retirés. Configuration version 3. Migration `0030` : tous les canaux suivent le serveur, qui prend les valeurs de départ ; `write`, `react` et `speak` ne sont pas encore appliqués.
- **V1.16, T271** : toujours version 17 ; `confirmation_required` et `confirmed` sur les sept demandes de « Changements à confirmer », `explain_access` et `access_explained`, `filter` de `fetch_offline_members` par rôle. Pas de migration.
- **V1.16, T274** : le client demande d'abord pour les sept demandes, dans une même fenêtre, affiche `access_explained` et le redemande à chaque changement, et lit par rôle les porteurs hors ligne. Aucun message ne change.
- **V1.16, T275** : toujours version 17 ; `write`, `react` et `speak` sont appliqués, et un droit perdu a effet tout de suite (F605, F607). Type `SpeechRight` ; champ `speech` de `VoiceState` et de `voice_joined` ; `speech_right_changed`. Pas de migration.
- **V1.16, T277** : toujours version 17 ; `see_members` est appliqué (F602, F603) : « Ce qu'apprend un visiteur ». `member_count` de `ServerSnapshot` peut valoir `null`. Pas de migration.
- **V1.16, T279** : toujours version 17 ; `expose` dans `ChangeAction` ; blocs `[[roles]]` obligatoires dans le TOML de configuration (F618). Pas de migration.

Limites connues de la V1 :

- Un nouveau `ban` remplace le précédent.

Précisions de comportement (T2a) :

- **Non-lus** : ses propres messages ne comptent jamais ; `mark_read` vers un message plus ancien que le dernier lu est sans effet ; un message d'un autre canal donne `not_found`.
- **`kick`** : vise un utilisateur connecté et visible de l'appelant ; hors ligne ou Invisible hors vocal, `not_found`.
- **`kick` et `ban` de soi-même** : `invalid_state`.
- **`ban`** : une identité connue hors ligne peut être bannie ; un nouveau `ban` remplace le précédent.
- **`grant_role` et `revoke_role` sur un utilisateur hors ligne** : `member_roles_changed` part à tous, `members_changed` à qui lit les membres hors ligne ; il reçoit ses droits dans `welcome`.

## Limites connues (V1.1)

Tous les changements de la V1.1 sont faits et décrits plus haut.

V1.2 :

- Un invité qui quitte le canal réservé reçoit `layout_changed` sans ce canal (et non `view_refreshed`) : c'est le même message qu'un membre dont le canal devient réservé, et il n'y a rien à rattraper.
- L'invité reçoit `view_refreshed` après `voice_moved` (et non avant) : l'invitation n'est posée que par un déplacement réussi.
- L'état de coupure d'un utilisateur n'est connu des clients que lorsqu'il est en vocal (`voice_states`, `voice_joined`) ou au moment où il change (`server_mute_changed`) : un client qui se connecte ne sait pas qu'un utilisateur hors vocal est coupé, jusqu'à ce qu'il rejoigne un canal.

- Un admin reçoit les événements de tous les canaux : le bot ne lit qu'un canal parce qu'il jette lui-même le reste, pas parce que le serveur le lui cache.
- Le MCP et le bot sont des sessions ordinaires : chacun compte dans le nombre maximum d'utilisateurs et apparaît dans la liste des connectés.
- Chaque message du bot affiche « modifié », puisqu'il est édité au fil de la réponse.

## V1.2 — reste à livrer

Tout le protocole de la V1.2 est livré : serveur, `client-core` (session `screen`, T27), captures et codecs de macOS et Windows (T29, T30) et interface (T31). Il ne reste que les essais à la main de [v1.2/manual-tests.md](v1.2/manual-tests.md).

Le push-to-talk (F99–F103), le lien d'invitation (F104–F107), la réduction de bruit (F126–F128) et l'autocomplétion (F113) ne changent rien au protocole : le lien est fabriqué par le client avec l'adresse et l'empreinte qu'il connaît.

Points tranchés par le prototype de relais (T19, voir « V1.2 — mesures des prototypes » de [v1.2/decisions.md](v1.2/decisions.md)) :

- Pistes de réception proposées par le client, dont le serveur change la source sans renégocier : confirmé (aussi avec des horloges RTP différentes par partageur). Le repli `share_track` est inutile et n'existe pas.
- Mode de str0m pour la vidéo : par trames, comme l'audio.
- Tampon de renvoi vidéo : 1 000 paquets par piste (valeur par défaut de str0m).

## Limites connues (V1.5)

- **Ordre des `reaction_changed`** (T62) : chaque `count` est exact au moment de son écriture, mais deux réactions au même emoji traitées presque en même temps par deux sessions peuvent être diffusées dans l'ordre inverse de leur écriture ; un lecteur peut alors afficher l'avant-dernier nombre jusqu'au rechargement de l'historique ou au changement suivant. Même cas que deux `message_edited` rapprochés.
- **Message supprimé pendant une diffusion de réaction ou d'épingle** (T62) : un `delete_message` traité entre l'écriture d'une réaction (ou d'une épingle) et sa diffusion peut faire arriver `message_deleted` avant `reaction_changed` (ou `message_pinned`). Seuls des lecteurs du message le reçoivent ; le client ignore un événement sur un message qu'il ne connaît plus.
- **Message cité supprimé pendant une diffusion** (T60) : un `delete_message` du message cité, traité entre la lecture en base d'une réponse (envoi ou modification) et sa diffusion, peut faire arriver `message_deleted` avant un `message_created` ou un `message_edited` qui porte encore le texte cité (`available`). Seuls des lecteurs qui pouvaient lire le message cité le reçoivent ; le texte disparaît au rechargement (`unavailable`).
- **Réponses comptées à la connexion** (T60, T68) : le client ne sait pas lesquelles des réponses comptées dans `welcome` visaient un message supprimé ensuite ; sa pastille peut rester trop haute jusqu'à ce qu'il lise le canal ou se reconnecte.
- **`pins` et `search_results` sans numéro de demande** (T67, T69) : une page ne dit pas à quelle demande elle répond (seulement son canal pour `pins`). Le client n'a donc qu'une recherche en route à la fois et tient ses demandes d'épinglés en file ; une page mal rattachée peut être montrée un instant avant d'être redemandée. Un identifiant de demande lèverait la contrainte : changement de protocole, non fait.
- **Durée de la recherche** (T57, T64) : la recherche tourne sur le fil unique de la base. Un mot très fréquent qui n'existe que dans des canaux que le demandeur ne lit pas est le pire cas : toutes ses correspondances sont lues puis écartées par les droits (environ 23 ms par page sur un million de messages, contre 2 à 3 ms pour un mot rare, aller-retour compris ; mesures de T70). Ce temps de réponse laisse deviner qu'un mot est très employé dans des canaux illisibles, sans rien dire de leurs messages.

## Limites connues (V1.6)

- **Plan de nettoyage périmé** (T80) : `apply_cleanup` ne porte pas le compte attendu. Ce qui arrive entre `cleanup_plan` et `apply_cleanup` part aussi ; l'admin ne l'apprend que par `cleanup_applied`.
- **Pages de la banque de GIF** (T82) : un GIF dont le compte d'envois monte entre deux pages peut être sauté. Le curseur n'est pas chiffré : il laisse lire un compte d'envois, jamais un `FileId`.
- **Banque désactivée** (T82) : `fetch_gifs` est refusé à tous, admins compris, et `/gifs/` répond `404` : un admin ne peut ni lister ni voir ce qu'il retirerait (à trancher par Bastien, [v1.6/decisions.md](v1.6/decisions.md)).
- **Jeton refusé = tentative ratée** (T78) : au 6ᵉ jeton refusé en une minute, l'adresse est bloquée 60 s, WebSocket compris. Un client doit arrêter ses transferts dès que sa session tombe.
- **Dimensions et format d'une image** : annoncés par le client qui envoie, jamais vérifiés par le serveur, qui ne décode rien de ce qui arrive par le protocole (seuls les GIF du dossier de dépôt, F274, ont leur première image décodée).

## Limites connues (V1.7)

- **Pseudo en retard** (T102) : un `message_created` ou une page lus en base juste avant un renommage peuvent arriver après `nickname_changed`, avec l'ancien pseudo. Le client affiche le pseudo qu'il tient par `user_id`.
- **Personne citée renommée** (T277) : un visiteur n'est pas prévenu du nouveau pseudo de qui est seulement mentionné, a réagi ou a demandé une lecture ; il le lit à la page suivante. Les identifiants se suivent, et un pseudo déjà pris est refusé : un visiteur peut en déduire qu'un membre existe, jamais lequel est là.
- **Ce qui trahit un Invisible** (S12) : ses actions restent visibles comme celles d'un membre hors ligne (messages, réactions, pseudo, accroche, liens, photo) ; il compte dans le nombre maximum d'utilisateurs, donc un serveur « plein » peut trahir une présence cachée ; sa toute première connexion fait monter `member_count` sans que personne n'apparaisse.
- **Nombre de messages d'une fiche** (T102) : `message_count` compte tous les messages du membre, canaux réservés et messages sous le plancher du demandeur compris ; un membre peut y lire l'activité d'un admin dans un canal qu'il ne voit pas (à valider par Bastien, X4).
- **Mentions d'avant la V1.7** (T104) : si deux mentionnés d'un même message ont échangé leurs pseudos depuis, la plage va à celui qui porte le pseudo au moment de la migration ; une mention perd sa plage, donc sa mise en évidence, quand un pseudo plus long qui commence pareil existait à la migration (à valider par Bastien, X5).
- **Recherche et pseudos** (T107) : la recherche porte sur le texte écrit, le client surligne dans le texte affiché ; un message trouvé par un ancien pseudo n'a pas de mot surligné.
- **Photo non décodée** (T108) : le serveur ne lit que la signature des douze premiers octets ; le format et les dimensions annoncés ne sont pas vérifiés, et un fichier qui commence comme une image peut ne pas en être une. Le client vérifie l'en-tête et borne le décodage.
- **Photos désactivées** (T108) : `GET /avatars/…` répond `404` à tous, admins compris, alors que les identifiants restent donnés ; un admin ne voit pas la photo qu'il retire.
- **Pseudo et caractères trompeurs** (T101) : l'accroche refuse les séparateurs de ligne et les contrôles bidirectionnels, le pseudo les accepte toujours.

## Limites connues (V1.8)

- **Fin d'un bannissement temporaire** : aucun message ne l'annonce ; une conversation `read_only` ne redevient `open` chez un client connecté qu'à son prochain `fetch_conversations` ou `open_direct`.
- **Ce qui laisse deviner un blocage** : le bloqué ne reçoit plus « écrit… » ni accusé de lecture du bloqueur ; `direct_unavailable` répond aussi pour un refus des messages privés, mais une fiche qui affiche `available` suivie d'un refus d'écrire le laisse deviner.
- **`direct_peers`** : borné à 200 et tenu par le client entre deux connexions (il compte les `message_created` et `message_deleted` qu'il reçoit) ; une purge par la rétention ne le corrige qu'à la reconnexion.
- **Identifiants** : les conversations prennent leur `ChannelId` dans la suite des canaux ; un membre qui crée un canal ou une conversation peut en déduire combien de lieux ont été créés entre-temps, sans rien savoir d'eux.
- **Membre bloqué** : un « Vu » déjà affiché chez lui disparaît à sa reconnexion (`seen` à `null`).
- **Admin bloqué** : un admin passe le refus des messages privés ; un `direct_unavailable` reçu d'un membre non banni ne peut donc venir que d'un blocage, et il le déduit.
- **Déblocage** : les messages envoyés par le débloqué pendant le blocage, au-dessus de la dernière lecture, redeviennent non lus.
- **Non-lus au-delà de 100 conversations** : les conversations non lues plus anciennes ne sont connues du client qu'en chargeant leurs pages.
- **Téléchargement commencé** : un `GET /files/` déjà parti quand son participant est retiré ou quitte le groupe va à son terme ; le droit est relu à chaque requête, pas pendant l'envoi (comme pour un canal).
- **Accusé et sortie du vocal** : la publication d'une lecture relit la visibilité de la session juste avant d'écrire. Les requêtes d'une session passant l'une après l'autre, seule une sortie du vocal provoquée par un tiers (déplacement, expulsion, coupure) entre les deux peut laisser partir l'accusé d'une session `invisible`.
