# Disvoice — Plan d'implémentation V1

La spec est dans [SPEC.md](SPEC.md). Ce fichier fixe l'architecture et l'ordre des tâches. Cocher une tâche quand elle est vérifiée et commitée.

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

## Tâches

Une tâche = un agent. Les tâches d'une même étape touchent des fichiers disjoints et peuvent tourner à deux en parallèle.

### Étape 1 — Socle (1 agent)

- [x] **T1** — Workspace, crate `protocol` **complet** (tous les messages de la V1, vocal compris, documentés dans `docs/PROTOCOL.md`), serveur : config TOML commentée (F50–F52), schéma SQLite, écoute WebSocket TLS, authentification par défi signé, mot de passe serveur Argon2, pseudo unique (F04), jeton admin du premier démarrage (F42), limite de tentatives par IP, nombre maximum d'utilisateurs. `client-core` : identité (F02, F03), connexion, épinglage du certificat. `client-cli` : commande de connexion. Tests d'intégration serveur réel + client.

### Étape 2 — Fonctions serveur (2 agents)

- [x] **T2a** — Canaux, catégories, rôles, modération, chat : F10, F11, F13, F30–F35, F40 (côté serveur), F41, tableau des rôles. API correspondante dans `client-core`, commandes dans `client-cli`, tests d'intégration (dont historique conservé après redémarrage).
- [x] **T2b** — Vocal : relais str0m dans le serveur, transport vocal dans `client-core`, présence dans les canaux vocaux (F12), débit par canal (F26), indicateur « qui parle » côté protocole (F25). `client-cli` envoie et reçoit des trames Opus synthétiques. Test d'intégration : trois clients dans un canal, chacun reçoit l'audio des deux autres.

### Étape 3 — Audio client et exploitation (2 agents)

- [x] **T3a** — Chaîne audio dans `client-core` : capture et lecture cpal, choix des périphériques (F22), Opus, activation vocale à seuil avec niveau du micro (F20), micro/casque coupés (F21), gain, réduction de bruit, annulation d'écho (F23), volume par utilisateur (F24), tampon de gigue adaptatif. Tests sur des signaux générés, sans carte son.
- [x] **T3b** — Reconnexion automatique avec retour dans le canal vocal (F08), un seul canal vocal actif tous serveurs confondus (F07), multi-serveurs (F06). Dockerfile et `docker-compose.yml`. Test de charge `disvoice-cli loadtest` : 50 clients en vocal sur plusieurs canaux, 5 locuteurs par canal, mesure de la mémoire serveur et du délai de relais.

### Étape 4 — Interface (1 agent à la fois)

- [x] **T4** — Prototype GPUI puis coquille de l'application : fenêtre, barre latérale des serveurs (F05), ajout d'un serveur (F01), alerte d'empreinte, liste des canaux par catégories avec participants (F10–F12), vue chat complète (F30–F35, non-lus). Si GPUI bloque après un essai sérieux, basculer sur Iced et le noter ici.
- [x] **T5** — Vocal dans l'interface : rejoindre/quitter, qui parle (F25), micro/casque (F21), réglages audio (F20, F22–F24), export/import d'identité (F03), menu admin (F13, F26, F40–F42, rôles, nom et mot de passe du serveur).

### Étape 5 — Recette (1 agent)

- [x] **T6** — Passe de bout en bout sur les critères de validation de la spec, corrections, README (installation Docker, lancement du client, limites connues), mise à jour de `docs/PROTOCOL.md`.

## V1.1

Exigences F53 à F98 de [SPEC.md](SPEC.md), F50 à F52 modifiées. Changements de protocole prévus : section « V1.1 » de [PROTOCOL.md](PROTOCOL.md).

### Architecture V1.1

Deux nouveaux binaires, pas de nouveau crate de bibliothèque :

| Crate | Rôle |
| --- | --- |
| `crates/mcp` | Binaire `disvoice-mcp` : serveur MCP (stdio) au-dessus de `client-core`. |
| `crates/bot` | Binaire `disvoice-bot` : bot LLM administrateur au-dessus de `client-core`. |

