# Disvoice — Plan d'implémentation

La spec est dans [SPEC.md](SPEC.md). Ce fichier ne contient que le travail en cours : l'architecture, l'état de reprise et les tâches qui restent (V1.8 : T116 à T134). Une tâche vérifiée et commitée est cochée, puis déplacée dans l'historique.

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

**La V1.8 « Rester joignable » est préparée, rien n'est codé** : exigences F315 à F378 dans [SPEC.md](SPEC.md), protocole 9 décrit comme « prévu » dans [PROTOCOL.md](PROTOCOL.md), tâches T116 à T134 (étapes 68 à 77) ci-dessous, choix dans [v1.8/decisions.md](v1.8/decisions.md). Aucune tâche n'est commencée : la prochaine étape est la 68 (prototypes T116 et T117). Avant de coder, Bastien lit les 59 « Choix à valider (V1.8) » de [v1.8/essais.md](v1.8/essais.md#choix-à-valider-v18) ; les prototypes peuvent partir sans attendre.

**Le code est celui de la V1.7 « Profil »** : T99 à T115 faites (étapes 58 à 67), exigences F277 à F314, protocole 8. Version `0.7.0-beta.1` dans `Cargo.toml`, tag `v0.7.0-beta.1` posé sur le commit de recette (voir `git tag`). Recette : [v1.7/recette.md](v1.7/recette.md) ; tâches : [v1.7/historique.md](v1.7/historique.md) ; choix : [v1.7/decisions.md](v1.7/decisions.md) ; plan : [v1.7/plan.md](v1.7/plan.md). Les plans des versions passées sont dans `docs/v1.x/plan.md`.

**Vérifié** : `cargo fmt`, les trois `clippy`, `cargo test --workspace` (3 200 réussis, 1 ignoré) sur `main` ; chaque test cité par la recette existe sous son nom ; image Docker de 20,7 Mo.

**Non vérifié** : rien de la V1.7 n'a été vu à l'écran ni entendu, et rien n'a tourné sous Windows hors CI. Le dessin avec les avatars n'est pas mesuré (T100 reste ouverte jusqu'à l'essai T114.1) ; la lecture de l'inactivité n'a été mesurée qu'au prototype.

**Tests instables connus**, à reprendre : `software_delay_of_the_voice_chain_stays_under_80_ms` (échoue sous charge, passe seul) ; `media::tests::chain::a_viewer_switches_from_one_share_to_another` (un échec sur la CI Linux le 19/12/2026 : une image de l'ancien partage reçue après le changement ; code du partage non touché par la V1.7 ; à établir : test sensible à l'ordonnancement ou vrai défaut).

**Tags plus anciens** : `v0.6.0-beta.3` sur `2e4f814` (release complète). `0.6.0-beta.4` n'a jamais eu de tag. **T93** (mémoire des GIF animés, R8 de la V1.6) reste à lancer à part, machine libre.

**Reste à Bastien** :

- la séance d'essais à la main de la V1.7, dans l'ordre de [v1.7/essais.md](v1.7/essais.md) (60 essais : d'abord les mesures machine libre T114.1, T112.1 et T100.3, puis un client, deux clients, la fiche, l'admin, l'absence automatique, le MCP, Windows) ; la liste de tout ce qui reste, toutes versions confondues, est dans [ESSAIS.md](ESSAIS.md) ;
- les « Choix à valider (V1.7) » : [v1.7/essais.md](v1.7/essais.md#choix-à-valider-v17) : X1 à X3 sont validés (18/12/2026), X4 à X14 attendent, ainsi que les 46 choix de cadrage ;
- `[profile] photos = false` du fichier : le code l'applique à chaud (`provisioning/apply.rs`, relevé du 19/12/2026), contrairement à la note T108 de [v1.7/decisions.md](v1.7/decisions.md) ; seul le chemin `apply_config` a un test, l'essai T108.3 le confirmera pour le fichier ;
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

## V1.8

« Rester joignable » : messages privés et groupes, blocage, notifications système, arrière-plan avec icône de zone de notification, réglage des sons, photo du serveur, amis en ligne, profil plus fluide. Exigences F315 à F378 de [SPEC.md](SPEC.md), F33 à F35, F59 à F62, F65, F76, F90, F114 à F116, F129, F138, F153, F160, F164, F168 à F171, F174, F177, F180, F215 à F218, F220, F223, F236, F249, F255, F256, F258, F259, F262, F286, F291, F301, F302, F304, F305, F307 et F310 étendues ou modifiées. Choix fonctionnels arrêtés : `docs/v1.8/spec.md`, qui fait foi. Protocole 9 : [PROTOCOL.md](PROTOCOL.md), « V1.8 — prévu (protocole 9) ». Choix techniques et choix de cadrage à valider : [v1.8/decisions.md](v1.8/decisions.md). Version visée à la fin : `0.8.0-beta.1`.

La V1.7 est dans [v1.7/plan.md](v1.7/plan.md).

### Architecture V1.8

Pas de nouveau crate, pas de nouveau binaire, pas de nouveau port.

- **Ce qui existe déjà** (relevé du 19/12/2026) : tout le chat pend d'un `ChannelId` (messages, réactions, épinglés, mentions, fichiers, non-lus, recherche). Les droits de lecture viennent de la disposition seule (`hub/scope.rs`). Fermer la fenêtre quitte le client. `crates/platform` n'a rien pour l'icône, les notifications, la pastille ni le démarrage, et GPUI 0.2.2 non plus. Les sons passent par une seule règle, `cue_allowed`.
- **Conversation = lieu de chat** : une conversation est désignée par un `ChannelId`. Elle a une ligne dans `channels`, marquée par une colonne `place` (`layout`, `direct`, `group`), nom vide et position 0, pour que les clés étrangères du chat tiennent sans rien dupliquer. S'ajoutent `conversations` (genre, nom, gestionnaire, création, dernière activité, paire unique pour un message privé à deux) et `conversation_members` (arrivée, plancher de lecture, masquée, dernière lecture publiée). Les messages de chat du protocole servent tels quels, avec le `ChannelId` de la conversation.
- **Jamais dans la disposition** : la lecture de `channels` qui construit `Layout` (`storage/sqlite/layout.rs`) ne prend que `place = 'layout'`. C'est le seul filtre nécessaire pour la disposition, le diff de configuration, le fichier miroir, la rétention par canal et la recherche « Tout le serveur » ; `heaviest_channels` et `largest_files` (`storage.rs`) reçoivent le même filtre.
- **Serveur, module `direct/`** (nouveau) : ouvrir, créer, ajouter, retirer, renommer, quitter, masquer, lister ; « écrit… » ; accusés ; blocage et refus ; recherche de membres. Les règles sont des fonctions pures (`direct/rules.rs` : gestionnaire suivant, groupe plein, nom affiché, qui reçoit quoi).
- **Droits** : `rights.rs` reste le seul point d'entrée et gagne le sous-module `rights/direct.rs` : lire (participant, plancher d'arrivée), écrire (participant, pas bloqué, autre non banni, messages privés activés), gérer (gestionnaire), ouvrir (refus, blocage, rôle admin). Dans une conversation, le rôle admin ne donne rien. `hub/scope.rs` construit la portée d'une session à partir de la disposition et de ses conversations.
- **Non-lus et accusés** : les non-lus restent dans `read_states`. L'accusé est la dernière lecture publiée d'un participant, gardée à part dans `conversation_members` : elle suit `mark_read`, sauf pour un Invisible hors vocal, dont la lecture avance sans être publiée. « écrit… » n'est jamais écrit dans la base.
- **Blocage** : table `blocks` (qui, qui, date) ; `users.direct_policy`. Rien n'en sort vers le membre bloqué : mêmes réponses, même présence.
- **Réglages du serveur** : section `[direct_messages]` (`enabled`, `groups`, `keep`) et `server_photo` en tête du fichier ; lus, écrits, comparés, planifiés et appliqués à chaud comme `[profile]`. Diffusés par `server_features_changed`.
- **Rétention et nettoyage** : `cleanup/retention.rs` gagne une passe « conversations » à durée unique, par lots, par la même fonction de suppression que les canaux ; `CleanupTarget::DirectMessagesOlderThan` passe par elle.
- **Photo du serveur** : cible d'envoi `server_photo`, blob référencé par `settings` avec ses déclencheurs de `refs`, servie par `GET /avatars/<AvatarId>`. Comptée par `files/quota.rs` dans le total seulement.
- **SQLite** : `0017` (T120) : `channels.place`, `conversations`, `conversation_members`, index. `0018` (T124) : `blocks`, `users.direct_policy`, réglages `direct_messages` et `direct_groups`. `0019` (T126) : réglage `direct_keep`, sans index (mesure de T117). `0020` (T128) : photo du serveur dans `settings`, réglage `server_photo`, cible d'un envoi dans `uploads`.
- **Client, lieux** (`client-core`) : une seule fonction rend le lieu affiché (canal ou conversation) ; `Slot` garde un `ChannelId`. `state/conversations.rs` (nouveau) tient la liste, les participants, les « écrit… » et les accusés. `ChannelChat` sert tel quel.
- **Client, « ce message me prévient-il »** : `notify/` (nouveau), fonction pure `decide` (message, lieu, niveau, statut, fenêtre au premier plan, lieu affiché, blocage, réglages) → notification, son, comptage. Le fil, la pastille de l'application, l'accueil et les sons passent par elle. Les niveaux sont dans `notifications.json`, par serveur.
- **Client, sons** : `CueKind` gagne « Message privé » et « Message ». `cue_allowed` reste la seule règle : elle reçoit les interrupteurs par son et par catégorie. La copie de l'interrupteur général dans `CuePlayer` disparaît. « Écouter » est une commande à part, qui ne passe pas par la règle.
- **Client, système** : quatre traits dans `client-core` (`desktop/`, nouveau) : `TrayIcon` (image d'état, menu, clics), `Notifier` (autorisation, afficher, clic), `AppBadge` (nombre, point, rien), `Autostart` (lire, activer, retirer). Deux implémentations chacun : `crates/platform` (`tray/`, `notify/`, `badge/`, `autostart/`, avec `macos.rs`, `windows.rs`, `unavailable.rs`) et celle des tests. Le menu de l'icône envoie les `Intent` existants (`ToggleMic`, `ToggleDeafen`, `Profile(ChooseStatus)`) et un `Intent::Quit` nouveau.
- **Client, fenêtre** (`crates/client`) : `on_window_should_close` cache ou quitte selon le réglage ; `on_reopen`, le second lancement, un lien d'invitation, l'icône et une notification rouvrent par un seul chemin. `client-core` apprend si la fenêtre est au premier plan (`observe_window_activation`).
- **Client, interface** : `views/conversations.rs` (section et lignes), `views/member_picker.rs`, `views/notifications.rs` (onglet), `views/home/friends.rs`, tuile de serveur à photo dans `views/widgets.rs`.
- **Traduction** : un catalogue par domaine (`i18n/direct.rs`, `i18n/notifications.rs`, `i18n/desktop.rs`).

### Prototypes et replis

Code jetable, dans des `examples/` sur une branche `proto/v1.8` qui n'est pas fusionnée. Seules les mesures entrent dans [v1.8/decisions.md](v1.8/decisions.md).

| Prototype | Ce qu'on mesure | Critère de réussite | Repli si le critère n'est pas atteint |
| --- | --- | --- | --- |
| **T116** — icône, fenêtre cachée, pastille, démarrage | macOS, exemple GPUI de `crates/client/examples`, code écrit avec `objc2` et `objc2-app-kit`. (a) `NSStatusItem` créé, image changée 100 fois : durée de l'appel. (b) Fenêtre fermée par `on_window_should_close` puis cachée (`orderOut`), rouverte par le code que le clic appellera : durée, cadre et écran retrouvés, 20 fois. (c) Processus vivant fenêtre cachée : part de cœur sur 60 s. (d) Pastille du Dock : nombre, « 99+ », point, rien, relus par `badgeLabel`. (e) `SMAppService.mainApp` depuis le `.app` signé ad hoc : inscrire, lire l'état, retirer. Windows : le même exemple avec `Shell_NotifyIconW`, `ShowWindow`, `ITaskbarList3::SetOverlayIcon` et la clé `Run`, compilé par la CI seulement. | (a) Moins de 50 ms au p99. (b) Moins de 500 ms, cadre identique au pixel, 20 fois sur 20, sans quitter. (c) Moins de 1 % d'un cœur. (d) Les quatre états relus tels qu'écrits. (e) Les trois appels réussissent et l'état lu suit. La CI compile l'exemple Windows. | (a) ou (b) en échec avec le code direct : crates `tray-icon` et `muda`, ligne dans les dépendances. Toujours en échec sur un système : pas d'icône sur ce système, F350 y est grisée et la croix quitte (déjà prévu par F350). Fenêtre non cachable sous Windows : elle est réduite au lieu d'être cachée, noté « à valider par Bastien ». (c) en échec : le client cesse de dessiner fenêtre cachée ; sinon noté et mesuré à la recette. (d) en échec : pas de pastille sur ce système, noté dans les essais. (e) en échec : fichier `LaunchAgents` de la session ; en échec aussi : réglage grisé sur macOS, noté « à valider par Bastien ». |
| **T117** — coût des messages privés | Base générée : 2 000 membres, 1 000 conversations pour un même membre, 1 000 000 de messages privés et 1 000 000 de messages de canaux. (a) Première page de la liste des conversations (50). (b) Non-lus de ce membre à la connexion. (c) Passe de rétention qui retire 200 000 messages pendant qu'une autre connexion lit un historique : latence de cette lecture. (d) Octets par message privé et par message de canal (taille de la base divisée par le nombre de lignes, index compris). (e) Lecture de la disposition avec 100 000 conversations dans `channels`. | (a) Moins de 50 ms au p95. (b) Moins de 50 ms au p95. (c) Moins de 50 ms au p95 pendant toute la passe. (d) Moins de 1,2 fois. (e) Moins de 10 ms, comme sans conversation. | Les mesures (a) et (b) se font avec ce que le plan retient déjà : dernière activité gardée dans `conversations`, non-lus bornés aux 100 conversations les plus récentes (`MAX_UNREAD_CONVERSATIONS`). (a) Dernière activité recopiée par participant dans `conversation_members`, avec un index couvrant (membre, masquée, activité). (b) Compteur de non-lus tenu par participant, mis à jour à l'envoi, au lieu d'être compté à la connexion. (c) Lots de 500 messages par transaction, puis de 100, avec une pause entre deux lots. (d) Un index en moins, choisi d'après le plan des requêtes. (e) Index partiel sur `place = 'layout'`. Si (c) ou (e) ne tiennent toujours pas : tables de messages à part pour les conversations, et le plan est repris avant T120. |
| **T118** — notifications système | macOS, exemple lancé depuis un `.app` signé ad hoc (script de `scripts/bundle-macos.sh`), code écrit avec `objc2-user-notifications`. (a) Demande d'autorisation : réponse reçue, accordée ou refusée, sans plantage ; état relu. (b) Si accordée : 20 notifications muettes, délai entre la demande et la fin de `add`. (c) Même exemple lancé hors paquet (`cargo run`) : pas de plantage, « indisponible ». (d) Le délégué reçoit l'ouverture d'une notification (déclenchée à la main, essai T118.2). Windows : toast WinRT par `CreateToastNotifierWithId`, identifiant d'application inscrit dans `HKCU\Software\Classes\AppUserModelId`, compilé par la CI seulement. | (a) Réponse en moins de 5 s après le choix, état relu identique. (b) Moins de 1 s au p95, 20 sur 20 sans erreur. (c) Aucun plantage. (d) Non mesuré par l'agent : vu à l'essai T118.2. La CI compile l'exemple Windows. | macOS, autorisation impossible avec la signature ad hoc : pas de notification sur macOS tant qu'il n'y a pas de Developer ID ; l'onglet affiche « Indisponible sur ce système. », la pastille et le son restent ; noté « à valider par Bastien ». Windows, toast non affiché ou clic non reçu client caché : bulle de l'icône (`Shell_NotifyIconW`, `NIF_INFO`), dont le clic est reçu par la fenêtre de l'icône. Aucune API dépréciée (`NSUserNotification`) n'est utilisée. |

T116 et T118 sont mesurés sous macOS par l'agent, fenêtre ouverte le moins longtemps possible, sans clic ni frappe simulés, et sans répondre à une boîte du système : ce qui demande un clic (icône, menu, notification, autorisation) ne se vérifie qu'à la main ([v1.8/essais.md](v1.8/essais.md)), comme tout le comportement sous Windows. Ces essais se font à la séance de fin, sur le client fini : T123 et T130 livrent donc, derrière le même trait, le chemin principal et le repli de chaque système (fenêtre réduite et bulle de l'icône sous Windows), et le choix entre les deux se fait d'après les essais, par une constante de `crates/platform`. T117 n'ouvre aucune fenêtre.

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 68 | T116 — prototype : icône, fenêtre cachée, pastille, démarrage | T117 — prototype : coût des messages privés |
| 69 | T118 — prototype : notifications système | T119 — protocole 9 |
| 70 | T120 — serveur : messages privés à deux | T121 — client : réglage des sons |
| 71 | T122 — serveur : groupes, « écrit… », accusés | T123 — client : icône, arrière-plan, pastille, démarrage |
| 72 | T124 — serveur : blocage, refus, recherche de membres, `[direct_messages]` | T125 — client : messages privés à deux |
| 73 | T126 — serveur : rétention, stockage, nettoyage, tri des amis | T127 — client : groupes, « écrit… », « Vu » |
| 74 | T128 — serveur : photo du serveur | T129 — client : blocage, refus, lecture seule |
| 75 | T130 — client : notifications système | T131 — MCP, bot, ligne de commande |
| 76 | T132 — client : photo du serveur, stockage | T133 — client : amis en ligne, profil plus fluide |
| 77 | T134 — recette V1.8 et version `0.8.0-beta.1` | — |

Les règles des étapes à deux agents s'appliquent : un worktree par agent (branche `v1.8/tNNN`), les corrections mécaniques des `match` exhaustifs à la tâche qui touche `crates/protocol` (T119), hors des croisements connus listés ci-dessous, seuls `Cargo.toml` (racine) et `Cargo.lock` peuvent se croiser, et le chef d'orchestre fusionne le second après le premier. Une tâche qui crée un module le déclare dans le fichier parent : ces lignes font partie de ses fichiers. Aucune tâche ne dépend d'une tâche de sa propre étape. Croisements connus :

- Étape 68 : `docs/v1.8/decisions.md` (chaque prototype y écrit ses mesures sous son propre titre) ; rien dans le code (`crates/client/examples` et `crates/server/examples`).
- Étape 69 : aucun (T118 reste sur la branche `proto/v1.8`).
- Étapes 70 à 74 : aucun, un agent est sur le serveur et l'autre sur le client. T121 et T123 n'ont besoin d'aucune tâche du serveur ; chaque autre tâche du client a besoin de tâches du serveur d'étapes précédentes.
- Étape 75 : `client-core/src/i18n/mod.rs` (T130 y déclare un catalogue, T131 y ajoute les textes des outils).
- Étape 76 : `app/intent.rs`, `app/model/mod.rs`, `app/view/mod.rs`, `i18n/mod.rs`, `views/mod.rs`, et le modèle et la vue de l'accueil (`app/model/home*`, `app/view/home*`, vue de l'accueil : T132 n'y change que la photo donnée à la tuile du serveur, T133 y ajoute la section « Amis en ligne »). T132 ne touche pas à `views/profile.rs`, T133 ne touche pas à `views/widgets.rs`. Chacune a son catalogue (`i18n/server_photo.rs` pour T132, `i18n/friends.rs` et `i18n/profile.rs` pour T133) et sa propre boîte « Retirer la photo ? », avec ses propres textes : deux occurrences, pas de composant commun, et aucune n'attend l'autre.

### Refus à la relecture

Ceux des versions précédentes s'appliquent ([v1.2/plan.md](v1.2/plan.md) à [v1.7/plan.md](v1.7/plan.md)), avec `docs/v1.8/spec.md` comme périmètre. S'ajoutent :

- Une conversation qui apparaît dans la disposition, le fichier de configuration, le fichier miroir, la liste `channels` d'un client, la liste par canal ou les plus gros fichiers du stockage, la recherche « Tout le serveur », ou une rétention par canal.
- Le texte d'un message privé, un nom de fichier, un nom de groupe ou une liste de participants dans un journal, une réponse du MCP, du bot ou de la ligne de commande, ou une erreur.
- Une réponse à un non-participant différente de celle d'un identifiant inconnu ; un message, une réaction, un épinglé, un fichier ou un résultat de recherche d'avant l'arrivée donné à un participant d'un groupe.
- Un droit sur une conversation décidé ailleurs que dans `rights` ; le rôle admin qui y donne un droit ; une limite tenue par le client seul (10 participants, 100 groupes, 100 bloqués, 64 caractères, gestionnaire).
- Une réponse, une diffusion ou une présence qui diffère pour un membre bloqué, hors le refus « MP impossible. » et la coupure de « écrit… » et des accusés (F336) ; un blocage gardé par pseudo ; un blocage qui change quelque chose dans un canal.
- Un « écrit… » écrit dans la base ; un « écrit… » ou un accusé donné hors des participants, d'un Invisible hors vocal, ou entre deux membres dont l'un a bloqué l'autre.
- Un GIF d'une conversation qui entre dans la banque ; un fichier d'une conversation hors des quotas ; un nettoyage de canal qui touche une conversation.
- Une désactivation (messages privés, groupes, photo du serveur) qui efface quelque chose ; un réglage du serveur réglable hors du fichier de configuration.
- Un niveau de notification envoyé au serveur ; un second endroit qui décide si un message prévient, compte ou sonne ; un second endroit qui décide si un son est joué ; une notification qui porte son propre son ; un aperçu affiché quand « Masquer l'aperçu » est coché ; une notification pour un message de l'historique.
- Un appel système (icône, notification, pastille, démarrage) hors de `crates/platform`, sans trait côté `client-core`, ou dans la tâche de l'interface ; un `unsafe` sans commentaire `// SAFETY:` ; une permission du système demandée en plus de celle de notifier ; une API dépréciée du système.
- Un clic simulé, une fenêtre déplacée ou une boîte du système validée par un agent ; une mesure du client prise pendant que Bastien utilise la machine.
- Le client qui reste lancé après « Quitter » ; un appel vocal coupé par la fermeture de la fenêtre quand la croix réduit ; deux chemins pour rouvrir la fenêtre.
- Le serveur qui décode la photo du serveur ; une photo de serveur servie sans jeton, comptée dans le quota d'un membre, ou touchée par un nettoyage.
- Une dépendance ajoutée sans sa ligne dans [v1.8/decisions.md](v1.8/decisions.md) ; un champ, une migration ou un chemin de code gardé pour un ancien client ou une ancienne base.
- Hors périmètre : appels ou vocal dans une conversation, chiffrement de bout en bout, demandes de message privé, conversations entre serveurs, réponse depuis une notification, notifications poussées client fermé, réglage de sons par serveur, sons importés, recadrage à la main.

### Étape 68 — Prototypes (2 agents)

- [x] **T116** — Prototype : icône, fenêtre cachée, pastille, démarrage. Prépare F350 à F356.
  - **Fichiers** : `crates/client/examples/tray_probe/` (branche `proto/v1.8`) ; `docs/v1.8/decisions.md` (mesures), `docs/v1.8/essais.md`.
  - **Contenu** : l'exemple et les cinq mesures du tableau des prototypes ; la version Windows du même exemple ; la liste des dépendances réellement nécessaires et de leurs features.
  - **Tests** : aucun test gardé ; les mesures et la commande qui les donne sont écrites dans `decisions.md`.
  - **Refusé si** : une mesure sans sa commande ; un clic simulé ; un critère déclaré atteint sans chiffre ; un repli choisi sans le noter « à valider par Bastien ».
  - **Dépend de** : rien.
- [x] **T117** — Prototype : coût des messages privés. Prépare F323, F324, F368 et les cibles non fonctionnelles.
  - **Fichiers** : `crates/server/examples/direct_probe/` (branche `proto/v1.8`) ; `docs/v1.8/decisions.md`.
  - **Contenu** : le schéma prévu pour `0017`, la base générée et les cinq mesures du tableau ; le plan de chaque requête (`EXPLAIN QUERY PLAN`) ; les index retenus.
  - **Tests** : aucun test gardé ; mesures, commande et taille de la base dans `decisions.md`.
  - **Refusé si** : une base plus petite que celle du tableau ; une mesure prise sans les index que le plan retiendra.
  - **Dépend de** : rien.

### Étape 69 — Notifications (prototype), protocole (2 agents)

- [x] **T118** — Prototype : notifications système. Prépare F341, F346 à F348.
  - **Fichiers** : `crates/client/examples/notify_probe/` (branche `proto/v1.8`) ; `docs/v1.8/decisions.md`, `docs/v1.8/essais.md`.
  - **Contenu** : l'exemple, son paquet `.app` signé ad hoc et les mesures du tableau ; la version Windows ; l'état de l'autorisation relevé ; ce que le système affiche quand son propre « Ne pas déranger » est actif (essai à la main).
  - **Tests** : aucun test gardé.
  - **Refusé si** : la boîte d'autorisation validée par l'agent ; une API dépréciée ; un critère déclaré atteint sans chiffre.
  - **Dépend de** : T116 (même branche, même façon d'écrire le code système).
- [x] **T119** — Protocole 9. F315 à F340, F361, F362, F366 à F370, F373 (types et messages).
  - **Fichiers** : `crates/protocol/` ; `docs/PROTOCOL.md` ; corrections mécaniques des `match` exhaustifs dans `crates/server`, `crates/client-core`, `crates/client-cli`, `crates/bot`, `crates/mcp` (réponse `invalid_state` ou ignoré, sans comportement).
  - **Contenu** : version 9 ; types, constantes, messages et erreurs de « V1.8 — prévu (protocole 9) », validés à la construction (`ConversationName`, `MemberQuery`, bornes des listes).
  - **Tests** : aller-retour JSON de chaque message et de chaque type ; refus à la construction juste au-dessous et juste au-dessus de chaque borne ; un client en protocole 8 est refusé par un serveur en 9 et l'inverse.
  - **Refusé si** : un `_ =>` ajouté ; un champ facultatif « par prudence » ; un type sans validation ; un écart avec `docs/PROTOCOL.md`.
  - **Dépend de** : rien.

### Étape 70 — Messages privés côté serveur, sons côté client (2 agents)

- [x] **T120** — Serveur : messages privés à deux. F315, F316, F317, F322, F323 à F326 (côté serveur), F329, F330 ; F33 à F35, F114, F116, F217, F218, F220, F223, F236, F249 étendues.
  - **Fichiers** : `crates/server/` : `direct/` (nouveau), `rights.rs`, `rights/direct.rs` (nouveau), `hub/` (`scope.rs`, diffusion aux participants), `chat/`, `files/` (envoi dans une conversation, banque de GIF), `storage/sqlite/` (dont `layout.rs`), `storage.rs`, `net/` (routage), migration `0017` ; `docs/PROTOCOL.md`.
  - **Contenu** : `open_direct`, `hide_conversation`, `fetch_conversations`, les réponses `conversation` et `conversations`, `conversation_opened`, `conversation_closed` ; le chat entier dans une conversation, par les messages existants ; non-lus des conversations dans `welcome` et en direct ; conversation à deux invisible chez l'autre jusqu'au premier message ; masquée puis revenue au premier message ; filtre `place = 'layout'` ; journaux sans contenu.
  - **Tests** : fonctions pures de `rights/direct.rs` (participant ou non, admin non participant, soi-même). Vrai serveur : ouvrir deux fois rend la même conversation, dans les deux sens ; s'écrire à soi-même refusé ; membre hors ligne qui retrouve message et non-lu à sa connexion ; envoyer, modifier, supprimer, réagir, répondre, épingler (51ᵉ refusé), chercher, envoyer un fichier avec « Fichiers » désactivé dans les canaux ; fichier compté dans le quota de son auteur et le total ; GIF envoyé absent de la banque ; `@tous` sans mention ; mention d'un non-participant non retenue ; admin qui supprime le message d'un autre : refusé ; tiers et admin non participants : chaque requête du chat répond comme pour un identifiant inconnu, et ils ne reçoivent aucune diffusion, et `GET /files/` d'un fichier de la conversation leur répond `404` ; conversation neuve : l'autre ne reçoit rien avant le premier message ; aucune rétention de canal ne touche une conversation, historique gardé sans limite (F329) ; conversation masquée : aucune diffusion (modification, réaction, épinglé) avant ce qui la fait réapparaître ; liste triée par dernier message, page de 50 puis suite ; masquer vaut encore après une reconnexion, tombe au message suivant et à un `open_direct` ; vocal, partage d'écran, modération vocale et réglages de canal sur le `ChannelId` d'une conversation : `not_found`, participant compris ; la disposition, le miroir, `read_config`, la recherche du serveur, `heaviest_channels` et `largest_files` ne montrent aucune conversation ; `apply_config` ne supprime aucune conversation ; redémarrage : tout est retrouvé ; journal capturé : ni texte ni nom de fichier.
  - **Refusé si** : un message de chat doublé pour les conversations ; un second filtre de disposition ; un droit lu hors de `rights`.
  - **Dépend de** : T117, T119.
- [x] **T121** — Client : réglage des sons. F357 à F359, F360 (les deux sons et l'ordre) ; F59, F60, F62, F138 étendues.
  - **Fichiers** : `crates/client-core/` : `audio/cue.rs`, `audio/` (lecteur), `app/model/alerts.rs`, `app/model/voice.rs`, `app/model/settings*`, `app/view/settings*`, `app/intent.rs`, `settings/` (`audio.json`), `i18n/` ; `crates/client/src/views/settings*`.
  - **Contenu** : `CueKind::DirectMessage` et `CueKind::Message` (formes générées, « Message » à demi-volume) ; cinq catégories ; interrupteur par son et par catégorie, gardés dans `audio.json` ; `cue_allowed` étendue, copie de `CuePlayer` retirée ; « Écouter » ; fonction pure qui choisit le son d'un message (message privé, mention, message). Les déclencheurs des deux nouveaux sons arrivent avec T130.
  - **Tests** : `cue_allowed` pour chaque son : général, catégorie, son, casque coupé, « Ne pas déranger » ; catégorie coupée puis rétablie : chaque son retrouve son réglage ; chaque `CueKind` appartient à une catégorie et une seule (`match` exhaustif) ; les 21 formes sont distinctes deux à deux ; « Message » à la moitié de l'amplitude ; « Écouter » joue tout coupé et en « Ne pas déranger » ; réglages relus après relance ; ordre des trois sons d'un message.
  - **Refusé si** : un son décidé hors de `cue_allowed` ; un fichier son embarqué ; une allocation dans le rappel audio.
  - **Dépend de** : rien.

### Étape 71 — Groupes côté serveur, arrière-plan côté client (2 agents)

- [x] **T122** — Serveur : groupes, « écrit… », accusés de lecture. F318 à F320, F327, F328, F333 (côté serveur) ; F286 étendue.
  - **Fichiers** : `crates/server/` : `direct/`, `rights/direct.rs`, `hub/` (visibilité d'un Invisible pour « écrit… » et accusés), `chat/` (plancher d'arrivée), `storage/sqlite/` ; `docs/PROTOCOL.md`.
  - **Contenu** : `create_group`, `add_participant`, `remove_participant`, `rename_conversation`, `leave_conversation`, `conversation_updated` ; gestionnaire et sa succession ; plancher d'arrivée appliqué à l'historique, aux épinglés, à la recherche, aux messages cités et aux non-lus ; suppression du groupe et de ses fichiers au dernier départ ; `typing` relayé aux participants connectés, borné en fréquence ; `read_receipt` et `seen` publiés par `mark_read`.
  - **Tests** : fonctions pures : gestionnaire suivant, groupe plein, nom affiché. Vrai serveur : groupe de 3, de 10, 11ᵉ refusé (`conversation_full`) ; 101ᵉ groupe refusé ; non-gestionnaire qui ajoute, retire, renomme : refusé ; nom de 64 caractères, 65 refusé, vide retire le nom ; ajouté : ne lit rien d'avant, par chaque requête de lecture ; cité d'avant : indisponible ; retiré : plus rien, plus aucune diffusion, `/files/` en `404` ; fichier d'avant l'arrivée : `/files/` en `404` ; `typing` non relayé vers celui chez qui un message privé n'est pas encore apparu ; rajouté : depuis la nouvelle arrivée ; gestionnaire qui quitte : le plus ancien le devient ; dernier qui quitte : messages et blobs partis du disque ; groupe réduit à deux distinct du message privé de la paire ; quitter un message privé à deux refusé ; `typing` reçu par les autres seulement, pas par un non-participant, pas d'un Invisible hors vocal, rien en base ; plus de 1 `typing` par 3 s ignoré ; journal capturé : ni nom de groupe ni liste de participants ; accusé qui avance en direct, absent pour un Invisible hors vocal (ses non-lus avancent quand même), publié à son retour à un statut visible, à sa connexion suivante sous un statut visible, ou à son entrée en vocal ; `mark_read` sans effet : rien ; groupe masqué : ni `conversation_updated` ni `read_receipt`.
  - **Refusé si** : le plancher appliqué par une requête et pas par une autre ; un `typing` gardé.
  - **Dépend de** : T120.
- [x] **T123** — Client : icône, arrière-plan, pastille, démarrage. F350 à F356, F324 (marquer lu au premier plan) ; F129 étendue.
  - **Fichiers** : `crates/platform/` (`tray/`, `badge/`, `autostart/`, `window/`, `Cargo.toml`) ; `crates/client-core/` : `desktop/` (nouveau), `app/intent.rs`, `app/model/` (`desktop.rs` nouveau, réglages), `app/view/`, `settings/` (`interface.json`), `i18n/desktop.rs` ; `crates/client/src/` : `main.rs`, `views/settings*` ; `scripts/bundle-macos.sh` si le paquet doit changer ; `CLAUDE.md` (la parenthèse des appels système de `crates/platform` gagne l'icône, les notifications, la pastille et le démarrage).
  - **Contenu** : traits `TrayIcon`, `AppBadge`, `Autostart` et leurs implémentations ; fonction pure état vocal → image de l'icône ; fonction pure état → menu (libellés, coché, inactif) ; `Intent::Quit` ; croix qui cache ou quitte ; un seul chemin pour rouvrir (icône, « Ouvrir Disvoice », Dock, second lancement, lien d'invitation) ; fenêtre au premier plan connue de `client-core`, et `mark_read` envoyé seulement fenêtre au premier plan et lieu affiché (F324) ; sous Windows, fenêtre cachée et repli « fenêtre réduite » derrière le même trait ; pastille calculée par une fonction pure à partir des non-lus existants (mentions, réponses) ; « Lancer au démarrage » et « Démarrer réduit » ; réglages grisés là où un trait répond « indisponible ».
  - **Tests** : image de l'icône pour chaque état vocal (casque coupé l'emporte, coupé par un admin) ; menu pour chaque état, dans les deux langues, « Couper le micro » inactif coupé par un admin ; chaque entrée du menu envoie l'`Intent` de son bouton ; croix : cache quand coché, quitte quand décoché ou icône indisponible ; `Quit` quitte le vocal et déconnecte ; pastille : nombre, « 99+ », point, rien ; point de l'icône de zone de notification dans les deux premiers cas ; fenêtre cachée ou en arrière-plan : aucun `mark_read`, le message reste non lu, puis le lieu est marqué lu au retour au premier plan ; « Démarrer réduit » inactif quand l'icône est indisponible ; case de démarrage qui suit la source de test, « Démarrer réduit » inactif sans elle ; lancement réduit : fenêtre non montrée. Avec les implémentations de test ; le vrai système n'est vu qu'aux essais.
  - **Refusé si** : un appel système hors de `crates/platform` ; un clic simulé ; le client qui interroge le système dans la tâche de l'interface.
  - **Dépend de** : T116.

### Étape 72 — Blocage côté serveur, messages privés côté client (2 agents)

- [x] **T124** — Serveur : blocage, refus, recherche de membres, bannissement, `[direct_messages]`. F321 (recherche), F332, F334 à F340, F367 (`enabled`, `groups`) ; F76 étendue.
  - **Fichiers** : `crates/server/` : `direct/`, `rights/direct.rs`, `moderation/` (bannissement et conversations), `profile/` (`direct` d'une fiche), `config/`, `mirror/`, `provisioning/`, `hub/`, `storage/sqlite/`, migration `0018` ; `disvoice.toml` d'exemple ; `docs/PROTOCOL.md`.
  - **Contenu** : `block_user`, `unblock_user`, `fetch_blocked`, `set_direct_policy`, `search_members` ; `welcome.direct_policy` et `welcome.blocked` ; `Profile.direct` ; refus `direct_unavailable` identique pour blocage et refus ; lecture seule quand l'autre est banni, levée au débannissement ; gestionnaire banni remplacé ; « écrit… » et accusés coupés entre bloqués ; `[direct_messages] enabled` et `groups` lus, écrits, comparés, planifiés, appliqués à chaud, diffusés par `server_features_changed` ; refus `direct_messages_disabled` et `groups_disabled`.
  - **Tests** : fonctions pures : ouvrir et écrire pour chaque couple (bloqué, bloquant, refus, admin, banni, désactivé). Vrai serveur : bloqué qui écrit : `direct_unavailable`, et sa vue de mon profil, de mon statut et de ma présence est identique octet pour octet avant et après ; bloquant qui écrit : refusé aussi ; débloqué : rouvert ; bloqué qui crée un groupe avec moi ou m'y ajoute : refusé ; groupe partagé : ses messages arrivent, mon non-lu ne monte pas, même s'il me mentionne ou me répond, et mon masquage ne tombe pas ; `seen` à `null` de l'un pour l'autre après une reconnexion ; groupe dont il ne reste que des bannis : le plus ancien en est le gestionnaire ; gestionnaire débanni : il ne le redevient pas ; canal : rien ne change ; 101ᵉ blocage refusé ; se bloquer refusé ; blocage gardé après un renommage et un redémarrage ; deux membres sans lien s'écrivent sans accord préalable ; refus : nouvelle conversation et ajout refusés, premier message dans une conversation ouverte avant le refus mais où rien n'a été envoyé refusé aussi, conversation dont tous les messages ont été supprimés toujours ouverte, conversation existante toujours ouverte, admin passe, je peux écrire le premier ; `search_members` : règle de F221, 25 au plus, hors ligne compris, ni moi ni les bannis, Invisible trouvé comme un hors-ligne ; banni : conversation en lecture seule pour l'autre, rien pour lui, rouverte au débannissement ; expulsé : rien ne change ; désactivation : chaque requête refusée (sauf `fetch_conversations`, page vide, et les requêtes de blocage et de `direct_policy`, toujours servies), suppression de son propre message refusée aussi, rien d'effacé, tout revenu à la réactivation, changement vu en direct ; plan de configuration sans suppression.
  - **Refusé si** : un code d'erreur, un champ ou une diffusion propre au blocage, hors la coupure de « écrit… » et des accusés (le refus d'écrire est `direct_unavailable` dans les deux cas ; la limite connue est écrite dans `docs/PROTOCOL.md`).
  - **Dépend de** : T122.
- [x] **T125** — Client : messages privés à deux. F315 à F317, F322 à F326, F329, F333, F378 (« Envoyer un message privé ») ; F35, F153, F168 à F171, F174, F177, F180, F236, F249, F307 étendues.
  - **Fichiers** : `crates/client-core/` : `state/` (`conversations.rs` nouveau), `app/model/` (`conversations.rs` nouveau, `events.rs`, `slots*`, `home*`, `member_card.rs`), `app/view/` (`conversations.rs` nouveau, `chat.rs`, `home*`, `member_card.rs`), `app/intent.rs`, `i18n/direct.rs` ; `crates/client/src/views/` (`conversations.rs` nouveau, panneau des salons, fil, accueil, `member_card.rs`).
  - **Contenu** : la fonction unique du lieu affiché ; section « Messages privés » (lignes, extrait, pastille, « Voir plus », vide) ; fil d'une conversation avec tout le chat, fichiers et GIF de la banque compris, quel que soit le réglage « Fichiers » des canaux ; colonne de droite : participants ; masquer ; non-lus de conversation comptés comme mentions personnelles sur la carte, dans les tris, dans la bande de chiffres, dans « On parle de vous » et dans la pastille de l'application (fonction de T123) ; bouton de la fiche.
  - **Tests** : lieu affiché pour un canal, une conversation, un identifiant inconnu ; modèle de vue de la section pour 0, 1, 50 et 51 conversations ; extrait « Vous : » ; tri après un message reçu ; conversation qui apparaît au premier message reçu ; masquée puis revenue, au message reçu et en la rouvrant par la fiche ; « Joindre » et GIF présents dans une conversation quand les fichiers sont désactivés dans les canaux ; pastille de l'application avec un message privé non lu ; compteur de la carte, tri et accueil non calme avec un seul message privé non lu ; `@tous` non proposé et non mis en évidence ; saisie des mentions limitée aux participants ; pseudo ou photo changés vus dans la liste et le titre ; fiche : bouton présent pour un autre, absent pour moi. Intégration : deux clients sans interface s'écrivent, l'un hors ligne retrouve ses non-lus.
  - **Refusé si** : une copie de `ChannelChat` ; un compteur recalculé hors du modèle ; de la logique dans `crates/client`.
  - **Dépend de** : T120, T123 (pastille).

### Étape 73 — Rétention côté serveur, groupes côté client (2 agents)

- [x] **T126** — Serveur : rétention, stockage, nettoyage, tri des amis. F367 (`keep`), F368 à F370, F373 (côté serveur) ; F76, F255, F256, F258, F259 étendues.
  - **Fichiers** : `crates/server/` : `cleanup/`, `storage.rs`, `storage/sqlite/`, `config/`, `mirror/`, `provisioning/`, `direct/` (`direct_peers`), `net/handshake.rs`, migration `0019` ; `docs/PROTOCOL.md`.
  - **Contenu** : `keep` lu, écrit, comparé, planifié (raccourcir = suppression au sens de F89 quand des messages partiraient) ; passe de rétention des conversations, par lots, épinglés épargnés, diffusée aux participants ; ligne `direct_messages` du stockage ; `CleanupTarget::DirectMessagesOlderThan` avec son aperçu ; `direct_peers` du `welcome`, 200 au plus.
  - **Tests** : fonction pure : ce qui part pour une durée donnée. Vrai serveur : message de 8 jours parti avec son blob sous `keep = 7`, message de 6 jours gardé, épinglé gardé ; `keep = "forever"` : rien ne part ; participants connectés prévenus ; `keep` raccourci dans le plan : marqué suppression, refusé sans `allow_deletions` ; allongé : pas une suppression ; rétention active messages privés désactivés ; aperçu du nettoyage égal à ce qui part ensuite ; nettoyage par un membre refusé ; « vider un canal » et « fichiers anciens » ne touchent aucune conversation ; totaux du stockage exacts après envois et suppressions, et aucun identifiant de conversation dans la réponse ; `direct_peers` : ordre par nombre de messages à deux, groupes ignorés, 201 pairs donnent 200.
  - **Refusé si** : une seconde fonction de suppression de messages ; une passe en une seule transaction ; un total qui laisse deviner une conversation.
  - **Dépend de** : T117, T124.
- [x] **T127** — Client : groupes, « écrit… », « Vu ». F318 à F321, F327, F328, F331 (choix des membres), F333 ; F286 étendue.
  - **Fichiers** : `crates/client-core/` : `state/conversations.rs`, `app/model/` (`conversations.rs`, `member_picker.rs` nouveau, `events.rs`), `app/view/` (`conversations.rs`, `member_picker.rs` nouveau, `chat.rs`), `app/intent.rs`, `i18n/direct.rs` ; `crates/client/src/views/` (`member_picker.rs` nouveau, `conversations.rs`, fil).
  - **Contenu** : « + » et choix des membres (connectés, recherche, phrase sur le chiffrement, un = message privé, plusieurs = groupe) ; nom d'un groupe sans nom ; ligne à deux avatars ; gestion par le gestionnaire (ajouter, retirer, renommer) ; quitter avec confirmation ; lignes discrètes d'arrivée, de départ, de retrait et de renommage ; « écrit… » émis à la frappe (un envoi par 3 s) et affiché 6 s ; « Vu » et « Vu par ».
  - **Tests** : nom affiché pour 2, 3, 12 participants et avec un nom ; choix : 9 cochés au plus, le 10ᵉ refusé avec le texte ; recherche vide, 25 résultats ; actions du gestionnaire absentes pour un autre ; « Quitter ce groupe ? » : « Annuler » n'envoie rien ; phrase sur le chiffrement présente en haut du choix ; « Vu par » et « écrit… » avec le nouveau pseudo après un renommage ; texte de « écrit… » pour 1, 2, 3 personnes, disparu après 6 s (horloge de test) et à l'envoi ; un seul `typing` émis sur 3 s de frappe, aucun en Invisible hors vocal ; « Vu » sous le bon message, qui avance ; « Vu par » à 3 pseudos puis « et {n} autres » ; lignes discrètes non gardées après un rechargement de l'historique ; retiré d'un groupe affiché : le fil se ferme.
  - **Refusé si** : une horloge réelle dans un test ; la règle du gestionnaire tenue par le client seul.
  - **Dépend de** : T122, T124, T125.

### Étape 74 — Photo du serveur côté serveur, blocage côté client (2 agents)

- [x] **T128** — Serveur : photo du serveur. F361, F362, F365, F366, F367 (`server_photo`) ; F76 étendue.
  - **Fichiers** : `crates/server/` : `profile/` ou `server_photo/` (nouveau), `files/` (`upload`, `quota.rs`, service de `/avatars`), `rights.rs`, `config/`, `mirror/`, `provisioning/`, `storage.rs`, `storage/sqlite/`, `net/handshake.rs`, migration `0020` ; `docs/PROTOCOL.md`.
  - **Contenu** : cible d'envoi `server_photo` ; `set_server_photo`, `remove_server_photo`, `server_photo_changed` ; `ServerSnapshot.photo` ; réglage `server_photo` lu, écrit, planifié, appliqué à chaud ; ligne `server_photo_bytes` du stockage ; ancienne photo effacée.
  - **Tests** : envoi par un admin : diffusé, relu au `welcome`, servi avec le jeton, refusé sans ; par un membre : `forbidden` ; 256 Kio accepté, un octet de plus refusé ; GIF et fichier quelconque refusés par leur début ; quota total juste au-dessous et juste au-dessus, quota d'aucun membre touché ; remplacement : ancien blob parti du disque ; retrait ; désactivée : `ServerSnapshot.photo` à `null`, `server_photo_changed` avec `null` à tous, `/avatars/` en `404`, envoi refusé (`server_photo_disabled`), photo revenue à la réactivation ; rétention et chaque nettoyage : photo intacte ; redémarrage.
  - **Refusé si** : une seconde route de service ; un décodage ; un quota compté hors de `files/quota.rs`.
  - **Dépend de** : T126 (ordre des migrations).
- [x] **T129** — Client : blocage, refus, lecture seule, désactivation. F331 (page de profil), F332, F335 à F340, F378 (« Bloquer », états du bouton) ; F304, F305, F310 étendues.
  - **Fichiers** : `crates/client-core/` : `state/` (bloqués, politique, fonctions du serveur), `app/model/` (`conversations.rs`, `member_card.rs`, `profile.rs`, `events.rs`), `app/view/` (`conversations.rs`, `chat.rs`, `member_card.rs`, `profile.rs`), `app/intent.rs`, `i18n/direct.rs` ; `crates/client/src/views/` (`member_card.rs`, `profile.rs`, fil, `conversations.rs`).
  - **Contenu** : « Bloquer » et « Débloquer » dans la fiche ; « Membres bloqués » et « Refuser les messages privés » dans la page de profil, par serveur, avec la phrase sur le chiffrement ; saisie remplacée (bloqué par moi, autre banni) ; refus « MP impossible. » affiché sans détail ; bouton de la fiche grisé avec son explication ; messages privés ou groupes désactivés : section, « + », bouton et groupes cachés, à chaud ; message d'un bloqué dans un groupe : ni non-lu ni pastille.
  - **Tests** : modèle de la saisie pour chaque état (ouverte, bloqué par moi, autre banni) ; fiche : chaque état du bouton ; liste des bloqués après blocage, déblocage, renommage du bloqué ; refus coché relu après reconnexion ; phrase sur le chiffrement présente à côté de « Refuser les messages privés » ; textes des limites (100 bloqués, 100 groupes) ; erreur `direct_unavailable` → « MP impossible. » ; désactivation reçue en direct : section partie, conversation affichée fermée ; groupes désactivés : groupes partis, messages privés à deux restés ; non-lu d'un groupe inchangé par le message d'un bloqué.
  - **Refusé si** : un texte qui dit au bloqué qu'il l'est ; un état décidé par le client contre la réponse du serveur.
  - **Dépend de** : T124, T127.

### Étape 75 — Notifications, outils (2 agents)

- [ ] **T130** — Client : notifications système. F341 à F349, F354 (lieux réglés sur « Rien »), F360 (déclencheurs) ; F61, F65, F115, F129, F164, F215, F216, F291 modifiées.
  - **Fichiers** : `crates/platform/` (`notify/`, `tray/windows.rs` pour la bulle de repli, `Cargo.toml`) ; `crates/client-core/` : `notify/` (nouveau), `desktop/` (`Notifier`), `settings/` (`notifications.json`), `app/model/` (`notifications.rs` nouveau, `alerts.rs`, `events.rs`, `desktop.rs`, `home*`), `app/view/`, `app/intent.rs`, `i18n/notifications.rs` ; `crates/client/src/` : `main.rs`, `views/` (`notifications.rs` nouveau, `settings*`, menus du canal, de la conversation et du serveur) ; `scripts/bundle-macos.sh` et le paquet Windows si l'identifiant d'application le demande.
  - **Contenu** : `notify::decide` ; niveaux par serveur, canal et conversation, avec héritage, gardés dans `notifications.json`, oubliés avec le serveur ; menu « Notifications » et cloche barrée ; onglet « Notifications » (la case de F216 y passe) ; texte d'une notification (auteur, lieu, aperçu, « Nouveau message ») ; clic : fenêtre rouverte par le chemin de T123, serveur et lieu ouverts ; sous Windows, toast et repli « bulle de l'icône » derrière le même `Notifier` ; autorisation demandée au premier lancement, état affiché, « Ouvrir les réglages du système » ; sons « Message privé » et « Message » déclenchés ; son de mention muet quand le lieu est affiché au premier plan ; pastille et accueil sans les lieux réglés sur « Rien ».
  - **Tests** : `decide`, table complète : genre de message (privé, mention, `@tous`, réponse, ordinaire) × niveau (hérité ou non) × premier plan et lieu affiché × statut × auteur bloqué × réglages ; mention d'un membre bloqué dans un canal : prévient comme avant ; un message = une notification au plus ; mon propre message : rien ; message de l'historique : rien ; héritage canal → serveur → défaut, conversation « Tout » sauf serveur « Rien » ; « Rien » : pas de pastille, pas dans le compteur de la carte, de la pastille de l'application ni de l'accueil ; texte pour chaque genre de lieu, spoiler masqué, 100 caractères, fichier sans texte, aperçu masqué ; clic vers un lieu disparu : le serveur s'ouvre ; autorisation refusée, indisponible : textes de l'onglet ; réglages relus après relance, effacés avec le serveur ; son choisi selon F360 ; notification toujours muette. Avec le `Notifier` de test.
  - **Refusé si** : une décision prise hors de `decide` ; un niveau envoyé au serveur ; la boîte d'autorisation validée par l'agent.
  - **Dépend de** : T118, T121, T123, T129.
- [x] **T131** — MCP, bot, ligne de commande. F371 ; F90, F262, F330 (outils), F331 (`README.md`).
  - **Fichiers** : `crates/client-core/src/admin_tools/`, `crates/mcp/`, `crates/bot/`, `crates/client-cli/` ; `docs/MCP.md`, `docs/BOT.md`, `README.md`.
  - **Contenu** : `read_storage` avec la ligne des messages privés et la photo du serveur ; `plan_cleanup` et `apply_cleanup` avec la purge des messages privés, pour le MCP et pour le bot (avec sa confirmation) ; `[direct_messages]` et `server_photo` dans la description de `read_config` et `plan_config` ; le bot et la ligne de commande ignorent tout ce qui touche une conversation ; phrase sur le chiffrement dans le `README.md`.
  - **Tests** : chaque outil contre un vrai serveur ; purge refusée sans `allow_deletions` ; aucune réponse d'outil ne contient un texte, un nom de fichier, un nom de groupe ni un participant d'une conversation (serveur rempli pour le test) ; message privé écrit au bot : aucune réponse, aucune commande exécutée ; `disvoice-cli` : aucune conversation dans ses listes.
  - **Refusé si** : un outil qui ouvre, liste ou lit une conversation.
  - **Dépend de** : T126, T128.

### Étape 76 — Photo du serveur, amis en ligne (2 agents)

- [ ] **T132** — Client : photo du serveur, stockage, purge. F361 à F366, F369, F370 (côté client), F377 (photo du serveur) ; F65, F160, F169, F174, F180, F255, F256, F301 étendues.
  - **Fichiers** : `crates/client-core/` : `profile/photo.rs` (réemploi), `state/`, `library/` ou `cache/` (dernière photo de chaque serveur), `app/model/` (`server_photo.rs` nouveau, `storage*`, `home*`), `app/view/`, `app/intent.rs`, `i18n/server_photo.rs` (nouveau) ; `crates/client/src/views/` (`widgets.rs`, menu du serveur, accueil, panneau des salons, onglet « Stockage », réglages).
  - **Contenu** : « Photo du serveur » dans le menu du serveur (choisir, aperçu, « Enregistrer », retirer avec confirmation), pour un admin ; tuile du serveur à photo ou à initiales, même forme, partout où les initiales sont dessinées ; dernière photo gardée sur le disque pour un serveur non connecté, mise à jour ou effacée à la connexion, oubliée avec le serveur ; « Masquer les photos » ; lignes « Messages privés » et « Photo du serveur » du stockage ; nettoyage « Supprimer les messages privés de plus de N jours » avec aperçu et confirmation.
  - **Tests** : préparation : mêmes cas que la photo de profil, par la même fonction ; menu absent pour un membre et quand la photo est désactivée ; tuile : photo, initiales, masquée (aucun téléchargement) ; changement reçu en direct ; serveur hors ligne : photo du disque, effacée quand le serveur n'en a plus ; modèle des deux lignes du stockage ; aperçu de purge affiché avant la confirmation, rien n'est envoyé sans elle.
  - **Refusé si** : une seconde préparation de photo ; une tuile dessinée à deux endroits ; une photo téléchargée quand elles sont masquées.
  - **Dépend de** : T126, T128, T129 (fonctions du serveur côté client).
- [ ] **T133** — Client : amis en ligne, profil plus fluide. F372 à F377 ; F302, F304, F305 modifiées.
  - **Fichiers** : `crates/client-core/` : `app/model/` (`friends.rs` nouveau, `home*`, `profile.rs`), `app/view/` (`friends.rs` nouveau, `home*`, `profile.rs`), `app/intent.rs`, `i18n/friends.rs` (nouveau), `i18n/profile.rs` ; `crates/client/src/views/` (`home/friends.rs` nouveau, accueil, `profile.rs`, `member_card.rs` pour la confirmation d'un admin).
  - **Contenu** : section « Amis en ligne » (par serveur, tri de F373 à partir de `direct_peers`, « en vocal dans {salon} » cliquable, 10 puis « Voir tout ({n}) », clic : `open_direct`, et la fiche si les messages privés sont désactivés ou si la réponse est `direct_unavailable`) ; enregistrement des champs du profil à la sortie du champ et sur Entrée, « Enregistré ✓ », refus à côté du champ et ancienne valeur revenue ; boîte « Retirer la photo ? » pour ma photo et pour un admin qui retire celle d'un membre.
  - **Tests** : fonction pure du tri (messages, puis pseudo sans casse ni accents, puis sans message privé) ; section : serveur seul non listé, personne nulle part, Invisible absent, deux serveurs = deux lignes, 10 puis 11 ; salon invisible : pas de texte ; clic : message privé, ou fiche si désactivé ou refusé ; profil : sortie du champ et Entrée envoient, valeur inchangée n'envoie rien, « Enregistré ✓ » 2 s (horloge de test), refus : texte et ancienne valeur, lien ajouté ou retiré envoyé aussitôt, photo toujours par « Enregistrer » ; confirmation : « Annuler » et Échap n'envoient rien.
  - **Refusé si** : un tri fait dans la vue ; un bouton « Enregistrer » resté sur un champ de texte.
  - **Dépend de** : T125, T126, T129.

### Étape 77 — Recette

- [ ] **T134** — Recette V1.8 et version `0.8.0-beta.1`. F315 à F378 et exigences étendues.
  - **Fichiers** : `docs/v1.8/recette.md` (nouveau), `docs/RECETTE.md`, `docs/v1.8/essais.md`, `docs/ESSAIS.md`, `docs/PROTOCOL.md` (section « prévu » fondue dans le corps), `docs/PLAN.md`, `Cargo.toml`, `Cargo.lock`, `README.md` ; corrections des écarts trouvés.
  - **Contenu** : tableau exigence → test pour F315 à F378 et les exigences étendues ; cibles non fonctionnelles de la V1.8 mesurées ou notées non mesurées ; taille de l'image Docker ; liste des essais à la main rangée dans l'ordre d'une séance ; version `0.8.0-beta.1`. Pas de tag : il est posé par Bastien.
  - **Tests** : chaque test cité existe sous ce nom (vérifié par recherche) ; `cargo test --workspace` et les trois `clippy` de « À savoir pour la suite ».
  - **Refusé si** : une exigence sans test ni essai à la main nommé ; un essai déclaré fait.
  - **Dépend de** : T116 à T133.

## Boucle de travail

Le chef d'orchestre (session principale) ne code pas les tâches lui-même :

1. Il lance un agent Opus par tâche (deux en parallèle quand l'étape le prévoit), avec la tâche, les exigences F concernées et les fichiers autorisés.
2. L'agent implémente, fait passer `cargo fmt`, `cargo clippy` et `cargo test`, lance le skill `code-review` sur ses changements (depuis `HEAD`), corrige ce qu'il juge fondé, puis rend la main avec un rapport : ce qui est fait, ce qui ne l'est pas, les remarques de revue écartées et pourquoi. Il ne commite pas.
3. Pour une grosse tâche seulement (protocole, serveur ou droits touchés, plusieurs crates, ou plus de 300 lignes de diff), un sous-agent Fable relit le diff sans voir ce rapport : exigences F, `CLAUDE.md`, « Refus à la relecture » de la version en cours. Ce qu'il trouve de fondé retourne à l'agent Opus. Sinon, le chef d'orchestre passe directement au point 4.
4. Le chef d'orchestre vérifie : relit le diff, relance build, lint et tests lui-même, compare aux exigences F. Si c'est insuffisant, il renvoie l'agent corriger.
5. Il coche la tâche, la déplace dans `historique.md` du dossier de la version en cours, note les décisions dans son `decisions.md` et les essais à la main dans son `essais.md`, avec une ligne dans la liste vivante [ESSAIS.md](ESSAIS.md), commite le code et ses documents ensemble, pousse sur `main` une seule fois par tâche (une seule fois par étape quand deux agents travaillent en parallèle), supprime le worktree de l'agent (`git worktree remove`, la branche reste), puis lance la tâche suivante. Filet de sécurité : `scripts/clean-worktrees.sh`, lancé par un hook Claude local, retire les worktrees propres déjà fusionnés et vide le `target/` des autres après une heure sans activité.
