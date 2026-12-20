# Disvoice V1.8 — Plan d'implémentation

Partie V1.8 de [PLAN.md](../PLAN.md). Toutes les tâches sont faites : [historique.md](historique.md).

## V1.8

« Rester joignable » : messages privés et groupes, blocage, notifications système, arrière-plan avec icône de zone de notification, réglage des sons, photo du serveur, amis en ligne, profil plus fluide. Exigences F315 à F378 de [SPEC.md](../SPEC.md), F33 à F35, F59 à F62, F65, F76, F90, F114 à F116, F129, F138, F153, F160, F164, F168 à F171, F174, F177, F180, F215 à F218, F220, F223, F236, F249, F255, F256, F258, F259, F262, F286, F291, F301, F302, F304, F305, F307 et F310 étendues ou modifiées. Choix fonctionnels arrêtés : `docs/v1.8/spec.md`, qui fait foi. Protocole 9 : [PROTOCOL.md](../PROTOCOL.md), « Messages privés (F315 à F340) » et « Photo du serveur (F361 à F366) ». Choix techniques et choix de cadrage à valider : [v1.8/decisions.md](decisions.md). Version visée à la fin : `0.8.0-beta.1`.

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

Code jetable, dans des `examples/` sur une branche `proto/v1.8` qui n'est pas fusionnée. Seules les mesures entrent dans [v1.8/decisions.md](decisions.md).

| Prototype | Ce qu'on mesure | Critère de réussite | Repli si le critère n'est pas atteint |
| --- | --- | --- | --- |
| **T116** — icône, fenêtre cachée, pastille, démarrage | macOS, exemple GPUI de `crates/client/examples`, code écrit avec `objc2` et `objc2-app-kit`. (a) `NSStatusItem` créé, image changée 100 fois : durée de l'appel. (b) Fenêtre fermée par `on_window_should_close` puis cachée (`orderOut`), rouverte par le code que le clic appellera : durée, cadre et écran retrouvés, 20 fois. (c) Processus vivant fenêtre cachée : part de cœur sur 60 s. (d) Pastille du Dock : nombre, « 99+ », point, rien, relus par `badgeLabel`. (e) `SMAppService.mainApp` depuis le `.app` signé ad hoc : inscrire, lire l'état, retirer. Windows : le même exemple avec `Shell_NotifyIconW`, `ShowWindow`, `ITaskbarList3::SetOverlayIcon` et la clé `Run`, compilé par la CI seulement. | (a) Moins de 50 ms au p99. (b) Moins de 500 ms, cadre identique au pixel, 20 fois sur 20, sans quitter. (c) Moins de 1 % d'un cœur. (d) Les quatre états relus tels qu'écrits. (e) Les trois appels réussissent et l'état lu suit. La CI compile l'exemple Windows. | (a) ou (b) en échec avec le code direct : crates `tray-icon` et `muda`, ligne dans les dépendances. Toujours en échec sur un système : pas d'icône sur ce système, F350 y est grisée et la croix quitte (déjà prévu par F350). Fenêtre non cachable sous Windows : elle est réduite au lieu d'être cachée, noté « à valider par Bastien ». (c) en échec : le client cesse de dessiner fenêtre cachée ; sinon noté et mesuré à la recette. (d) en échec : pas de pastille sur ce système, noté dans les essais. (e) en échec : fichier `LaunchAgents` de la session ; en échec aussi : réglage grisé sur macOS, noté « à valider par Bastien ». |
| **T117** — coût des messages privés | Base générée : 2 000 membres, 1 000 conversations pour un même membre, 1 000 000 de messages privés et 1 000 000 de messages de canaux. (a) Première page de la liste des conversations (50). (b) Non-lus de ce membre à la connexion. (c) Passe de rétention qui retire 200 000 messages pendant qu'une autre connexion lit un historique : latence de cette lecture. (d) Octets par message privé et par message de canal (taille de la base divisée par le nombre de lignes, index compris). (e) Lecture de la disposition avec 100 000 conversations dans `channels`. | (a) Moins de 50 ms au p95. (b) Moins de 50 ms au p95. (c) Moins de 50 ms au p95 pendant toute la passe. (d) Moins de 1,2 fois. (e) Moins de 10 ms, comme sans conversation. | Les mesures (a) et (b) se font avec ce que le plan retient déjà : dernière activité gardée dans `conversations`, non-lus bornés aux 100 conversations les plus récentes (`MAX_UNREAD_CONVERSATIONS`). (a) Dernière activité recopiée par participant dans `conversation_members`, avec un index couvrant (membre, masquée, activité). (b) Compteur de non-lus tenu par participant, mis à jour à l'envoi, au lieu d'être compté à la connexion. (c) Lots de 500 messages par transaction, puis de 100, avec une pause entre deux lots. (d) Un index en moins, choisi d'après le plan des requêtes. (e) Index partiel sur `place = 'layout'`. Si (c) ou (e) ne tiennent toujours pas : tables de messages à part pour les conversations, et le plan est repris avant T120. |
| **T118** — notifications système | macOS, exemple lancé depuis un `.app` signé ad hoc (script de `scripts/bundle-macos.sh`), code écrit avec `objc2-user-notifications`. (a) Demande d'autorisation : réponse reçue, accordée ou refusée, sans plantage ; état relu. (b) Si accordée : 20 notifications muettes, délai entre la demande et la fin de `add`. (c) Même exemple lancé hors paquet (`cargo run`) : pas de plantage, « indisponible ». (d) Le délégué reçoit l'ouverture d'une notification (déclenchée à la main, essai T118.2). Windows : toast WinRT par `CreateToastNotifierWithId`, identifiant d'application inscrit dans `HKCU\Software\Classes\AppUserModelId`, compilé par la CI seulement. | (a) Réponse en moins de 5 s après le choix, état relu identique. (b) Moins de 1 s au p95, 20 sur 20 sans erreur. (c) Aucun plantage. (d) Non mesuré par l'agent : vu à l'essai T118.2. La CI compile l'exemple Windows. | macOS, autorisation impossible avec la signature ad hoc : pas de notification sur macOS tant qu'il n'y a pas de Developer ID ; l'onglet affiche « Indisponible sur ce système. », la pastille et le son restent ; noté « à valider par Bastien ». Windows, toast non affiché ou clic non reçu client caché : bulle de l'icône (`Shell_NotifyIconW`, `NIF_INFO`), dont le clic est reçu par la fenêtre de l'icône. Aucune API dépréciée (`NSUserNotification`) n'est utilisée. |