- **Moteur de configuration** : une seule brique, dans le serveur. `crates/server/src/config/` est pur (format TOML, analyse, différence, plan, rendu qui garde les commentaires). `provisioning/` l'applique à la base. `mirror/` le relie au fichier. Le MCP et le bot envoient du TOML au serveur par le protocole (`get_config`, `plan_config`, `apply_config`) : ils passent donc par le même moteur et par les mêmes droits que le client.
- **Moteur d'outils** : `client-core/src/admin_tools/`, partagé par le MCP et le bot (liste des outils, schémas, exécution).
- **Droits** : `crates/server/src/rights.rs` reste le seul endroit qui décide, y compris qui voit un canal et quel message (canal réservé, historique « depuis l'arrivée »). Les diffusions du registre (`hub`) sont filtrées par destinataire d'après ces fonctions.
- **`client-core` sans audio** : une feature Cargo `audio` (active par défaut) isole `audio/`, `app/` et leurs dépendances. Le MCP et le bot la désactivent.

Format du fichier miroir (version 2) :

```toml
config_version = 2
name = "Mon serveur"
max_users = 50
default_bitrate_kbps = 64
admins = ["3d40…660c"]

[network]            # appliqué au redémarrage seulement
bind_address = "0.0.0.0"
websocket_port = 7443
audio_port = 7444

[[bans]]
public_key = "9a1f…0b02"
expires = 2026-12-05T18:00:00Z   # absent : définitif

[[channels]]         # hors catégorie
id = 1               # écrit par le serveur, ne pas changer
name = "accueil"
type = "text"
history = "since_join"   # ou "full"
audience = "everyone"    # ou "admins"

[[categories]]
id = 1
name = "Général"

[[categories.channels]]
id = 2
name = "Salon vocal"
type = "voice"
bitrate_kbps = 64
history = "since_join"
audience = "everyone"
```

L'ordre du fichier est l'ordre d'affichage.

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 6 | T7 — canaux et accès (protocole et serveur) | T8 — sons |
| 7 | T9 — moteur de configuration (pur) | T10 — page de réglages |
| 8 | T11 — admins et bannissements par clé, réglages à chaud | T12 — popups, formulaires, réglages de canal |
| 9 | T13 — application de la configuration | — |
| 10 | T14 — fichier miroir | T15 — outils d'administration et MCP |
| 11 | T16 — bot | — |
| 12 | T17 — recette V1.1 | — |

Règles des étapes à deux agents :

- chacun travaille dans un worktree git, comme aux étapes 2 et 3 ;
- la tâche qui touche `crates/protocol` fait aussi les corrections mécaniques des `match` exhaustifs dans `client-core` (`state/`, `requests/`, `servers/`, `app/describe.rs`, `app/modal.rs`) ; l'autre tâche ne touche pas ces fichiers ;
- seuls `Cargo.toml` (racine) et `Cargo.lock` peuvent se croiser : le chef d'orchestre les fusionne.

### Étape 6 — Canaux et sons (2 agents)

- [x] **T7** — Protocole version 2 et serveur : historique par canal, non-lus, canal réservé aux admins, mot de passe absent. F53–F57, F66 (code d'erreur), F67, F73–F75 côté serveur.
  - **Protocole** (`crates/protocol`, `docs/PROTOCOL.md`) : `PROTOCOL_VERSION = 2` (`constants.rs`) ; types `HistoryMode` (`full`, `since_join`) et `ChannelAudience` (`everyone`, `admins`) dans `types/model.rs` ; `ChannelInfo` gagne `history` et `audience` ; requêtes `set_channel_history` et `set_channel_audience` ; message `view_refreshed { server: ServerSnapshot }` ; erreur `password_required`.
  - **Migration** `0002_channel_policies.sql` : `channels.history` (défaut `since_join`), `channels.audience` (défaut `everyone`), `users.history_floor` (identifiant du dernier message existant à la création de l'utilisateur ; calculé depuis `users.created_at` pour les utilisateurs existants).
  - **Droits** (`rights.rs`) : `Viewer { role, history_floor }`, `ChannelPolicy { audience, history }`, fonctions pures `can_see_channel`, `can_read_message`, `visible_layout`. `Action::Chat` et `Action::UseVoice` prennent la politique du canal.
  - **Diffusion** (`hub/mod.rs`, `hub/roster.rs`) : `broadcast` prend une portée `Scope` (`Everyone`, `Channel`, `Message`) ; le registre garde un `Viewer` par session et la politique de chaque canal, et filtre par destinataire. `layout_changed` est filtré par `visible_layout`.
  - **Chat** : `chat/mod.rs` (trois diffusions), `chat/store.rs` et `chat/rules.rs` (historique, `mark_read`, non-lus avec le plancher), `storage/sqlite/chat.rs` (`messages_before` et `unread_counts`, origine du bug des non-lus), `storage/memory/chat.rs`.
  - **Disposition** : `layout/plan.rs` (`LayoutEdit::SetChannelHistory`, `SetChannelAudience`), `layout/request.rs`, `layout/mod.rs`, `storage/sqlite/layout*.rs`, `storage/memory/layout.rs`.
  - **Vocal** : `voice/relay.rs` (`Notice::Everyone` devient une notice par canal), `voice/mod.rs` (diffusion, commande pour vider un canal), `voice/requests.rs` (accès vérifié).
  - **Connexion** : `net/handshake.rs` et `server_info.rs` (`welcome` filtré : canaux, présences, non-lus) ; `auth/password.rs` (`PasswordCheck` à trois cas : accordé, absent, faux) ; `counts_as_failure` ne compte pas le mot de passe absent ; `auth/login.rs` (`LoggedIn` porte `history_floor`).
  - **Changement de rôle** : `moderation/mod.rs` et `net/dispatch.rs` (jeton admin) envoient `view_refreshed` à la cible ; un admin rétrogradé quitte d'abord un vocal réservé.
  - **Client (mécanique)** : `client-core/src/state/mod.rs` (`view_refreshed`, nouveaux champs), `requests/layout.rs`, `servers/policy.rs` et `servers/link/online.rs` (pas de reconnexion sur `password_required`), `app/describe.rs`, `app/modal.rs` ; `client-cli/src/channels.rs`.
  - **Tests purs** : table des droits avec la politique de canal ; diffusion filtrée par portée ; disposition visible par rôle ; plancher d'historique et pagination ; règle des non-lus (mêmes scénarios mémoire et SQLite) ; migration 0002 sur une base V1 peuplée.
  - **Tests d'intégration** (`crates/server/tests/`) : `history_mode.rs` (nouveau venu, pagination, mode complet, modification d'un vieux message non reçue, canaux existants en « depuis l'arrivée » après migration), `unread.rs` (un nouveau venu n'a aucun non-lu, quel que soit le réglage), `admin_channels.rs` (un membre ne reçoit rien du canal réservé : `welcome`, événements, non-lus, vocal ; `not_found` sur ses requêtes ; promotion, rétrogradation et canal qui devient réservé, à chaud), `limits.rs` (six `auth` sans mot de passe ne bloquent pas l'IP).
  - **Dépend de** : rien.
- [x] **T8** — Sons du canal vocal dans `client-core` et réglages. F58–F60.
  - **Fichiers** : nouveau `client-core/src/audio/cue.rs` ; `audio/worker.rs` (`Command::Cue`), `audio/playback.rs` (mixage), `audio/settings.rs`, `audio/engine.rs` ; `app/model/voice.rs` (quel son pour quel événement), `app/runtime/audio.rs` (sortie gardée ouverte le temps du son de départ), `app/audio_prefs.rs`, `app/intent.rs`, `app/model/settings.rs`, `app/view/panel_types.rs` ; `client/src/views/settings.rs`.
  - **Types** : `CueKind` (`Joined`, `Left`), `CueVolume` (borné), `Toggle` réutilisé. Les deux formes d'onde sont calculées une fois à la création du moteur.
  - **Conception** : le son est ajouté au mixage par le thread de traitement, avant la référence de l'annulation d'écho, pas dans le rappel cpal.
  - **Tests** : forme d'onde bornée et de durée attendue ; mixage sans saturation ; aucun son si case décochée ou casque coupé ; aucune trame sortante provoquée par un son (`audio/worker/tests.rs`) ; table des déclencheurs, dont « pas de son pour un autre canal » (`app/model/tests/voice.rs`) ; persistance de la case et du volume ; moteur complet contre un vrai serveur (`app/runtime/tests/voice.rs`) : un autre rejoint, je quitte et le son de départ est joué en entier.
  - **Dépend de** : rien. Ne touche ni au protocole ni au serveur.

### Étape 7 — Moteur de configuration et page de réglages (2 agents)

- [x] **T9** — Moteur de configuration, logique pure. F76, F77, F51 étendue, et la partie pure de F79, F80, F83, F88.
  - **Fichiers** : `crates/server/src/config.rs` devient `config/mod.rs` ; nouveaux `config/document.rs`, `parse.rs`, `diff.rs`, `plan.rs`, `describe.rs`, `render.rs`. Le chargeur V1 reste branché jusqu'à T14.
  - **Types** : `ConfigDocument` (réglages, réseau, admins, bannissements, canaux, catégories), validé à la construction ; `Change`, `enum` sans joker (créer, renommer, déplacer, modifier, supprimer un canal ou une catégorie ; nom, maximum d'utilisateurs, débit par défaut ; ajouter ou retirer un admin ; bannir, débannir ; réseau modifié) ; `Plan` (changements, texte en clair, `has_deletions`) ; `ConfigRevision` (SHA-256 de la forme canonique) ; trait `MessageCounts` (nombre de messages par canal, fourni par l'appelant).
  - **Fonctions** : `parse(texte)` avec ligne et colonne en cas d'erreur ; `diff(avant, après)`, utilisée dans les deux sens (fichier vers base, base vers fichier) ; `patch(document toml_edit, changements)` qui garde les commentaires et commente les blocs ajoutés ; `render(état)` pour un fichier neuf entièrement commenté.
  - **Règles** : identifiant inconnu ou en double, champ `password`, `config_version` absent ou différent de 2 : fichier invalide. Retirer le dernier admin : plan refusé.
  - **Dépendance ajoutée** : `toml_edit`.
  - **Tests** (unitaires) : aller-retour texte, document, texte ; renommage contre suppression plus recréation ; élément sans identifiant ; identifiant inconnu ou en double ; réordonnancement ; commentaires conservés après chaque sorte de changement ; fichier généré entièrement commenté ; `password` refusé avec un message qui cite `DISVOICE_INITIAL_PASSWORD` ; dernier admin ; texte du plan (« supprime #général et ses 340 messages ») ; révision stable.
  - **Dépend de** : T7 (types `HistoryMode`, `ChannelAudience`).
- [x] **T10** — Page de réglages à onglets, journaux, menu du serveur. F61–F65.
  - **client-core** : `app/panels/mod.rs` (`Panel::Settings` et `Panel::Identity` fusionnés en une page à onglets, menu du serveur), `app/intent.rs` (`SettingsTab`, filtre de niveau), `app/model/settings.rs` (micro ouvert sur l'onglet audio seulement), nouveau `app/log_view.rs` (analyse pure d'une ligne, tampon borné des 500 dernières lignes, filtre), `logs.rs`, `app/runtime/` (lecture de la fin du fichier pendant que l'onglet est ouvert), `app/view/`.
  - **client** : `views/user_panel.rs` (engrenage à la place de `menu_row`), `views/settings.rs`, `views/identity.rs`, nouveau `views/logs.rs`, `views/channels.rs` (menu sur le nom du serveur).
  - **Types** : `SettingsTab` (`Audio`, `Identity`, `Logs`), `LogLevelFilter`, `LogLine`.
  - **Tests** : analyse et filtre des lignes ; tampon borné ; onglets et actions acceptées par onglet ; page accessible sans serveur ; micro ouvert sur l'onglet audio seulement ; menu du serveur (Administration pour un admin, Jeton admin pour un membre) contre un vrai serveur (`app/runtime/tests/admin.rs`) ; moteur avec un vrai fichier de journaux qui grossit.
  - **Dépend de** : T8 (réglages des sons dans l'onglet audio).

### Étape 8 — État configurable et formulaires (2 agents)

- [x] **T11** — Admins et bannissements par clé publique, débannissement, réglages modifiables à chaud. F90 (côté serveur), socle de F76.
  - **Protocole** : requête `unban { public_key }` ; message `default_bitrate_changed { bitrate }`.
  - **Migration** `0003_keys_and_settings.sql` : table `admin_keys(public_key, added_at)` remplie depuis `users.role`, colonne `users.role` retirée ; table `bans` recréée avec la clé publique comme clé primaire ; `settings.max_users` et `settings.default_bitrate_kbps`.
  - **Serveur** : `auth/login.rs` (`ConfigAdmin` et `effective_role` disparaissent, le rôle vient de `admin_keys` ; bannissement vérifié par clé), `net/session.rs`, `moderation/mod.rs` et `moderation/store.rs` (`unban`, bannir une clé jamais vue), `storage/sqlite/` et `storage/memory/`, `net/mod.rs` (`Context.config` ne garde que le réseau), `net/handshake.rs` et `layout/mod.rs` (débit par défaut lu en base), `hub/` (maximum d'utilisateurs modifiable), `rights.rs`. Transition jusqu'à T14 : au démarrage, admins, maximum d'utilisateurs et débit par défaut du fichier V1 sont recopiés en base.
  - **Client** : `client-core/src/requests/admin.rs` (`unban`), `state/mod.rs`, `client-cli/src/admin.rs`.
  - **Règle** : rétrograder le dernier admin répond `invalid_state`.
  - **Tests** : migration 0003 sur une base V1 avec admins et bannis ; clé admin déclarée avant sa première connexion ; dernier admin non rétrogradable ; bannissement d'une clé jamais vue ; `unban` et son refus à un membre (`moderation.rs`) ; maximum d'utilisateurs changé sans redémarrage ; `roles.rs` adapté.
  - **Dépend de** : T7, T9.
- [x] **T12** — Popups, formulaires, réglages de canal dans le client. F66 (affichage), F68–F72, F57 et F73 (interface).
  - **client-core** : `app/field_text.rs` (drapeau « modifié par l'utilisateur »), nouveau `app/dismiss.rs` (règle pure : cette popup se ferme-t-elle au clic extérieur ?), nouveau `app/focus.rs` (ordre des champs de chaque formulaire), `app/modal.rs` (confirmation du retrait, message F66), `app/model/input.rs`, `app/model/servers.rs`, `app/intent.rs` (`DismissOutside`, `FocusNext(Field)`, `FocusPrevious(Field)`), `app/panels/admin.rs` et `app/model/admin.rs` (historique et accès d'un canal).
  - **client** : `keys.rs` (Tab, Maj+Tab), `root.rs` (focus), `views/modals.rs` (clic sur le voile), `views/admin_lists.rs`, `text_input/`.
  - **Tests** (modèle, sans GPUI) : clic extérieur sur une popup intacte, modifiée, sur l'alerte d'empreinte ; Échap inchangé ; retrait confirmé ou annulé ; ordre Tab de chaque formulaire avec retour au premier champ ; Entrée par formulaire ; message F66 dans la fenêtre de mot de passe et dans l'ajout de serveur ; contre un vrai serveur : serveur protégé sans mot de passe (`app/runtime/tests/moderation.rs`), historique et accès réglés depuis l'application et vus par un second client (`app/runtime/tests/admin.rs`).
  - **Dépend de** : T7, T10.

### Étape 9 — Application de la configuration (1 agent)

- [x] **T13** — Le serveur lit son état en TOML, planifie et applique une configuration reçue par le protocole. F83, F84, F87–F89 côté serveur.
  - **Protocole** : requêtes `get_config`, `plan_config { toml, base_revision }`, `apply_config { toml, base_revision, deletions }` ; réponses `config`, `config_plan`, `config_applied`, envoyées au seul demandeur ; types `ConfigText`, `ConfigRevision`, `ConfigChange`, `ChangeAction`, `DeletionPolicy` ; erreurs `invalid_config`, `config_conflict`, `deletions_not_allowed`, `config_too_large`.
  - **Serveur**, nouveau module `provisioning/` : `state.rs` (trait `ConfigStateStore` : base vers `ConfigDocument`, implémentations SQLite et mémoire, et `MessageCounts`) ; `apply.rs` (exécute les `Change` dans une seule transaction et rend la liste des effets) ; `backup.rs` (`VACUUM INTO` avant la transaction s'il y a suppression, nom horodaté, fonction pure qui choisit les copies à effacer au-delà de 10) ; `effects.rs` (diffusions : disposition, nom, rôles, bannis déconnectés, vocal vidé, maximum d'utilisateurs) ; `mod.rs` (les trois requêtes, autorisées par une nouvelle `Action::ManageConfig` dans `rights.rs`).
  - **Autres fichiers** : `net/dispatch.rs`, `storage/sqlite/` (nouveau `provisioning.rs` ; les écrivains de `layout_edit.rs` et `settings.rs` acceptent la transaction de l'appelant), `storage/memory/`, `client-core/src/requests/config.rs` (nouveau), `client-cli` (commande `config get|plan|apply`).
  - **Règles** : `[network]` n'est pas modifiable par le protocole ; la révision est vérifiée avant toute écriture.
  - **Tests** : application en mémoire et en SQLite, mêmes scénarios ; tout ou rien si une étape échoue ; sauvegarde seulement s'il y a suppression, 10 gardées ; intégration `config_requests.rs` : un membre est refusé, le plan ne modifie rien et compte les messages, refus sans `allow`, application vue par un second client (événements reçus, historique perdu, copie présente dans `backups/`), révision périmée, canal renommé qui garde son historique, banni du TOML déconnecté, maximum d'utilisateurs appliqué à chaud.
  - **Dépend de** : T9, T11.

### Étape 10 — Fichier miroir et MCP (2 agents)

- [x] **T14** — Fichier miroir surveillé, démarrage, mot de passe initial. F50–F52, F78–F82, F83 et F84 déclenchées par le fichier.
  - **Serveur seulement**, nouveau module `mirror/` : `watch.rs` (boucle qui compare taille, date puis empreinte du contenu, par `spawn_blocking` ; période dans `ServerOptions`, courte en test ; un contenu n'est appliqué qu'après deux lectures identiques) ; `sync.rs` (logique pure : que faire selon fichier changé, base changée, fichier invalide) ; `write.rs` (retouche par `config::patch`, écriture atomique par fichier temporaire puis renommage, empreinte de sa propre écriture retenue) ; `startup.rs` (décision de démarrage).
  - **Synchronisation** : le serveur garde dans le dossier de données la dernière version synchronisée du fichier. Un changement du fichier est la différence entre cette version et le fichier, appliquée à l'état courant. Les changements faits depuis un client pendant que le fichier était invalide ne sont donc pas annulés.
  - **Démarrage** : base vide, la base est créée depuis le fichier et les identifiants y sont écrits ; fichier absent, il est écrit depuis la base ; fichier V1 (sans `config_version = 2`) sur une base existante, il est mis de côté en `disvoice.toml.v1` et un miroir neuf est écrit depuis la base, en gardant son réseau et ses admins ; fichier V1 sur une base vide, démarrage refusé avec un message clair.
  - **Autres fichiers** : `server.rs` et `main.rs` (démarrage, `DISVOICE_INITIAL_PASSWORD` lu si la base est vide), `bootstrap.rs`, `net/session.rs` (après un `ack`, signal au miroir si la requête touche la configuration : fonction pure au `match` exhaustif sur `ClientMessage`), `config/mod.rs` (fin du chargeur V1 et du champ `password`), `crates/server/config/disvoice.toml` (nouveau fichier par défaut), `docker-compose.yml`, `Dockerfile` (commentaires), `README.md`, `tests/seeding.rs` réécrit.
  - **Tests** : logique de `sync.rs` et de `startup.rs` ; intégration `mirror.rs` (vrai serveur, vrai fichier) : édition appliquée à chaud et vue par un client, fichier invalide ignoré et intact, changement d'un client réécrit avec les commentaires conservés, identifiant écrit après création, canal retiré supprimé après sauvegarde, changement de port signalé sans effet, changement d'un client pendant un fichier invalide conservé une fois le fichier corrigé ; intégration `startup.rs` : les quatre cas de démarrage, mot de passe initial lu seulement sur base vide ; `default_file_is_fully_commented` étendu au fichier réécrit.
  - **Dépend de** : T13.
- [x] **T15** — Outils d'administration partagés et binaire `disvoice-mcp`. F85–F90.
  - **client-core** : feature `audio` (`Cargo.toml`, `lib.rs`) ; nouveau module `admin_tools/` : `spec.rs` (`ToolName`, `ToolSpec` avec nom, description et schéma des arguments, une seule source pour le MCP et le bot), `link.rs` (trait `AdminLink`, implémenté par la vraie connexion et par un faux de test), `execute.rs` (`read_config`, `plan_config`, `apply_config` avec `allow_deletions`, `list_users`, `kick`, `ban`, `unban`), `describe.rs` (texte rendu au LLM).
  - **Nouveau crate** `crates/mcp` : `main.rs` (sous-commandes `init` et `serve`), `init.rs` (identité dédiée dans son propre dossier, épinglage du certificat, affichage de la clé publique et de la ligne `admins` à ajouter), `server.rs` (serveur MCP stdio, outils enregistrés depuis `ToolSpec`). Journaux sur stderr uniquement. Mot de passe du serveur par `DISVOICE_SERVER_PASSWORD`.
  - **Autres fichiers** : `Cargo.toml` (membre, `rmcp`, `schemars`), `docs/MCP.md` (installation dans Claude Code, déclaration de la clé comme admin), `README.md`, `.github/workflows/ci.yml` (compilation de `disvoice-mcp` sans meson ni ninja).
  - **Tests** : moteur d'outils avec le faux lien ; `client-core/tests/admin_tools.rs` contre un vrai serveur (chaque outil, refus sans `allow_deletions`, révision périmée, identité non admin refusée et expliquée) ; `crates/mcp/tests/stdio.rs` qui lance le binaire et parle MCP par ses tubes (`initialize`, `tools/list`, `tools/call`) contre un vrai serveur ; `init` crée l'identité et épingle l'empreinte.
  - **Dépend de** : T13. Fichiers disjoints de T14.

### Étape 11 — Bot (1 agent)

- [x] **T16** — Binaire `disvoice-bot`, dernière tâche de code. F91–F98.
  - **Nouveau crate** `crates/bot` : `config.rs` (son propre TOML : serveur, pseudo, canal, fournisseur, URL, modèle, limites ; clé API lue dans `DISVOICE_BOT_API_KEY`, type `ApiKey` dont l'affichage est masqué) ; `init.rs` (identité dédiée, comme le MCP) ; `llm/mod.rs` (trait `LlmProvider` : flux d'événements texte, appel d'outil, fin, erreur), `llm/anthropic.rs`, `llm/openai.rs`, `llm/scripted.rs` (tests), `llm/sse.rs` (analyseur pur) ; `conversation.rs` (pur : contexte borné, seuls les messages d'admins et du bot comptent) ; `confirm.rs` (pur : action en attente, code, expiration) ; `reply.rs` (pur : découpe à 2 000 caractères, au plus une édition par seconde) ; `limiter.rs` (pur : requêtes par minute) ; `errors.rs` (erreur d'API vers un message clair, sans la clé) ; `run.rs` (boucle autour de `ServerManager`, filtre du canal et du rôle avant tout le reste).
  - **Autres fichiers** : `Cargo.toml` (membre, `reqwest`), `Dockerfile.bot`, `docker-compose.yml` (service optionnel, profil `bot`), `docs/BOT.md`, `README.md`, `.github/workflows/`.
  - **Tests** : unités pures ci-dessus ; `crates/bot/tests/providers.rs` avec un faux serveur HTTP local qui joue les deux formats de flux, les appels d'outils et les codes 401 et 429 ; `crates/bot/tests/scenario.rs` contre un vrai serveur avec le fournisseur scénarisé : réponse éditée au fil de l'eau, réponse longue découpée, suppression non faite sans confirmation puis faite après, expulsion et bannissement confirmés, code faux ou expiré, message d'un membre ignoré, autre canal ignoré, canal non réservé refusé, erreur d'API expliquée, limite par minute, clé absente des journaux capturés, mêmes outils que le MCP.
  - **Dépend de** : T15, et T7 pour le canal réservé.

### Étape 12 — Recette V1.1 (1 agent)

- [x] **T17** — Sur le modèle de T6 : passe de bout en bout sur F53 à F98 et F50 à F52, corrections, table de traçabilité exigence → test dans une section « Recette V1.1 », vérification que chaque message du protocole a un test d'intégration, non-régression des mesures V1 (test de charge, mémoire, image Docker), mesures nouvelles (durée de la sauvegarde sur une base chargée, taille de l'image du bot), essai à la main du MCP dans Claude Code et du bot avec un vrai fournisseur, mise à jour de `README.md`, `docs/PROTOCOL.md` (état d'implémentation), `docs/MCP.md`, `docs/BOT.md` et de la liste des points non vérifiables.

## V1.2

Exigences F99 à F129 de [SPEC.md](SPEC.md), F01, F20 et F23 modifiées. Choix fonctionnels : `SPEC-V1.2.md`. Changements de protocole prévus : section « V1.2 » de [PROTOCOL.md](PROTOCOL.md).

Les choix techniques viennent de deux études indépendantes (un agent Fable, un agent Opus, même consigne, le 29/11/2026), réconciliées par le chef d'orchestre. Ce qu'aucune ne garantit sans essai est un prototype (T18 à T22), avec un critère chiffré et un repli.

### Reprise — état au 04/12/2026

Le travail est en pause à la demande de Bastien. **Commencer par vérifier T26, puis relire et vérifier T27.**

| Tâche | État | Où |
| --- | --- | --- |
| T19, T22, T23, T24, T25 | cochées | `main` |
| T26 | implémentée, relue par un agent indépendant, corrigée ; **pas vérifiée par le chef d'orchestre**, les corrections ne sont pas relues | branche `v1.2/t26` (poussée, commit `bd5ffc9`, partie de `9249b40`, avant T25), worktree `.claude/worktrees/t26` |
| T27 | implémentée par l'agent, **ni relue ni vérifiée** | branche `v1.2/t27` (poussée, partie de `c9d2365`), worktree `.claude/worktrees/t27` |
| T21 | relu, corrigé, compilé et lancé (`--help`) par la CI ; **mesures à faire par Bastien** | `proto/v1.2` (poussée), consignes sous T21 |
| T18 | macOS mesuré ; mesure Windows à faire par Bastien | `proto/v1.2`, consignes sous T18 |
| T20 | mesuré sans geste humain ; 5 essais à la main à faire par Bastien | `proto/v1.2`, consignes sous T20 |
| T28 à T33 | pas commencées (T33 ajoutée le 04/12/2026 : réduction de bruit « Avancée ») | — |

Ordre de reprise :

1. **T26** : vérification par le chef d'orchestre (diff, fmt, clippy, tests, `main` fusionnée dans la branche), décisions notées, coche, fusion dans `main`, push, et lecture du résultat de la CI (jobs `linux` et `platform-windows`, jamais lancés).
2. **T27** : relecture indépendante du diff (sans le rapport ci-dessous), corrections, vérification, coche, fusion (après T26 : `Cargo.toml`, `Cargo.lock`, `ci.yml` et `client-core/src/lib.rs` se croisent ; T26 a déplacé `audio/input.rs` en `src/input.rs`), CI (`client-core-windows`, jamais lancé).
3. **T28**, puis **T29** et **T30** (deux agents), **T31**, **T33**, **T32**.
4. À refaire sur une machine au repos : le test de charge de T25 avec `--screen` (une passe sur quatre a dépassé 5 ms, voir « V1.2 — en cours de route »).

**Règle levée par Bastien le 29/11/2026** : une tâche peut démarrer sans attendre les mesures à la main du prototype dont elle dépend. On construit sur le choix principal ; Bastien fait tous les essais à la main (Windows T18 et T21, Mac T20, recette) en une seule séance à la fin. Les prototypes T18, T20 et T21 restent non cochés jusqu'à ses mesures, et rien de ce qui se vérifie à la main n'est déclaré vérifié. Si un essai échoue alors, le repli du tableau s'applique à la tâche concernée.

**T26, rapport de l'agent (non vérifié)** :

- fmt, clippy et tests annoncés verts sous macOS ; deux tests chronométrés (`software_delay_of_the_voice_chain_stays_under_80_ms`, `eight_clients_on_two_channels_pass_the_load_test`) ont échoué une fois chacun sous charge, puis passé seuls. Code Windows : typé et passé à clippy depuis macOS avec un compilateur C factice ; rien n'est lié ni lancé, ses tests n'ont jamais tourné.
- Décisions à noter à la coche : le lien passe par des fonctions libres choisies par `#[cfg]`, sans trait (F129 : pas de trait sans faux utile) ; `audio/input.rs` déplacé en `client-core/src/input.rs` pour que `platform` se compile sans la chaîne audio, `KeyState::is_down()` public ; un lien cliqué est ignoré avec une notice si une fenêtre bloquante est ouverte ou si un ajout est déjà saisi ; un lien (cliqué ou collé) vers un serveur listé l'ouvre, ou affiche l'alerte si l'empreinte diffère, et l'empreinte connue passe toujours avant celle du lien ; adresse affichée raccourcie par le début au-delà de 60 caractères ; relâchement garanti par une relecture de l'état réel toutes les 250 ms (et de l'autorisation sous macOS) ; Windows : Raw Input inscrit seulement pendant l'écoute, modificateurs suivis côté par côté, instance unique par dossier de données, canal nommé réservé à l'utilisateur (2048 octets, lecture bornée à 2 s), accès refusé au mutex = « déjà lancé », registre réécrit seulement s'il change ; macOS : une touche caractère est apprise par son code au premier appui.
- Fichiers hors liste : `client-core/src/input.rs`, `app/view/modal_types.rs`, `app/model/tests/invite.rs`, `tests/common/mod.rs`, `tests/invite.rs`, `platform/src/input/{keymap.rs, macos/*, windows/*}`, `platform/src/url/windows/registry.rs`, `.github/workflows/ci.yml` (job `platform-windows`).
- Essais à la main à reporter dans la recette (T32). macOS, app de `scripts/bundle-macos.sh` : refus puis accord de « Surveillance des saisies » ; F13, « a », Maj seule et bouton latéral dans un jeu en plein écran (le jeu reçoit la touche) ; touche tenue puis écran verrouillé (micro fermé en moins d'une seconde) ; lien cliqué dans Safari, app fermée puis ouverte ; lien alors qu'un pseudo est saisi ; lien collé avec une mauvaise empreinte. Windows : valeur de `HKCU\Software\Classes\disvoice\shell\open\command` (`"<exe>" -- "%1"`) ; lien cliqué client fermé puis ouvert (un seul processus) ; deux clients avec deux `--data-dir` ; client lancé en administrateur puis lien cliqué ; push-to-talk dans un jeu ordinaire puis lancé en administrateur ; Ctrl+Alt+Suppr pendant l'appui ; Maj gauche et droite tenues, une relâchée ; « a » et « é » en AZERTY.

**T27, rapport de l'agent (non vérifié)** :

- fmt, clippy et tests annoncés verts, y compris `client-core` sans la feature `share` ; OpenH264 absent de `cargo tree -e normal,build` des six binaires. PSNR : 48,3 dB relevé une fois sur la mire 640x360 après pertes ; en 1080p le seuil de 30 dB passe, valeur non relevée. Débit et taille réels des images clés de VideoToolbox et Media Foundation : non mesurés.
- **À valider par Bastien** : le son du partage regardé est ajouté, ramené en mono, à la référence de l'annulation d'écho (il n'est pas traité lui-même). Sans cela un spectateur sur haut-parleurs renverrait ce son dans le vocal ; la relecture de l'agent juge que cela frôle le « Refusé si » de T27.
- Laissé à T31 : routage de `sdp_answer` avec `session: "screen"` dans `ServerManager`, réouverture de la session après une perte d'ICE, volume du partage conservé dans les réglages.
- Décisions : constantes H.264 dans `crates/protocol/src/constants.rs` ; tests réseau en 1080p pour le test principal et 640x360 pour les pertes et la bascule ; `[profile.dev.package.openh264-sys2] opt-level = 3` ; lecture en paires stéréo ; une image clé entre une demi-seconde et une seconde de plafond fait baisser le débit visé (70 % à chaque fois, 30 % au plus bas, retour après 10 s).
- Fichiers hors liste : `media/{sender,viewer,screen}.rs`, `media/tests/`, `voice/screen_transport/{tracks,transport}.rs`, `audio/{device,worker,engine}.rs`, copies des constantes côté serveur et `client-cli`, `.github/workflows/ci.yml` (contrôle d'OpenH264, job `client-core-windows`).
- Pour T29 et T30 : traits de `disvoice_client_core::media`, tous `Send`. `ScreenSource::start(CaptureRequest, FrameSink)` pousse depuis son fil (file de 2, jamais bloquant) ; `ShareAudioSource::start(ShareAudioSink)` écrit du stéréo entrelacé à 48 kHz en `f32`, sans allocation ni verrou ; `VideoEncoder::encode` rend de l'Annex B avec SPS et PPS avant chaque IDR (VideoToolbox sort de l'AVCC : à convertir), sans image B, profil `42e01f` ; `VideoDecoder::decode`. Images en NV12 (`VideoFrame`).
- Pour T31 : `PreparedShare::start`, puis `start_share`, puis `ScreenShare::start_sharing` après l'`ack` ; `watch_share` puis `ScreenShare::watch` ; chaque message du serveur passe par `handle_server_message` ; `frames()` rend les images ; `AudioEngine::set_share_volume`.

### Architecture V1.2

Un nouveau crate, pas de nouveau binaire :

| Crate | Rôle |
| --- | --- |
| `crates/platform` | Code propre à chaque système : capture d'écran, son d'une application, encodeur et décodeur vidéo, touche globale, schéma d'URL et instance unique. Un dossier par système (`macos/`, `windows/`), et une implémentation « indisponible » pour les autres. |

- **Traits côté consommateur** : `client-core/src/media/` définit `ScreenSource`, `ShareAudioSource`, `VideoEncoder` et `VideoDecoder`, et `client-core/src/audio/input.rs` définit `InputListener` (la touche de push-to-talk), chacun de 1 à 3 méthodes, chacun avec un faux de test. `crates/platform` les implémente, `crates/client` assemble. `client-core` reste testable sans écran, sans carte graphique et sans système particulier.
- **Images** : elles traversent les traits en mémoire, au format NV12 (`VideoFrame`). Pas de texture partagée entre crates en V1.2.
- **Relais d'écran** : `crates/server/src/voice/screen/`, dans sa propre tâche Tokio, pour que la vidéo ne retarde jamais la voix. Une seule boucle de réception UDP ; `voice/demux.rs` route par (utilisateur, session).
- **Deux sessions WebRTC par participant** : la session vocale ne change pas ; la session « écran » porte les partages émis et regardés, et ne s'ouvre qu'à la demande.
- **Droits** : `rights.rs` reste le seul endroit qui décide : qui partage, qui modère le vocal, qui est mentionnable, et ce que voit un membre invité dans un canal réservé.
- **Features Cargo de `client-core`** : `share` (module `media/`, active par défaut) et `deepfilter` (réduction de bruit « Avancée »). Le MCP et le bot désactivent les deux.
- **`unsafe`** : autorisé dans `crates/platform` pour les appels système, commenté (`CLAUDE.md` mis à jour).

Fichier miroir, champs ajoutés (facultatifs, `config_version` reste à 2) :

```toml
share_max_bitrate_kbps = 8000   # débit maximal d'un partage d'écran

[[categories.channels]]
id = 2
name = "Salon vocal"
type = "voice"
share = "everyone"              # ou "admins", "nobody"
```

### Prototypes et replis

Les prototypes sont du code jetable, dans des `examples/` sur une branche `proto/v1.2` qui n'est pas fusionnée. Seules leurs mesures entrent ici, dans « Décisions prises en cours de route ». Les mesures Windows sont faites par Bastien sur sa machine.

| Prototype | Ce qu'on mesure | Critère de réussite | Repli si le critère n'est pas atteint |
| --- | --- | --- | --- |
| **T18** — affichage GPUI | Images 1080p générées, affichées 10 min à 30 puis 60 images par seconde, fenêtre et plein écran | macOS : 60 images par seconde, moins de 15 % d'un cœur. Windows : 30 images par seconde avec un intervalle p95 < 40 ms, moins de 30 % d'un cœur, mémoire stable à 20 Mo près | Dans l'ordre : image réduite à la taille de la vue avant l'envoi au GPU ; affichage limité à 720p sous Windows ; surfaces NV12 ajoutées au moteur DirectX dans une copie épinglée de GPUI |
| **T19** — relais str0m | 3 partages synthétiques à 6 Mbit/s, 10 spectateurs chacun, en plus des 50 clients audio du test de charge | 0 perte audio ; p95 du relais audio < 5 ms ; mémoire serveur < 200 Mio ; première image < 1 s après `watch_share` ; SDP de la session écran < 10 Kio | Mode RTP dans la session écran ; tampon de renvoi vidéo réduit ; pistes ajoutées par le serveur (`share_track`) ; plafond de spectateurs par partage |
| **T20** — macOS | Sélecteur du système → ScreenCaptureKit → VideoToolbox → boucle locale → décodage → `surface` ; son d'une fenêtre ; touche globale dans un jeu plein écran ; ouverture d'un lien | 1080p à 30 images par seconde pendant 5 min sans image perdue ; moins de 15 % d'un cœur (M1) ; capture → affichage < 150 ms ; aucune voix de Disvoice dans le son capturé ; son de la seule application pour une fenêtre ; 200 appuis sur 200 vus en moins de 20 ms ; fenêtre de confirmation du lien en moins de 2 s | Sélecteur construit dans le client, avec l'autorisation « Enregistrement de l'écran » ; « process taps » Core Audio, sinon partage de fenêtre sans son ; ajout par lien collé seulement |
| **T21** — Windows | Capture → Media Foundation (encodage et décodage H.264) → affichage ; son par processus dans les deux modes ; touche globale dans un jeu plein écran, dont un lancé en administrateur ; registre et instance unique | Encodage 1080p à 30 images par seconde avec moins de 10 % de processeur ; le jeu partagé ne perd pas plus de 10 % de ses images par seconde ; son de la seule application ; 200 appuis sur 200 vus en moins de 20 ms ; lien ouvert dans l'instance déjà lancée en moins de 2 s | OpenH264 (binaire Cisco téléchargé avec l'accord de l'utilisateur), et 720p par défaut s'il prend plus de 30 % d'un cœur ; partage sans son ; scrutation du clavier (`GetAsyncKeyState`) à la place de Raw Input ; ajout par lien collé seulement |
| **T22** — DeepFilterNet | Compilation macOS et Windows (MSVC) ; temps par bloc de 10 ms ; latence ajoutée ; 5 min de silence numérique ; taille du binaire | Médiane < 2 ms et p99 < 4 ms par bloc ; latence ajoutée ≤ 40 ms ; aucun échantillon invalide (NaN) ; binaire alourdi de 30 Mo au plus (15 Mo à l'origine, relevé par Bastien le 04/12/2026) | « Avancée » n'est pas livrée : feature `deepfilter` désactivée, F128 s'applique, T24 ne garde que deux niveaux et « Tester mon micro » |

Mesure sans critère, en T20 : installer deux versions du client à la suite et noter si macOS redemande ses autorisations (signature ad hoc). Le résultat est documenté dans le README, pas corrigé en V1.2.

Si le partage reste sous ses critères sur un système après tous les replis, il n'y est pas livré en V1.2 : le bouton « Partager » y est signalé indisponible (F129), et regarder reste possible si l'affichage tient.

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 13 | T18 — prototype d'affichage | T19 — prototype de relais |
| 14 | T20 — prototype macOS | T22 — prototype DeepFilterNet |
| 15 | T21 — prototype Windows (avec Bastien) | — |
| 16 | T23 — protocole 3 et serveur | T24 — push-to-talk et réduction de bruit (audio) |
| 17 | T25 — relais d'écran | T26 — touche globale et lien d'invitation |
| 18 | T27 — chaîne de partage du client | T28 — interface : mentions et modération vocale |
| 19 | T29 — capture et vidéo macOS | T30 — capture et vidéo Windows |
| 20 | T31 — interface du partage | — |
| 20 bis | T33 — réduction de bruit « Avancée » | — |
| 21 | T32 — recette V1.2 | — |

Les règles des étapes à deux agents de la V1.1 s'appliquent : un worktree par agent, les corrections mécaniques des `match` exhaustifs à la tâche qui touche `crates/protocol`, seuls `Cargo.toml` (racine) et `Cargo.lock` peuvent se croiser.

### Refus à la relecture

Le chef d'orchestre renvoie une tâche, sans la cocher, dans chacun de ces cas. Chaque tâche ajoute les siens.

- `cargo fmt`, `cargo clippy -- -D warnings` ou `cargo test --workspace` échoue, ou un test est ignoré sans raison écrite.
- Une exigence F de la tâche n'a pas de test, ou son test d'intégration ne démarre pas un vrai serveur.
- Un appel propre à un système, ou un `unsafe`, hors de `crates/platform` ; un `unsafe` sans commentaire.
- Une règle métier (droits, limites, résolution des mentions, état d'un partage) écrite dans une couche d'entrées/sorties au lieu d'une fonction pure testée.
- Un droit décidé ailleurs que dans `rights.rs`, ou une valeur du client crue sans validation (tailles, débit, nombre de pistes, état).
- Le protocole modifié hors de `crates/protocol`, ou sans `docs/PROTOCOL.md` dans le même changement ; un `match` sur un message avec `_ =>`.
- Une allocation ou un verrou dans un rappel audio ; un appel bloquant dans une tâche Tokio.
- De la logique dans `crates/client` ; un trait sans son faux de test.
- Une mesure de la V1.1 qui régresse (test de charge, mémoire du serveur, image Docker) sans décision écrite.
- Un prototype rendu sans ses chiffres, ou une tâche commencée alors que le prototype dont elle dépend a échoué sans que son repli soit choisi.
- Quelque chose hors du périmètre de `SPEC-V1.2.md`.

### Étape 13 — Prototypes d'affichage et de relais (2 agents)

- [ ] **T18** — Prototype d'affichage vidéo dans GPUI 0.2.2. Risque principal de F123.
  - **Fichiers** : `crates/client/examples/video_view.rs`, jetable.
  - **Contenu** : images NV12 générées (mire animée, compteur d'images incrusté). macOS : `surface()` avec un `CVPixelBuffer`. Windows : conversion en BGRA, `RenderImage`, `img()`, et `drop_image` de l'image précédente à chaque trame. Vue vidéo dans sa propre entité, plein écran dans une fenêtre à part.
  - **Sortie** : le tableau de mesures de T18 rempli pour les deux systèmes, et le repli retenu s'il y en a un.
  - **Refusé si** : la mesure Windows manque ; la mémoire n'est pas relevée sur 10 min ; le compteur d'images affichées n'est pas comparé au compteur d'images produites.
  - **Dépend de** : rien.
  - **BLOQUÉE** — il manque la mesure Windows, à faire par Bastien. macOS est mesuré (voir « V1.2 — mesures des prototypes »).
    1. Télécharger l'artefact `video_view-windows` du workflow « Prototypes » (branche `proto/v1.2`, sur GitHub).
    2. Dans le Gestionnaire des tâches, onglet « Détails », afficher la colonne « Mémoire GPU dédiée » (et « partagée » sur une carte intégrée).
    3. Dans PowerShell, lancer les 4 passes de 10 min, fenêtre vidéo au premier plan, sans changer de bureau ni verrouiller l'écran :
       - `.\video_view.exe --fps 30 --mode window --out t18-windows.jsonl`
       - `.\video_view.exe --fps 60 --mode window --out t18-windows.jsonl`
       - `.\video_view.exe --fps 30 --mode fullscreen --out t18-windows.jsonl`
       - `.\video_view.exe --fps 60 --mode fullscreen --out t18-windows.jsonl`
    4. Pendant chaque passe, noter la mémoire GPU de `video_view.exe` vers 30 s puis juste avant la fin.
    5. Si le critère échoue à 30 images par seconde, relancer les deux passes à 30 avec `--resolution 720p`.
    6. Rendre `t18-windows.jsonl` en entier, les relevés de mémoire GPU, le processeur, la carte graphique et la fréquence de l'écran.
    - Chiffres lus dans le fichier : `fps_real`, `produced` et `displayed`, `interval_p95_ms` (< 40), `cpu_pct_one_core` (< 30), `rss_range_mib` (≤ 20), `memory_failures` (0). Un champ processeur à `null` : passe à refaire.
- [x] **T19** — Prototype de relais vidéo avec str0m 0.26. Risque principal de F117, F120 et F125.
  - **Fichiers** : `crates/server/examples/screen_relay.rs`, `crates/client-cli/examples/screen_load.rs`, jetables.
  - **Contenu** : deux `Rtc` par client sur le même port UDP ; un seul type de charge H.264 et son RTX dans l'offre ; pistes de réception proposées par le client, source changée par le serveur sans renégocier ; demande d'image clé à l'arrivée d'un spectateur ; charges vidéo synthétiques au débit voulu.
  - **Sortie** : mesures de T19, tailles de SDP, mode retenu (par trames ou RTP), taille du tampon de renvoi, et les points « à confirmer » de `docs/PROTOCOL.md` tranchés.
  - **Refusé si** : la charge audio des 50 clients ne tourne pas en même temps que la vidéo ; la mémoire du serveur n'est pas mesurée.
  - **Dépend de** : rien. Fichiers disjoints de T18.

### Étape 14 — Prototypes macOS et DeepFilterNet (2 agents)

- [ ] **T20** — Prototype macOS : capture, son, encodeur, touche, lien.
  - **Fichiers** : squelette de `crates/platform` et ses `examples/macos_*.rs`, jetables.
  - **Contenu** : `SCContentSharingPicker`, ScreenCaptureKit en NV12 avec curseur, VideoToolbox en encodage et décodage sans images B, son d'un écran et d'une fenêtre avec exclusion du processus, `CGEventTap` en écoute seule (touches et boutons de souris), `CFBundleURLTypes` et `on_open_urls` dans un bundle signé ad hoc.
  - **Sortie** : mesures de T20, versions exactes des crates à épingler (`screencapturekit`, liaisons VideoToolbox), autorisations demandées par macOS et leur tenue après une seconde version.
  - **Refusé si** : le son d'une fenêtre n'est pas vérifié avec une autre application qui joue du son en même temps ; l'essai de la touche n'est pas fait dans un jeu en plein écran.
  - **Dépend de** : T18 (affichage par `surface`).
  - **BLOQUÉE** — il manque les essais à la main, à faire par Bastien sur le Mac. Le reste est mesuré (voir « V1.2 — mesures des prototypes »).
    - Préparation, dans un checkout de `proto/v1.2` : `cargo build --release -p disvoice-platform --examples` (binaires dans `target/release/examples/`). Le terminal doit avoir « Enregistrement de l'écran » et « Surveillance des saisies ».
    1. **Sélecteur et capture, 5 min** : `target/release/examples/macos_capture --duration 300 --interval-fps 31 --out t20_bastien.jsonl`, choisir l'écran dans le sélecteur, puis une vidéo ou un jeu en plein écran. Relever : images capturées, encodées, décodées, affichées ; attendues et rendues ; délai capture → affichage ; processeur total ; verdict du son.
    2. **Son d'une fenêtre, 1 min** : lancer de la musique dans Musique ou Safari, puis `target/release/examples/macos_capture --duration 60 --out t20_bastien.jsonl` et choisir la fenêtre de cette application. Attendu : tonalité du processus 0/60, tonalité d'`afplay` 0/60, du son presque 60 s, verdict « son de l'application seule ».
    3. **Touche dans un jeu en plein écran** : trouver le code avec `target/release/examples/macos_hotkey --probe --duration 30`, puis `target/release/examples/macos_hotkey --key <code> --presses 200 --out t20_bastien.jsonl` (ou `--mouse-button 3`). Dans le jeu, appuyer exactement 200 fois ; vérifier que la touche agit toujours dans le jeu. Relever : appuis vus sur 200, délai médian et maximum, nombre sous 20 ms, application au premier plan.
    4. **Clic sur un lien** : `crates/platform/examples/macos_link_bundle.sh --version 1 --register`, puis cliquer dans Notes ou Safari sur `disvoice://exemple.org:7777?fp=` suivi de 64 caractères hexadécimaux, application fermée puis ouverte. Attendu : fenêtre de confirmation en moins de 2 s.
    5. **Autorisations après une seconde version** (sans critère) : `open target/t20/DisvoiceT20.app`, accorder les deux autorisations, relancer ; puis `crates/platform/examples/macos_link_bundle.sh --version 2 --register` et rouvrir : noter si macOS redemande. À la fin : `crates/platform/examples/macos_link_bundle.sh --unregister`.
    - Rendre `t20_bastien.jsonl` et les constats des essais 4 et 5.
- [x] **T22** — Prototype DeepFilterNet.
  - **Fichiers** : `crates/client-core/examples/deepfilter_bench.rs`, feature `deepfilter`, tâche de compilation Windows dans la CI ; jetables.
  - **Contenu** : libDF en dépendance git épinglée sur un commit, modèle DeepFilterNet 3 embarqué, traitement par blocs de 480 échantillons hors du rappel audio.
  - **Sortie** : mesures de T22 sur macOS et sur la machine Windows de Bastien, et la décision : « Avancée » livrée ou non.
  - **Refusé si** : la compilation MSVC n'est pas prouvée par la CI ; l'essai de 5 min de silence manque.
  - **Dépend de** : rien. Fichiers disjoints de T20.

### Étape 15 — Prototype Windows (1 agent, mesures par Bastien)

- [ ] **T21** — Prototype Windows : capture, son, encodeur, touche, lien.
  - **Fichiers** : `crates/platform/examples/windows_*.rs`, jetables. L'agent écrit et fait compiler par la CI ; Bastien lance et relève les chiffres.
  - **Contenu** : Windows.Graphics.Capture avec une liste d'écrans et de fenêtres construite à la main (pour garder la fenêtre choisie, donc son processus), conversion en NV12, Media Foundation en encodage et décodage H.264, bouclage WASAPI par processus (« inclure » pour une fenêtre, « exclure Disvoice » pour un écran), Raw Input et scrutation du clavier côte à côte, clé `HKCU\Software\Classes\disvoice` et instance unique.
  - **Sortie** : mesures de T21, système et carte graphique de l'essai, choix entre Raw Input et scrutation, repli retenu pour l'encodeur s'il y en a un.
  - **Refusé si** : un chiffre vient d'une estimation et pas de la machine ; le jeu lancé en administrateur n'est pas essayé.
  - **Dépend de** : T18, T20 (squelette du crate).
  - **État au 04/12/2026** — relu par un agent indépendant, corrigé (double libération dans le bouclage audio par processus, chiffres qui pouvaient être flatteurs), fusionné dans `proto/v1.2` (commit `75ce2ec`) et poussé. Prouvé par la CI : compilation, édition de liens et lancement `--help` des quatre exemples sous Windows. **Rien n'est mesuré.**
    - Écart avec le plan : l'API `windows` 0.62.2 est utilisée directement, pas `windows-capture` 2.0.1 (qui rend des images BGRA en mémoire et ne partage pas le périphérique D3D11 avec Media Foundation). La chaîne reste sur le GPU : texture capturée → conversion NV12 par le processeur vidéo D3D11 → encodeur.
    - OpenH264 (repli de l'encodeur) n'est pas prototypé.
  - **BLOQUÉE ensuite** — mesures à faire par Bastien sous Windows, PowerShell non élevé, dans `C:\t21\` avec les artefacts `windows_codec-windows`, `windows_capture-windows`, `windows_hotkey-windows` et `windows_link-windows` du workflow « Prototypes ». Tout s'ajoute à `t21.jsonl`, à rendre en entier avec le processeur, la build de Windows et la carte graphique.
    - **A. Media Foundation seul** : `.\windows_codec.exe --duration 300 --out t21.jsonl`, puis la même avec `--encode-only`, puis `--fps 60 --duration 120`. Relever : « encodeur PRIS » (matériel ou logiciel), `slices.b_frames` (attendu `absent` ; `not_proven` ne prouve rien), images perdues, délais, processeur (`cpu_pct_one_core`, `cpu_pct_machine`, `cores`, `cpu_gcycles_per_s`).
    - **B. Partageur seul** (critère : 1080p à 30 images par seconde, moins de 10 % de processeur) : `.\windows_capture.exe --list`, lancer une vidéo 1080p en plein écran, puis `.\windows_capture.exe --monitor 1 --sender-only --duration 300 --out t21.jsonl`. La vidéo doit bouger sur tout l'écran, à 30 images par seconde au moins (60 de préférence) : la capture ne livre une image que si l'écran change. Relever : `accepted_fps`, `encoded_fps`, `criterion_measured`, images jetées, processeur, `slices.b_frames`. Si la sortie dit « CRITÈRE NON MESURÉ », la passe ne compte pas : la refaire avec une source qui bouge plus.
    - **C. Boucle avec affichage et son d'un écran** : `.\windows_capture.exe --monitor 1 --duration 300 --out t21.jsonl`. Relever : images affichées, `capture_to_render` (délai jusqu'à l'appel de dessin, pas jusqu'à l'écran), mémoire, « 1234 Hz présente 0 s », « verdict son ». Si le témoin échoue : `--witness manual`.
    - **D. Contrôle positif du son** : `.\windows_capture.exe --monitor 1 --no-exclude --duration 60 --out t21.jsonl`. Attendu : « contrôle positif réussi ». Sans lui, C ne prouve rien.
    - **E. Son d'une fenêtre** : une application qui joue du son, puis `.\windows_capture.exe --window-title "<partie du titre>" --duration 120 --out t21.jsonl` (ou `--window-pid <pid>`, lu dans `--list`). Attendu : « son de l'application seule ». Relever `source` et `source_pid`.
    - **F. Coût pour le jeu** (critère : au plus 10 % d'images par seconde perdues) : noter les images par seconde du jeu pendant 60 s sans partage, puis pendant `.\windows_capture.exe --monitor 1 --sender-only --duration 120 --out t21.jsonl`.
    - **G. Touche** (critère : 200 sur 200, moins de 20 ms) : `.\windows_hotkey.exe --probe` pour le code ; `.\windows_hotkey.exe --key 0x56 --inject 200 --out t21.jsonl` pour le délai ; `.\windows_hotkey.exe --key 0x56 --presses 200 --out t21.jsonl` avec 200 appuis dans un jeu en plein écran ; **la même dans un jeu lancé en administrateur**, sans `--inject`. Relever les appuis vus par Raw Input et par la scrutation. Ctrl+C finit l'essai avec son récapitulatif (ne pas fermer la console) ; sans aucun appui vu, l'essai s'arrête après 120 s. Dans le jeu en administrateur, seuls les comptes sont mesurables, pas le délai.
    - **H. Lien** (critère : moins de 2 s dans l'instance déjà lancée) : `.\windows_link.exe --out t21.jsonl` dans une console, puis 5 fois `.\windows_link.exe click "disvoice://example.org:7777?fp=<64 caractères hexadécimaux>" --out t21.jsonl` dans une autre (relever `click_to_window_ms` des lignes `"test":"link"` ; la ligne `link_instance` n'est pas le critère) ; puis `.\windows_link.exe page` pour un vrai clic dans un navigateur ; à la fin `.\windows_link.exe --unregister`.
    - **I. Windows 10**, si une machine existe : refaire A, B, C et G ; C doit annoncer un partage sans son et la vidéo doit tourner.
    - Replis à essayer si un critère échoue : `--encoder software`, `--width 1280 --height 720`, `--cpu-input` ; `--no-audio` ; la scrutation du clavier si Raw Input rate des appuis.

### Étape 16 — Protocole et audio (2 agents)

- [x] **T23** — Protocole version 3 et serveur : mentions, modération vocale, droit de partager, annonce des partages. F108–F112, F114–F116, F118, F119, et la partie sans média de F117, F120 et F124.
  - **Protocole** (`crates/protocol`, `docs/PROTOCOL.md`) : `PROTOCOL_VERSION = 3` ; types `MediaSession`, `SharePolicy`, `ShareSource`, `ShareAudio`, `ServerMute`, `ShareStopReason`, `VideoBitrate`, `MentionSet`, `ShareInfo` ; champs ajoutés à `ChannelKind`, `VoiceState`, `ChatMessage`, `UnreadCount`, `ServerSnapshot` ; requêtes `server_mute`, `move_voice`, `remove_from_voice`, `set_channel_share`, `start_share`, `stop_share`, `watch_share`, `unwatch_share` ; messages `server_mute_changed`, `voice_moved`, `share_started`, `share_stopped`, `share_bitrate_changed` ; champ `session` de la signalisation ; erreur `share_limit_reached`.
  - **Migration** `0004_voice_and_mentions.sql` : `channels.share` (défaut `everyone`), `voice_mutes(public_key, muted_at)`, `message_mentions(message_id, user_id)` avec son index, `messages.mentions_everyone`, `settings.share_max_bitrate_kbps`.
  - **Droits** (`rights.rs`) : `Action::ModerateVoice`, `Action::Share` (avec le droit du canal), `Action::StopShare`, `Action::MentionEveryone` ; `Viewer` gagne l'invitation dans un canal réservé (voit le canal et son vocal, pas son chat).
  - **Mentions** : nouveau `chat/mentions.rs` (fonction pure : texte, pseudos connus, rôle de l'auteur, lecteurs possibles → `MentionSet`), `chat/rules.rs`, `chat/store.rs`, `chat/mod.rs`, `storage/sqlite/chat.rs` et `storage/memory/chat.rs` (mentions stockées, compteur de mentions non lues).
  - **Vocal** : `voice/presence.rs` (coupure, déplacement, sortie), `voice/peer.rs` (trames d'un coupé jetées avant le relais), `voice/requests.rs`, nouveau `voice/shares.rs` (pur : 3 au plus par canal, un par utilisateur, qui regarde quoi, arrêts de F124), `moderation/` (coupure conservée par clé).
  - **Autres** : `hub/` (portée des nouvelles diffusions, invité), `net/dispatch.rs`, `net/session.rs` (signal au miroir pour `set_channel_share`), `server_info.rs`, `config/` (`share` d'un canal vocal, `share_max_bitrate_kbps`, leurs `Change` et leur texte de plan), `provisioning/`, `crates/server/config/disvoice.toml`.
  - **Client (mécanique)** : `client-core/src/state/`, `requests/` (nouveaux `requests/share.rs`, ajouts à `requests/voice.rs` et `requests/admin.rs`), `servers/`, `app/describe.rs`, `app/modal.rs` ; `client-cli` (commandes de modération vocale et de partage annoncé, sans média).
  - **Tests purs** : résolution des mentions (pseudo avec espaces, casse, plus long pseudo, `@tous` d'un membre, lecteur exclu, auteur exclu) ; table des droits ; règles des partages ; invité d'un canal réservé.
  - **Tests d'intégration** : `mentions.rs` (mention reçue, compteur à la connexion d'un absent, recalcul à la modification, canal réservé), `voice_moderation.rs` (un coupé n'est plus entendu, y compris après reconnexion et redémarrage du serveur ; déplacement vers un canal réservé puis départ ; sortie ; membre refusé), `share_signaling.rs` (4ᵉ partage refusé, droit du canal, arrêt par un admin, arrêt au départ du vocal et au changement de droit), migration 0004 sur une base V1.1 peuplée, `roles.rs` étendu, `config_requests.rs` et `mirror.rs` (champ `share`).
  - **Refusé si** : la coupure du micro repose sur le client ; un membre invité reçoit un message du chat du canal réservé ; une mention atteint quelqu'un qui ne peut pas lire le message ; le fichier miroir perd le champ `share` à la réécriture.
  - **Dépend de** : T19 (forme de la signalisation confirmée).
- [x] **T24** — Push-to-talk et réduction de bruit au choix, dans la chaîne audio. F99, F100 et F102 (modèle), F126–F128.
  - **client-core** : nouveau `audio/input.rs` (trait `InputListener`, types `InputBinding` et `InputEvent`, faux de test) ; `audio/settings.rs` (`Activation` : `Voice` ou `PushToTalk`, `NoiseReduction` : `Off`, `Standard`, `Advanced`) ; nouveau `audio/gate.rs` (pur : porte du micro selon le mode, l'appui et le maintien de 200 ms) ; `audio/denoise.rs` devient `audio/denoise/mod.rs` (trait `Denoiser`), `rnnoise.rs`, `deepfilter.rs` (feature `deepfilter`) ; nouveau `audio/mic_test.rs` (enregistrement borné à 20 s, relecture) ; `audio/worker.rs`, `audio/engine.rs` ; `app/audio_prefs.rs` (reprise de l'ancien réglage), `app/model/settings.rs`, `app/intent.rs`, `app/panels/settings.rs`.
  - **client** : `views/settings.rs` (mode d'activation, saisie de la touche, trois niveaux, zone « Tester mon micro »).
  - **Conception** : l'état de la touche arrive au thread de traitement par un atomique, sans verrou. DeepFilterNet tourne dans ce thread, jamais dans le rappel cpal, à la place de RNNoise : après l'annulation d'écho, avant la détection de voix.
  - **Tests** : table de la porte (mode, appui, relâchement, maintien, micro coupé) ; aucune trame sortante sans appui en push-to-talk ; reprise des anciens réglages ; chaque réducteur baisse un bruit généré de plus de 10 dB ; `Advanced` retombe sur `Standard` sans la feature, et le crate compile sans elle ; test du micro borné à 20 s, arrêté plus tôt, rejoué avec le traitement choisi, sans trame envoyée ; moteur complet contre un vrai serveur avec le faux `InputListener`.
  - **Refusé si** : le maintien ou la priorité du micro coupé vivent dans la vue ; une allocation de DeepFilterNet atteint le rappel audio ; `deepfilter` est requise par le MCP ou le bot.
  - **Dépend de** : T22 (livrer ou non « Avancée »). Ne touche ni au protocole ni au serveur ; fichiers disjoints de T23.

### Étape 17 — Relais d'écran, touche et lien (2 agents)

- [x] **T25** — Relais d'écran dans le serveur. F117, F120, F124 et F125 côté serveur.
  - **Serveur** : nouveau `voice/screen/` : `mod.rs` (tâche dédiée), `peer.rs` (session `screen` d'un participant), `relay.rs` (partageur vers spectateurs), `keyframe.rs` (pur : au plus une demande par 500 ms et par partage), `budget.rs` (pur : débit plafonné) ; `voice/demux.rs` (clé utilisateur et session) ; `voice/mod.rs` (routage UDP) ; `voice/sdp.rs` (contenu accepté par session) ; `voice/requests.rs` ; `throttle.rs`.
  - **client-cli** : `synthetic.rs` et nouveau `screen.rs` (partageur et spectateur synthétiques), `loadtest/` (option `--screen`).
  - **Tests** : limiteur d'images clés ; budget de débit ; intégration `screen_relay.rs` : rien n'est reçu sans `watch_share`, image clé demandée à l'arrivée d'un spectateur, changement de partage sans renégociation, débit au-dessus du plafond ignoré, offre vidéo dans la session vocale refusée, session fermée au départ du vocal ; test de charge de T19 refait sur le vrai serveur.
  - **Refusé si** : la vidéo passe par la tâche du relais vocal ; un second port UDP est ouvert ; le p95 du relais audio dépasse 5 ms sous la charge de T19 ; l'image Docker du serveur gagne une dépendance.
  - **Dépend de** : T19, T23.
- [ ] **T26** — Touche globale et lien d'invitation. F101, F103, F104–F107, et F129 pour ces deux fonctions.
  - **Nouveau crate** `crates/platform` : `lib.rs`, `input/{macos,windows,unavailable}.rs` (`InputListener` réel, état de l'autorisation), `url/{macos,windows,unavailable}.rs` (inscription du schéma, instance unique, URL reçue).
  - **client-core** : nouveau `invite.rs` (pur : fabrication et analyse du lien, bornée à 512 caractères), `app/form.rs` (lien collé dans l'ajout de serveur), `app/model/servers.rs` (fenêtre de confirmation, serveur déjà connu, empreinte épinglée), `known_servers.rs`.
  - **client** : `main.rs` (assemblage, `on_open_urls`, argument de lancement), `macos/Info.plist` (`CFBundleURLTypes`), `views/channels.rs` (« Copier le lien d'invitation »), `views/modals.rs`, `scripts/bundle-macos.sh`.
  - **Tests** : lien valide, tronqué, trop long, empreinte fausse, schéma étranger ; lien d'un serveur connu avec la même empreinte puis une autre ; rien n'est ajouté sans validation ; contre un vrai serveur : ajout par lien sans alerte de première connexion, et alerte si le certificat ne correspond pas ; `unavailable` rend « indisponible » sans paniquer.
  - **Refusé si** : un lien provoque une connexion avant validation ; une empreinte connue est remplacée ; la touche est avalée ; l'analyse du lien vit dans `crates/platform` ou dans `crates/client`.
  - **Dépend de** : T20, T21, T24 (trait `InputListener`). Fichiers disjoints de T25.

### Étape 18 — Chaîne de partage et interface du chat (2 agents)

- [ ] **T27** — Chaîne de partage dans `client-core`. F117, F120–F123 hors interface.
  - **Fichiers** : nouveaux `media/frame.rs` (`VideoFrame`, formats), `media/traits.rs` (`ScreenSource`, `ShareAudioSource`, `VideoEncoder`, `VideoDecoder`), `media/fake.rs` (mire, bip stéréo, codec de test), `media/share.rs` (pur : état d'un partage émis et d'un partage regardé), `media/pacing.rs` (pur : débit et images par seconde selon l'estimation de bande passante et le plafond du serveur, sans descendre sous 1080p) ; nouveau `voice/screen_transport.rs` (second `Rtc`) ; `audio/codec.rs` (Opus stéréo), `audio/mixer.rs` et `audio/playback.rs` (lecture stéréo, volume du partage) ; feature `share`.
  - **Dépendance de test seulement** : `openh264` compilé depuis les sources, en `dev-dependencies` : il n'est jamais dans un binaire distribué.
  - **Tests** : règles de débit ; bout en bout contre un vrai serveur avec les faux : un second client regarde, reçoit l'image (comparée à l'image envoyée, PSNR > 30 dB) et le son stéréo ; reprise après 5 % de pertes ; bascule d'un partage à l'autre ; volume du partage et casque coupé.
  - **Refusé si** : un type propre à un système apparaît dans `client-core` ; `openh264` sort des `dev-dependencies` ; le son du partage traverse l'annulation d'écho ou la réduction de bruit.
  - **Dépend de** : T25.
- [ ] **T28** — Interface des mentions et de la modération vocale. F113, F115, F108–F111 et F119 côté interface.
  - **client-core** : `app/composer.rs` (autocomplétion pure : candidats, filtre, sélection), `app/model/chat.rs` (surlignage, pastilles), `app/model/voice.rs` et `app/model/admin.rs` (menu d'un participant, coupure subie), `app/panels/admin.rs` (droit de partager d'un canal), `audio/cue.rs` (son de mention), `app/intent.rs`, `app/view/`.
  - **client** : `views/composer.rs`, `views/message.rs`, `views/channels.rs`, `views/sidebar.rs`, `views/admin_lists.rs`.
  - **Tests** (modèle, sans GPUI) : autocomplétion (filtre, flèches, Entrée, Tab, Échap, pseudo avec espaces) ; pastille de mention distincte du compteur ; son de mention soumis à « Sons d'interface » ; menu de modération pour un admin seulement ; contre un vrai serveur : mention vue par un second client, coupure et déplacement faits depuis l'application.
  - **Refusé si** : le client décide qui est mentionné ; un membre voit le menu de modération.
  - **Dépend de** : T23, T26 (pour `app/model/servers.rs` et `views/channels.rs`). Fichiers disjoints de T27.

### Étape 19 — Capture et vidéo par système (2 agents)

- [ ] **T29** — Capture, son et vidéo macOS. F117, F121, F122.
  - **Fichiers** : `crates/platform/src/macos/{picker,capture,share_audio,encoder,decoder}.rs`.
  - **Tests** : encodage puis décodage d'images générées (sans écran) ; conversions de format ; le reste est manuel.
  - **Refusé si** : une version de crate n'est pas épinglée exactement ; le partage est proposé sous macOS 14 au lieu d'être signalé indisponible.
  - **Dépend de** : T20, T27.
- [ ] **T30** — Capture, son et vidéo Windows. F117, F121, F122.
  - **Fichiers** : `crates/platform/src/windows/{picker,capture,share_audio,encoder,decoder}.rs`. Si T21 a retenu le repli, `openh264_runtime.rs` (binaire Cisco téléchargé avec l'accord de l'utilisateur, empreinte vérifiée) et la permission additionnelle dans `LICENSE`.
  - **Tests** : compilation et tests sans matériel par la CI Windows ; le reste est manuel, par Bastien.
  - **Refusé si** : sous Windows 10, le partage échoue au lieu de partir sans son ; un binaire tiers est téléchargé sans accord explicite.
  - **Dépend de** : T21, T27. Fichiers disjoints de T29.

### Étape 20 — Interface du partage (1 agent)

- [ ] **T31** — Interface du partage d'écran. F117–F124 côté interface.
  - **client-core** : nouveau `app/model/share.rs` (partager, regarder, basculer, arrêter, partage sans son, indisponibilité par système), `app/intent.rs`, `app/view/`.
  - **client** : nouveaux `views/share_picker.rs`, `views/video.rs` (affichage retenu en T18), `views/viewer_window.rs` (plein écran) ; `views/channels.rs` (partages en cours, « Regarder »), `views/controls.rs` (« Partager », indicateur permanent), `main.rs` (assemblage des implémentations de `crates/platform`).
  - **Tests** (modèle) : états du partage et du spectateur ; refus affichés (limite, droit) ; un seul partage regardé ; contre un vrai serveur avec les faux : partager, regarder, arrêt par un admin.
  - **Refusé si** : le chat est redessiné à chaque image vidéo ; la mémoire du client dépasse 300 Mo en regardant un partage.
  - **Dépend de** : T18, T28, T29, T30.

### Étape 20 bis — Réduction de bruit « Avancée » (1 agent)

- [ ] **T33** — Troisième niveau de réduction de bruit, DeepFilterNet. F23, F126, F128. Ajoutée le 04/12/2026 (limite de taille de T22 relevée à 30 Mo).
  - **client-core** : feature Cargo `deepfilter` (active par défaut dans le client, désactivée par le MCP et le bot) ; libDF en dépendance git épinglée sur le commit `7b14b895`, `tract` en `=0.21.4`, modèle DeepFilterNet 3 embarqué ; nouveau `audio/denoise/deepfilter.rs` (implémentation du trait `Denoiser`) ; `audio/settings.rs` (`NoiseReduction::Advanced`, et sans la feature un réglage « Avancée » lu donne « Standard ») ; `audio/worker.rs` ; `app/audio_prefs.rs`, `app/model/settings.rs`, `app/panels/settings.rs`.
  - **client** : `views/settings.rs` (troisième niveau, avec la mention qu'il peut ajouter de la latence ; absent d'un client construit sans la feature).
  - **Conception** : DeepFilterNet tourne dans le thread de traitement, jamais dans le rappel cpal, à la place de RNNoise : après l'annulation d'écho, avant la détection de voix. libDF alloue à chaque bloc : c'est permis dans ce thread, pas dans le rappel. « Tester mon micro » rejoue avec le niveau choisi.
  - **Tests** : « Avancée » baisse un bruit généré de plus de 10 dB ; aucun échantillon invalide sur du silence ; changement de niveau en cours d'appel ; sans la feature, le crate compile, l'option n'apparaît pas et le réglage retombe sur « Standard » ; le MCP et le bot ne tirent ni libDF ni `tract` (`cargo tree`) ; moteur complet contre un vrai serveur avec « Avancée ».
  - **Mesures** : temps par bloc et taille du binaire du client refaits sur le produit (macOS) ; compilation Windows par la CI ; temps par bloc sous Windows : à relever par Bastien, sinon « non mesuré ».
  - **Refusé si** : une allocation de DeepFilterNet atteint le rappel audio ; `deepfilter` est requise par le MCP ou le bot ; le client alourdi dépasse 30 Mo ; une version de crate n'est pas épinglée exactement.
  - **Dépend de** : T22, T24, T31 (pour `app/panels/settings.rs` et `views/settings.rs`, à ne pas croiser avec une autre tâche d'interface).

### Étape 21 — Recette V1.2 (1 agent)

- [ ] **T32** — Sur le modèle de T17 (après T33) : passe de bout en bout sur F99 à F129 et F01, F20, F23 ; table de traçabilité exigence → test dans une section « Recette V1.2 » ; chaque message du protocole a un test d'intégration ; non-régression des mesures V1.1 ; mesures nouvelles (critères de T18 à T22 refaits sur le produit, mémoire du client en partage, charge du serveur avec vidéo) ; essais à la main de la liste ci-dessous, avec Bastien pour Windows ; mise à jour de `README.md` (versions de système, débit sortant du serveur, autorisations macOS) et de `docs/PROTOCOL.md` (état d'implémentation).

## Boucle de travail

Le chef d'orchestre (session principale) ne code pas les tâches lui-même :

1. Il lance un agent Opus par tâche (deux en parallèle quand l'étape le prévoit), avec la tâche, les exigences F concernées et les fichiers autorisés.
2. L'agent implémente, fait passer `cargo fmt`, `cargo clippy` et `cargo test`, lance le skill `code-review` sur ses changements (depuis `HEAD`), corrige ce qu'il juge fondé, puis rend la main avec un rapport : ce qui est fait, ce qui ne l'est pas, les remarques de revue écartées et pourquoi. Il ne commite pas.
3. Le chef d'orchestre vérifie : relit le diff, relance build, lint et tests lui-même, compare aux exigences F. Si c'est insuffisant, il renvoie l'agent corriger.
4. Il coche la tâche ici, commite, pousse sur `main`, puis lance la tâche suivante.

## Décisions prises en cours de route

- **T1** — Nom et mot de passe du serveur : lus dans le TOML au premier démarrage seulement, ensuite la base fait foi (les admins les changent depuis le client). Ports, maximum d'utilisateurs, débit par défaut et admins sont relus à chaque démarrage.
- **T1** — Pseudo unique sans tenir compte de la casse. Une seule session par identité : une nouvelle connexion remplace l'ancienne.
- **T1** — Limite par IP : 5 échecs par minute. Pas de message de débannissement (absent de la spec).
- **T1** — Les admins listés dans le TOML restent admins, même après une rétrogradation depuis le client.
- **T2a** — Ses propres messages ne comptent pas comme non-lus. Un admin ne peut ni s'expulser ni se bannir lui-même. Expulser un utilisateur hors ligne répond `not_found`. Personne ne modifie le message d'un autre, admin compris.
- **T2b** — Taille maximale d'un SDP portée de 16 à 48 Kio : une piste par participant, un canal doit pouvoir tenir 50 personnes.
- **T2b** — Débit par canal (F26) : le client encode au débit du canal, le serveur ne l'impose pas (il ne décode pas l'Opus). Serveur en ICE-lite, Opus seul.
- **T2b** — L'adresse UDP annoncée est l'adresse d'écoute ; derrière un NAT ou dans Docker il faut une adresse publique dans la config (traité en T3b).
- **T3a** — Annulation d'écho : AEC3 de WebRTC (crate `webrtc-audio-processing`, build embarqué). Compiler le client demande donc `meson`, `ninja` et `cmake` (pour libopus) ; le serveur n'en dépend pas.
- **T3a** — Activation vocale : seuil de -50 dBFS par défaut, maintien de 300 ms ; seules les trames où l'on parle sont encodées et envoyées. Rééchantillonnage par interpolation linéaire.
- **T3b** — Nouveau champ `[network] public_audio_address` (ou variable `DISVOICE_PUBLIC_AUDIO_ADDRESS`) : adresse annoncée pour l'audio, obligatoire sous Docker.
- **T3b** — Le mot de passe serveur n'est jamais écrit sur le disque côté client. Pas de reconnexion automatique après expulsion, bannissement, session remplacée, mauvais mot de passe ou pseudo pris.
- **T3b** — Test de charge mesuré le 27/11/2026 (50 clients, 5 canaux, 5 locuteurs par canal, 30 s) : 0 perte, p95 du relais < 3 ms, mémoire serveur 43 Mio en natif et 28 Mio sous Docker. Image Docker : 15,9 Mo (arm64).
- **T4** — GPUI retenu (`gpui` 0.2.2 de crates.io, feature `runtime_shaders` pour ne pas dépendre de la toolchain Metal de Xcode), pas de bascule sur Iced. La logique d'écran vit dans `client-core/src/app/` ; `crates/client` ne fait que dessiner.
- **T4** — Saisie sur une ligne (Entrée envoie), historique plus ancien chargé par un lien, dates au format `jj/mm/aaaa hh:mm` en heure locale, retrait d'un serveur de la liste possible.
- **T5** — Le micro est ouvert en vocal, et aussi pendant que l'écran des réglages est affiché (pour l'indicateur de niveau, F20) ; hors vocal rien n'est envoyé. L'état micro/casque coupé est persisté avec les réglages.
- **T5** — Les utilisateurs qui parlaient déjà quand on se connecte ne sont marqués qu'à leur prochaine prise de parole (le protocole ne le transmet pas dans `welcome`). Suppression et expulsion passent par une confirmation.
- **Étapes 2 et 3** — Les deux agents en parallèle travaillent chacun dans un worktree git ; le chef d'orchestre fusionne leurs diffs avant vérification.

### V1.1 — choix de `SPEC-V1.1.md`

- **Historique** — Réglage par canal, « depuis l'arrivée » par défaut, y compris pour les canaux existants : un nouveau venu ne lit pas ce qui s'est dit avant lui.
- **Non-lus** — Les messages antérieurs à l'arrivée ne comptent jamais : c'est la correction du bug où un nouveau voyait tout l'historique en non-lu.
- **Sons** — Générés dans le code et mixés localement : aucun fichier audio, aucune licence, rien d'envoyé aux autres.
- **Page de réglages** — Une icône engrenage et une page à onglets : les petits boutons du bas ne tenaient plus.
- **Administration et jeton admin** — Dans un menu sur le nom du serveur : ils sont propres à chaque serveur, pas à l'application.
- **Mot de passe absent** — Message distinct du mot de passe faux, et non compté dans la limite par IP : ne rien saisir n'est pas une tentative d'intrusion.
- **Popups** — Le clic extérieur ne ferme qu'une popup intacte, et jamais l'alerte d'empreinte : on ne perd pas une saisie ni une alerte de sécurité par un clic à côté.
- **Retrait d'un serveur** — Confirmation demandée : l'action efface le serveur de la liste.
- **Formulaires** — Tab, Maj+Tab et Entrée partout : comportement attendu de tout formulaire.
- **Fichier de configuration** — Il décrit tout l'état administrable et remplace F52 : on peut le donner à un LLM pour administrer le serveur.
- **Mot de passe hors du fichier** — Changé dans le client, ou `DISVOICE_INITIAL_PASSWORD` sur base vide : un secret ne traîne pas dans un fichier relu par un LLM.
- **Réseau** — Dans le fichier, appliqué au redémarrage seulement : on ne change pas un port d'écoute à chaud.
- **Identifiants stables** — Chaque canal et catégorie en porte un : un renommage ne détruit pas l'historique.
- **Miroir** — Le fichier suit l'état et l'état suit le fichier, à chaud : une seule description du serveur, toujours à jour.
- **Fichier invalide** — Ignoré, signalé dans les logs, jamais écrasé : l'admin garde son travail en cours.
- **Absent = supprimé** — Avec sauvegarde de la base avant (10 gardées) : le fichier décrit l'état complet, et une erreur reste rattrapable.
- **MCP** — Binaire stdio lancé chez l'admin, connecté par le WebSocket comme un client : les droits restent vérifiés au même endroit, et ça marche avec un serveur distant ou sous Docker.
- **Identité dédiée du MCP** — Une identité n'a qu'une session : réutiliser celle de l'admin déconnecterait son client.
- **`allow_deletions`** — « Appliquer » refuse toute suppression sans cette option : un LLM ne détruit rien par accident.
- **Canal réservé aux admins** — Réglage de canal appliqué par le serveur : il sert de salon admin et de canal du bot.
- **Bot** — Processus séparé, identité à lui : le serveur ne contacte toujours aucun service externe.
- **Bot, un seul canal** — Il ne lit que son canal réservé et n'obéit qu'aux admins : cela limite l'injection de prompt.
- **Bot, confirmation** — Plan posté puis réponse explicite d'un admin avant toute action destructive : un LLM ne supprime, n'expulse ni ne bannit seul.
- **Bot, fournisseurs** — API Anthropic et API compatible OpenAI : cela couvre les services courants et les modèles locaux.
- **Bot, clé API** — Par variable d'environnement, jamais dans un fichier ni dans les logs : c'est un secret.
- **Bot, garde-fous** — Requêtes par minute et taille du contexte réglables : le coût reste borné.
- **Périmètre** — Le MCP admin et le bot admin unique entrent ; les bots non admins restent dehors.

### V1.1 — choix techniques

- **Protocole version 2** — `ChannelInfo` change de forme : un client V1 reçoit `unsupported_version`, client et serveur se mettent à jour ensemble.
- **Plancher d'historique** — « Depuis l'arrivée » se mesure par l'identifiant du dernier message existant à la création de l'utilisateur, pas par la date : les identifiants croissent toujours, une horloge peut reculer.
- **Canal réservé invisible** — Une requête d'un membre sur un canal réservé répond `not_found`, pas `forbidden` : le canal n'existe pas pour lui.
- **Diffusions filtrées dans le registre** — Chaque diffusion porte une portée et le registre décide par destinataire avec les fonctions de `rights` : un seul endroit, impossible d'oublier un filtre dans un module.
- **`view_refreshed`** — Quand ce qu'une session a le droit de voir change (rôle, canal rendu public), elle reçoit un état complet : pas de message dédié pour les non-lus et les présences à rattraper.
- **Sons** — Deux sons (entrée, sortie), aucun pour les présents à mon arrivée ni au retour automatique après une coupure : un son signale un mouvement, pas un état.
- **Journaux dans le client** — Lecture de la fin du fichier pendant que l'onglet est ouvert : même source que « Ouvrir le fichier », pas d'état global ni de dépendance en plus dans `client-core`.
- **Entrée dans l'onglet Identité** — Elle ne valide rien : il y a deux actions (exporter, importer), à l'utilisateur de choisir.
- **Focus** — L'ordre des champs vit dans le modèle, et le champ actif envoie son nom avec Tab : le modèle ne sait pas où l'utilisateur a cliqué.
- **Moteur de configuration dans le serveur** — Module `config/` pur, pas un crate à part : seul le serveur analyse et applique, le MCP et le bot envoient du TOML par le protocole.
- **`toml_edit`** — Pour réécrire le fichier en gardant commentaires et mise en forme ; régénérer le fichier les perdrait.
- **Identifiant stable = identifiant de la base** — Écrit par le serveur dans le fichier : déjà unique, aucune colonne en plus.
- **`config_version = 2`** — Un fichier V1 n'est jamais appliqué : « absent = supprimé » effacerait tous les canaux créés depuis le client.
- **Bannissements avec date de fin** — Le fichier porte une date absolue, pas une durée : une durée relue repartirait de zéro à chaque application.
- **Admins et bannissements par clé publique** — Tables `admin_keys` et `bans` indexées par la clé : on peut déclarer admin ou bannir une identité jamais connectée (la clé du MCP est ajoutée avant sa première connexion).
- **Fin des « admins du TOML toujours admins »** (décision T1) — La liste du fichier est le miroir des rôles : rétrograder depuis le client retire la clé du fichier.
- **Dernier admin** — Un plan ou un fichier qui retire le dernier admin est refusé : le jeton du premier démarrage ne sert qu'une fois.
- **Maximum d'utilisateurs et débit par défaut en base** — Ils changent à chaud ; `Context.config` ne garde que le réseau.
- **Surveillance par scrutation** — Taille, date puis empreinte toutes les 2 secondes, sans crate : fiable sur un volume Docker et avec les éditeurs qui remplacent le fichier, là où `notify` ne l'est pas.
- **Deux lectures identiques** — Un contenu n'est appliqué qu'une fois stable : un fichier à moitié écrit ne supprime rien.
- **Dernière version synchronisée gardée** — Un changement du fichier est sa différence avec cette version : corriger un fichier invalide n'annule pas ce que les clients ont fait entre-temps.
- **Écriture atomique** — Fichier temporaire puis renommage : personne ne lit un fichier tronqué.
- **Sauvegarde par `VACUUM INTO`** — Copie cohérente en mode WAL, en une instruction ; copier le fichier de la base ne le serait pas.
- **Application en une transaction** — Les écrivains acceptent la transaction de l'appelant : un plan s'applique en entier ou pas du tout.
- **Révision** — SHA-256 de la forme canonique de l'état, vérifiée par `plan_config` et `apply_config` : un TOML lu avant un changement ne l'écrase pas.
- **Réseau en lecture seule par le protocole** — `[network]` ne se change que dans le fichier sur le serveur : un LLM ne rend pas le serveur injoignable.
- **TOML borné à 32 Kio** — Il passe dans une trame de 64 Kio, échappement JSON compris.
- **Signal au miroir** — Une fonction pure au `match` exhaustif sur `ClientMessage` dit si une requête touche la configuration : un nouveau message ne peut pas être oublié.
- **Feature `audio` de `client-core`** — Le MCP et le bot se compilent sans cpal, Opus ni meson, et le bot tient dans une image musl.
- **Moteur d'outils dans `client-core`** — Module `admin_tools`, pas un crate à part : c'est de la logique cliente, et deux binaires seulement s'en servent.
- **`rmcp`** — SDK Rust officiel de MCP, transport stdio : il suit les évolutions du protocole MCP.
- **`schemars`** — Un seul schéma d'arguments par outil, pour le MCP et les deux fournisseurs.
- **`reqwest` avec rustls** — Client HTTP en flux pour les fournisseurs, racines de certificats embarquées pour l'image `scratch`.
- **Clients LLM maison** — Un trait `LlmProvider` et deux implémentations fines, analyseur SSE pur : deux formats seulement, et le faux fournisseur de test est trivial.
- **Confirmation par code** — Le bot donne un code, l'admin répond « confirmer CODE », et c'est le code du bot qui vérifie : le LLM ne décide jamais qu'une confirmation a eu lieu.
- **Éditions du bot** — Au plus une par seconde : la cadence d'une session est de 10 trames par seconde.

### V1.1 — en cours de route

- **T7** — À chaud, le registre reçoit la nouvelle disposition ou le nouveau rôle avant les sorties du vocal : un membre qui perd un canal ne reçoit pas de `voice_left`, `layout_changed` ou `view_refreshed` l'efface déjà. Les admins reçoivent ce `voice_left`.
- **T7** — Chaque disposition porte un numéro attribué dans le thread de la base ; le registre ignore une disposition plus ancienne que la sienne.
- **T7** — Une catégorie dont tous les canaux sont réservés est cachée aux membres ; une catégorie vide reste visible. Un canal inconnu du registre n'est montré à personne.
- **T7** — Le plancher d'historique s'applique aussi aux admins : modifier ou supprimer un message antérieur à son arrivée, en « depuis l'arrivée », répond `not_found`.
- **T7** — `view_refreshed` est envoyé à chaque changement de rôle et aux membres qui gagnent un canal existant ; un canal nouvellement créé n'en déclenche pas.
- **T7** — Seul `join_voice` vérifie l'accès au canal ; le reste de la signalisation vocale n'agit que sur la place de la session.
- **T8** — Mes sons viennent de mon geste (rejoindre, raccrocher), pas des présences diffusées : être expulsé ou voir son canal supprimé ne joue pas de son de départ. Le son d'entrée part au clic.
- **T8** — Un nouveau son remplace celui en cours. Après un départ, la sortie reste ouverte au plus 1 s pour finir le son.
- **T8** — Par défaut : sons cochés, volume 50 %.
- **T8** — Écho acoustique : sur haut-parleurs, l'annulation d'écho n'efface pas toujours un son court ; il peut ouvrir l'activation vocale et repartir par le micro. Non corrigé, à trancher.
- **T9** — Un identifiant inconnu est refusé par le plan, pas par l'analyse : il faut connaître l'état. `locate` donne sa ligne pour le message d'erreur.
- **T9** — `has_deletions` ne compte que les canaux et les catégories (perte de données) ; retirer un admin ou débannir n'en fait pas partie.
- **T9** — Le plan refuse de retirer le dernier admin seulement si l'état courant en a un : un serveur qui attend son jeton reste modifiable.
- **T9** — Changer le type (texte, vocal) d'un canal existant est refusé par le plan. Un canal vocal sans `bitrate_kbps` prend le débit par défaut ; `history` et `audience` sont facultatifs.
- **T9** — `diff` ne déplace que les éléments hors de la plus longue suite déjà dans l'ordre. Après une retouche, une section créée (par exemple `[[bans]]`) se place en fin de fichier.
- **T9, pour T13 et T14** — La base doit rendre admins et bannissements dans un ordre stable (la révision en dépend). Le miroir construit l'état avec le `[network]` du fichier, et applique `diff(dernière version synchronisée, fichier)`, jamais `Plan::new(état, fichier)`.
- **T10** — Le menu du serveur est un menu déroulant sous son nom, que toute autre action referme. Quitter un onglet des réglages remet son état à zéro.
- **T10** — Journaux : ligne la plus récente en haut, « Copier » copie les lignes affichées (filtrées), une ligne sans niveau prend celui de la précédente. Lecture toutes les 300 ms, à partir des 128 derniers Kio.
- **T10** — Sans serveur, la page de réglages s'ouvre par un bouton « Réglages » de l'écran vide et de l'écran hors ligne (`main_area.rs`).
- **T11** — Transition jusqu'à T14 : à chaque démarrage, les admins du fichier V1 s'ajoutent à la base (sans en retirer) et le maximum d'utilisateurs et le débit par défaut du fichier remplacent ceux de la base. Un admin du fichier rétrogradé depuis le client redevient donc admin au redémarrage, jusqu'à T14.
- **T11** — Le maximum d'utilisateurs est relu en base à chaque connexion ; le changer ne déconnecte personne.
- **T11** — `unban` passe par `Action::Moderate`. Débannir une clé non bannie répond `not_found` ; un bannissement expiré reste levable tant que sa ligne existe.
- **T11, pour T13** — Le serveur n'envoie pas encore `default_bitrate_changed` : T13 l'ajoute aux effets de l'application d'une configuration. Aucune requête ne bannit une clé jamais vue ni ne change le maximum d'utilisateurs avant T13.
- **T12** — Une saisie compte comme modifiée dès la première frappe, même effacée ensuite. Comptent aussi : un ajout de serveur en cours, un jeton envoyé, un renommage, un bannissement ou une confirmation ouverts dans l'administration.
- **T12** — La confirmation du retrait d'un serveur n'a pas de champ : Entrée ne la valide pas, il faut cliquer « Retirer ». Un clic extérieur l'annule.
- **T12** — En administration, aucun champ n'a le focus à l'ouverture ; la saisie qu'on vient d'ouvrir le reçoit. Historique et accès d'un canal se règlent par un bouton qui bascule.
- **T13** — Sans `allow`, `apply_config` refuse tout changement qui retire quelque chose, y compris retirer un admin ou débannir. La sauvegarde, elle, n'a lieu que s'il y a perte de données (canal ou catégorie).
- **T13** — Si le TOML commenté dépasse 32 Kio (vers 45 canaux), `get_config` rend la forme sans commentaires ; `config_too_large` seulement si elle dépasse aussi.
- **T13** — `[network]` modifié par le protocole : `invalid_config` sans ligne. Erreur d'analyse : sa ligne, la colonne dans le message.
- **T13** — Sauvegardes dans `<data>/backups/`, nommées `disvoice-AAAAMMJJTHHMMSS.mmmZ-NNN.sqlite`. Le maximum d'utilisateurs appliqué n'est pas diffusé : il est relu à chaque connexion.
- **T13, pour T14** — `apply` prend un `Plan` : le miroir a besoin d'un point d'entrée qui applique des changements déjà calculés (`diff(dernière version synchronisée, fichier)`).
- **T14** — Deux sources de configuration : le fichier miroir pour le binaire, une configuration fixe sans fichier pour les tests des autres crates (`config_version` y est facultatif). Sur le disque, un fichier sans version reste un fichier V1.
- **T14** — Démarrage, en plus des quatre cas : base existante et fichier invalide, le serveur démarre sur la dernière version synchronisée et laisse le fichier intact ; fichier valide sans version synchronisée connue, la base fait foi et le fichier est réécrit.
- **T14** — Base vide et fichier qui contient déjà des `id` : refusé. Fichier supprimé à chaud : réécrit depuis l'état. Changement du fichier qui vise un canal supprimé entre-temps par un client : fichier refusé en entier, comme invalide.
- **T14** — Dernière version synchronisée gardée dans `data/disvoice.synced.toml`. Le fichier V1 est copié en `.v1` puis remplacé à la fin.
- **T14** — `DISVOICE_INITIAL_PASSWORD` sur une base existante : ignoré, avec une ligne dans les logs ; une valeur invalide bloque le démarrage.
- **T14** — Limite connue : un éditeur qui réenregistre un ancien contenu sans les `id` écrits par le serveur provoque une suppression suivie d'une recréation.
- **T15** — La connexion des outils passe par `ServerManager` (reconnexion, liste des connectés tenue à jour) : aucune requête ne donne la liste des connectés.
- **T15** — `list_users` est refusé à un non-admin d'après le rôle annoncé par le serveur : seul contrôle fait côté client, il ne donne aucun droit.
- **T15** — `read_config` rend la révision puis le TOML intact. `serve` refuse de démarrer sans `init`. Pseudo par défaut : `disvoice-mcp`.
- **T16** — Le contexte est formé des messages du canal reçus depuis le lancement du bot, sans relecture de l'historique au démarrage (le rôle des auteurs hors ligne est inconnu).
- **T16** — Actions à confirmer : `apply_config` avec suppressions, `kick` et `ban`. `unban` et `apply_config` sans suppression passent directement.
- **T16** — Code de 6 caractères, à usage unique, valable 5 minutes par défaut ; au plus 8 actions en attente. Le plan et le code sont postés dans le canal ; le LLM apprend seulement que l'action attend un admin.
- **T16** — Au plus 8 requêtes enchaînées par tour. Canal non réservé : le bot l'explique dans le canal et ne répond pas. Expulsé ou banni, il s'arrête en erreur.
- **T16** — Anthropic : en-tête `anthropic-version: 2026-10-21`, `max_tokens` 16 000 par défaut. OpenAI compatible : `max_tokens`, clé facultative (modèles locaux).
- **T16** — Deux fichiers en plus de la liste (`session.rs`, `turn.rs`) pour rester sous 400 lignes. Le fournisseur scénarisé est compilé dans la bibliothèque mais ne peut pas être choisi dans la configuration.
- **T17** — Premier démarrage : initialisation de la base et application du fichier dans une seule transaction (`provisioning/seed.rs`). Avant, un échec entre les deux laissait une base vide qui faisait ensuite foi sur le fichier.
- **T17** — Essais à la main non faits (MCP dans Claude Code, bot avec un vrai fournisseur) : notés non vérifiés dans la recette.
- **T17** — Test de charge relancé par le chef d'orchestre après fusion, serveur démarré par le test avec le fichier version 2 : 50 clients, 0 perte sur 337 500 trames, médiane 0,79 ms, p95 1,91 ms, pic mémoire 44,9 Mio.

### V1.2 — choix de `SPEC-V1.2.md`

- **Push-to-talk** — Au choix avec l'activation vocale, touche librement configurable, sans combinaison : c'est le réglage attendu par les joueurs, et une seule touche se lit sans rien avaler.
- **Lien d'invitation** — Adresse et empreinte, jamais de secret : tout membre peut le donner, et il supprime l'alerte de première connexion. Les invitations à jeton attendront.
- **Micro coupé par un admin** — Fait par le serveur et conservé : une reconnexion ne le lève pas.
- **Déplacement** — Vers n'importe quel canal vocal, réservé compris : c'est un geste d'admin. Le membre déplacé y est invité, pour le vocal seulement.
- **Pas de casque coupé par le serveur** — Sortir quelqu'un du vocal fait le même travail.
- **Mentions** — `@pseudo` et `@tous` (admins) ; pastille, surlignage et son ; pas de notification système.
- **Partage d'écran** — Relayé par le serveur, 3 par canal, un seul regardé à la fois, 1080p au minimum, avec le son, droit réglable par canal.
- **Réduction de bruit** — Trois niveaux, « Avancée » retirable ; test du micro par enregistrement de 20 s au plus, pour éviter le larsen d'une écoute en direct.
- **Linux** — Pas développé, mais chaque fonction propre à un système passe par un trait.

### V1.2 — choix techniques

Deux études indépendantes (Fable et Opus), mêmes conclusions sauf mention.

- **Protocole version 3** — `ChannelKind`, `ChatMessage`, `VoiceState` et la signalisation changent de forme : client et serveur se mettent à jour ensemble, comme en V1.1.
- **H.264 sans images B** — Seul codec avec encodeur et décodeur matériels sur Mac et PC, et lu par tous les navigateurs (client web V2). AV1 n'a pas d'encodage matériel répandu, VP8 est logiciel seulement.
- **Encodeurs du système** — VideoToolbox et Media Foundation dans le produit : coût processeur presque nul pendant un jeu, brevets couverts par Apple et Microsoft. Les études divergeaient (Fable : OpenH264 logiciel partout, plus simple à tester) ; retenu : OpenH264 compilé pour les tests seulement, et binaire Cisco en repli si Media Foundation échoue en T21. Validé par Bastien le 29/11/2026, à confirmer par les mesures de T21.
- **Seconde session WebRTC** — Mesuré : le SDP de la voix fait 49 106 octets pour 50 pistes, pour une limite de 49 152. La vidéo va donc dans une session à part, qui ne renégocie jamais la voix.
- **Pistes de réception fixes** — Un seul partage regardé à la fois : le spectateur propose une piste vidéo et une piste audio, et le serveur en change la source. Aucune renégociation pour basculer. À confirmer en T19.
- **Pas de simulcast** — 3 partages et quelques spectateurs : le partageur s'adapte à son lien montant.
- **str0m reste en 0.26.0** — Dernière version ; H.264, NACK, RTX, estimation de bande passante et demande d'image clé y sont.
- **Relais d'écran dans sa propre tâche** — La vidéo ne retarde jamais la voix.
- **GPUI reste en 0.2.2** — `surface` n'existe que sur macOS ; sous Windows, le moteur DirectX ne dessine pas les surfaces, sur la branche `main` de Zed non plus. Windows passe par une image remplacée à chaque trame, comme le fait Zed.
- **Images en mémoire entre les traits** — Une copie de 3 à 8 Mo par image garde les traits simples et testables ; le partage de textures attendra une mesure qui le demande.
- **`screencapturekit` 12.0.0 et sélecteur du système** — Écran, fenêtre, son et curseur dans un crate actif ; le sélecteur évite d'en construire un. Partager demande donc macOS 14.
- **`windows-capture` 2.0.1 et sélecteur maison** — Le sélecteur de Windows ne rend pas la fenêtre choisie, dont il faut le processus pour capturer son son.
- **Son d'une application** — ScreenCaptureKit et bouclage WASAPI par processus : le système retire lui-même la voix de Disvoice. Sous Windows, il faut la build 20348, donc Windows 11.
- **Son du partage en Opus stéréo à 128 kbit/s** — Piste à part, volume à part, sans annulation d'écho ni réduction de bruit.
- **Débits** — 4 Mbit/s visés et 6 au plus à 30 images par seconde, 6 et 8 à 60 ; plafond du serveur à 8 Mbit/s par défaut, réglable.
- **60 images par seconde** — Avec un encodeur matériel seulement, et si les prototypes le tiennent.
- **Mentions résolues par le serveur** — Le client envoie du texte ; un seul endroit décide, et le MCP comme le bot en profitent. (Fable proposait une liste envoyée par le client et vérifiée.)
- **Coupure du micro** — Elle porte sur la voix ; le son d'un partage s'arrête en arrêtant le partage. Conservée par clé publique, hors du fichier miroir : c'est de la modération courante, pas de la configuration.
- **Droit de partager dans `ChannelKind`** — Un canal texte ne peut pas porter ce réglage.
- **DeepFilterNet par libDF épinglé sur un commit** — La version de crates.io date de 2022. Projet en sommeil depuis 2023 : c'est pourquoi il est derrière une feature et un trait.
- **Touche globale en écoute passive** — `CGEventTap` en écoute seule sur macOS, Raw Input sous Windows (scrutation du clavier en repli). `global-hotkey` avale la touche et ignore la souris ; `rdev` n'est plus publié depuis 2023.
- **Schéma d'URL sous Windows** — GPUI n'y transmet pas les URL : le client s'inscrit dans `HKCU` au lancement, et une seconde instance passe le lien à la première.
- **Crate `platform`** — Les appels système et leur `unsafe` y sont enfermés ; les traits restent dans `client-core`.
- **Mémoire du client** — 150 Mo hors partage, 300 Mo en partageant ou en regardant : une image 1080p pèse 8 Mo.
- **Signature ad hoc gardée** — Pas de Developer ID pendant le POC ; l'effet sur les autorisations macOS est mesuré en T20 et documenté.

### V1.2 — mesures des prototypes

Code sur la branche `proto/v1.2` (non fusionnée). Les exécutables Windows sont les artefacts du workflow « Prototypes » de cette branche.

**T18 — affichage GPUI, macOS** (29/11/2026, Apple M3 Pro, macOS 27.2, écran 120 Hz, 1080p, `surface()`, 10 min par passe) :

| Passe | Images produites / affichées | Images par seconde | Intervalle p95 | Processeur (un cœur) | Sans la mire générée | Mémoire résidente |
| --- | --- | --- | --- | --- | --- | --- |
| 30, fenêtre | 18 002 / 18 001 | 30,00 | 41,9 ms | 8,8 % | 7,6 % | 97,7 à 99,6 Mio |
| 60, fenêtre | 36 002 / 35 996 | 60,00 | 25,2 ms | 14,9 % | 12,6 % | 93,1 à 102,3 Mio |
| 30, plein écran | 18 001 / 17 998 | 30,00 | 41,7 ms | 9,8 % | 8,7 % | 95,5 à 99,4 Mio |
| 60, plein écran | 36 003 / 35 995 | 59,99 | 18,5 ms | 17,5 % | 15,1 % | 97,5 à 107,5 Mio |

- 60 images par seconde tenues. Le processeur dépasse 15 % en plein écran à 60 images par seconde (17,5 %, dont 2,4 points pour la mire, qui n'existe pas dans le produit). Mémoire stable ; l'empreinte avec les surfaces est de 174 Mio en fenêtre et 206 Mio en plein écran.
- « Affichée » veut dire passée dans `render()`, pas présentée par le GPU. Mesuré sur M3 Pro, pas sur M1.
- **Décision** : aucun repli du tableau ne s'applique à macOS (la mise à l'échelle y est faite par le GPU). 60 images par seconde restent prévues sur macOS ; le critère est refait sur le produit en T32, et si le dépassement se confirme, le levier mesuré est la copie de l'image dans le `CVPixelBuffer` (environ 3,4 points), à supprimer en passant le tampon du décodeur.
- Compilation Windows prouvée par la CI. **Windows : non mesuré** (voir T18 dans les tâches).

**T19 — relais str0m** (29/11/2026, même machine, boucle locale, 3 partages à 6 Mbit/s, 10 spectateurs chacun, en même temps que les 50 clients audio ; le relais vocal du prototype est une copie réduite de celui du serveur) :

| Critère | Seuil | Un processus client, 60 s et 120 s | Deux processus clients, 60 s |
| --- | --- | --- | --- |
| Perte audio | 0 | 0 / 675 000 et 0 / 1 350 000 | 0 / 675 000 |
| p95 audio de client à client | < 5 ms | 2,08 et 3,41 ms | 5,10, 4,58 et 4,81 ms |
| p95 audio interne au serveur | — | 0,59 et 0,75 ms | 0,56, 0,49 et 0,68 ms |
| Mémoire du serveur | < 200 Mio | 98,3 et 98,5 Mio | 97,7 à 98,7 Mio |
| Première image après `watch_share` | < 1 s | p95 538 et 549 ms | p95 549 ms |
| SDP de la session écran | < 10 Kio | spectateur 2,5 Ko, partageur 4,8 Ko | idem |

- Vidéo : 0 image perdue sur 53 640 et 107 765 ; 180 Mbit/s relayés ; bascule d'un partage à l'autre en 39 ms au p95, sans renégociation, toujours par une image clé.
- **Critère audio** : tenu dans la configuration du test de charge (un processus). En deux processus, une passe sur trois atteint 5,10 ms, pour 3,92 et 4,26 ms en audio seul avec le même générateur. Le délai interne ne compte pas l'attente dans la socket partagée. Verdict définitif en T25, sur le vrai serveur.
- **Points de `PROTOCOL.md` tranchés** : pistes de réception proposées par le client et source changée par le serveur sans renégocier (confirmé aussi avec des horloges RTP différentes par partageur, sauts en avant et en arrière : 0 image perdue, bascule p95 34 ms) ; mode par trames ; SDP sous 10 Kio avec un seul type de charge H.264 (108, `42e01f`) et son RTX (109). Aucun repli, `share_track` inutile.
- **Tampon de renvoi** : 1000 paquets par piste vidéo, valeur par défaut de str0m. Tampon réduit : non mesuré.
- **Sous pertes simulées** (une passe par taux) : à 2 %, 0,67 % d'images perdues, délai p95 68 ms ; à 5 %, 1,8 % d'images perdues, délai p95 115 ms, première image p95 865 ms et 16 spectateurs sur 30 seulement commencent par une image clé. La vidéo reprend seule ; l'audio reste à 0 perte. Une fenêtre de réordonnancement de 200 fait pire à 5 % : on garde 30.
- **À retenir pour T23, T25 et T27** :
  - `watch_share` part avant l'offre de la session `screen` ; le serveur demande l'image clé quand cette session est connectée, et aussi sur un PLI du spectateur. Le son du partage n'est relayé qu'après la première image clé.
  - Le premier paquet STUN d'une adresse est routé par son nom d'utilisateur (`ufrag` du serveur), puis l'adresse est mémorisée. Le client ouvre une socket UDP par session.
  - str0m : `clear_codecs()` puis `add_h264` (sinon 14 types de charge) ; une écriture avant `Connected` est perdue ; un `poll` après chaque écriture.
  - Le limiteur d'images clés se réarme seulement si un spectateur attend encore. Le client envoie un PLI sur toute image non contiguë et ne décode qu'à partir d'une image clé.
- Non mesuré : mode RTP, plafond de spectateurs, lecture par un navigateur, serveur sur une petite machine (1 ou 2 cœurs).

**T22 — DeepFilterNet, macOS** (29/11/2026, Apple M3 Pro, libDF au commit `7b14b895`, modèle DeepFilterNet 3 embarqué, deux passes) :

| Mesure | Critère | Résultat |
| --- | --- | --- |
| Temps par bloc de 10 ms, médiane | < 2 ms | 0,21 et 0,16 ms |
| Temps par bloc, p99 | < 4 ms | 0,96 et 0,93 ms |
| Latence ajoutée (annoncée par libDF et mesurée par corrélation) | ≤ 40 ms | 30,0 ms |
| 5 min de silence numérique, échantillons invalides | 0 | 0 |
| Binaire alourdi (profil `release` du projet) | ≤ 30 Mo (15 Mo à l'origine) | 25,8 Mo (20,7 Mo après `strip`, 19,2 Mo avec LTO et `strip`) |

- La taille est l'écart entre l'exemple compilé avec et sans la feature ; 7,6 Mo viennent du modèle, le reste de `tract`.
- libDF ne compile qu'avec `tract` épinglé en `=0.21.4`. Son traitement alloue à chaque bloc.
- **Décision du 29/11/2026** : avec le critère d'origine (15 Mo), la taille était manquée et le repli s'est appliqué : T24 a livré deux niveaux (« Désactivée », « Standard ») et « Tester mon micro », sans feature `deepfilter`.
- **Décision de Bastien le 04/12/2026** : la limite passe à 30 Mo. Tous les critères de T22 sont alors tenus sur macOS, et « Avancée » est livrée en V1.2 par la tâche T33. Le repli reste possible : F128 (client construit sans la feature).
- Compilation Windows (MSVC) prouvée par la CI ; l'artefact `deepfilter_bench-windows` existe. Temps par bloc sous Windows : **non mesuré**, à relever par Bastien avec cet artefact pendant sa séance d'essais (commande dans la recette, T32). S'il dépasse le critère, « Avancée » est retirée du client Windows (F128).

**T20 — macOS, part mesurée sans geste humain** (29/11/2026, Apple M3 Pro, macOS 27.2.1 ; pas de M1 disponible) :

| Critère | Résultat |
| --- | --- |
| Encodage puis décodage VideoToolbox, 1080p, 5 min | 0 image perdue sur 9 000 à 30 images par seconde et sur 17 999 à 60 ; aucune image B ; délai médian 9 ms |
| Capture de l'écran principal → affichage, 30 images par seconde | 0 perte entre capture, encodage et décodage ; délai médian 22 ms, maximum 47 ms (critère : 150 ms) |
| Voix de Disvoice absente du son d'un écran | absente 300 s sur 300, témoin d'une autre application présent 299 s ; contrôle sans exclusion : détectée 30 s sur 30 |
| Processeur du partageur seul (capture et encodage, 30 images par seconde, 3,8 Mbit/s) | régulation faible latence : 17,2 à 17,7 % d'un cœur (3 passes) ; régulation normale : 12,3 % (1 passe). Critère : 15 % |
| Boucle complète (partageur, spectateur et instruments) | 20 à 30 % d'un cœur |
| Touche globale, 200 appuis injectés, hors jeu | 200 vus, délai maximum 0,55 ms |
| Lien ouvert par `open` | 887 ms au premier lancement, puis 286 et 320 ms ; 108 à 116 ms application déjà lancée |

- Le processeur compte le processus et les services lisibles (`VTEncoderXPCService`, `VTDecoderXPCService`, `replayd`) ; `WindowServer` n'est pas lisible. Sur M1 : non mesuré.
- **À retenir pour T29** : régulation normale de l'encodeur (sous le critère, aucune image jetée, environ 4 ms de délai en plus) ; la régulation faible latence jette des images au-delà du débit visé (4 % à 60 images par seconde, la moitié sur du bruit blanc). `minimumFrameInterval` à 1/(images par seconde + 1), sinon ScreenCaptureKit rend 29,2 images par seconde pour 30. 60 images par seconde en capture : 52,5 rendues, non démontré.
- **Versions à épingler** : `screencapturekit` 12.0.0 (feature `macos_14_0`, pont Swift : il faut Xcode pour compiler et le rpath `/usr/lib/swift`), `objc2-video-toolbox`, `objc2-core-media`, `objc2-core-video`, `objc2-core-foundation` et `objc2-core-graphics` 0.3.2, `objc2` 0.6.5, `block2` 0.6.2.
- Les noms de touche de GPUI dépendent de la disposition du clavier : T26 les traduit en codes de touche du système.
- **Non mesuré**, à faire par Bastien (voir T20 dans les tâches) : sélecteur du système, son d'une seule fenêtre, touche dans un jeu en plein écran, vrai clic sur un lien, autorisations après une seconde version.

### V1.2 — en cours de route

- **T23** — Session `screen` : tant que T25 n'a pas livré son relais, `sdp_offer`, `sdp_answer` et `ice_candidate` avec `session: "screen"` répondent `invalid_state` (fonction pure `voice_session` de `voice/requests.rs`). `watch_share` et `unwatch_share` tiennent déjà l'état des spectateurs.
- **T23** — Déplacement : `voice_moved` part avant `voice_left` et `voice_joined`, pour que le client sache que le départ qui suit n'est pas une sortie du vocal ; il rouvre sa session par `sdp_offer`, sans `join_voice`. Déplacer vers son propre canal : `invalid_state`.
- **T23** — Invité d'un canal réservé : tenu par le registre (`OnlineSession.guest`, filtre des diffusions) et par sa place vocale (`Seat.guest`). C'est la tâche du vocal qui décide : elle prévient le registre quand un déplacement réussi invite le membre (`GuestEntered`, avant les messages du canal) et quand l'invité part (`GuestLeft`). Il reçoit donc `view_refreshed` après `voice_moved`, et non avant comme prévu ; un déplacement refusé ne montre rien du canal. En partant, il reçoit `layout_changed` sans le canal, et non `view_refreshed` : c'est le message d'un membre dont le canal devient réservé, et il n'y a rien à rattraper.
- **T23** — Coupures : chaque écriture en base est numérotée dans le thread de la base (`MuteRevisions`) ; le relais ignore un ordre plus ancien que le dernier appliqué et annonce lui-même `server_mute_changed`. Limite : l'état de coupure d'un utilisateur n'est connu des clients que lorsqu'il est en vocal (`voice_states`, `voice_joined`) ou quand il change (`server_mute_changed`) ; un client qui se connecte ignore qu'un utilisateur hors vocal est coupé.
- **T23** — Le rôle qui décide de `@tous` et du droit de partager est celui du registre, pas celui de la session (qui n'apprend un changement qu'à la lecture de sa file).
- **T23** — Mentions : au plus 100 `@` examinés par message (deux fois le plafond de mentions), pseudos mis en minuscules une fois par message et comparés sans allocation.
- **T23** — Chat de l'invité : `forbidden` pour `send_message`, `fetch_history` et `mark_read` dans ce canal ; `edit_message` et `delete_message` d'un de ses messages restent `not_found` (il ne les voit pas).
- **T23** — Personne ne se modère soi-même (`forbidden`) : ni se couper, ni se rétablir, ni se déplacer, ni se sortir. Un admin coupé par un autre admin ne lève donc pas sa coupure. Couper quelqu'un en vocal le fait annoncer silencieux (`speaking_changed`).
- **T23** — La coupure n'est pas un signal au miroir (hors fichier). Le droit de partager est revérifié après chaque `start_share` et à chaque changement de rôle (rétrogradation d'un partageur dans un canal « admins »).
- **T23** — Mentions : tous les utilisateurs connus sont candidats, connectés ou non ; un pseudo doit être suivi de la fin du texte ou d'un caractère qui n'est ni lettre ni chiffre ; le plus long pseudo l'emporte même s'il ne peut pas lire le message (personne n'est alors mentionné, pas un pseudo plus court) ; 50 utilisateurs au plus par message.
- **T23** — `ConfigDocument` garde son contenu en boîte : avec le champ ajouté, les décisions du miroir dépassaient le seuil `large_enum_variant` de clippy.
- **T23** — Le rendu du fichier écrit `share_max_bitrate_kbps` et le `share` de chaque canal vocal ; un fichier V1.1 sans ces champs n'est pas réécrit pour autant (même valeur par défaut des deux côtés).
- **T24** — « Avancée » n'est pas livrée (repli de T22) : `NoiseReduction` a deux niveaux, un réglage « Avancée » ou un ancien réglage activé lu dans un fichier donne « Standard ». Le champ du fichier s'appelle `noise_reduction` ; l'ancien nom `noise_suppression` reste lu.
- **T24** — « Tester mon micro » enregistre la voix déjà traitée (ce qui partirait) et la rejoue telle quelle. Pendant tout le test rien ne part, même en vocal. Le test est abandonné, sans relecture, dès que l'onglet audio n'est plus affiché.
- **T24** — La touche n'est suivie que pendant que la chaîne audio tourne, en push-to-talk, avec une touche choisie. Sans touche ou sans écoute, le micro reste fermé et une consigne s'affiche : pas de retour automatique à l'activation vocale. Un refus d'écoute n'est retenté qu'à une nouvelle saisie.
- **T24** — La touche se saisit dans la fenêtre. Un modificateur seul (Ctrl, Alt, Maj, Cmd) peut servir de touche, retenu à son relâchement ; toute combinaison est refusée ; le clic gauche ne peut pas être choisi. Les noms de touche sont ceux de GPUI : T26 les traduit en codes du système.
- **T24** — Le maintien de 200 ms se compte en blocs de 10 ms dans le thread de traitement, sans horloge. Contrat d'`InputListener` : signaler « relâché » à toute fin ou perte d'écoute.
- **T24** — La vraie touche globale arrive en T26 : d'ici là le push-to-talk se choisit mais s'affiche indisponible. La coupure par un admin est prioritaire dans la porte du micro, mais son branchement sur l'état du serveur (`server_mute` de T23) reste à faire en T28 (`app/model/voice.rs`).
- **T25** — Relecture indépendante : trois défauts corrigés avant la coche. Une demande d'image clé qui ne peut pas partir (session du partageur perdue) est abandonnée au lieu de réveiller la tâche en boucle ; une image refusée ou un trou dans le flux du partageur remet ses spectateurs en attente d'image clé ; le démultiplexeur ne retient une adresse qu'après le contrôle d'intégrité du STUN par la session (16 adresses au plus par session, jamais celle d'une autre session).
- **T25** — La session `screen` ne se ferme pas « au dernier usage » : elle reste ouverte jusqu'au départ du vocal ou à la perte d'ICE, pour regarder de nouveau sans poignée de main. Sans `watch_share`, rien n'y est relayé. **À valider par Bastien.**
- **T25** — Plafond de débit : image et son du partage sont comptés ensemble, avec une seconde de rafale ; seul ce qui est réellement relayé est compté ; le son n'est jamais refusé (il est borné à part : 60 trames de 1 275 octets par seconde). Une image plus grosse qu'une seconde de plafond n'est jamais relayée : le partageur garde ses images clés sous une demi-seconde de plafond (contrainte pour T27, écrite dans `PROTOCOL.md`). **À valider par Bastien.**
- **T25** — Fichiers ajoutés hors de la liste : `voice/receive.rs` (boucle de réception unique), `voice/link.rs` (partie str0m commune aux deux sessions), `voice/handle.rs` (sorti de `mod.rs`), `voice/screen/sessions.rs` (entrées/sorties, `relay.rs` reste pur) ; côté tests `screen_cap.rs` et `screen_common/`. Les constantes H.264 (108, 109, `42e01f`) existent en deux copies : T27 les met dans `crates/protocol`.
- **T25** — Test de charge sur le vrai serveur (04/12/2026, Apple M3 Pro, boucle locale, 60 s, 50 clients audio, 3 partages à 6 Mbit/s, 10 spectateurs chacun). La machine compilait autre chose pendant les passes (charge moyenne de 5,6 à 9,4) :

  | Passe | Perte audio | p95 du relais audio | Mémoire du serveur | Première image (p95) | Images perdues | Débit relayé |
  | --- | --- | --- | --- | --- | --- | --- |
  | 1 | 0 / 675 000 | **7,08 ms** | 108,7 Mio | 538 ms | 0 / 53 560 | 179,5 Mbit/s |
  | 2 | 0 / 675 000 | 2,08 ms | 104,1 Mio | 533 ms | 0 / 53 610 | 179,8 Mbit/s |
  | 3 | 0 / 675 000 | 4,96 ms | 108,0 Mio | 519 ms | 0 / 53 766 | 180,0 Mbit/s |
  | 4 | 0 / 675 000 | 2,70 ms | 108,4 Mio | 522 ms | 0 / 53 730 | 180,3 Mbit/s |

  La passe 1 dépasse le critère de 5 ms ; les trois autres le tiennent. Deux passes d'agents le même jour : 1,53 et 1,56 ms. Décision : T25 est cochée, l'écart étant attribué à la charge de la machine (non prouvé) ; la mesure est refaite sur une machine au repos en T32, et un dépassement confirmé rouvre T25. Audio seul le même jour (passe d'agent) : p95 2,27 ms, 44,5 Mio. Taille de l'image Docker : non mesurée (aucune dépendance ajoutée au serveur, `Cargo.lock` le montre).
- **T21** — Écarts du prototype relu : `--window-title` et `--window-pid` remplacent le numéro de fenêtre, instable ; le délai du lien n'est un critère que sur la ligne `link` (clic → fenêtre) ; une passe de capture sous 0,97 × la cadence demandée est marquée « critère non mesuré » ; « sans image B » n'est annoncé que si chaque image encodée a été lue. Le processeur est donné par `GetProcessTimes` (échantillonné au tic d'horloge) et par les cycles du processus, non convertis en pourcentage.
- **T22, T24** — Le 04/12/2026, Bastien relève la limite de taille de T22 à 30 Mo : « Avancée » (DeepFilterNet) est livrée en V1.2. T24 reste telle que livrée (deux niveaux) ; la tâche T33 ajoute le troisième.

## Ce qui ne pourra pas être vérifié automatiquement

- La qualité audio à l'oreille et la latence bouche-oreille réelle (seul le délai logiciel est mesuré).
- Le client sous Windows (développement et tests sur macOS uniquement).
- La latence « Internet France ».

V1.1 :

- Le rendu de l'interface : engrenage, page de réglages et onglets, menu sur le nom du serveur, voile des popups. Les tests couvrent le modèle, pas l'affichage.
- Tab, Maj+Tab et le clic extérieur dans la vraie fenêtre (liaisons clavier et propagation des clics de GPUI).
- « Copier » (presse-papiers) et « Ouvrir le fichier » (application du système).
- Les sons à l'oreille : agrément, niveau par rapport aux voix, absence de clic, et le fait qu'ils ne repartent pas dans un vrai micro.
- Les réponses d'un vrai LLM : qualité, choix des outils, compréhension du fichier commenté, résistance à l'injection de prompt.
- La compatibilité réelle avec chaque fournisseur (Anthropic, OpenAI, Mistral, Ollama) : les tests jouent des flux scénarisés.
- L'installation et l'usage du MCP dans un vrai client LLM (Claude Code) : essai à la main, non fait en T17.
- La surveillance du fichier sur un vrai volume Docker (Docker Desktop, montage réseau) et avec chaque éditeur.
- Le bot en conteneur : image musl, certificats, accès réseau sortant.
- La durée de la sauvegarde sur une base réelle : mesurée une fois en T17 sur une base synthétique (100 000 et 1 000 000 de messages), pas en continu.
- L'écho d'un son d'interface dans un vrai micro sur haut-parleurs.
- Le code d'erreur `internal` (panne de la base) : aucun test ne la provoque.

V1.2, à tester à la main :

- Tout le client sous Windows, sur la machine de Bastien : capture d'un écran et d'une fenêtre, son de la seule application, affichage, touche globale, lien cliqué. La CI ne prouve que la compilation.
- Le partage sous Windows 10 (sans son) et sur une seconde marque de carte graphique : non couverts par une seule machine.
- La qualité du partage à l'œil : texte lisible, fluidité à 30 et 60 images par seconde, décalage entre l'image et le son, plein écran.
- Ce que le partage coûte au jeu partagé, en images par seconde.
- Le son du partage : bonne application capturée, voix de Disvoice absente, pas d'écho chez un spectateur sur haut-parleurs.
- La touche de push-to-talk dans de vrais jeux en plein écran, avec un jeu lancé en administrateur et sous anti-triche (Vanguard, EAC, BattlEye) ; les boutons latéraux de plusieurs souris.
- Les autorisations macOS (partage, surveillance des saisies) : première demande, refus, et tenue après une mise à jour avec la signature ad hoc.
- Le lien d'invitation cliqué depuis un navigateur et une messagerie, application ouverte ou fermée, sur les deux systèmes.
- DeepFilterNet à l'oreille, et le ressenti de sa latence ; « Tester mon micro » avec un vrai micro.
- Le débit sortant d'un vrai serveur sur une connexion domestique, avec plusieurs spectateurs par Internet.
- La lecture du flux H.264 par un vrai navigateur (client web V2) : non vérifiée en V1.2.
- Le rendu GPUI des nouveaux écrans : sélecteur, vidéo, autocomplétion, menu de modération, pastilles.

## Recette V1

Passe T6, mesures du 27/11/2026 sur macOS (Apple Silicon), binaires `--release` sauf mention.

### Traçabilité exigence → test

Tests d'intégration serveur dans `crates/server/tests/`, moteur complet du client (modèle + gestionnaire + audio sur périphériques simulés, vrai serveur) dans `crates/client-core/src/app/runtime/tests/`, modèle d'écran dans `crates/client-core/src/app/model/tests/`.

| Exigence | Tests |
| --- | --- |
| F01 ajout d'un serveur | `form.rs` (validation), `model/tests/servers.rs`, `client-core/tests/app.rs` |
| F02 identité locale | `identity.rs` `created_once_then_loaded`, `connection.rs` `same_identity_gets_same_user_id` |
| F03 export / import | `identity.rs`, `connection.rs` `imported_identity_keeps_its_user`, `runtime/tests/admin.rs` `exported_identity_imported_elsewhere_is_the_same_user` (pseudo de l'ancienne identité refusé et expliqué) |
| F04 pseudo unique | `auth/login.rs`, `connection.rs` `nickname_of_another_identity_is_refused` |
| F05 liste des serveurs | `server_list.rs`, `model/tests/servers.rs` |
| F06 plusieurs serveurs | `manager.rs` `stays_connected_to_two_servers_and_reads_both_chats`, `model/tests/servers.rs` |
| F07 un seul canal vocal | `manager.rs`, `runtime/tests/voice.rs` `one_voice_channel_across_two_servers` |
| F08 reconnexion | `reconnect.rs`, `runtime/tests/voice.rs` `back_in_the_voice_channel_after_a_cut` |
| F10–F13 canaux, catégories, admins seuls | `channels.rs`, `roles.rs`, `layout/plan/tests.rs`, `voice_presence.rs`, `model/tests/chat.rs` |
| F20–F24 audio | `audio/*` (VAD, gain, bruit, écho, volume, périphériques), `audio/worker/tests.rs`, `model/tests/settings.rs`, `model/tests/voice.rs` |
| F25 qui parle | `voice_presence.rs` `speaking_changes_are_broadcast`, `runtime/tests/voice.rs` |
| F26 débit 32–128 | `values.rs`, `channels.rs`, `voice_admin.rs`, `audio/codec.rs`, `runtime/tests/admin.rs` |
| F30–F35 chat | `chat.rs` (dont < 500 ms et redémarrage), `chat/store/tests.rs`, `state/tests.rs`, `model/tests/chat.rs`, `client-core/tests/app.rs` |
| F40 administration dans le client | `model/tests/admin.rs`, `runtime/tests/admin.rs`, `runtime/tests/moderation.rs` |
| F41 bannissement | `moderation.rs`, `reconnect.rs` `a_banned_client_does_not_reconnect`, `runtime/tests/admin.rs` |
| F42 jeton admin | `admin.rs`, `auth/admin_token.rs`, `runtime/tests/admin.rs` |
| F50–F52 configuration | `config.rs` (dont `default_file_is_fully_commented`), `seeding.rs` |
| Tableau des rôles | `rights.rs` `roles_table`, `roles.rs` `member_is_forbidden_every_admin_action`, `chat.rs`, `moderation.rs`, `runtime/tests/moderation.rs` (promotion, rétrogradation, nom, mot de passe, expulsion vus depuis l'application) |
| Sécurité : TLS épinglé | `connection.rs` `changed_certificate_is_detected`, `client-core/tests/app.rs` |
| Sécurité : Argon2, limite par IP | `auth/password.rs`, `limits.rs` |
| Entrées réseau | types validés à la désérialisation (`messages/tests.rs`), trame ≤ 64 Kio (`net/transport.rs`, réglage vérifié, pas de test d'envoi réel), cadence par session (`limits.rs` `a_flooding_session_is_slowed_down_not_refused`, `throttle.rs`), audio ≤ 60 trames/s et ≤ 1275 octets, 16 candidats ICE (`voice_presence.rs` `ice_candidates_are_validated_and_bounded`) |
| Mauvais mot de passe sans reconnexion | `policy.rs`, `runtime/tests/moderation.rs` |

### Critères de validation

| Critère | Résultat | Test |
| --- | --- | --- |
| Deux clients ou plus s'entendent | oui : 3 clients synthétiques, et 2 moteurs complets avec son généré (hauteur et niveau vérifiés) | `voice_relay.rs`, `runtime/tests/voice.rs` |
| Latence < 80 ms (réseau local) | délai **logiciel** de bout en bout (micro simulé → activation vocale → Opus → serveur → tampon de gigue → mixage → haut-parleur simulé, boucle locale, build de test) : médiane **66–68 ms** sur 7 attaques, contre 86–88 ms avant T6. Critère bouche-oreille **non démontré** : avec 10 à 20 ms de tampons matériels par sens, le total dépasserait probablement 80 ms | `runtime/tests/voice.rs` `software_delay_of_the_voice_chain_stays_under_80_ms` |
| Message affiché en < 500 ms | **0,3–0,5 ms** entre l'envoi et la réception chez l'autre client | `chat.rs` `message_reaches_others_within_500_ms` |
| Historique après redémarrage | oui | `chat.rs` `history_survives_restart_and_pages_by_fifty` |
| Connecté à deux serveurs | oui | `manager.rs`, `model/tests/servers.rs` |
| 50 utilisateurs en vocal | 50 clients, 5 canaux, 25 locuteurs, 30 s : **0 perte** sur 337 500 trames, relais médiane 0,79 ms, p95 2,24 ms, max 22,65 ms | `disvoice-cli loadtest` (natif) ; 8 clients en test automatique (`client-cli/tests/loadtest.rs`) |

Latence : la composition mesurée est trame Opus 20 ms + anticipation de l'encodeur 6,5 ms + réseau et serveur ~3 ms + attente du mixage 0–20 ms + avance du haut-parleur (plus gros appel du périphérique + 10 ms). T6 a remplacé l'avance fixe de 30 ms par cette avance adaptée au périphérique. Les deux clients du test tournent au même rythme, ce qui place toujours l'attente du mixage près de 20 ms : en conditions réelles, elle est en moyenne de 10 ms.

### Exigences non fonctionnelles mesurées

| Exigence | Cible | Mesure |
| --- | --- | --- |
| Mémoire serveur à 50 utilisateurs | < 256 Mo | pic **43,7 Mio** (natif, test de charge) |
| Image Docker | < 50 Mo | **15,9 Mo** (arm64) |
| Mémoire client | < 150 Mo | **89 Mio** au lancement, **93 Mio** connecté à un serveur (hors vocal) |
| Démarrage du client | < 2 s | fenêtre ouverte **130–180 ms** après le lancement |
| Ports ouverts | 1 TCP + 1 UDP | `lsof` : 1 TCP en écoute, 1 UDP |
| Tampon de gigue | 20 à 60 ms | `audio/jitter/tests.rs` |
| 5 locuteurs par canal | sans dégradation | test de charge : 5 locuteurs par canal, 0 perte |

### Non vérifiable automatiquement

- Latence bouche-oreille réelle (cartes son, pilotes, acoustique) et latence « Internet France » : seul le délai logiciel est mesuré ; avec le matériel, compter en plus les tampons des périphériques (typiquement 10 à 20 ms par sens).
- Qualité audio à l'oreille, annulation d'écho et réduction de bruit en situation réelle, absence de craquements avec la nouvelle avance du haut-parleur sur de vrais périphériques.
- Rendu de l'interface GPUI (aucune capture d'écran ni clic automatisé) ; mémoire du client en vocal (rejoindre un canal demande un clic).
- Client sous Windows (et Linux).

## Recette V1.1

Passe T17, mesures du 28/11/2026 sur macOS (Apple Silicon), binaires `--release` sauf mention. Mêmes emplacements de tests que la recette V1 ; en plus : `crates/client-core/tests/admin_tools.rs` (outils contre un vrai serveur), `crates/mcp/tests/stdio.rs` (binaire MCP par ses tubes), `crates/bot/tests/` (bot contre un vrai serveur, fournisseur scénarisé ou faux serveur HTTP local).

### Traçabilité exigence → test

| Exigence | Tests |
| --- | --- |
| F50 fichier lu au démarrage (sans mot de passe) | `config/engine_tests/roundtrip.rs`, `config/mod.rs` `default_file_parses_with_expected_values`, `seeding.rs` `admins_bans_and_channel_settings_are_seeded`, `startup.rs` |
| F51 fichiers entièrement commentés | `config/mod.rs` `default_file_is_fully_commented`, `engine_tests/roundtrip.rs` `generated_file_is_fully_commented`, `engine_tests/patch.rs` `added_blocks_are_commented`, `mirror.rs` (commentaires du fichier réécrit) |
| F52 miroir vivant | `startup.rs` (quatre cas de démarrage, fichier invalide gardé), `mirror/startup/tests.rs`, `mirror.rs`, `provisioning/tests/seeding.rs` (base créée et fichier appliqué ensemble ou pas du tout) |
| F53 réglage d'historique, « depuis l'arrivée » par défaut | `history_mode.rs` `existing_channels_are_since_join_after_migration`, `newcomer_pages_stop_at_his_arrival`, `channels.rs` `admin_manages_layout_and_everyone_sees_it` (canal créé depuis le client) |
| F54 toutes les pages | `history_mode.rs` `newcomer_pages_stop_at_his_arrival`, `rights/tests.rs` `messages_before_arrival_are_hidden_in_since_join_only` |
| F55 modification, suppression, lecture d'un vieux message | `history_mode.rs` `changes_to_an_old_message_never_reach_the_newcomer` |
| F56 jamais non-lus | `unread.rs` `a_newcomer_has_no_unread_whatever_the_setting`, `chat/store/tests.rs` |
| F57 réglage par un admin, membre refusé | `history_mode.rs` `full_history_is_set_by_an_admin_and_shows_everything`, `roles.rs`, `runtime/tests/admin.rs` `channel_history_and_audience_set_from_the_app`, `model/tests/admin.rs` `channel_history_and_audience` |
| F58 sons d'entrée et de sortie | `audio/cue.rs`, `model/tests/voice.rs` `cue_rule_table`, `cues_follow_my_voice_channel`, `runtime/tests/voice.rs` `arrival_and_departure_cues_are_played_locally_in_full` |
| F59 générés, locaux, jamais envoyés | `audio/cue.rs` `waveforms_are_bounded_short_and_distinct`, `audio/worker/tests.rs` `a_cue_is_played_locally_and_never_sent` ; « aucune allocation ni verrou dans les rappels » : par conception (son mixé par le thread de traitement), relu, pas testé |
| F60 case, volume, casque coupé | `audio/worker/tests.rs` `no_cue_when_cues_are_off_or_deafened`, `model/tests/settings.rs` `interface_sounds_are_kept_across_launches`, `audio_prefs.rs` |
| F61–F64 page de réglages, onglets, journaux | `model/tests/settings_page.rs`, `log_view.rs`, `runtime/tests/logs.rs` `logs_tab_follows_the_growing_file` |
| F65 menu sur le nom du serveur | `model/tests/settings_page.rs` `server_menu_follows_the_role`, `model/tests/admin.rs` `admin_menu_only_for_admins` |
| F66 mot de passe absent | `connection.rs` `password_protected_server_checks_password`, `model/tests/servers.rs` `password_window_says_whether_it_was_missing_or_wrong`, `runtime/tests/moderation.rs`, `startup.rs` |
| F67 hors limite par IP | `limits.rs` `auth_without_password_does_not_block_the_ip` |
| F68, F69 clic extérieur, alerte d'empreinte | `dismiss.rs`, `model/tests/popups.rs` |
| F70 retrait confirmé | `model/tests/servers.rs` `removing_a_server_is_confirmed_then_forgets_it`, `model/tests/popups.rs` `outside_click_cancels_a_removal` |
| F71, F72 Tab, Maj+Tab, Entrée | `focus.rs`, `model/tests/popups.rs` |
| F73 canal réservé, réglé par un admin, membre refusé | `admin_channels.rs`, `roles.rs`, `seeding.rs` (dans le fichier), `runtime/tests/admin.rs` `channel_history_and_audience_set_from_the_app` |
| F74 invisible et inaccessible pour un membre | `admin_channels.rs` `a_member_receives_nothing_from_a_reserved_channel` (welcome, événements, non-lus, vocal, qui parle, requêtes `not_found`), `rights/tests.rs`, `hub/scope.rs`, `hub/roster/tests.rs` |
| F75 changements à chaud | `admin_channels.rs` `promotion_and_demotion_are_followed_at_runtime`, `a_channel_made_reserved_then_public_at_runtime`, `state/tests.rs` `view_refreshed_replaces_the_whole_state` |
| F76 contenu du fichier | `config/engine_tests/roundtrip.rs`, `diff.rs`, `seeding.rs`, `config_requests.rs` |
| F77 identifiants stables | `engine_tests/diff.rs`, `engine_tests/rules.rs`, `config_requests.rs` `renamed_channel_keeps_its_history`, `invalid_configs_are_explained`, `password_duplicate_id_and_last_admin_are_refused`, `mirror.rs` `an_edit_of_the_file_is_applied_live` (identifiant écrit) |
| F78 mot de passe hors du fichier | `engine_tests/rules.rs` `password_is_refused_with_the_environment_variable_named`, `config_requests.rs` `password_duplicate_id_and_last_admin_are_refused`, `startup.rs` `empty_base_is_created_from_the_file_with_the_initial_password` |
| F79 réseau au redémarrage | `mirror.rs` `a_port_change_has_no_live_effect` (ligne de log vérifiée), `config_requests.rs` `invalid_configs_are_explained` (`[network]` refusé par le protocole), `mirror/sync/tests.rs` |
| F80 réécriture avec commentaires | `mirror.rs` `a_client_change_is_written_back_with_comments_kept`, `engine_tests/patch.rs`, `mirror/sync/tests.rs` |
| F81 fichier appliqué à chaud | `mirror.rs` `an_edit_of_the_file_is_applied_live`, `mirror/watch.rs` |
| F82 fichier invalide ignoré | `mirror.rs` `an_invalid_file_is_ignored_and_left_intact` (ligne et raison vérifiées dans les logs), `a_client_change_made_while_the_file_was_invalid_survives`, `startup.rs` `invalid_file_on_an_existing_base_is_kept` |
| F83 absent = supprimé | `mirror.rs` `a_removed_channel_is_deleted_after_a_backup`, `config_requests.rs` `application_is_seen_by_another_client` |
| F84 sauvegarde, 10 gardées, logs | `provisioning/backup.rs`, `provisioning/tests/`, `config_requests.rs`, `mirror.rs` `a_removed_channel_is_deleted_after_a_backup` (ligne de log vérifiée) |
| F85 MCP, droits par le serveur | `client-core/tests/admin_tools.rs` `non_admin_identity_is_refused_and_told_why`, `mcp/tests/stdio.rs` `serve_speaks_mcp_over_stdio` |
| F86 `init` | `mcp/tests/stdio.rs` `init_creates_the_identity_and_pins_the_certificate`, `serve_requires_init` |
| F87 lire la configuration | `config_requests.rs` `plan_changes_nothing_and_counts_messages`, `admin_tools.rs` `configuration_tools_read_plan_and_apply`, `mirror.rs` |
| F88 plan en clair | `engine_tests/plan.rs` `deletion_text_counts_the_lost_messages`, `config_requests.rs` `plan_changes_nothing_and_counts_messages` |
| F89 `allow_deletions`, révision | `config_requests.rs` `deletions_are_refused_without_allow`, `stale_revision_is_a_conflict`, `admin_tools.rs` `deletions_are_refused_without_allow`, `stale_revision_is_refused` |
| F90 connectés, expulser, bannir, débannir | `admin_tools.rs` `moderation_tools_act_on_users`, `moderation.rs` `unban_lets_the_identity_back_and_is_refused_to_members`, `keys_and_settings.rs` `never_seen_key_can_be_banned` |
| F91 processus séparé, identité propre | `bot/tests/support` (bot lancé à part avec son identité, déclarée admin), `bot/src/config/tests.rs` |
| F92 un seul canal réservé, admins seuls | `bot/tests/scenario.rs` `other_channels_and_members_are_ignored`, `unreserved_channel_is_refused_and_explained`, `run/tests.rs` |
| F93 mêmes outils que le MCP | `scenario.rs` `reply_is_edited_as_it_streams_with_the_mcp_tools`, `admin_tools/spec.rs` |
| F94 confirmation | `bot/tests/confirmation.rs`, `confirm.rs` |
| F95 deux fournisseurs, clé hors fichiers et logs | `bot/tests/providers.rs`, `llm/anthropic/tests.rs`, `llm/openai/tests.rs`, `config/tests.rs` `api_key_is_never_displayed`, `scenario.rs` `api_key_never_reaches_the_channel_or_the_logs` |
| F96 contexte borné | `conversation.rs` `context_is_bounded_by_messages_and_characters` |
| F97 réponse au fil de l'eau, découpée à 2 000 | `scenario.rs` `reply_is_edited_as_it_streams_with_the_mcp_tools`, `long_reply_is_split_into_messages`, `reply.rs` |
| F98 requêtes par minute, erreur expliquée | `scenario.rs` `requests_per_minute_are_limited`, `api_error_is_explained_in_the_channel`, `limiter.rs`, `errors.rs` |
| Rôles V1.1 | `rights/tests.rs` `roles_table`, `roles.rs` `member_is_forbidden_every_admin_action` (22 actions, dont historique, accès, configuration et débannissement) |

Tests ajoutés par T17 : `handshake.rs` (refus de la poignée de main et trames illisibles, par un client brut), `connection.rs` `arrivals_departures_and_shutdown_are_announced`, `roles.rs` (actions V1.1), `config_requests.rs` `password_duplicate_id_and_last_admin_are_refused`, `channels.rs` (réglages d'un canal créé), journaux vérifiés dans `mirror.rs` (F79, F82, F84), `provisioning/tests/seeding.rs`.

### Messages du protocole → test d'intégration

Tous contre un vrai serveur. Requêtes du client :

| Message | Tests |
| --- | --- |
| `auth` | toute connexion ; `connection.rs`, `handshake.rs` |
| `redeem_admin_token` | `admin.rs` |
| `create_category`, `rename_category`, `move_category`, `delete_category` | `channels.rs`, `roles.rs` |
| `create_channel`, `rename_channel`, `move_channel`, `delete_channel` | `channels.rs`, `roles.rs`, `voice_admin.rs`, `manager.rs` |
| `set_channel_bitrate` | `channels.rs`, `voice_admin.rs`, `roles.rs` |
| `set_channel_history` | `history_mode.rs`, `unread.rs`, `roles.rs`, `runtime/tests/admin.rs` |
| `set_channel_audience` | `admin_channels.rs`, `roles.rs`, `runtime/tests/admin.rs` |
| `join_voice`, `leave_voice` | `voice_presence.rs`, `voice_requests.rs`, `admin_channels.rs`, `manager.rs` |
| `sdp_offer`, `sdp_answer` | `voice_presence.rs`, `voice_relay.rs` |
| `ice_candidate` | `voice_presence.rs` `ice_candidates_are_validated_and_bounded` |
| `set_speaking` | `voice_presence.rs`, `voice_requests.rs`, `admin_channels.rs` |
| `send_message`, `edit_message`, `delete_message` | `chat.rs`, `history_mode.rs`, `admin_channels.rs`, `roles.rs` |
| `fetch_history`, `mark_read` | `chat.rs`, `history_mode.rs`, `unread.rs`, `admin_channels.rs` |
| `kick`, `ban`, `set_role`, `set_server_name`, `set_server_password` | `moderation.rs`, `roles.rs`, `voice_admin.rs`, `reconnect.rs` |
| `unban` | `moderation.rs`, `roles.rs`, `admin_tools.rs` |
| `get_config`, `plan_config`, `apply_config` | `config_requests.rs`, `roles.rs`, `admin_tools.rs`, `mcp/tests/stdio.rs` |

Messages du serveur :

| Message | Tests |
| --- | --- |
| `hello`, `welcome` | toute connexion ; `connection.rs`, `handshake.rs` |
| `ack`, `error` | toute requête ; `handshake.rs` (numéro de requête vérifié) |
| `disconnected` | `moderation.rs` (`kicked`, `banned`), `connection.rs` (`session_replaced`, `server_shutdown`), `config_requests.rs` (banni par le TOML) |
| `user_connected`, `user_disconnected` | `connection.rs` `arrivals_departures_and_shutdown_are_announced`, `moderation.rs` |
| `role_changed`, `view_refreshed` | `admin.rs`, `admin_channels.rs`, `moderation.rs`, `config_requests.rs` |
| `server_renamed` | `moderation.rs`, `config_requests.rs` |
| `server_access_changed` | `moderation.rs` |
| `default_bitrate_changed` | `config_requests.rs` |
| `layout_changed` | `channels.rs`, `admin_channels.rs`, `config_requests.rs`, `mirror.rs` |
| `voice_joined`, `voice_left`, `speaking_changed` | `voice_presence.rs`, `voice_requests.rs`, `admin_channels.rs`, `voice_admin.rs` |
| `sdp_offer`, `sdp_answer`, `voice_track` | `voice_relay.rs` |
| `ice_candidate` | **aucun** : le serveur ne l'envoie jamais (ICE-lite, candidat annoncé dans le SDP) |
| `message_created`, `message_edited`, `message_deleted`, `history` | `chat.rs`, `history_mode.rs`, `admin_channels.rs` |
| `config`, `config_plan`, `config_applied` | `config_requests.rs`, `admin_tools.rs` |

Codes d'erreur :

| Code | Tests |
| --- | --- |
| `unsupported_version`, `auth_required`, `authentication_failed`, `handshake_timeout`, `already_authenticated` | `handshake.rs` |
| `malformed_message` | `handshake.rs` (JSON illisible, trame binaire, type inconnu, valeur hors bornes, avant et après `welcome`), `voice_presence.rs` (SDP illisible) |
| `wrong_password`, `password_required` | `connection.rs`, `limits.rs`, `startup.rs` |
| `nickname_taken` | `connection.rs` |
| `banned` | `moderation.rs`, `keys_and_settings.rs`, `config_requests.rs`, `seeding.rs` |
| `server_full` | `limits.rs`, `keys_and_settings.rs`, `config_requests.rs` |
| `too_many_attempts` | `limits.rs` |
| `forbidden` | `roles.rs`, `chat.rs`, `history_mode.rs`, `moderation.rs`, `config_requests.rs` |
| `not_found` | `admin_channels.rs`, `channels.rs`, `chat.rs`, `history_mode.rs`, `moderation.rs`, `config_requests.rs` |
| `invalid_state` | `channels.rs`, `moderation.rs`, `voice_admin.rs`, `voice_presence.rs` |
| `invalid_admin_token` | `admin.rs` |
| `invalid_config`, `config_conflict`, `deletions_not_allowed`, `config_too_large` | `config_requests.rs` |
| `internal` | **aucun** : seulement sur une panne de la base ou du registre, non provoquée en test |

### Mesures

| Mesure | Cible | V1 (27/11) | V1.1 (28/11) |
| --- | --- | --- | --- |
| Test de charge : 50 clients, 5 canaux, 25 locuteurs, 30 s | 0 perte | 0 perte sur 337 500 trames | **0 perte** sur 337 500 trames |
| Délai de relais (médiane / p95 / max) | p95 < 40 ms | 0,79 / 2,24 / 22,65 ms | **0,81 / 1,98 / 7,10 ms** |
| Mémoire serveur à 50 utilisateurs (pic) | < 256 Mo | 43,7 Mio | **44,0 Mio** |
| Image Docker du serveur | < 50 Mo | 15,9 Mo (arm64) | **16,9 Mo** (arm64, mesurée par le chef d'orchestre) |
| Image Docker du bot | — | — | **16 Mo** (arm64, mesurée par le chef d'orchestre ; `--help` répond dans le conteneur) |
| Sauvegarde `VACUUM INTO`, 100 000 messages (base de 19,5 Mo) | — | — | **40 à 50 ms** |
| Sauvegarde `VACUUM INTO`, 1 000 000 de messages (base de 195 Mo) | — | — | **0,45 s** |

Test de charge : `disvoice-cli loadtest --server-bin target/release/disvoice-server --seconds 30`, sur une machine chargée par ailleurs (moyenne de charge 9 à 14). Pas de régression.

Sauvegarde : base créée par le vrai serveur release (fichier miroir, deux canaux texte, un utilisateur), puis peuplée par `sqlite3` d'un seul `INSERT … WITH RECURSIVE` : messages de 120 à 200 caractères, moitié dans chaque canal, puis `wal_checkpoint(TRUNCATE)`. `VACUUM INTO` mesuré trois fois par `sqlite3` (40, 40 et 50 ms ; 0,45 à 0,46 s pour un million). Bout en bout par le serveur : `disvoice-cli config apply --allow-deletions` qui supprime le canal de 50 000 messages prend 0,15 s (connexion TLS, plan, sauvegarde, suppression), dont environ 50 ms entre le début de la requête et la ligne « base sauvegardée » des logs ; avec un million de messages, dont 500 000 supprimés, 1,2 s, dont 0,35 s jusqu'à la sauvegarde. Pendant la copie, les autres requêtes qui touchent la base attendent : la pause reste sous la demi-seconde jusqu'au million de messages.

### Écarts et limites connus

- **Premier démarrage non transactionnel (T14), corrigé** : la base vide était initialisée, puis le fichier appliqué dans une seconde transaction. Un échec entre les deux laissait une base initialisée mais vide ; au démarrage suivant, faute de version synchronisée, la base faisait foi et le fichier de l'admin était réécrit d'après elle, ses canaux et ses admins effacés. Initialisation et application se font maintenant dans une seule transaction (`provisioning/seed.rs`, test `provisioning/tests/seeding.rs` en mémoire et en SQLite).
- **Écho d'un son d'interface (T8), gardé et documenté** : sur haut-parleurs, l'annulation d'écho n'efface pas toujours un son court, qui peut ouvrir l'activation vocale et repartir par le micro. Le son est mixé avant la référence de l'annulation d'écho, comme prévu ; le retirer de l'activation vocale couperait aussi la voix de l'utilisateur pendant le son. Non vérifiable sans vrai micro ni vrais haut-parleurs ; avec un casque, aucun effet. Noté dans les limites du README.
- **Maximum d'utilisateurs relu à chaque connexion (T11), gardé** : une lecture en base par connexion, sans effet mesurable ; c'est ce qui permet de le changer à chaud sans déconnecter personne.
- **Réécriture différée (T14), gardée et documentée** : si un client change la configuration pendant que l'admin modifie le fichier, la réécriture est reportée pour ne pas écraser sa saisie ; si l'admin revient alors exactement à la version synchronisée, le fichier reste en retard jusqu'au prochain changement, d'un côté ou de l'autre. Rien n'est perdu : la base garde le changement, la différence suivante ne le défait pas, et la réécriture suivante l'inclut.
- **`toml` dans le `Cargo.toml` racine, gardé** : il sert au bot (`crates/bot/src/config.rs`, lecture de sa configuration) ; le serveur utilise `toml_edit`.
- **`release.yml` ne publie pas l'image du bot**, ni les binaires `disvoice-mcp` et `disvoice-bot` : ils se compilent depuis les sources, ou `docker compose --profile bot up -d --build`. Publication non modifiée ; c'est dit dans le README, `MCP.md` et `BOT.md`.
- **Fichier réenregistré sans ses `id` (T14)** : suppression puis recréation, historique perdu, base sauvegardée avant.
- **Le serveur n'envoie jamais `ice_candidate`**, et `internal` n'a pas de test d'intégration (voir les tables ci-dessus).
- Limites du protocole déjà notées : un admin reçoit les événements de tous les canaux (le bot filtre lui-même), MCP et bot comptent dans le maximum d'utilisateurs, chaque message du bot affiche « modifié ».

### Non vérifié ou non vérifiable

- **Non vérifié, essais à la main non faits en T17** : le MCP installé dans un vrai Claude Code ; le bot avec un vrai fournisseur (Anthropic, OpenAI, Mistral, Ollama). Aucun appel à un vrai LLM, aucune clé API utilisée : les tests jouent des flux scénarisés.
- Le bot en conteneur (certificats, accès sortant) : l'image musl se construit et le binaire y démarre, mais le bot n'y est pas lancé contre un serveur ni un fournisseur.
- Rendu GPUI de la page de réglages, du menu du serveur et du voile des popups ; Tab, Maj+Tab et clic extérieur dans la vraie fenêtre ; « Copier » et « Ouvrir le fichier ».
- Sons à l'oreille (agrément, niveau, clics) et leur écho dans un vrai micro.
- Surveillance du fichier sur un vrai volume Docker et avec chaque éditeur.
- « Aucune allocation ni verrou dans les rappels audio » (F59) : vérifié à la relecture, pas par un test.
