# Disvoice — Plan d'implémentation

La spec est dans [SPEC.md](SPEC.md). Ce fichier ne contient que le travail en cours : l'architecture, l'état de reprise et les tâches qui restent (V1.7 : T99 à T115). Une tâche vérifiée et commitée est cochée, puis déplacée dans l'historique.

Les documents de suivi sont rangés par version, dans `docs/v1.x/` : `spec.md` (choix fonctionnels arrêtés avec Bastien), `plan.md` (versions passées), `historique.md`, `decisions.md`, `recette.md`, `essais.md`. Les fichiers du même nom à la racine de `docs/` n'en sont que l'index. Une tâche de la version en cours ne lit que ce fichier, [SPEC.md](SPEC.md) et le dossier de sa version ; une exigence F d'une version passée se retrouve par une recherche dans `docs/`.

| Fichier | Contenu |
| --- | --- |
| [HISTORIQUE.md](HISTORIQUE.md) | Tâches terminées, par version |
| [DECISIONS.md](DECISIONS.md) | Décisions prises en cours de route et mesures des prototypes, par version |
| [ESSAIS.md](ESSAIS.md) | Liste unique de ce que Bastien doit encore essayer à la main, par thème ; détail dans les pages par version |
| [RECETTE.md](RECETTE.md) | Ce qui ne se vérifie pas automatiquement, et les recettes par version |

Quand une nouvelle version commence, la section de la version terminée part dans `docs/v1.x/plan.md`.

## Architecture

Workspace Cargo, un crate par responsabilité :

| Crate | Rôle |
| --- | --- |
| `crates/protocol` | Messages WebSocket (serde, JSON), types partagés, constantes. Aucune E/S. |
| `crates/server` | Binaire `disvoice-server` : config TOML, SQLite, WebSocket TLS, auth, canaux, chat, modération, relais vocal str0m. |
| `crates/client-core` | Bibliothèque sans interface : identité, connexion multi-serveurs, reconnexion, chat, transport vocal (str0m côté client), chaîne audio. |
| `crates/client-cli` | Binaire `disvoice-cli` : client sans interface pour les tests d'intégration, les bots et le test de charge. |
| `crates/client` | Binaire `disvoice` : interface GPUI, ne contient que de l'UI au-dessus de `client-core`. |

Décisions :

- **Signalisation** : WebSocket sur TLS (rustls), messages JSON typés par un champ `type`. JSON pour rester lisible et compatible avec le futur client web.
- **TLS** : certificat auto-signé généré au premier démarrage et gardé dans le dossier de données. Le client épingle l'empreinte (comme SSH).
- **Identité** : paire de clés Ed25519. Le serveur envoie un défi aléatoire, le client le signe. Pas de mot de passe utilisateur.
- **Stockage** : SQLite via `rusqlite` (feature `bundled`), migrations numérotées embarquées dans le binaire.
- **Vocal** : SFU str0m, un seul port UDP, offre/réponse SDP échangées sur le WebSocket. Le serveur ne décode jamais l'Opus, il relaie les paquets RTP aux autres membres du canal.
- **Audio client** : cpal → gain → annulation d'écho → réduction de bruit → détection de voix → Opus → RTP. En réception : tampon de gigue adaptatif (20–60 ms) par locuteur → Opus → volume par utilisateur → mixage → cpal.
- **Bannissement** : par identité seule. **Licence** : AGPL-3.0-or-later (choisie le 28/11/2026, fichier `LICENSE`).
- **Docker** : build multi-étapes, binaire statique (musl), image finale minimale, données dans un volume `/data`.

## Reprise — état au 18/12/2026

