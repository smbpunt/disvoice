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

## Reprise — état au 19/12/2026

**La V1.7 « Profil » est codée** : T99 à T115 sont faites (étapes 58 à 67), exigences F277 à F314, protocole 8. Version `0.7.0-beta.1` dans `Cargo.toml`, tag `v0.7.0-beta.1` posé sur le commit de recette (voir `git tag`). Recette : [v1.7/recette.md](v1.7/recette.md) ; ce qui a été fait, relu et vérifié, tâche par tâche : [v1.7/historique.md](v1.7/historique.md) ; choix : [v1.7/decisions.md](v1.7/decisions.md). Aucune tâche n'est en cours ; aucune version suivante n'est préparée. Les plans des versions passées sont dans `docs/v1.x/plan.md`.

**Vérifié** : `cargo fmt`, les trois `clippy`, `cargo test --workspace` (3 200 réussis, 1 ignoré) sur `main` ; chaque test cité par la recette existe sous son nom ; image Docker de 20,7 Mo.

**Non vérifié** : rien de la V1.7 n'a été vu à l'écran ni entendu, et rien n'a tourné sous Windows hors CI. Le dessin avec les avatars n'est pas mesuré (T100 reste ouverte jusqu'à l'essai T114.1) ; la lecture de l'inactivité n'a été mesurée qu'au prototype.

**Tests instables connus**, à reprendre : `software_delay_of_the_voice_chain_stays_under_80_ms` (échoue sous charge, passe seul) ; `media::tests::chain::a_viewer_switches_from_one_share_to_another` (un échec sur la CI Linux le 19/12/2026 : une image de l'ancien partage reçue après le changement ; code du partage non touché par la V1.7 ; à établir : test sensible à l'ordonnancement ou vrai défaut).

**Tags plus anciens** : `v0.6.0-beta.3` sur `2e4f814` (release complète). `0.6.0-beta.4` n'a jamais eu de tag. **T93** (mémoire des GIF animés, R8 de la V1.6) reste à lancer à part, machine libre.

**Reste à Bastien** :

