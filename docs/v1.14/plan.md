# Disvoice V1.14 — Plan des livraisons publiées

Partie V1.14 de [PLAN.md](../PLAN.md) pour la `0.14.0-beta.1`, la `0.14.0-beta.2` et la `0.14.0-beta.3`, publiées ; tâches T202 à T251 : [history.md](../v1.14/history.md). Sortie du plan le 29/12/2026, textes d'origine.

## État au 29/12/2026

**V1.14 : les deux livraisons sont publiées** (`/goal` du 28/12/2026) (session `/goal` du 24/12/2026, T164 à T227). V1.12 et V1.13 finies : tags `v0.12.0-beta.1` et `v0.13.0-beta.1` posés et publiés le 25/12/2026 ; `v0.13.0-beta.2` posé le 26/12/2026 sur `b1316066`, CI verte partout, macOS compris (run 51865649078), publication : run 51868277264.

- **T202** (prototype du lecteur) : bon sous macOS et sous Windows (T202.1 fait par Bastien le 26/12/2026), mesures dans [v1.14/decisions.md](../v1.14/decisions.md).
- **T203** (prototype `yt-dlp`) : fini le 28/12/2026. Sur le NAS, 96,5 % de réussites, mais des temps au-dessus des seuils, acceptés par Bastien. Pas de moteur JavaScript ; Deno en secours est une piste pour plus tard. Mesures et décision dans [v1.14/decisions.md](../v1.14/decisions.md).
- **Faites** : T204, protocole 14 (étape 116) ; T205, droits et configuration du serveur, et T206, état et règles du client (étape 117) ; T207, messages de lecture au serveur, et T208, lecteur macOS et page (étape 118) ; T209, file et horloge du serveur (étape 119) ; T210, lecteur Windows (étape 119) ; T211, lancement par un lien, et T212, commandes et bandeau (étape 120) ; T213, lecteur dans l'appel, et T214, messages, aperçu et réglages (étape 121) ; T215, fenêtre à part et plein écran, et T216, confidentialité, outils et documentation (étape 122) ; T217, recette des vidéos (étape 123) ; T219, programme de musique, connexion et recherche (étape 124) ; T220, session du programme et recherche au serveur (étape 125) ; T221, son et cache du programme (étape 125) ; T223, mises à jour de `yt-dlp` (étape 126) ; T225, `!play`, résultats et états du client (étape 127) ; T226, image, publication et documentation (étape 128).
- **Hors plan** : tests fiables sous charge, et T228, trois corrections du partage, faits le 26/12/2026.
- **Première livraison, les vidéos** : codée et recettée, version `0.14.0-beta.1`. Recette, choix et limites : [v1.14/acceptance.md](../v1.14/acceptance.md). Tag `v0.14.0-beta.1` posé le 26/12/2026 sur `2e3e4393`, publié (run 51989623948) : client macOS, client Windows, image du serveur. L'image de musique n'est pas publiée, comme prévu (X58).
- **Faites pour la `0.14.0-beta.2`**, au 29/12/2026 : étapes 129 à 132 (T237, T230, T234, T244, T245, T232, T238, T240), T231 et T222 (étape 133, mesures de T218 tenues), T241 et T235 (étape 134), T229 et T224 (étape 135), T236 et T233 (étape 136, sélection sur plusieurs messages tenue), T242 et T239 (étape 137), T243 (étape 138), T227 (étape 139). Détail : [v1.14/history.md](../v1.14/history.md).
- **Pour reprendre** : la `0.14.0-beta.2`, musique YouTube, corrections et interface ([feuille de route](../ROADMAP.md)). Choix de Bastien : D1 à D32 de [v1.14/decisions.md](../v1.14/decisions.md), [maquettes](../v1.14/mockups.html). Partie technique préparée le 28/12/2026 par quatre sous-agents, vérifiée et tranchée ; choix X77 à X91 acceptés, sauf X80 et X87, annulés. **Musique et vidéo sont séparées depuis le 28/12/2026 (D31)** : le code de la `0.14.0-beta.1` les met encore dans une seule file. **Toutes les tâches sont faites et la version est publiée.** Tag `v0.14.0-beta.2` posé le 29/12/2026 sur `16d861f8`, après confirmation de Bastien (run 52522941716, entièrement vert) : images du serveur et de la musique sur Docker Hub (amd64 et arm64), client Windows et `.dmg` macOS sur GitHub. Reste : les essais à la main, les plus importants d'abord ([essais](../v1.14/manual-tests.md)), et les choix X92 à X145 à valider ([recette](../v1.14/acceptance.md#choix-de-la-0140-beta2-à-valider)).
- **Dernier état vérifié** : `main` à `415a609e` (T227) : 6 584 réussis, 0 échec, 5 ignorés, sur ce Mac. Dernière CI entièrement verte : `415a609e` (runs 52504307684 et 52504307659) ; les jobs macOS manquent parfois de machine chez GitHub, les relancer suffit.
- **Script de vérification** de l'orchestrateur (hors git) : tests lancés par `cargo-nextest`, comme la CI, sans nouvel essai ; le délai de la chaîne vocale est mesuré seul, car il dépasse son seuil quand la machine est chargée. `the_music_takes_nothing_from_the_voice` a été rouge une fois, à 152 de charge (musique perdue, aucune voix) ; 5 sur 5 ensuite, machine libérée.
- **Écart** : T225 (`e8c1f391`) a été poussée avec un test rouge, `software_delay_of_the_voice_chain_stays_under_80_ms` (86,3 ms, machine chargée). Rejoué au calme : 10 réussites sur 10, entre 66,7 et 68,5 ms.
- **Défaut du vocal à corriger, plus ancien que la V1.14** : après environ 90 arrivées dans un canal, ceux qui y sont restés n'entendent plus les nouveaux venus (trouvé par T222, [historique](../v1.14/history.md)). Hors du plan de la `0.14.0-beta.2` : à placer par Bastien.
- **À signaler** : la liste d'`unsafe` permis dans `CLAUDE.md` ne cite ni la veille (T187) ni la barre de titre des fenêtres (T191).