T74 à T92 et T94 à T98 sont faites. Version `0.6.0-beta.4` dans `Cargo.toml`, **sans tag** (retours d'essais du 18/12/2026, étape 57 : T96 envoi de fichiers, T97 visionneuse, T98 miniature des GIF déposés) ; le dernier tag est `v0.6.0-beta.3`, sur `2e4f814`. Protocole 7, inchangé depuis `beta.3`. Plan de la version : [v1.6/plan.md](v1.6/plan.md) ; recette : [v1.6/recette.md](v1.6/recette.md). Les versions passées sont dans `docs/v1.x/plan.md`.

**V1.7 préparée le 18/12/2026, aucune tâche commencée** : exigences F277 à F314, protocole 8 décrit, tâches T99 à T115 (étapes 58 à 67) dans la section [V1.7](#v17) plus bas. Prochaine étape : 58 (prototypes T99 et T100, deux agents). Les choix de cadrage de la V1.7 sont à valider par Bastien : [v1.7/decisions.md](v1.7/decisions.md), repris dans [v1.7/essais.md](v1.7/essais.md#choix-à-valider-v17). Le code est toujours en `0.6.0-beta.4`, protocole 7.

**Tags posés** : `v0.6.0-beta.1` sur `191037c` (release incomplète : ni `.dmg` universel ni release GitHub) et `v0.6.0-beta.2` sur `bb1dbd4` (`beta.1` + test et workflow Release corrigés ; release complète : image du serveur `amd64` et `arm64`, `.dmg` universel, `.zip` Windows). `v0.6.0-beta.3` sur `2e4f814` : release complète (image du serveur `amd64` et `arm64`, `.dmg` universel, `.zip` Windows) ; la mémoire des GIF animés n'y est pas mesurée (T93).

**Retours d'essais du 15/12/2026** : [v1.6/spec.md § 8](v1.6/spec.md#8-retours-dessais-du-15122026) (R1 à R11), tâches T89 à T95 dans [v1.6/plan.md](v1.6/plan.md#étape-56--retours-dessais-du-15122026). Reste **T93** (mesure de la mémoire des GIF animés par défaut, R8) : lancée à part, par son propre `/goal`, machine libre ; sa ligne de la recette est à compléter.

**Reste à Bastien** :

- la suite de la séance d'essais à la main, sur `0.6.0-beta.4` construite depuis `main` : [ESSAIS.md](ESSAIS.md), en commençant par T96.1 (dire si le serveur du 18/12 tournait sous Docker), T97 et T98, puis le reste de la section V1.6. Rien de la V1.6 n'a été vu à l'écran par un humain, et rien n'a tourné sous Windows ;
- les « Choix à valider (V1.6) » : [v1.6/essais.md](v1.6/essais.md#choix-à-valider-v16), qui renvoie à [v1.6/decisions.md](v1.6/decisions.md) ; d'abord Z1 (serveur du 18/12 sous Docker ou non), puis X6 (protocole 7) et X8 (redessin deux fois par seconde du curseur) ; X7 est tranché (T98), puis les deux points sur la banque de GIF (X1, X2) ;
- les choix à valider des versions précédentes ([ESSAIS.md](ESSAIS.md), « Choix à valider »).

**Script de vérification** du chef d'orchestre : `.claude/verify.sh <worktree> <journal>` (hors dépôt), à lancer par `zsh`.

**À savoir pour la suite** :

- après chaque fusion : `cargo clippy -p disvoice-bot -p disvoice-mcp --all-targets -- -D warnings`, `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings`, puis `gh run list --branch main`. `cargo test --workspace` ne voit pas ces configurations ;
- un worktree d'agent part de `origin/main`, pas du `main` local : pousser `main` avant de lancer un agent ;
- la CI ne se lance pas pour un push qui ne touche que `docs/` ou des `.md` (`paths-ignore` de `ci.yml`) : la CI à lire est alors celle du dernier commit de code ;
- le code Windows de `crates/platform` et de `crates/client` ne se compile pas sur le Mac : seule la CI le vérifie ;
- aucune mesure du client ne peut tourner pendant que Bastien utilise la machine (fenêtre recouverte non dessinée).

## V1.7

Profil des membres : page de profil, pseudo, statut, accroche, liens, photo, fiche d'un membre. Exigences F277 à F314 de [SPEC.md](SPEC.md), F01, F04, F24, F60, F61, F63, F76, F90, F112, F115, F116, F134, F135, F138, F141, F160, F169, F183, F233, F255 et F259 étendues. Choix fonctionnels arrêtés : `docs/v1.7/spec.md`, qui fait foi. Protocole 8 : [PROTOCOL.md](PROTOCOL.md), « V1.7 — prévu (protocole 8) ». Choix techniques et choix de cadrage à valider : [v1.7/decisions.md](v1.7/decisions.md). Version visée à la fin : `0.7.0-beta.1`.

La V1.6 est dans [v1.6/plan.md](v1.6/plan.md).

### Architecture V1.7

Pas de nouveau crate, pas de nouveau binaire, pas de nouveau port.

- **Ce qui existe déjà** (relevé du 18/12/2026) : un message retient déjà l'identité de son auteur (`messages.author_id`), et le pseudo est lu par jointure à chaque lecture ; les mentions retenues sont gardées par identité (`message_mentions`), mais le texte garde `@pseudo` et le client retrouve la mention en cherchant le pseudo actuel dans le texte. Le pseudo change aujourd'hui à chaque connexion (`record_login`). Le serveur ne tient ni statut ni liste des membres hors ligne ; « N en ligne » est compté par le client.
- **Pseudo** : `set_nickname` remplace le renommage à la connexion. `auth/login.rs` ne renomme plus une identité connue ; la règle d'unicité (`nickname_available`) reste la seule, appelée par la connexion et par `set_nickname`, dans la transaction qui écrit.
- **Mentions qui suivent** : `chat/mentions.rs` (`resolve`, fonction pure) rend aussi les plages de chaque `@pseudo` reconnu, mention retenue ou non ; elles vont dans une table à part (message, rang, début, longueur, utilisateur), et `message_mentions` ne change pas. Le serveur joint le pseudo actuel à la lecture. Côté client, une seule fonction pure de `client-core` rend le texte affiché d'un message (plages remplacées) ; le fil, les extraits, la copie, la modification et le bot l'appellent tous.
- **Statut** : dans `hub/roster.rs`, par session, jamais dans la base. La visibilité est une fonction pure (`statut`, `en vocal`, `qui regarde` → caché, ou visible avec son statut montré), seul endroit qui décide ce qu'une session voit d'un Invisible ; `Roster::users()` pour une session, les diffusions `user_connected` / `user_disconnected` / `status_changed`, `fetch_profile` et `kick` passent par elle. Les règles internes du hub (droits, nettoyage) continuent de voir tout le monde.
- **Profil** (`crates/server/src/profile/`, nouveau) : accroche, liens, photo, lecture d'une fiche. Les droits restent dans `rights.rs` (se modifier, modifier un autre, retirer chez un autre). Les parties activées sont un réglage du serveur, lu dans `[profile]` du fichier, sur le modèle de `gif_library`.
- **Photo** : une cible d'envoi de plus (`avatar`) dans le transport de la V1.6 ; le contenu est un blob comme les autres, référencé par `users` avec ses déclencheurs de `refs`, servi par `GET /avatars/<AvatarId>`. `files/signature.rs` lit douze octets au lieu de six et reconnaît PNG, JPEG et WebP en plus du GIF. `files/quota.rs` reste la seule fonction de quota : `member_usage` compte aussi la photo.
- **SQLite** : `0013` (T102) : index `messages_by_author`. `0014` (T104) : table `mention_spans`, remplie pour les mentions déjà retenues des messages existants. `0015` (T106) : `users.tagline`, table `profile_links`, réglages `profile_photos`, `profile_links`, `profile_taglines`. `0016` (T108) : `users.avatar` (blob), `users.avatar_id`, `users.avatar_size`, cible d'un envoi dans `uploads`.
- **Inactivité** : trait `IdleSource` défini dans `client-core` (`presence/`, nouveau) : une lecture rend les secondes sans clavier ni souris et l'état de la session (active, verrouillée, écran en veille), ou « indisponible ». Deux implémentations : `crates/platform` (`idle/` : `macos.rs`, `windows.rs`, `unavailable.rs`) et celle des tests. La règle est une fonction pure (`presence::effective` : statut choisi, lecture, en vocal, réglages → statut du moment, celui qui part dans `auth` et dans `set_status`). Le moteur lit la source toutes les 5 secondes par un `ticker`, seulement quand la règle peut changer quelque chose (statut choisi « En ligne », réglage coché, au moins un serveur connecté).
- **Ne pas déranger** : `cue_allowed` reste la seule règle d'un son ; elle reçoit le statut choisi, et le son de mention passe par elle. Un son de plus, « Profil modifié par un admin » (T105), pour les quatre actions d'admin sur un profil.
- **Client, logique** (`client-core`) : `presence/` (statut choisi, règle, source), `profile/` (préparation de la photo : fonctions pures sur des octets ; analyse d'un lien saisi ; adresse d'un lien), `app/model/profile.rs` et `app/model/member_card.rs`, vues correspondantes dans `app/view/`. Le statut choisi est un état du client, envoyé à chaque serveur connecté.
- **Client, interface** (`crates/client`) : `views/profile.rs` (remplace `views/identity.rs`), `views/member_card.rs` (fenêtre flottante, par `anchored` et `deferred` comme le sélecteur de réactions), `views/status_menu.rs`, `views/widgets.rs` (un seul composant d'avatar, photo ou initiales, avec ou sans pastille). Les photos passent par le cache d'images de la V1.6 (`PictureCache`).
- **Traduction** : un catalogue par domaine (`i18n/profile.rs`, `i18n/presence.rs`, `i18n/member_card.rs`).

### Prototypes et replis

Code jetable, dans des `examples/` sur une branche `proto/v1.7` qui n'est pas fusionnée. Seules les mesures entrent dans [v1.7/decisions.md](v1.7/decisions.md).

| Prototype | Ce qu'on mesure | Critère de réussite | Repli si le critère n'est pas atteint |
| --- | --- | --- | --- |
| **T99** — inactivité et verrouillage | macOS, binaire d'exemple lancé sans la permission « Surveillance de l'entrée » (état relevé par `CGPreflightListenEventAccess` et noté). (a) `CGEventSource::seconds_since_last_event_type` (état combiné de la session, tout type d'événement), lue toutes les secondes pendant 120 s. (b) Coût de 10 000 lectures. (c) `CGSessionCopyCurrentDictionary` (clé `CGSSessionScreenIsLocked`) et `CGDisplayIsAsleep` : lecture et coût de 10 000 lectures. Windows : le même exemple, écrit avec `GetLastInputInfo`, `GetTickCount64` et `WTSQuerySessionInformationW` (`WTSSessionInfoEx`), compilé par la CI seulement. | (a) Sans la permission, la valeur est lisible ; d'une lecture à l'autre elle monte d'environ 1 s ou retombe près de 0, jamais autre chose (120 lectures, 0 écart). (b) Moins de 1 ms par lecture au p99. (c) Session ouverte et écran allumé lus comme tels, moins de 1 ms au p99. La CI compile l'exemple Windows. | (a) ou (b) en échec : l'inactivité est celle de la fenêtre de Disvoice (événements reçus par GPUI), noté « à valider par Bastien », et F288 est précisée. (c) en échec sur un système : F289 n'y est pas livrée, seule la durée joue ; noté « à valider par Bastien » et dans les essais. Aucun observateur Objective-C, aucune fenêtre cachée de plus : si la lecture périodique ne suffit pas, on s'arrête là. |
| **T100** — photos dans le fil et la liste | Fenêtre de 1440×900, fil en `list` virtualisée de 200 messages de 50 auteurs, un avatar de 36 px par message, et liste de 50 membres ; sources : 50 photos de 256 px (JPEG et PNG mêlés), par `PictureCache`. Même fil avec les initiales, en témoin. Défilement piloté de bout en bout, puis fil quitté. Mémoire lue par le processus lui-même. | Coût des photos au-dessus du témoin : pic < 20 Mo ; fil quitté : retour à moins de 5 Mo du témoin ; intervalle p95 entre deux dessins < 16,7 ms ; aucune photo absente d'une capture prise à l'arrêt ; avatar rond net (pas de carré, pas de bord crénelé visible sur la capture). | Dans l'ordre : (1) décoder chaque photo à deux fois sa taille d'affichage avant de la donner au cache (64, 88 ou 264 px) ; (2) une seule image décodée par membre, partagée par toutes ses apparitions ; (3) pas d'avatar dans le fil sur les messages qui suivent un message du même auteur, noté « à valider par Bastien », F300 précisée. Si aucun ne tient : pas d'avatar dans le fil, noté de même. |

T100 est mesuré sous macOS par l'agent, fenêtre ouverte le moins longtemps possible, sans clic ni frappe simulés. T99 ne verrouille pas l'écran et ne met rien en veille : l'état « verrouillé » et l'état « écran en veille » ne se vérifient qu'à la main ([v1.7/essais.md](v1.7/essais.md)), comme tout le comportement sous Windows.

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 58 | T99 — prototype : inactivité et verrouillage | T100 — prototype : photos dans le fil et la liste |
| 59 | T101 — protocole 8 | — |
| 60 | T102 — serveur : pseudo, fiche, nombre de membres | T103 — client : inactivité (source, règle, réglages) |
| 61 | T104 — serveur : mentions qui suivent | T105 — client : pseudo |
| 62 | T106 — serveur : statut et visibilité, accroche, liens, `[profile]` | T107 — client : mentions qui suivent |
| 63 | T108 — serveur : photo de profil | T109 — client : statut, absence automatique, « Ne pas déranger » |
| 64 | T110 — client : page de profil | T111 — client : fiche d'un membre |
| 65 | T112 — client : fiche ouverte de partout, avatar du fil, nombre de membres | T113 — MCP, bot, ligne de commande |
| 66 | T114 — client : photos partout, réglage « Masquer » | — |
| 67 | T115 — recette V1.7 et version `0.7.0-beta.1` | — |

Les règles des étapes à deux agents s'appliquent : un worktree par agent (branche `v1.7/tNNN`), les corrections mécaniques des `match` exhaustifs à la tâche qui touche `crates/protocol` (T101), hors des croisements connus listés ci-dessous, seuls `Cargo.toml` (racine) et `Cargo.lock` peuvent se croiser, et le chef d'orchestre fusionne le second après le premier. Une tâche qui crée un module le déclare dans le fichier parent : ces lignes font partie de ses fichiers. Aucune tâche ne dépend d'une tâche de sa propre étape. Croisements connus :

- Étape 58 : aucun (`crates/platform/examples` et `crates/client/examples`).
- Étapes 60 à 63 : aucun, un agent est sur le serveur et l'autre sur le client. T103 n'a besoin d'aucun serveur ; chaque tâche du client a besoin d'une tâche du serveur d'une étape précédente.
- Étape 64 : `app/intent.rs`, `app/model/mod.rs`, `app/model/events.rs`, `app/view/mod.rs`, `i18n/mod.rs`, `views/mod.rs`, `views/settings.rs` (T110 y remplace l'onglet « Identité », T111 y retire l'ancienne fiche `user_card`). T110 ne touche pas à `views/member_card.rs`, T111 ne touche pas à `views/profile.rs`. « Modifier mon profil » de la fiche ouvre les réglages par l'`Intent` qui ouvre déjà l'onglet « Identité » : T111 n'attend rien de T110.
- Étape 65 : aucun (T112 : `crates/client`, `client-core/app` ; T113 : `crates/mcp`, `crates/bot`, `crates/client-cli`, `client-core/admin_tools`).
- Étape 66 : T114 est seule, parce qu'elle repasse sur les vues de T111 et T112.

### Refus à la relecture

Ceux des versions précédentes s'appliquent ([v1.2/plan.md](v1.2/plan.md) à [v1.6/plan.md](v1.6/plan.md)), avec `docs/v1.7/spec.md` comme périmètre. S'ajoutent :

- Un pseudo copié dans une donnée durable (base, fichier du client hors de l'entrée du serveur), ou un pseudo envoyé sans son `user_id` ; un texte de message réécrit par le serveur ; un pseudo cherché dans le texte par le client (hors `@tous`).
- Une identité connue renommée par une connexion ; l'unicité vérifiée hors de la transaction qui écrit, ou écrite deux fois.
- Une présence d'un Invisible hors vocal donnée à une autre session : liste, compteur, `user_connected`, `status_changed`, statut d'une fiche, ou réponse différente de celle d'un membre hors ligne. Ce qu'il fait (messages, réactions, profil modifié) n'est pas une présence. La visibilité ou le statut montré décidés ailleurs que dans leur fonction pure. Un statut écrit dans la base.
- Le serveur qui décide d'un statut, ou le client qui change un statut choisi à la main ; un passage « Absent » automatique pendant un appel vocal.
- Un appel système d'inactivité hors de `crates/platform`, sans trait côté `client-core`, ou dans la tâche de l'interface ; un `unsafe` sans commentaire `// SAFETY:` ; une permission du système demandée en plus.
- Un son joué en « Ne pas déranger », ou un second endroit qui décide si un son est joué.
- Une adresse libre dans un profil, sur le fil ou dans la base ; un site hors de la liste ; un lien ouvert sans l'avertissement ; le client qui contacte l'adresse d'un lien.
- Le serveur qui décode une photo, la lit au-delà de ses douze premiers octets, ou la garde entière en mémoire ; des octets de photo dans le WebSocket ; une photo servie sans jeton ; une photo envoyée avec ses métadonnées ou sans passer par la préparation de `client-core` ; un GIF accepté.
- Un quota de photo compté ailleurs que dans `files/quota.rs`, vérifié hors de la transaction qui réserve, ou sans test juste au-dessous et juste au-dessus ; une photo touchée par un nettoyage ou par la rétention.
- Un droit sur le profil d'un autre décidé ailleurs que dans `rights.rs` ; une limite tenue par le client seul (5 liens, 100 caractères, 256 Kio, partie désactivée).
- Un second composant d'avatar, ou un avatar dessiné à la main hors de `views/widgets.rs` ; une photo affichée ou téléchargée avec « Masquer les photos de profil » coché.
- Une seconde fenêtre pour le volume ou les actions d'admin ; la fiche qui refuse de s'ouvrir pour un membre hors ligne.
- Hors de `docs/v1.7/spec.md` : bannière, couleur d'accent, pronoms, fuseau horaire, activité en cours, texte libre de statut, statut « en jeu », message privé, liste des membres hors ligne, recadrage à la main, modification d'un profil par le MCP ou le bot, validation préalable d'une photo.
- Un champ facultatif, une valeur par défaut « pour les anciens clients » ou une migration de compatibilité (`CLAUDE.md`) ; le calcul des plages des mentions déjà retenues (T104) n'en est pas une.
- Une dépendance ajoutée sans ligne dans [v1.7/decisions.md](v1.7/decisions.md) ; l'image Docker au-dessus de 50 Mo ; le client au-dessus de 150 Mo.
- Une tâche construite sur un prototype sans ses chiffres, ou sur une piste que le prototype a écartée.
- Un essai à la main, un rendu ou une mesure déclarés vérifiés sans l'avoir été ; un clic ou une frappe simulés, un écran verrouillé ou une fenêtre déplacée sur la machine de Bastien.

### Étape 58 — Prototypes (2 agents)

- [ ] **T99** — Prototype : inactivité et verrouillage. Prépare F288, F289, F292.
  - **Fichiers** : `crates/platform/examples/idle_probe/` (branche `proto/v1.7`) ; `docs/v1.7/decisions.md` (mesures).
  - **Contenu** : la ligne T99 du tableau des prototypes. Sur macOS, les lectures et leurs coûts ; sous Windows, le même exemple, que la CI compile (workflow lancé sur la branche).
  - **Tests** : aucun test automatique ; le journal de l'exemple (120 lectures, coûts p50 et p99, état de la permission) est recopié dans les décisions.
  - **Refusé si** : une dépendance ajoutée à `crates/platform` ; un écran verrouillé ou mis en veille par l'agent ; un chiffre sans la commande qui le produit.
  - **Dépend de** : rien.
- [ ] **T100** — Prototype : photos dans le fil et la liste. Prépare F300.
  - **Fichiers** : `crates/client/examples/proto_avatars/` (branche `proto/v1.7`) ; `docs/v1.7/decisions.md` (mesures).
  - **Contenu** : la ligne T100 du tableau des prototypes, puis les replis dans l'ordre tant que les critères ne sont pas atteints. Rend la piste retenue et les consignes pour T112 et T114.
  - **Tests** : aucun test automatique ; mémoire (départ, pic, retour), intervalles entre deux dessins et une capture à l'arrêt, pour le témoin et pour chaque piste essayée.
  - **Refusé si** : une mesure prise fenêtre recouverte ; un clic ou une frappe simulés ; `img()` sans cache attaché à la vue.
  - **Dépend de** : rien.

### Étape 59 — Protocole

- [ ] **T101** — Protocole 8. F277 à F314 (types et messages).
  - **Fichiers** : `crates/protocol/` ; corrections mécaniques des `match` dans `crates/server`, `client-core`, `client-cli`, `bot`, `mcp` ; `docs/PROTOCOL.md` (« Ordre de livraison »).
  - **Contenu** : tout « V1.7 — prévu (protocole 8) » : types validés à la construction, champs ajoutés (`OnlineUser`, `ChatMessage`, `Reply`, `ServerSnapshot`, `auth`, `welcome`, `UploadTarget`, `storage`), messages, erreurs, constantes, `PROTOCOL_VERSION = 8`. Le serveur rend les valeurs par défaut et répond `invalid_state` aux requêtes nouvelles ; le client envoie `status: "online"`.
  - **Tests** : aller-retour JSON de chaque type et message ; bornes de chaque type (juste dedans, juste dehors) : `Tagline` à 100 et 101 caractères, deux lignes, blancs seuls ; `LinkHandle` à 64 et 65, point au début, `/`, espace ; 5 et 6 liens, doublon ; `MentionSpan` hors du texte, plages qui se recouvrent, non triées, de longueur 1, 100 et 101 plages, plages sur un message sans texte ; `begin_upload` cible `avatar` : GIF, rectangle, 257 px, avec `thumbnail_size` ; client en version 7 refusé.
  - **Refusé si** : un `_ =>` ajouté ; un état invalide représentable (lien sans site, plage vide, photo de profil avec miniature) ; un champ facultatif « par prudence ».
  - **Dépend de** : rien (les prototypes ne changent pas le protocole).

### Étape 60 — Pseudo côté serveur, inactivité côté client (2 agents)

- [ ] **T102** — Serveur : pseudo, fiche, nombre de membres. F277 à F280, F283 (côté serveur), F307 (données), F314 (côté serveur).
  - **Fichiers** : `crates/server/` : `auth/`, `profile/` (nouveau : `set_nickname`, `fetch_profile`), `rights.rs`, `hub/`, `net/` (`handshake.rs`, `dispatch.rs`), `storage/sqlite/`, migration `0013` ; `docs/PROTOCOL.md`.
  - **Contenu** : `auth.nickname` ignoré pour une identité connue, `welcome.nickname` ; `set_nickname` (soi, un autre pour un admin), `nickname_changed`, `profile_moderated` (`nickname_changed`) ; `fetch_profile` (pseudo, rôle, date d'arrivée, nombre de messages ; statut `online` ou `null`, accroche, liens et photo vides en attendant T106 et T108) ; index `messages_by_author` ; `member_count` et `member_count_changed`.
  - **Tests** (vrai serveur) : pseudo changé puis historique relu : nouveau pseudo sur les anciens messages, le message cité, les réacteurs, les plus gros fichiers ; pseudo pris par un autre, avec une autre casse ; sa propre casse changée ; pseudo identique : rien de diffusé ; deux `set_nickname` simultanés du même pseudo ; ancien pseudo repris aussitôt par un tiers ; reconnexion avec l'ancien pseudo dans `auth`, puis avec un pseudo pris par un autre : pseudo gardé, `welcome.nickname` juste, pas d'erreur ; identité nouvelle avec un pseudo pris : `nickname_taken` ; membre sur un autre : `forbidden` ; `user_id` inconnu ; admin sur un autre : `nickname_changed` à tous, `profile_moderated` à la cible seule ; admin sur lui-même : pas de `profile_moderated` ; cible hors ligne renommée : `welcome.nickname` nouveau à son retour ; membre banni renommé par un admin ; `fetch_profile` d'un membre hors ligne, banni, inconnu, de soi ; nombre de messages après un envoi et une suppression ; réponse en moins de 50 ms pour 100 000 messages d'un auteur ; `member_count` à la première connexion d'une identité, inchangé à une reconnexion et à un bannissement.
  - **Refusé si** : l'unicité vérifiée hors transaction ; un parcours de toute la table des messages pour compter ; un pseudo écrit par `record_login` pour une identité connue.
  - **Dépend de** : T101.
- [ ] **T103** — Client : inactivité. F288 à F290, F292 (logique et source).
  - **Fichiers** : `crates/client-core/` : `presence/` (nouveau : trait `IdleSource`, doublure de test, règle `effective`), `app/interface_prefs.rs` (deux réglages) ; `crates/platform/` : `idle/` (nouveau), `lib.rs`, `Cargo.toml`.
  - **Contenu** : piste retenue par T99 ; la source des trois systèmes ; la règle pure : statut choisi, lecture (secondes, session active, verrouillée, écran en veille, indisponible), en vocal, réglages (activé, durée) → statut du moment ; les deux réglages gardés d'un lancement à l'autre. Rien n'est encore envoyé au serveur ni affiché.
  - **Tests** : règle : 14 min 59 s et 15 min ; chaque durée proposée ; retour d'activité ; écran verrouillé à 0 s d'inactivité ; écran en veille ; en vocal à 2 h d'inactivité et écran verrouillé ; sortie du vocal déjà inactif ; statut choisi « Absent », « Ne pas déranger », « Invisible » : jamais changé ; réglage décoché, écran verrouillé compris ; source indisponible ; réglages relus après écriture, fichier illisible. La source réelle de macOS : une lecture rend une valeur (test sans matériel).
  - **Refusé si** : la règle dépend de l'horloge ou du système ; un appel système dans `client-core` ; une lecture qui peut bloquer.
  - **Dépend de** : T99.

### Étape 61 — Mentions côté serveur, pseudo côté client (2 agents)

- [ ] **T104** — Serveur : mentions qui suivent. F281, F282 (côté serveur).
  - **Fichiers** : `crates/server/` : `chat/` (`mentions.rs`, `store.rs`), `storage/sqlite/` (lectures de messages, `migrations.rs`), migration `0014` ; `docs/PROTOCOL.md`.
  - **Contenu** : `resolve` rend aussi les plages (fonction pure) ; table des plages (message, rang, début, longueur, utilisateur) écrite à l'envoi et à la modification, dans la transaction du message ; plages rendues avec le pseudo actuel dans toutes les lectures (`message_created`, `message_edited`, `history`, `pins`, `search_results`, `Reply`), comptées dans `MAX_PAGE_BYTES` ; plages des mentions déjà retenues calculées par la migration, pour les seuls utilisateurs de `message_mentions` (ce n'est pas une migration de compatibilité : sans elle, les mentions de la base en service perdraient leur mise en évidence, puisque le client ne cherche plus les pseudos).
  - **Tests** : `resolve` : plage de chaque occurrence, de soi-même, d'un membre qui ne peut pas lire, à côté d'un `@tous`, dans du code (aucune), positions comptées en points de code après un emoji, pseudo avec espace, plus long pseudo retenu, 100ᵉ et 101ᵉ occurrence. Vrai serveur : mention écrite avant un renommage : plage inchangée, `nickname` nouveau, `mentions` et compteur de mentions inchangés ; pseudo quitté repris par un tiers : l'ancien message désigne toujours le premier, un nouveau message le second ; message modifié : plages recalculées ; message supprimé : plages parties ; message cité : plages dans `Reply` ; page d'historique de messages à 100 plages : tient dans une trame ; migration : base de la V1.6 avec des mentions, plages trouvées, `message_mentions` inchangée ; mention dont le pseudo a changé depuis : pas de plage ; pseudo repris par un tiers : aucune plage pour le tiers ; `@pseudo` qui n'était pas une mention : aucune plage.
  - **Refusé si** : un `UPDATE` du texte d'un message ; `mentions` qui change de sens ; une seconde fonction de résolution.
  - **Dépend de** : T102.
- [ ] **T105** — Client : pseudo. F278 à F280, F283 (côté client), F134 et F135 étendues (pseudo).
  - **Fichiers** : `crates/client-core/` : `state/`, `server_list.rs`, `app/model/` (`events.rs`, `alerts.rs`, `replies.rs`), `app/view/` (`chat.rs`, `pins.rs`), `audio/` (son nouveau), `i18n/alerts.rs`, `i18n/profile.rs` ; `crates/client/src/views/main_area.rs`.
  - **Contenu** : pseudo de `welcome` gardé à la place de l'ancien, avec la ligne « Votre pseudo sur {serveur} est maintenant {pseudo}. » s'il diffère ; `nickname_changed` appliqué à tout ce qui est chargé (connectés, auteurs, messages cités, réacteurs, stockage) et, quand il me concerne, au pseudo gardé dans l'entrée du serveur ; `profile_moderated` : bandeau « Un admin a changé votre pseudo en {pseudo}. » et son « Profil modifié par un admin » (nouveau `CueKind`, généré dans le code, distinct des autres, soumis à `cue_allowed`) ; envoi de `set_nickname` (sans page de profil encore : exercé par les tests).
  - **Tests** : modèle : renommage reçu, fil, message cité, épinglés, résultats et accueil à jour ; bandeau et son pour la cible seulement ; son muet quand « Sons d'interface » est décoché ; `welcome.nickname` différent : entrée du serveur réécrite, ligne affichée une fois ; identique : rien ; renommé en ligne (par soi, par un admin) puis reconnecté : aucune ligne. Son : distinct de chaque autre `CueKind` (test existant de F138 étendu). Moteur (vrai serveur) : deux clients, l'un se renomme, l'autre voit ses anciens messages changer sans recharger.
  - **Refusé si** : un pseudo gardé ailleurs que dans l'état du serveur ; une règle recopiée dans `crates/client`.
  - **Dépend de** : T102.

### Étape 62 — Statut côté serveur, mentions côté client (2 agents)

- [ ] **T106** — Serveur : statut et visibilité, accroche, liens, `[profile]`. F284 à F287 (côté serveur), F293, F294, F296, F312.
  - **Fichiers** : `crates/server/` : `hub/` (`roster.rs`, visibilité), `net/handshake.rs`, `voice/` (annonce d'un Invisible qui rejoint ou quitte), `moderation/` (`kick` d'un Invisible), `profile/`, `rights.rs`, `config/`, `mirror/`, `provisioning/`, `storage/sqlite/`, migration `0015` ; `docs/PROTOCOL.md`.
  - **Contenu** : `auth.status`, `set_status`, `status_changed`, la fonction de visibilité et de statut montré, et tout ce qui passe par elle (`users` du `welcome` et de `view_refreshed`, `user_connected`, `user_disconnected`, `fetch_profile`, `kick`) ; `set_tagline`, `set_links`, `clear_tagline`, `remove_link`, `profile_changed`, `profile_moderated` ; section `[profile]` lue, écrite, comparée, planifiée ; `profile_features` et `profile_features_changed` ; refus `profile_part_disabled` ; parties désactivées lues vides, sauf par un admin.
  - **Tests** : fonction pure : visible et statut montré pour chaque statut, en vocal et hors vocal, vu par soi et par un autre. Vrai serveur : chaque passage de statut vu par un tiers ; connexion en `invisible` : aucun `user_connected`, absent du `welcome` d'un tiers et d'un admin, présent dans le sien ; passage en `invisible` : `user_disconnected` ; retour : `user_connected` ; Invisible qui rejoint un vocal : `user_connected` (`online`) avant `voice_joined`, puis `user_disconnected` après `voice_left` ; en vocal : `invisible` → `away` diffuse `away`, `do_not_disturb` → `invisible` diffuse `online`, `online` → `invisible` ne diffuse rien ; Invisible en vocal dont la connexion tombe ; `fetch_profile` d'un Invisible par un tiers, par un admin, par lui-même ; `kick` d'un Invisible hors vocal : `not_found`, comme pour un membre hors ligne, et il reste connecté ; première connexion d'une identité en `invisible` : `member_count_changed` seul ; `ban` d'un Invisible : déconnecté ; Invisible qui écrit ou change d'accroche : diffusé, toujours pas de présence ; session Invisible remplacée ; serveur plein avec un Invisible ; même statut renvoyé : rien de diffusé ; statut oublié après la déconnexion ; accroche à 100 caractères, retirée ; 5 liens, ordre gardé ; `clear_tagline` et `remove_link` par un admin (`profile_moderated` à la cible connectée, rien pour une cible hors ligne ni pour l'admin sur lui-même), par un membre (`forbidden`), lien absent ; chaque partie désactivée : refus, lecture vide par un membre et pleine par un admin, donnée revenue à la réactivation, retrait par un admin toujours permis ; `[profile]` relu et réécrit, plan sans suppression, changement à chaud.
  - **Refusé si** : un test de visibilité écrit à la main hors de la fonction ; un statut gardé après la fin de la session.
  - **Dépend de** : T102, T104 (ordre des migrations).
- [ ] **T107** — Client : mentions qui suivent. F281, F282 (côté client).
  - **Fichiers** : `crates/client-core/` : `app/model/` (`mentions.rs`, `chat.rs`, `bodies.rs`), `app/view/` (`mentions.rs`, `rich.rs`, `chat.rs`, `pins.rs`), `state/` ; `crates/client/src/views/rich_text.rs`.
  - **Contenu** : texte affiché d'un message par une seule fonction pure (plages remplacées par `@` et le pseudo actuel), utilisée par le fil, les extraits (message cité, épinglés, résultats, accueil), la copie et le début d'une modification ; mise en évidence par les plages dont l'utilisateur est dans `mentions`, sans recherche de pseudo dans le texte ; `nickname_changed` appliqué aux plages chargées.
  - **Tests** : texte affiché avec 0, 1 et 3 plages, plage en fin de texte, emoji avant la plage, pseudo plus long et plus court que l'ancien ; plage hors de `mentions` : pseudo actuel, pas de mise en évidence ; `@tous` toujours trouvé ; `@pseudo` sans plage affiché tel qu'écrit ; plages dans un message mis en forme (gras autour d'une mention) ; modification qui part du texte affiché ; texte affiché de plus de 2 000 caractères : la saisie signale la limite ordinaire ; copie. Moteur (vrai serveur) : deux clients, l'un se renomme, les mentions déjà affichées chez l'autre changent sans recharger et restent en évidence.
  - **Refusé si** : une recherche de pseudo dans le texte ; deux fonctions qui rendent le texte affiché.
  - **Dépend de** : T104, T105.

### Étape 63 — Photo côté serveur, statut côté client (2 agents)

- [ ] **T108** — Serveur : photo de profil. F298, F299, F302, F303 (côté serveur), F233, F255 et F259 étendues.
  - **Fichiers** : `crates/server/` : `files/` (`signature.rs`, `quota.rs`, `store.rs`, `lifecycle.rs`), `net/http/`, `profile/`, `rights.rs`, `storage/sqlite/`, migration `0016` ; `docs/PROTOCOL.md`.
  - **Contenu** : cible `avatar` de `begin_upload` et ses refus dans l'ordre du protocole ; signature sur douze octets ; `set_avatar`, `remove_avatar`, `avatar_changed`, `profile_moderated` ; `GET /avatars/<AvatarId>` ; photo dans `OnlineUser`, `ChatMessage.author_avatar` et `Profile` ; quota par membre et total ; `avatars_bytes` ; ancienne photo effacée du disque ; photos désactivées.
  - **Tests** (vrai serveur) : envoyer, attacher, télécharger : contenu identique ; PNG, JPEG, WebP acceptés ; GIF, PDF, fichier de 11 octets : `not_an_image`, envoi effacé ; 262 144 et 262 145 octets ; quota par membre juste au-dessous et juste au-dessus, avec et sans photo déjà en place ; quota total ; deux envois simultanés sous un quota qui n'en accepte qu'un ; admin hors quota par membre ; photo remplacée : ancienne absente du disque, ancien identifiant en `404` ; même contenu que la pièce jointe d'un message : le message se télécharge toujours après le retrait de la photo ; `set_avatar` d'un envoi d'une autre session, d'une cible `channel`, incomplet ; envoi jamais attaché, effacé à 10 minutes ; retrait par soi, par un admin (cible connectée, hors ligne, bannie), par un membre sur un autre, sans photo ; sans jeton, jeton d'une session fermée ; photos désactivées : refus de l'envoi et du retrait par soi, `404`, retrait par un admin permis, photo toujours comptée dans les quotas ; nettoyage et rétention : photo intacte ; `avatars_bytes` ; redémarrage : photo toujours servie, aucun orphelin effacé à tort.
  - **Refusé si** : un décodeur d'image appelé ; un corps gardé en mémoire ; un chemin de disque construit depuis une valeur reçue.
  - **Dépend de** : T106 (et sa migration `0015`).
- [ ] **T109** — Client : statut, absence automatique, « Ne pas déranger ». F284 à F291 (côté client).
  - **Fichiers** : `crates/client-core/` : `presence/`, `app/model/` (`voice.rs`, `alerts.rs`, `mentions.rs`, `events.rs`), `app/runtime/` (minuterie, source), `app/view/`, `state/`, `connection/` (`auth.status`), `i18n/presence.rs` ; `crates/client/` : `main.rs` (source passée au moteur), `views/status_menu.rs` (nouveau), `views/user_panel.rs`, `views/members.rs`, `views/widgets.rs` (pastille de statut).
  - **Contenu** : statut choisi, état du client ; statut du moment (règle de T103) envoyé dans `auth` et par `set_status` à chaque serveur connecté ; menu de statut sur mon avatar du panneau du bas ; minuterie de 5 s branchée ; `cue_allowed` avec le statut choisi, son de mention compris ; pastille de statut dans la liste des membres ; `status_changed`, `user_connected` et `user_disconnected` suivis ; statut « En ligne » au lancement.
  - **Tests** : modèle : chaque son de `CueKind` muet en « Ne pas déranger », joué sinon ; bandeau toujours affiché ; statut choisi envoyé à deux serveurs ; reconnexion et serveur ajouté pendant une absence automatique : `auth` porte `away` ; reconnexion d'un Invisible : `auth` porte `invisible` ; absence automatique annulée par l'activité, pas un statut choisi à la main ; relance du client : « En ligne ». Moteur (vrai serveur, source de test) : inactif 15 min → les autres voient `away`, retour → `online` ; écran verrouillé → `away` à la lecture suivante ; en vocal : rien ; Invisible : absent de la liste d'un second client. Minuterie arrêtée quand la règle ne peut rien changer.
  - **Refusé si** : un second filtre de son ; la source lue hors du moteur ; un statut choisi gardé d'un lancement à l'autre.
  - **Dépend de** : T103, T105, T106.

### Étape 64 — Page de profil, fiche d'un membre (2 agents)

- [ ] **T110** — Client : page de profil. F278, F288 et F292 (réglages affichés), F293, F294, F297, F298, F302 (ma photo), F304, F305.
  - **Fichiers** : `crates/client-core/` : `profile/` (nouveau : préparation de la photo, lien saisi, adresse d'un lien), `app/model/profile.rs`, `app/view/` (page), `app/intent.rs`, `i18n/profile.rs`, `Cargo.toml` ; `crates/client/src/views/` : `profile.rs` (remplace `identity.rs`), `settings.rs` (onglet).
  - **Contenu** : onglet « Profil » : choix du serveur, pseudo, accroche, liens (site, adresse ou identifiant), photo (sélecteur du système, refus de F297, préparation, aperçu, « Enregistrer », retrait), statut, absence automatique et sa durée (grisée avec « Indisponible sur ce système. » quand la source l'est), identité (export et import, inchangés) ; envoi de la photo par le transport de la V1.6 puis `set_avatar` ; refus du serveur affichés ; `profile_features` tenu dans l'état du serveur et `profile_features_changed` suivi : parties désactivées absentes, à chaud ; accroche débarrassée de ses espaces de début et de fin avant l'envoi. La préparation tourne hors de la tâche de l'interface.
  - **Tests** : préparation : JPEG avec EXIF et GPS : plus aucune métadonnée, orientation appliquée (les 8 valeurs) ; paysage, portrait et carré recadrés au centre ; 256 px laissé, 257 px réduit, 100 px non agrandi ; PNG avec transparence gardée ; WebP ; WebP animé ; GIF refusé ; faux PNG, fichier tronqué ; 2 Mo et 2 Mo + 1 octet ; résultat toujours sous 256 Kio. Lien saisi : adresse de chaque site, avec et sans `www.`, avec `@`, avec barre finale et paramètres ; adresse reconstruite de chaque site ; site hors liste ; identifiant invalide ; sixième lien ; doublon. Modèle : page sans serveur connecté ; serveur choisi qui se déconnecte ; partie désactivée au `welcome`, puis par `profile_features_changed` page ouverte, puis réactivée ; accroche saisie avec des espaces autour, accroche d'espaces seuls (retirée) ; refus `nickname_taken`, `storage_quota_reached` ; « Annuler » de l'aperçu n'envoie rien ; source d'inactivité indisponible : réglage grisé. Moteur (vrai serveur) : pseudo, accroche, liens et photo enregistrés puis relus par un second client ; photo retirée.
  - **Refusé si** : une préparation d'image dans `crates/client` ; une adresse libre gardée ou envoyée ; la mémoire d'une image de 8 000 px gardée après la préparation.
  - **Dépend de** : T105, T108, T109.
- [ ] **T111** — Client : fiche d'un membre. F306, F307, F309 à F311, F283, F295, F296, F302 (actions d'admin), F134 et F135 étendues (accroche, lien, photo).
  - **Fichiers** : `crates/client-core/` : `app/model/member_card.rs` (nouveau), `app/model/voice.rs` (ancienne fiche retirée), `app/model/moderation.rs`, `app/model/alerts.rs`, `app/view/` (fiche), `app/intent.rs`, `i18n/member_card.rs`, `i18n/alerts.rs` ; `crates/client/src/views/` : `member_card.rs` (nouveau), `modals.rs` et `settings.rs` (ancienne fiche retirée), `moderation.rs` ; `crates/client/assets/icons/` (une icône par site).
  - **Contenu** : fenêtre flottante près du clic, une seule à la fois, placée par une fonction pure pour tenir dans la fenêtre du client ; ouverte depuis les endroits qui ouvrent déjà une fiche (liste des membres, participants du vocal) ; `fetch_profile` à l'ouverture, redemandé sur `profile_changed` ; profil (initiales en attendant T114), volume local, actions d'admin de F310 (celles de l'onglet « Membres » comprises, qui les garde) ; liens avec l'icône de leur site ; avertissement avant d'ouvrir un lien ; membre hors ligne ; bandeaux de F296 et F302 avec le son de T105 ; « Modifier mon profil ».
  - **Tests** : placement : clic près de chaque bord et de chaque coin, fenêtre plus petite que la fiche ; modèle : seconde fiche qui ferme la première ; Échap ; ma propre fiche sans volume ni actions ; membre sans aucune action d'admin ; admin : actions vocales seulement si le membre est en vocal, « Expulser » seulement s'il est vu connecté, absent pour un Invisible ; membre hors ligne : « Hors ligne », volume présent ; lien : avertissement puis ouverture, annulation ; `nickname_changed`, `status_changed` et `profile_changed` reçus fiche ouverte ; partie désactivée : absente de la fiche pour un membre, présente avec son retrait pour un admin ; chaque `LinkSite` a son icône ; ma pastille « Invisible » ; membre qui se déconnecte fiche ouverte ; bandeau et son de chaque `ProfileModeration`. Moteur (vrai serveur) : un admin renomme, retire l'accroche, un lien et la photo depuis la fiche ; la cible voit chaque bandeau.
  - **Refusé si** : une modale centrée ; un droit décidé dans la vue ; l'ancienne fiche encore atteignable.
  - **Dépend de** : T105, T106, T108, T109.

### Étape 65 — Fiche de partout, MCP (2 agents)

- [ ] **T112** — Client : fiche ouverte de partout, avatar du fil, nombre de membres. F300 (fil), F308, F314 (affichage), F169 et F183 étendues.
  - **Fichiers** : `crates/client-core/` : `app/model/member_card.rs`, `app/view/` (`chat.rs`, `server.rs`, `home_busy.rs`, accueil), `app/intent.rs`, `i18n/welcome.rs` ; `crates/client/src/views/` : `message.rs`, `rich_text.rs`, `pins.rs`, `search_results.rs`, `reactions.rs`, `call.rs`, `call_share.rs`, `home_calm.rs`, `home_cards.rs`.
  - **Contenu** : ouverture de la fiche depuis chaque endroit de F308 qui ne l'ouvre pas encore (auteur dans le fil, les épinglés et les résultats ; mention ; qui a réagi ; vue d'appel et partage regardé ; accueil, avec le serveur de l'entrée) ; avatar de l'auteur dans le fil, en initiales, selon la piste retenue par T100 ; « {n} en ligne · {m} membres » sous le nom du serveur et sur sa carte.
  - **Tests** : modèle : fiche ouverte depuis chaque endroit de F308, sur le bon membre et le bon serveur ; auteur hors ligne ; mention d'un membre hors ligne ; `@tous` n'ouvre rien ; plage hors de `mentions` : ouvre la fiche aussi ; nombre de membres au `welcome` et après `member_count_changed` ; « 1 en ligne · 1 membre ». Mesure du fil avec avatars en initiales : intervalle p95 entre deux dessins < 16,7 ms (dépassé de moins de 20 % : noté « à valider par Bastien » ; au-delà, BLOQUÉE) ; la mémoire des photos se mesure en T114.
  - **Refusé si** : une seconde façon d'ouvrir une fiche ; un clic sur l'auteur qui casse le menu du message (clic droit).
  - **Dépend de** : T100, T107, T111.
- [ ] **T113** — MCP, bot, ligne de commande. F313, F280 et F281 (bot).
  - **Fichiers** : `crates/client-core/src/admin_tools/`, `crates/mcp/`, `crates/bot/`, `crates/client-cli/` ; `docs/MCP.md`, `docs/BOT.md`.
  - **Contenu** : `list_users` : un `fetch_profile` par connecté visible, l'un après l'autre, et ses champs dans la réponse ; `[profile]` lu et réglé par les outils de configuration existants ; le bot lit le texte affiché des messages (fonction de T107) et le pseudo actuel de l'auteur ; la ligne de commande affiche le statut des connectés et sait envoyer `set_nickname` et `set_status`. Aucun outil ne modifie un profil.
  - **Tests** : `list_users` avec 4 connectés dont un Invisible (absent), un avec photo et un sans ; `[profile]` désactivé par `apply_config` sans `allow_deletions` ; membre refusé ; bot : message qui mentionne un membre renommé, lu avec le nouveau pseudo.
  - **Refusé si** : un outil qui écrit dans un profil ; le transport de fichiers activé dans le MCP ou le bot.
  - **Dépend de** : T106, T107, T108.

### Étape 66 — Photos partout

- [ ] **T114** — Client : photos partout, réglage « Masquer ». F300, F301, F303 (côté client), F311 (photo), F160 et F255 étendues.
  - **Fichiers** : `crates/client-core/` : `files/` (photos : téléchargement, mémoire), `app/model/`, `app/view/`, `app/interface_prefs.rs`, `i18n/` ; `crates/client/src/views/` : `widgets.rs`, `attachments/cache.rs`, `appearance.rs`, `admin_storage.rs` (ligne « Photos de profil »), et chaque appel d'`avatar` (`members.rs`, `user_panel.rs`, `top_bar.rs`, `participants.rs`, `call.rs`, `call_share.rs`, `home_calm.rs`, `home_cards.rs`, `message.rs`, `member_card.rs`, `profile.rs`).
  - **Contenu** : piste retenue par T100 ; un seul composant d'avatar (photo ou initiales, pastille facultative) ; photos demandées par `GET /avatars/…` quand elles approchent de la zone visible, gardées en mémoire dans un budget borné, relues quand l'identifiant change ; `avatar_changed` suivi ; réglage « Masquer les photos de profil » ; photos désactivées par le serveur ; ligne « Photos de profil » de l'onglet « Stockage » (`avatars_bytes`) ; mesure refaite dans le vrai client avec les critères de T100.
  - **Tests** : modèle : chaque endroit de F300 demande la photo du bon membre ; réglage coché : aucune demande, initiales ; photos désactivées puis réactivées ; photo en échec : initiales, pas de nouvelle demande avant la session suivante ; identifiant changé : ancienne image lâchée ; `avatar_changed` reçu fiche ouverte ; onglet « Stockage » : ligne « Photos de profil » avec son poids ; image annoncée trop grande par son en-tête : refusée, initiales. Moteur (vrai serveur) : photo changée chez l'un, vue chez l'autre sans relancer ; photo retirée par un admin. Mesure : seuil dépassé de moins de 20 % : chiffre noté « à valider par Bastien » et la tâche continue ; au-delà, BLOQUÉE.
  - **Refusé si** : `img()` sans le cache ; une photo écrite sur le disque du client ; un appel d'`avatar` oublié (recherche de `rounded_full` et d'`avatar(` jointe au rapport).
  - **Dépend de** : T100, T110, T112.

### Étape 67 — Recette

- [ ] **T115** — Recette V1.7 et version `0.7.0-beta.1`. F277 à F314 et exigences étendues.
  - **Fichiers** : `docs/v1.7/recette.md` (nouveau), `docs/RECETTE.md`, `docs/v1.7/essais.md`, `docs/ESSAIS.md`, `docs/PROTOCOL.md` (section « prévu » fondue dans le corps), `docs/PLAN.md`, `Cargo.toml`, `Cargo.lock`, `README.md` ; corrections des écarts trouvés.
  - **Contenu** : tableau exigence → test pour F277 à F314 et les exigences étendues ; cibles non fonctionnelles de la V1.7 mesurées ou notées non mesurées ; taille de l'image Docker ; liste des essais à la main rangée dans l'ordre d'une séance ; version `0.7.0-beta.1`. Pas de tag : il est posé par Bastien.
  - **Tests** : chaque test cité existe sous ce nom (vérifié par recherche) ; `cargo test --workspace` et les trois `clippy` de « À savoir pour la suite ».
  - **Refusé si** : une exigence sans test ni essai à la main nommé ; un essai déclaré fait.
  - **Dépend de** : T99 à T114.

## Boucle de travail

Le chef d'orchestre (session principale) ne code pas les tâches lui-même :

1. Il lance un agent Opus par tâche (deux en parallèle quand l'étape le prévoit), avec la tâche, les exigences F concernées et les fichiers autorisés.
2. L'agent implémente, fait passer `cargo fmt`, `cargo clippy` et `cargo test`, lance le skill `code-review` sur ses changements (depuis `HEAD`), corrige ce qu'il juge fondé, puis rend la main avec un rapport : ce qui est fait, ce qui ne l'est pas, les remarques de revue écartées et pourquoi. Il ne commite pas.
3. Pour une grosse tâche seulement (protocole, serveur ou droits touchés, plusieurs crates, ou plus de 300 lignes de diff), un sous-agent Fable relit le diff sans voir ce rapport : exigences F, `CLAUDE.md`, « Refus à la relecture » de la version en cours. Ce qu'il trouve de fondé retourne à l'agent Opus. Sinon, le chef d'orchestre passe directement au point 4.
4. Le chef d'orchestre vérifie : relit le diff, relance build, lint et tests lui-même, compare aux exigences F. Si c'est insuffisant, il renvoie l'agent corriger.
5. Il coche la tâche, la déplace dans `historique.md` du dossier de la version en cours, note les décisions dans son `decisions.md` et les essais à la main dans son `essais.md`, avec une ligne dans la liste vivante [ESSAIS.md](ESSAIS.md), commite le code et ses documents ensemble, pousse sur `main` une seule fois par tâche (une seule fois par étape quand deux agents travaillent en parallèle), supprime le worktree de l'agent (`git worktree remove`, la branche reste), puis lance la tâche suivante. Filet de sécurité : `scripts/clean-worktrees.sh`, lancé par un hook Claude local, retire les worktrees propres déjà fusionnés et vide le `target/` des autres après une heure sans activité.