- la séance d'essais à la main de la V1.7, dans l'ordre de [v1.7/essais.md](v1.7/essais.md) (60 essais : d'abord les mesures machine libre T114.1, T112.1 et T100.3, puis un client, deux clients, la fiche, l'admin, l'absence automatique, le MCP, Windows) ; la liste de tout ce qui reste, toutes versions confondues, est dans [ESSAIS.md](ESSAIS.md) ;
- les « Choix à valider (V1.7) » : [v1.7/essais.md](v1.7/essais.md#choix-à-valider-v17) : X1 à X3 sont validés (18/12/2026), X4 à X14 attendent, ainsi que les 46 choix de cadrage ;
- à éclaircir : [v1.7/decisions.md](v1.7/decisions.md) (T108) dit que `[profile] photos = false` du fichier ne s'applique qu'au premier démarrage, alors que F312 demande l'application à chaud ; les tests la montrent par `apply_config`, l'essai T108.3 dira ce qu'il en est pour le fichier ;
- les icônes de site sont dessinées à la main (X8) : les remplacer par celles de Simple Icons demande son accord pour le téléchargement ;
- la suite des essais de la V1.6 et les choix à valider des versions précédentes ([ESSAIS.md](ESSAIS.md)).

**Script de vérification** du chef d'orchestre : `.claude/verify.sh <worktree> <journal>` (hors dépôt), à lancer par `zsh`.

**À savoir pour la suite** :

- après chaque fusion : `cargo clippy -p disvoice-bot -p disvoice-mcp --all-targets -- -D warnings`, `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings`, puis `gh run list --branch main`. `cargo test --workspace` ne voit pas ces configurations ;
- un worktree d'agent part de `origin/main`, pas du `main` local : pousser `main` avant de lancer un agent ;
- la CI ne se lance pas pour un push qui ne touche que `docs/` ou des `.md` (`paths-ignore` de `ci.yml`) : la CI à lire est alors celle du dernier commit de code ;
- le code Windows de `crates/platform` et de `crates/client` ne se compile pas sur le Mac : seule la CI le vérifie ;
- aucune mesure du client ne peut tourner pendant que Bastien utilise la machine (fenêtre recouverte non dessinée) ;
- le serveur n'attend pas la fin des sessions à l'arrêt : un test ne doit rien affirmer sur le disque juste après `shutdown()`.

## V1.7

Profil des membres : page de profil, pseudo, statut, accroche, liens, photo, fiche d'un membre. Exigences F277 à F314 de [SPEC.md](SPEC.md), F01, F04, F24, F60, F61, F63, F76, F90, F112, F115, F116, F134, F135, F138, F141, F160, F169, F183, F233, F255 et F259 étendues. Choix fonctionnels arrêtés : `docs/v1.7/spec.md`, qui fait foi. Protocole 8 : [PROTOCOL.md](PROTOCOL.md), « Profil (F277 à F314) ». Choix techniques et choix de cadrage à valider : [v1.7/decisions.md](v1.7/decisions.md). Version visée à la fin : `0.7.0-beta.1`.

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

T99 est faite, T100 est faite sans ses mesures de dessin (à refaire machine libre, essai T100.3) : [v1.7/historique.md](v1.7/historique.md). Pistes retenues : lecture périodique de l'inactivité du système ; photos décodées à deux fois leur taille d'affichage, une image par membre (replis 1 et 2 de T100).

### Étape 59 — Protocole

T101 est faite : [v1.7/historique.md](v1.7/historique.md).

### Étape 60 — Pseudo côté serveur, inactivité côté client (2 agents)

T102 et T103 sont faites : [v1.7/historique.md](v1.7/historique.md).

### Étape 61 — Mentions côté serveur, pseudo côté client (2 agents)

T104 et T105 sont faites : [v1.7/historique.md](v1.7/historique.md).

### Étape 62 — Statut côté serveur, mentions côté client (2 agents)

T106 et T107 sont faites : [v1.7/historique.md](v1.7/historique.md).

### Étape 63 — Photo côté serveur, statut côté client (2 agents)

T108 et T109 sont faites : [v1.7/historique.md](v1.7/historique.md).

### Étape 64 — Page de profil, fiche d'un membre (2 agents)

T110 et T111 sont faites : [v1.7/historique.md](v1.7/historique.md).

### Étape 65 — Fiche de partout, MCP (2 agents)

T112 et T113 sont faites : [v1.7/historique.md](v1.7/historique.md).

### Étape 66 — Photos partout

T114 est faite : [v1.7/historique.md](v1.7/historique.md).

### Étape 67 — Recette

T115 est faite : [v1.7/historique.md](v1.7/historique.md).

## Boucle de travail

Le chef d'orchestre (session principale) ne code pas les tâches lui-même :

1. Il lance un agent Opus par tâche (deux en parallèle quand l'étape le prévoit), avec la tâche, les exigences F concernées et les fichiers autorisés.
2. L'agent implémente, fait passer `cargo fmt`, `cargo clippy` et `cargo test`, lance le skill `code-review` sur ses changements (depuis `HEAD`), corrige ce qu'il juge fondé, puis rend la main avec un rapport : ce qui est fait, ce qui ne l'est pas, les remarques de revue écartées et pourquoi. Il ne commite pas.
3. Pour une grosse tâche seulement (protocole, serveur ou droits touchés, plusieurs crates, ou plus de 300 lignes de diff), un sous-agent Fable relit le diff sans voir ce rapport : exigences F, `CLAUDE.md`, « Refus à la relecture » de la version en cours. Ce qu'il trouve de fondé retourne à l'agent Opus. Sinon, le chef d'orchestre passe directement au point 4.
4. Le chef d'orchestre vérifie : relit le diff, relance build, lint et tests lui-même, compare aux exigences F. Si c'est insuffisant, il renvoie l'agent corriger.
5. Il coche la tâche, la déplace dans `historique.md` du dossier de la version en cours, note les décisions dans son `decisions.md` et les essais à la main dans son `essais.md`, avec une ligne dans la liste vivante [ESSAIS.md](ESSAIS.md), commite le code et ses documents ensemble, pousse sur `main` une seule fois par tâche (une seule fois par étape quand deux agents travaillent en parallèle), supprime le worktree de l'agent (`git worktree remove`, la branche reste), puis lance la tâche suivante. Filet de sécurité : `scripts/clean-worktrees.sh`, lancé par un hook Claude local, retire les worktrees propres déjà fusionnés et vide le `target/` des autres après une heure sans activité.