T116 et T118 sont mesurés sous macOS par l'agent, fenêtre ouverte le moins longtemps possible, sans clic ni frappe simulés, et sans répondre à une boîte du système : ce qui demande un clic (icône, menu, notification, autorisation) ne se vérifie qu'à la main ([v1.8/essais.md](essais.md)), comme tout le comportement sous Windows. Ces essais se font à la séance de fin, sur le client fini : T123 et T130 livrent donc, derrière le même trait, le chemin principal et le repli de chaque système (fenêtre réduite et bulle de l'icône sous Windows), et le choix entre les deux se fait d'après les essais, par une constante de `crates/platform`. T117 n'ouvre aucune fenêtre.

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

Ceux des versions précédentes s'appliquent ([v1.2/plan.md](../v1.2/plan.md) à [v1.7/plan.md](../v1.7/plan.md)), avec `docs/v1.8/spec.md` comme périmètre. S'ajoutent :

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
- Une dépendance ajoutée sans sa ligne dans [v1.8/decisions.md](decisions.md) ; un champ, une migration ou un chemin de code gardé pour un ancien client ou une ancienne base.
- Hors périmètre : appels ou vocal dans une conversation, chiffrement de bout en bout, demandes de message privé, conversations entre serveurs, réponse depuis une notification, notifications poussées client fermé, réglage de sons par serveur, sons importés, recadrage à la main.

### Étape 68 — Prototypes (2 agents)

T116 et T117 sont faites : [historique.md](historique.md).

### Étape 69 — Notifications (prototype), protocole (2 agents)

T118 et T119 sont faites : [historique.md](historique.md).

### Étape 70 — Messages privés côté serveur, sons côté client (2 agents)

T120 et T121 sont faites : [historique.md](historique.md).

### Étape 71 — Groupes côté serveur, arrière-plan côté client (2 agents)

T122 et T123 sont faites : [historique.md](historique.md).

### Étape 72 — Blocage côté serveur, messages privés côté client (2 agents)

T124 et T125 sont faites : [historique.md](historique.md).

### Étape 73 — Rétention côté serveur, groupes côté client (2 agents)

T126 et T127 sont faites : [historique.md](historique.md).

### Étape 74 — Photo du serveur côté serveur, blocage côté client (2 agents)

T128 et T129 sont faites : [historique.md](historique.md).

### Étape 75 — Notifications, outils (2 agents)

T130 et T131 sont faites : [historique.md](historique.md).

### Étape 76 — Photo du serveur, amis en ligne (2 agents)

T132 et T133 sont faites : [historique.md](historique.md).

### Étape 77 — Recette

T134 est faite : [historique.md](historique.md).