**Suite** : la [`0.14.0-beta.3`](#0140-beta3--refus-de-youtube-et-retours-dessais), publiée le 29/12/2026.

## V1.14

« Musique et vidéos YouTube ». Exigences F514 à F567 de [v1.14/requirements.md](../v1.14/requirements.md) ; F118, F381, F385, F400, F427, F434, F435, F465, F467 et F489 étendues ; pour la `0.14.0-beta.2`, F126, F134, F136, F171, F181, F185, F218, F306, F440 et F481 modifiées ; pour la `0.14.0-beta.3`, F351, F354 et F526. Choix fonctionnels arrêtés : `docs/v1.14/spec.md`, qui fait foi. Choix techniques, limites et choix à valider : [v1.14/decisions.md](../v1.14/decisions.md). Commence quand la V1.13 est finie. Deux livraisons, chacune avec sa version : `0.14.0-beta.1` (vidéos par lien), puis `0.14.0-beta.2` (musique, recherche, playlists) ; la `0.14.0-beta.3` corrige après les premiers essais.

F531 (rien vers YouTube sans accord), F533 (jamais de lecture cachée) et F548 (la voix n'y perd rien) sont exigées avec leurs tests.

**Consigne de Bastien (24/12/2026)** : prototype du lecteur d'abord ; un cas fonctionnel non prévu se tranche au plus logique, se note dans `docs/v1.14/decisions.md` et se signale à la fin ; un problème technique critique arrête la tâche et se demande. **Rester simple** : le but est de regarder une vidéo ensemble ; entre deux façons de faire, prendre la plus simple.

**Arrêts prévus**, qui demandent Bastien : les deux de la première livraison (T202, et T203 sur le NAS) sont levés. Restent :

- T222, si une mesure de T218 échoue malgré son repli : la voix passe avant la musique ;
- T233, si la sélection sur plusieurs messages ne tient pas (D17) ; les autres tâches continuent ;
- T227 : levé le 29/12/2026, Docker Hub confirmé par Bastien ;
- T241, si la vidéo clignote quand la barre du plein écran disparaît (D18) ; les autres tâches continuent, barre laissée visible ;
- T251 : levé le 29/12/2026, tag `v0.14.0-beta.3` accepté par Bastien.

### Architecture V1.14

Un crate et un binaire de plus, `crates/music`. Aucun port de plus.

- **Serveur, lecture** : `playback/` (nouveau) : `model.rs` (file, contrôle), `clock.rs` et `reports.rs` (durée, blocage) purs ; `task.rs`, tâche propriétaire de tous les canaux, avec une musique et une vidéo séparées par canal (D31, T234), prévenue par `VoiceEvent::Seated | Left`, où `Seated` gagne le canal ; `start.rs`, résolution d'un lien hors de la tâche, par `Outbound` et l'oEmbed ; `notes.rs`. `rights/playback.rs`, seul point de contrôle.
- **Serveur, musique** : `music/` (nouveau) : session du programme sur `/music`, demandes en cours, état. `voice/music.rs` (nouveau) : avance de 10 s et cadence, partie pure à horloge injectée ; `TrackSource` dans `tracks.rs`.
- **Base**, migration `0026` : `channels.playback`, `playback_enabled`, `companion_key`, table `playback_notes`. Migration `0027` (T237) : `playback_notes` refaite.
- **Client, modèle** (`client-core`) : `state/playback.rs` ; `app/playback/` (purs : position, volume, contrôle, disposition, rattrapage) ; `app/composer/command.rs` (pur) ; `player/` (nouveau) : traits du lecteur, faux lecteur, messages de la page validés ; `video_plan` et `covered()` étendus ; `audio/music.rs` : voie stéréo à part des trois partages.
- **Client, système** (`crates/platform`) : `player/macos` et `player/windows`, page locale partagée. La liste des usages permis d'`unsafe` de `CLAUDE.md` gagne le lecteur et le réglage du rendu Windows, dans le même changement.
- **Client, interface** : `views/playback.rs` (tuile, bandeau), `views/queue.rs`, `views/player.rs` (place du lecteur), `views/watch_notice.rs` (accord), `views/admin_playback.rs`.
- **`crates/music`** : connexion, exécution bornée de `yt-dlp` derrière un trait `Extractor`, démultiplexeur WebM, cache, mise à jour. Dépend de `protocol`, jamais de `server`.

### Protocole 14

Écrit en entier par T204, musique comprise. Ce que la `0.14.0-beta.2` y change est dans « Protocole 15 ».

- **Types** : `VideoId` (11 caractères `A-Za-z0-9_-`), `PlaylistId`, lecture d'un lien YouTube (partagée par le client et le serveur), `PlaybackEntryId`, `PlaybackMedia` (`music`, `video`), `PlaybackPolicy` (`everyone`, `admins`, `nobody`), `PlaybackSpeed` (quatre valeurs), `PlaybackVolume` (0 à 100), horloge `waiting { position_ms } | loading | paused { position_ms } | playing { position_ms, speed }`, `TrackSource` (`member`, `music`), `opus_duration` (durée d'une trame d'après son premier octet).
- **Client → serveur**, sous `ClientMessage::Playback(PlaybackRequest)` :
  - `start_playback { text_channel_id, media, target }`, où `target` est une vidéo, une playlist ou l'identifiant du message d'un aperçu ; le canal vocal est celui de la session ;
  - `search_playback { text }` ;
  - `control_playback { entry_id, action }` : `pause`, `resume`, `seek { position_ms }`, `skip`, `remove`, `set_speed` ;
  - `set_playback_volume { channel_id, volume }`, `clear_playback_queue { channel_id }` et `stop_playback { channel_id }` ;
  - `watch_playback` et `unwatch_playback { entry_id }` : mon lecteur est affiché, ou retiré ;
  - `report_playback { entry_id, report }` : `playing { duration_ms }`, `blocked` ou `live` ;
  - `fetch_playback { channel_id }` : état et file, pour un présent (reprise après une coupure, position fraîche) ou un admin ;
  - `set_channel_playback { channel_id, policy }`, `set_playback_enabled { enabled }` et `get_playback_status` (admin).
- **Serveur → client**, sous `ServerMessage::Playback(PlaybackEvent)`. Accusé immédiat, résultat par événement :

| Événement | Champs | À qui |
| --- | --- | --- |
| `playback_changed` | `channel_id`, `current` : `{ entry_id, media, video_id, title, requester, duration_ms, clock }` (durée `null` si inconnue), ou `null` quand plus rien ne joue | ceux qui voient le canal vocal |
| `playback_queue_changed` | `channel_id`, `volume`, `entries` : les mêmes sans `clock` | les présents et les admins |
| `playback_stopped` | `channel_id`, `reason` : `music_lost`, `removed` (nombre) | les présents |
| `playback_queued` | `request_id`, `position`, `added`, `requested` | le demandeur |
| `playback_failed` | `request_id`, `reason` | le demandeur |
| `playback_search_results` | `request_id`, `results` : 5 au plus, `{ video_id, title, channel, duration_ms }` | le demandeur |
| `playback_status` | `enabled`, programme : `not_configured`, `absent`, `ready { version, yt_dlp }` ou `degraded { reason }` | les admins |

- **À l'arrivée dans le canal** : `playback_changed` **et** `playback_queue_changed`. Un membre sorti d'un canal réservé où il était invité (F110) n'a pas eu l'instantané de ce canal.
- **Raisons d'un échec** : `music_not_installed`, `music_unavailable`, `not_found`, `not_playable`, `live`, `adults_only`, `too_long`, `queue_full`, `rate_limited`, `youtube_unavailable`. Droits et état : codes existants.
- **Messages** : `MessageContent` devient texte et fichiers, **ou** note de lecture `{ media, video_id, title, outcome: played | blocked | live | failed }`.
- **Instantané** : lectures en cours des canaux visibles ; `ChannelKind::Voice` gagne `playback: PlaybackPolicy` ; `ServerFeatures` gagne `playback` et `music`, et `server_features_changed` les met à jour. `voice_track` porte un `TrackSource`. Description du serveur : `playback` par canal, `[playback]`.
- **Programme de musique** : `GET /music` en WebSocket, types à part (`crates/protocol/src/companion/`). `hello { protocol_version, challenge }`, `auth { public_key, signature, version }`. Serveur → programme : `describe`, `search`, `list`, `open { stream, video_id }`, `read { stream, from, count }`, `close`, `refused { reason }`, `replaced`. Programme → serveur : `described`, `found`, `listed`, `opened`, trames en binaire, `end`, `failed`, `status`.

### Protocole 15

Avec la `0.14.0-beta.2`, écrit en entier par T237, programme de musique compris. Raisons : [decisions.md](../v1.14/decisions.md#v114--choix-techniques-de-la-0140-beta2-28122026).

- **Retiré** : `set_playback_volume`, `PlaybackVolume`, `MAX_PLAYBACK_VOLUME`, `volume` de `playback_queue_changed`. Le volume **personnel** du client reste.
- **Deux lectures par canal (D31)** : `media` (`music` ou `video`) s'ajoute à `playback_changed`, `playback_queue_changed`, `clear_playback_queue`, `stop_playback` et aux lectures de l'instantané (16 au plus en tout). Il sort de `PlaybackEntry` : dit une seule fois, un message de musique ne peut pas porter une vidéo. `playback_stopped` ne le porte pas : sa seule raison, `music_lost`, ne touche que la musique. `fetch_playback` et l'arrivée donnent les deux. Les demandes qui visent un `entry_id` ne changent pas.
- **Bornes** : 200 éléments par file, celui en cours compris (`PlaybackQueue` 199, `QueuePlace` 0 à 199, `PlaybackCount` 1 à 200) ; `requested` est la longueur de la playlist, qui peut dépasser 200.
- **Demande ajoutée** : `move_playback_entry { entry_id, before: PlaybackEntryId | null }`, admins ; `null` : à la fin. Élément parti ou en cours, voisin parti, en cours, dans l'autre file ou l'élément lui-même : `ack`, sans effet.
- **`playback_queue_changed { channel_id, media, change }`**, `change` : `replaced { entries }`, `added { entries }` (à la fin), `removed { entry_ids }`, `moved { entry_id, before }`. 50 éléments au plus par message. L'état entier, à l'arrivée et sur `fetch_playback`, est un `replaced` suivi d'`added`, remis d'un bloc au registre des sessions. Un `replaced` vide dit que la file est finie. Un changement sur une file jamais reçue est ignoré ; qui sort du canal oublie sa file, sauf un admin qui l'a ouverte.
- **`CurrentPlayback`** gagne `note: MessageId | null` (message du chat de cet élément, ou de sa playlist) et `hold: null | refused { retry_in_ms } | lost | ready` (musique retenue, horloge en pause). `control_playback` `resume`, `pause` et `seek` pendant `refused` ou `lost` : `ack`, sans effet. Les passages d'un état à l'autre sont dans [decisions.md](../v1.14/decisions.md#v114--choix-techniques-de-la-0140-beta2-28122026).
- **Note de lecture** : un élément `{ media, video_id, title, outcome }`, ou une playlist `{ media, playlist_id, title | null, added }`. `outcome: played` devient `launched` : c'était son tour. Un refus tardif envoie `message_edited`, `edited_at` restant `null`.
- **`playback_failed`** : raison de plus, `youtube_refuses { retry_in_ms }`. `youtube_unavailable` reste pour le reste.
- **`playback_stopped`** `music_lost` : après 10 minutes.
- **`speaking_changed`** : aux seuls présents du canal ; ceux qui parlent déjà sont dits à qui arrive, et après `view_refreshed`.
- **`history`** gagne `pins: [MessageId]`, 50 au plus : les épinglés du canal ou de la conversation que ce lecteur peut lire.
- **Programme de musique** : `CompanionFailure` gagne `address_refused { retry_in_ms }` ; l'état dégradé `youtube_refuses` porte aussi `retry_in_ms` ; `listed` arrive en plusieurs messages de 50 vidéos au plus, avec `last`, et le `title` de la playlist ou `null`. Un `list` compte comme une seule demande.
- **Base**, migration `0027` : `playback_notes` refaite pour porter un élément ou une playlist, les notes existantes sont recopiées en une requête : les effacer demanderait d'effacer aussi leurs messages.

### Prototypes et replis

Code jetable, branche `proto/v1.14`, jamais fusionnée ; les mesures entrent dans [v1.14/decisions.md](../v1.14/decisions.md). La partie à faire à la main ne bloque aucune tâche (règle du 29/11/2026), sauf les arrêts ci-dessus et le petit programme Windows de T202 : sans lui, T210 et T213 ne commencent pas.

**T202 — lecteur YouTube.** Niveau : dev senior. Une fenêtre gpui 0.2.2 avec le lecteur, puis deux synchronisées par un petit serveur. macOS sur ce Mac ; Windows par un programme de la CI que Bastien lance.

| Ce qu'on mesure | Attendu | Repli, dans l'ordre |
| --- | --- | --- |
| Identité | aucune erreur 153 sur 10 vidéos | en-tête posé à la main ; sinon, arrêt |
| Affichage : redimensionnement, 100, 150 et 200 %, deux écrans, menus | visible, à sa place, aucun plantage | Windows : fenêtre possédée qui suit le client ; gpui modifié d'une ligne ou gpui 0.3.0, avec l'accord de Bastien ; partout : fenêtre à part pour le lecteur |
| Windows, `GPUI_DISABLE_DIRECT_COMPOSITION=1` : client entier et vidéos de la V1.12 | 55 images par seconde ; pas plus de 10 % de perte sur les mesures de T165 | comme ci-dessus |
| Lecture avec le son sans clic dans la page | 10 sur 10 | un clic dans la vidéo, dit à la personne |
| Écart entre deux clients, hors publicité | moins de 1 s dans 95 % des mesures | seuils réglés ; au-delà de 2 s, arrêt |
| Après une publicité, un chargement | rattrapage en moins de 5 s | « Resynchroniser » |
| `getDuration()`, position et état sur un direct et pendant une publicité ; code d'une vidéo pour adultes | relevés | règles de F520 et F536 ajustées |
| Pause, position et vitesse changées dans le lecteur par la personne, distinguées d'une publicité, d'un chargement et de nos propres commandes | 20 sur 20, aucune fausse pause | pause seule reconnue ; sinon, s'arrêter et demander |
| Mémoire en 1080p ; 10 s après la fermeture | moins de 600 Mo ; rendus | processus fermé de force |
| Clavier rendu après un clic hors de la vidéo ; touche pour parler et Échap dans la vidéo | oui | — |
| Son de la vidéo dans un partage d'écran | absent | avertissement, ou son du partage coupé pendant la vidéo |

**T203 — `yt-dlp`.** Niveau : dev senior. Sur ce Mac et dans une image de test, puis 48 h sur le NAS de Bastien. Aucun essai sur un serveur loué. Cette mesure ne bloque que la seconde livraison.

| Ce qu'on mesure | Attendu | Repli, dans l'ordre |
| --- | --- | --- |
| **48 h depuis le NAS de Bastien**, une demande toutes les 5 minutes | 95 % de réussites | musique reportée, sur décision de Bastien |
| 100 vidéos variées : Opus présent, trames, tailles | 98 % ; toutes à 20 ms ; moins de 1 000 octets | autres trames redécoupées ; réencodage dans le programme |
| Recherche ; lien jusqu'au premier son | 4 s ; 8 s, dans 95 % des cas | Deno et image Debian |
| WebM lu au fil de l'eau, fichiers hostiles | aucune panique, moins de 32 Mo | `webm-iterable` |
| Mise à jour : archive altérée, fausse signature | ancienne version gardée | — |
| 5 téléchargements et 3 recherches | moins de 512 Mo | moins de processus à la fois |

**T218 — musique dans le relais.** Première étape de T222, par le même dev, avec l'outil de charge de `client-cli` : le code est gardé. Le dev s'arrête et le dit si une ligne échoue malgré son repli.

| Ce qu'on mesure | Attendu | Repli |
| --- | --- | --- |
| 5 canaux de 10, musique **et voix ensemble**, 50 clients | 0 trame de voix perdue, p95 sous 5 ms | cadence dans une tâche à part |
| Écart de cadence pendant 10 minutes, avec arrivées et départs | moins de 5 ms au p99, 40 ms au plus | idem |
| Dérive sur une heure (horloge injectée) | moins de 20 ms | recalage |
| 10 canaux ouverts d'un coup | aucun bloc freiné | file de blocs à part |
| Arrivée en cours de morceau | premier son en moins d'une seconde | piste ouverte dès l'entrée |
| Saut, pause d'une heure, morceau suivant déjà prêt | ni silence de plus de 60 ms, ni accélération | fondu de 10 ms au client |

**T241 — lecteur : souris et volume.** Mesuré au début de la tâche, sous macOS ici, sous Windows par un programme de la CI que Bastien lance (essai à la main, ne bloque pas).

| Ce qu'on mesure | Attendu | Repli |
| --- | --- | --- |
| Retour de la barre quand la souris bouge sur la vidéo | moins de 200 ms, sur deux écrans et à 150 % | macOS : moniteur d'événements de l'application |
| Image noire quand la vidéo change de taille | moins de 100 ms, ni pause ni saut | barre laissée visible : D18 n'est plus tenue, demander à Bastien |
| Volume changé dans YouTube : curseur, touche M, casque coupé puis rendu | vu en moins de 500 ms, jamais écrasé | — |
| Volume relevé pendant une publicité, si l'on en voit une | juste | ne rien en conclure pendant la publicité |

**T233 — sélection du texte.** Contrôles à faire avant le reste de la tâche.

| Ce qu'on mesure | Attendu | Repli |
| --- | --- | --- |
| Hauteur d'un message avec et sans sélection | identique | — |
| Défiler et changer la taille de la fenêtre pendant le geste | aucun plantage | zones lues seulement une fois placées |
| Image pendant le geste, écran plein de messages | 16 ms au plus au p95 | ne redessiner que les messages touchés |
| Clic sur un lien juste après un geste | 20 sur 20 | — |
| Émojis composés, accents, chinois | texte copié exact | — |
| Geste au-delà du bord de la liste | elle défile, la sélection suit | sélection limitée à ce qui est affiché, à signaler |

Si la sélection sur plusieurs messages ne tient pas, le dev s'arrête et Bastien décide ; les autres tâches continuent.

**À mesurer sur le NAS de Bastien, sans bloquer** : une playlist de 200 vidéos (moins de 10 s ; repli : 100 demandées), et les limites de processus de T240 (aucun `yt-dlp` refusé ; repli : 512).

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 115 | T202 — prototype : lecteur YouTube | T203 — prototype : `yt-dlp` |
| 116 | T204 — protocole 14 | — |
| 117 | T205 — serveur : droits et configuration | T206 — client : état et règles |
| 118 | T207 — serveur : messages de lecture | T208 — système : lecteur macOS et page |
| 119 | T209 — serveur : file et horloge | T210 — système : lecteur Windows |
| 120 | T211 — serveur : lancer par un lien | T212 — client : commandes et bandeau |
| 121 | T213 — client : lecteur dans l'appel | T214 — client : messages, aperçu, réglages |
| 122 | T215 — client : fenêtre à part, plein écran | T216 — confidentialité, outils, documentation |
| 123 | T217 — recette des vidéos et version `0.14.0-beta.1` | — |
| 124 | T218, déplacée à l'étape 133 | T219 — programme de musique : connexion, recherche |
| 125 | T220 — serveur : session du programme, recherche | T221 — programme de musique : son et cache |
| 126 | T222, déplacée à l'étape 133 | T223 — programme de musique : mises à jour |
| 127 | T224, déplacée à l'étape 135 | T225 — client : `!play`, résultats, états |
| 128 | T226 — image, publication, documentation | — |
| 129 | T237 — protocole 15 | T230 — partage sous Windows 10, webcam |
| 130 | T234 — serveur : musique et vidéo séparées | T244 — client : musique et vidéo séparées |
| 131 | T245 — serveur : files longues et playlists | T232 — anneau de parole, épinglés |
| 132 | T238 — serveur : messages de lecture | T240 — programme de musique : refus de YouTube |
| 133 | T222 — serveur : musique dans le vocal (T218 d'abord) | T231 — client : bandeaux d'information |
| 134 | T235 — serveur : musique retenue | T241 — lecteur : volume et souris |
| 135 | T224 — client : écouter la musique | T229 — client : corrections d'affichage |
| 136 | T236 — client : écrans de la vidéo | T233 — client : sélection du texte |
| 137 | T242 — client : le bot et sa carte | T239 — réduction de bruit |
| 138 | T243 — client : files et messages | — |
| 139 | T227 — recette V1.14 et version `0.14.0-beta.2` | — |

Les règles des étapes à deux agents s'appliquent (un worktree par agent, branche `v1.14/tNNN`). Aucune tâche ne dépend d'une tâche de sa propre étape. Croisements connus :

- Étape 118 : T207 est tout serveur et bot ; `MessageContent` et ses `match` sont déjà faits par T204. T208 ne touche que `platform` et la page.
- Étape 120 : T211 est tout serveur, T212 tout client.
- Étape 121 : `views/call.rs` est à T213 ; T214 a le chat, l'aperçu et l'administration.
- Étape 129 : T237 touche au client la lecture seulement ; T230, la webcam et `platform/share`.
- Étape 130 : T234 est tout serveur, avec `disvoice-cli` et les tests du bot ; T244 est tout client (`client-core/app` et `client`).
- T234, T245, T238, T222 et T235 touchent tous `server/playback/` : jamais ensemble. T245 et T240 touchent `crates/music` : T245 d'abord.
- Étape 131 : T245 a `server/playback/` et le programme ; T232, `voice/relay.rs`, `hub/` et l'historique du chat.
- Étape 137 : T242 a les vues de l'appel ; T239, la chaîne audio du micro et son réglage. T232 passe avant T222 (`voice/relay.rs`).
- Étape 133 : T231 touche environ 35 fichiers de `client-core` ; T222 ne touche pas au client, sauf l'outil de charge.
- Étape 135 : T224 a `audio/`, les préférences et le volume de la musique ; T229, la disposition et les vues.
- Étape 136 : `views/playback.rs`, `view/banner.rs` et `model/playback/` sont à T236 ; T233 a le fil du chat et `rich_text`.

**Niveaux** : T204, T205, T207, T209, T211, T213, T219 à T224 sont **sensibles** (protocole, droits, base, contenu reçu du réseau, exécution d'un programme extérieur, ce qui joue et s'entend). T206, T208, T210, T212, T214, T215, T225 et T226 sont **normales** ; pour T208 et T210, l'orchestrateur relit en plus l'`unsafe` et l'isolement de la page. T216 est **simple**. T232, T234, T235, T237 à T240 et T245 sont **sensibles** ; T229, T230, T231, T233, T236 et T241 à T244 sont **normales** ; pour T230 et T241, l'orchestrateur relit en plus l'`unsafe`, et pour T236 la place du lecteur (F532, F533). T202, T203, T217 et T227 vont à un dev senior. T246 et T247 sont **sensibles** (texte reçu du réseau et règle de F564 ; chaîne audio) ; T248 et T249 sont **normales**, et pour T249 l'orchestrateur relit en plus l'`unsafe` ; T250 est **simple** ; T251 va à un dev senior.

**Windows** : T210, T213, T229, T230, T241 et T249 passent par une PR brouillon pour avoir la CI. GitHub n'a pas de Windows 10 : la preuve de T230 vient du testeur, et l'issue #18 reste ouverte jusque-là. **Fichiers proches de 400 lignes** : `messages/client.rs`, `messages/server.rs`, `server/view.rs`, `voice/relay.rs`, `rights.rs`, `config/describe.rs`, `config/parse.rs`, `provisioning/mod.rs`, `hub/roster.rs`, `model/chat.rs`, `model/events.rs`, `runtime/execute.rs`, `composer.rs`, `views/channels.rs` (relevé avant la V1.12). Relevé du 28/12/2026 : `playback/model.rs`, `voice/relay.rs`, `rights.rs`, `hub/roster.rs`, `hub/mod.rs`, `storage/memory/chat.rs`, `messages/client.rs`, `messages/server.rs`, `state/mod.rs`, `view/banner.rs`, `app/model/mod.rs`, `model/playback/mod.rs`, `model/alerts.rs`, `views/playback.rs`, `views/player.rs`, `views/member_card.rs`, `chat_list.rs`, `icons.rs`, `client/main.rs`. Relevé du 29/12/2026 : `music/ytdlp/mod.rs`, `icons.rs`, `platform/tray/windows/window.rs`, et les deux `tests/desktop.rs` de `client-core` ; chaque tâche découpe ceux qu'elle touche avant d'y ajouter.

### Tâches

**Première livraison : les vidéos**

- [x] **T203** — Prototype : `yt-dlp`. Tableau ci-dessus. Mesuré sur ce Mac le 26/12/2026 et sur le NAS de Bastien du 26 au 28/12/2026 (T203.1).

**Seconde livraison : la musique**


**Corrections et interface**


**Fin de version**

## `0.14.0-beta.3` — refus de YouTube et retours d'essais

[Spec, § 11](../v1.14/spec.md), qui fait foi ; F351, F354, F526 et F565 à F567 de [requirements.md](../v1.14/requirements.md) ; [choix techniques](../v1.14/decisions.md#v114--choix-techniques-de-la-0140-beta3-29122026) ; choix X146 à X153 et X155 à valider, sans bloquer le code. F531, F533 et F548 restent exigées avec leurs tests.

**Consigne de Bastien (24/12/2026)** : prototype du lecteur d'abord ; un cas fonctionnel non prévu se tranche au plus logique, se note dans `docs/v1.14/decisions.md` et se signale à la fin ; un problème technique critique arrête la tâche et se demande. **Rester simple** : le but est de regarder une vidéo ensemble ; entre deux façons de faire, prendre la plus simple.

**Tag** : posé le 29/12/2026 avec l'accord de Bastien, sur `d0317a4e`.

### Étapes

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 140 | T246 — programme de musique : journal des refus | T247 — client : niveau de la musique |
| 141 | T248 — client : lignes des files | T249 — client : icône près de l'horloge |
| 142 | T250 — guide d'installation de la musique | — |
| 143 | T251 — recette et version `0.14.0-beta.3` | — |

- Étape 140 : T246 est tout dans `crates/music` ; T247, dans `client-core/audio` et les préférences audio.
- Étape 141 : T248 a `client/views` et un module de `client-core/app` ; T249, `client-core/desktop`, `model/desktop.rs` et `platform/tray`.
- Étape 142 : T250 cite les messages exacts de T246, donc passe après.

**Niveaux** ([définitions](../WORKFLOW.md#boucle-de-travail)) : T247 sensible ; T246, T248 et T249 normales, l'orchestrateur relit en plus l'`unsafe` de T249 ; T250 simple ; T251, dev senior. T249 passe par une PR brouillon, pour la CI Windows.

### Tâches

Causes, choix et valeurs : [decisions.md](../v1.14/decisions.md#v114--choix-techniques-de-la-0140-beta3-29122026). Protocole, serveur et base ne changent pas. Les essais Tnnn.k sont à la main et ne bloquent rien.

- [x] **T246**, **T247** — Faites le 29/12/2026 ([historique](../v1.14/history.md#étape-140)).
- [x] **T248**, **T249** — Faites le 29/12/2026 ([historique](../v1.14/history.md#étape-141)).
- [x] **T250** — Faite le 29/12/2026 ([historique](../v1.14/history.md#étape-142)).
- [x] **T251** — Faite le 29/12/2026 ([historique](../v1.14/history.md#étape-143)).
