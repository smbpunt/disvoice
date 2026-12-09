# Disvoice — Historique des tâches terminées

Tâches cochées, gardées pour mémoire. Le travail en cours est dans [PLAN.md](PLAN.md), les décisions et les mesures dans [DECISIONS.md](DECISIONS.md), les recettes dans [RECETTE.md](RECETTE.md).

## V1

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

## V1.2 — tâches terminées

### Étape 13 — Prototypes d'affichage et de relais (2 agents)

- [x] **T19** — Prototype de relais vidéo avec str0m 0.26. Risque principal de F117, F120 et F125.
  - **Fichiers** : `crates/server/examples/screen_relay.rs`, `crates/client-cli/examples/screen_load.rs`, jetables.
  - **Contenu** : deux `Rtc` par client sur le même port UDP ; un seul type de charge H.264 et son RTX dans l'offre ; pistes de réception proposées par le client, source changée par le serveur sans renégocier ; demande d'image clé à l'arrivée d'un spectateur ; charges vidéo synthétiques au débit voulu.
  - **Sortie** : mesures de T19, tailles de SDP, mode retenu (par trames ou RTP), taille du tampon de renvoi, et les points « à confirmer » de `docs/PROTOCOL.md` tranchés.
  - **Refusé si** : la charge audio des 50 clients ne tourne pas en même temps que la vidéo ; la mémoire du serveur n'est pas mesurée.
  - **Dépend de** : rien. Fichiers disjoints de T18.

### Étape 14 — Prototypes macOS et DeepFilterNet (2 agents)

- [x] **T22** — Prototype DeepFilterNet.
  - **Fichiers** : `crates/client-core/examples/deepfilter_bench.rs`, feature `deepfilter`, tâche de compilation Windows dans la CI ; jetables.
  - **Contenu** : libDF en dépendance git épinglée sur un commit, modèle DeepFilterNet 3 embarqué, traitement par blocs de 480 échantillons hors du rappel audio.
  - **Sortie** : mesures de T22 sur macOS et sur la machine Windows de Bastien, et la décision : « Avancée » livrée ou non.
  - **Refusé si** : la compilation MSVC n'est pas prouvée par la CI ; l'essai de 5 min de silence manque.
  - **Dépend de** : rien. Fichiers disjoints de T20.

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
- [x] **T26** — Touche globale et lien d'invitation. F101, F103, F104–F107, et F129 pour ces deux fonctions.
  - **Nouveau crate** `crates/platform` : `lib.rs`, `input/{macos,windows,unavailable}.rs` (`InputListener` réel, état de l'autorisation), `url/{macos,windows,unavailable}.rs` (inscription du schéma, instance unique, URL reçue).
  - **client-core** : nouveau `invite.rs` (pur : fabrication et analyse du lien, bornée à 512 caractères), `app/form.rs` (lien collé dans l'ajout de serveur), `app/model/servers.rs` (fenêtre de confirmation, serveur déjà connu, empreinte épinglée), `known_servers.rs`.
  - **client** : `main.rs` (assemblage, `on_open_urls`, argument de lancement), `macos/Info.plist` (`CFBundleURLTypes`), `views/channels.rs` (« Copier le lien d'invitation »), `views/modals.rs`, `scripts/bundle-macos.sh`.
  - **Tests** : lien valide, tronqué, trop long, empreinte fausse, schéma étranger ; lien d'un serveur connu avec la même empreinte puis une autre ; rien n'est ajouté sans validation ; contre un vrai serveur : ajout par lien sans alerte de première connexion, et alerte si le certificat ne correspond pas ; `unavailable` rend « indisponible » sans paniquer.
  - **Refusé si** : un lien provoque une connexion avant validation ; une empreinte connue est remplacée ; la touche est avalée ; l'analyse du lien vit dans `crates/platform` ou dans `crates/client`.
  - **Dépend de** : T20, T21, T24 (trait `InputListener`). Fichiers disjoints de T25.

### Étape 18 — Chaîne de partage et interface du chat (2 agents)

- [x] **T27** — Chaîne de partage dans `client-core`. F117, F120–F123 hors interface.
  - **Fichiers** : nouveaux `media/frame.rs` (`VideoFrame`, formats), `media/traits.rs` (`ScreenSource`, `ShareAudioSource`, `VideoEncoder`, `VideoDecoder`), `media/fake.rs` (mire, bip stéréo, codec de test), `media/share.rs` (pur : état d'un partage émis et d'un partage regardé), `media/pacing.rs` (pur : débit et images par seconde selon l'estimation de bande passante et le plafond du serveur, sans descendre sous 1080p) ; nouveau `voice/screen_transport.rs` (second `Rtc`) ; `audio/codec.rs` (Opus stéréo), `audio/mixer.rs` et `audio/playback.rs` (lecture stéréo, volume du partage) ; feature `share`.
  - **Dépendance de test seulement** : `openh264` compilé depuis les sources, en `dev-dependencies` : il n'est jamais dans un binaire distribué.
  - **Tests** : règles de débit ; bout en bout contre un vrai serveur avec les faux : un second client regarde, reçoit l'image (comparée à l'image envoyée, PSNR > 30 dB) et le son stéréo ; reprise après 5 % de pertes ; bascule d'un partage à l'autre ; volume du partage et casque coupé.
  - **Refusé si** : un type propre à un système apparaît dans `client-core` ; `openh264` sort des `dev-dependencies` ; le son du partage traverse l'annulation d'écho ou la réduction de bruit.
  - **Dépend de** : T25.
- [x] **T28** — Interface des mentions et de la modération vocale. F113, F115, F108–F111 et F119 côté interface.
  - **client-core** : `app/composer.rs` (autocomplétion pure : candidats, filtre, sélection), `app/model/chat.rs` (surlignage, pastilles), `app/model/voice.rs` et `app/model/admin.rs` (menu d'un participant, coupure subie), `app/panels/admin.rs` (droit de partager d'un canal), `audio/cue.rs` (son de mention), `app/intent.rs`, `app/view/`.
  - **client** : `views/composer.rs`, `views/message.rs`, `views/channels.rs`, `views/sidebar.rs`, `views/admin_lists.rs`.
  - **Tests** (modèle, sans GPUI) : autocomplétion (filtre, flèches, Entrée, Tab, Échap, pseudo avec espaces) ; pastille de mention distincte du compteur ; son de mention soumis à « Sons d'interface » ; menu de modération pour un admin seulement ; contre un vrai serveur : mention vue par un second client, coupure et déplacement faits depuis l'application.
  - **Refusé si** : le client décide qui est mentionné ; un membre voit le menu de modération.
  - **Dépend de** : T23, T26 (pour `app/model/servers.rs` et `views/channels.rs`). Fichiers disjoints de T27.

### Étape 19 — Capture et vidéo par système (2 agents)

- [x] **T29** — Capture, son et vidéo macOS. F117, F121, F122.
  - **Fichiers** : `crates/platform/src/macos/{picker,capture,share_audio,encoder,decoder}.rs`.
  - **Tests** : encodage puis décodage d'images générées (sans écran) ; conversions de format ; le reste est manuel.
  - **Refusé si** : une version de crate n'est pas épinglée exactement ; le partage est proposé sous macOS 14 au lieu d'être signalé indisponible.
  - **Dépend de** : T20, T27.
- [x] **T30** — Capture, son et vidéo Windows. F117, F121, F122.
  - **Fichiers** : `crates/platform/src/windows/{picker,capture,share_audio,encoder,decoder}.rs`. Si T21 a retenu le repli, `openh264_runtime.rs` (binaire Cisco téléchargé avec l'accord de l'utilisateur, empreinte vérifiée) et la permission additionnelle dans `LICENSE`.
  - **Tests** : compilation et tests sans matériel par la CI Windows ; le reste est manuel, par Bastien.
  - **Refusé si** : sous Windows 10, le partage échoue au lieu de partir sans son ; un binaire tiers est téléchargé sans accord explicite.
  - **Dépend de** : T21, T27. Fichiers disjoints de T29.

### Étape 20 — Interface du partage (1 agent)

- [x] **T31** — Interface du partage d'écran. F117–F124 côté interface.
  - **client-core** : nouveau `app/model/share.rs` (partager, regarder, basculer, arrêter, partage sans son, indisponibilité par système), `app/intent.rs`, `app/view/`.
  - **client** : nouveaux `views/share_picker.rs`, `views/video.rs` (affichage retenu en T18), `views/viewer_window.rs` (plein écran) ; `views/channels.rs` (partages en cours, « Regarder »), `views/controls.rs` (« Partager », indicateur permanent), `main.rs` (assemblage des implémentations de `crates/platform`).
  - **Tests** (modèle) : états du partage et du spectateur ; refus affichés (limite, droit) ; un seul partage regardé ; contre un vrai serveur avec les faux : partager, regarder, arrêt par un admin.
  - **Refusé si** : le chat est redessiné à chaque image vidéo ; la mémoire du client dépasse 300 Mo en regardant un partage.
  - **Dépend de** : T18, T28, T29, T30.

### Étape 20 bis — Réduction de bruit « Avancée » (1 agent)

- [x] **T33** — Troisième niveau de réduction de bruit, DeepFilterNet. F23, F126, F128. Ajoutée le 04/12/2026 (limite de taille de T22 relevée à 30 Mo).
  - **client-core** : feature Cargo `deepfilter` (active par défaut dans le client, désactivée par le MCP et le bot) ; libDF en dépendance git épinglée sur le commit `7b14b895`, `tract` en `=0.21.4`, modèle DeepFilterNet 3 embarqué ; nouveau `audio/denoise/deepfilter.rs` (implémentation du trait `Denoiser`) ; `audio/settings.rs` (`NoiseReduction::Advanced`, et sans la feature un réglage « Avancée » lu donne « Standard ») ; `audio/worker.rs` ; `app/audio_prefs.rs`, `app/model/settings.rs`, `app/panels/settings.rs`.
  - **client** : `views/settings.rs` (troisième niveau, avec la mention qu'il peut ajouter de la latence ; absent d'un client construit sans la feature).
  - **Conception** : DeepFilterNet tourne dans le thread de traitement, jamais dans le rappel cpal, à la place de RNNoise : après l'annulation d'écho, avant la détection de voix. libDF alloue à chaque bloc : c'est permis dans ce thread, pas dans le rappel. « Tester mon micro » rejoue avec le niveau choisi.
  - **Tests** : « Avancée » baisse un bruit généré de plus de 10 dB ; aucun échantillon invalide sur du silence ; changement de niveau en cours d'appel ; sans la feature, le crate compile, l'option n'apparaît pas et le réglage retombe sur « Standard » ; le MCP et le bot ne tirent ni libDF ni `tract` (`cargo tree`) ; moteur complet contre un vrai serveur avec « Avancée ».
  - **Mesures** : temps par bloc et taille du binaire du client refaits sur le produit (macOS) ; compilation Windows par la CI ; temps par bloc sous Windows : à relever par Bastien, sinon « non mesuré ».
  - **Refusé si** : une allocation de DeepFilterNet atteint le rappel audio ; `deepfilter` est requise par le MCP ou le bot ; le client alourdi dépasse 30 Mo ; une version de crate n'est pas épinglée exactement.
  - **Dépend de** : T22, T24, T31 (pour `app/panels/settings.rs` et `views/settings.rs`, à ne pas croiser avec une autre tâche d'interface).

### Étape 21 — Recette V1.2 (1 agent)

- [x] **T32** — Sur le modèle de T17 (après T33) : passe de bout en bout sur F99 à F129 et F01, F20, F23 ; table de traçabilité exigence → test dans une section « Recette V1.2 » de [RECETTE.md](RECETTE.md) ; chaque message du protocole a un test d'intégration ; non-régression des mesures V1.1 ; mesures nouvelles (critères de T18 à T22 refaits sur le produit, mémoire du client en partage, charge du serveur avec vidéo) ; essais à la main de [ESSAIS.md](ESSAIS.md) et de [RECETTE.md](RECETTE.md), avec Bastien pour Windows ; mise à jour de `README.md` (versions de système, débit sortant du serveur, autorisations macOS) et de `docs/PROTOCOL.md` (état d'implémentation).

## V1.3 — tâches terminées

### Étape 22 — Protocole et mot de passe (2 agents)

- [x] **T34** — Protocole 4 et serveur. F140 (transport), F136 (raisons), F152.
  - **Fichiers** : `crates/protocol`, `crates/server`, `docs/PROTOCOL.md` ; dans `crates/client-core`, `crates/client-cli`, MCP et bot, seulement les corrections mécaniques (nouveaux champs reçus et gardés dans l'état connu, `join_voice` qui envoie `self_voice: "open"` en attendant T38).
  - **Contenu** : la section « V1.3 — prévu » de `PROTOCOL.md`, reportée dans ses sections et retirée ; `PROTOCOL_VERSION` à 4. Le serveur garde `self_voice` par session vocale et le diffuse ; chaque sortie du vocal porte sa raison ; `UnreadCount` sépare `mentions` et `everyone_mentions`, dans l'instantané comme dans `view_refreshed`. L'état connu de `client-core` (`state/`) suit `self_voice`, les raisons et les deux compteurs, sans rien afficher.
  - **Sortie** : un test d'intégration contre un vrai serveur pour `set_self_voice`, `self_voice_changed`, chaque `VoiceJoinReason` et chaque `VoiceLeaveReason`, et les deux compteurs de mentions ; la table message → test pour la recette.
  - **Refusé si** : une raison de sortie n'a pas son test ; `set_self_voice` hors vocal n'est pas refusé ; l'ordre `voice_left` puis `user_disconnected` n'est pas testé pour l'expulsion et le bannissement ; le test de charge régresse.
  - **Dépend de** : rien.
  - **Fait le 05/12/2026** : `crates/protocol` (`SelfVoice`, `VoiceJoinReason`, `VoiceLeaveReason`, `set_self_voice`, `self_voice_changed`, `UnreadCount.everyone_mentions`, version 4) ; serveur : `self_voice` gardé avec la place (`voice/presence.rs`), raisons portées par `SeatChange` et `Eviction` (`voice/orders.rs`), `moderation::expel` (vocal d'abord, puis déconnexion), portée `Scope::Departure` (le partant reçoit son départ une seule fois), non-lus séparés en SQLite et en mémoire ; `client-core` : `state/` suit `self_voice` et les deux compteurs, `join_voice` envoie `open` en attendant T38.
  - **Table message du protocole 4 → test d'intégration** (pour T42), fichiers de `crates/server/tests/` :

    | Message / champ | Test |
    | --- | --- |
    | `join_voice.self_voice`, `voice_joined.self_voice`, `VoiceState.self_voice` (`welcome`), `set_self_voice`, `self_voice_changed` | `self_voice.rs::self_voice_is_known_on_arrival_and_followed_live` |
    | `set_self_voice` hors vocal → `invalid_state` | `self_voice.rs::set_self_voice_outside_voice_is_refused` |
    | `self_voice_changed` filtré par la visibilité, `VoiceState.self_voice` (`view_refreshed`) | `self_voice.rs::self_voice_follows_channel_visibility` |
    | `joined`, `left`, `disconnected` | `voice_reasons.rs::joining_leaving_and_disconnecting_carry_their_reasons` |
    | `moved` (arrivée et départ), `removed` | `voice_reasons.rs::moved_and_removed_users_carry_their_reasons` |
    | `restricted` | `voice_reasons.rs::losing_access_to_the_channel_is_restricted` |
    | `kicked`, `banned`, ordre `voice_left` puis `user_disconnected` | `voice_admin.rs::kicked_or_banned_users_leave_voice` |
    | `deleted` | `voice_admin.rs::deleting_an_occupied_voice_channel_empties_it` |
    | `UnreadCount.mentions` / `everyone_mentions` (`welcome`, `view_refreshed`) | `unread.rs::personal_and_everyone_mentions_are_counted_apart` |
  - **Test de charge** (audio seul, 50 clients, 30 s, binaires `--release`, machine chargée : `uptime` 4,71 avant et 5,57 après) : 0 perte sur 337 500 trames, relais médiane 0,25 ms, p95 0,46 ms, max 4,13 ms, mémoire du serveur 44,3 Mio au pic. Avec vidéo (`--screen`) : non mesuré. À refaire machine au repos en T42.

- [x] **T35** — Mot de passe gardé. F130 à F133.
  - **Fichiers** : `crates/client-core` (nouveau module des mots de passe, `servers/`, `server_list.rs` pour son commentaire, modèle des serveurs et de l'administration), [DECISIONS.md](DECISIONS.md).
  - **Contenu** : lecture au lancement, envoi à l'authentification et aux reconnexions, effacement sur refus, sur retrait du serveur et quand l'instantané dit le serveur public, remplacement après `set_server_password` accepté.
  - **Sortie** : tests contre un vrai serveur : relance du client sans saisie ; mot de passe changé par un admin → demande puis remplacement ; serveur retiré → entrée effacée ; serveur devenu public → entrée effacée. Tests : droits `0600` du fichier sous Unix ; `servers.json` et les journaux d'un parcours complet ne contiennent pas le mot de passe.
  - **Refusé si** : un mot de passe refusé reste dans le fichier ; une écriture du fichier se fait dans une tâche Tokio sans `spawn_blocking`.
  - **Dépend de** : rien.
  - **Fait le 05/12/2026** : `client-core/src/passwords/` (fichier `passwords.json`, règle pure `effect`), `servers/passwords/` (événements d'une connexion → mot de passe, tâche d'écriture à part : la dernière image du fichier gagne, aucune attente d'écriture dans la lecture des événements), `link/online/pending.rs` (`set_server_password` accepté → nouveau mot de passe pour les reconnexions).
  - **Tests** : F130 `kept_password_survives_relaunch_and_is_replaced_after_a_change`, `file_survives_save_and_load_and_is_private` ; F131 `only_a_password_refusal_forgets_it`, `a_refusal_survives_an_interrupted_read`, `unreadable_password_file_asks_again` ; F132 `kept_password_is_forgotten_when_public_or_removed`, `a_public_server_no_longer_receives_the_old_password`, `password_never_shown_by_debug_or_errors`, `connect_request_debug_hides_the_password` ; F133 `access_changes_and_own_changes_are_followed`, `a_refused_password_change_keeps_everything` ; import d'identité `kept_password_survives_an_identity_import`. Tests d'intégration dans `crates/client-core/tests/passwords.rs`.

### Étape 23 — Raccourcis et événements (2 agents)

- [x] **T36** — Raccourcis globaux, cœur et systèmes. F143 à F145 (sans l'onglet, fait par T39).
  - **Fichiers** : `client-core/src/input.rs`, modèle et préférences de `client-core` (raccourcis gardés, saisie « appuyez sur une touche » avec modificateurs), `crates/platform` (macOS et Windows), [ESSAIS.md](ESSAIS.md).
  - **Contenu** : `Shortcut` validé ; valeurs par défaut par système ; refus d'un raccourci déjà pris avec le texte de F145 ; un raccourci produit la même intention que le bouton (`ToggleMic`, `ToggleDeafen`) ; micro coupé par un admin : rien. Le push-to-talk marche comme avant, sur la nouvelle écoute.
  - **Sortie** : tests du modèle avec le faux d'écoute (défauts, conflits, modificateur seul refusé, clic gauche refusé, coupure admin) ; essais à la main écrits dans [ESSAIS.md](ESSAIS.md) : chaque raccourci dans un jeu en plein écran sous macOS et Windows, touche non avalée, push-to-talk toujours bon.
  - **Refusé si** : la touche de push-to-talk change de comportement ; un appel système hors de `crates/platform` ; la CI Windows ne compile pas.
  - **Dépend de** : rien.
  - **Fait le 05/12/2026** : `client-core/src/input/` (`Shortcut` validé, `Shortcuts`, `WatchList`, conflits `taken_by`, défauts par système), `InputListener::watch(&WatchList, InputSink) -> Refusals` (un seul écouteur pour le push-to-talk et les raccourcis), raccourcis gardés dans `audio.json`, modèle `app/model/shortcuts.rs` ; `crates/platform/src/input/` : `layer.rs` (couche Maj d'un caractère, règle pure), macOS (un `CGEventTap`, disposition lue par `UCKeyTranslate` sur le fil principal), Windows (Raw Input, modificateurs par `GetAsyncKeyState`, bit Maj de `VkKeyScanW`).
  - **Tests** : F143 `a_shortcut_is_a_key_or_button_with_up_to_three_modifiers`, `the_left_click_and_a_lone_modifier_are_refused_when_reloaded`, `a_shortcut_is_captured_with_its_modifiers`, `control_and_option_on_a_letter_work_on_the_first_press`, `shift_and_a_digit_in_qwerty`, `shift_and_a_digit_in_azerty` ; F144 `defaults_follow_the_system`, `shortcuts_survive_a_restart`, `missing_shortcuts_take_the_defaults_and_cleared_ones_stay_cleared` ; F145 `a_shortcut_taken_by_another_line_is_refused_both_ways`, `a_shortcut_does_what_the_button_does_even_under_a_modal`, `the_mic_shortcut_does_nothing_while_muted_by_an_admin`, `a_held_shortcut_counts_once_per_press`, `a_held_shortcut_toggles_once_alongside_the_push_to_talk_key` (vrai serveur).
  - **Windows** : crates complètes non compilées localement (en-têtes C de `ring` et `aws-lc`) ; seuls les modules d'écoute l'ont été, dans un espace de contrôle (`clippy --target x86_64-pc-windows-msvc`). Aucun test Windows lancé : la CI compile, les essais sont dans [ESSAIS.md](ESSAIS.md) (T36).

- [x] **T37** — Bandeau et sons des événements. F134 à F138.
  - **Fichiers** : `client-core/src/audio/cue.rs` et le mixage des sons, modèle de `client-core` (`moderation.rs`, `voice.rs`, `events.rs`, `identity.rs`, `share_events.rs`, et un module pour la fonction événement → son et bandeau), [ESSAIS.md](ESSAIS.md).
  - **Contenu** : les textes du § 2 et les sons du § 3 de `SPEC-V1.3.md`, y compris les quatre sons de bascule (joués par l'intention, donc au clic comme au raccourci) ; « Casque coupé » joué en entier avant la coupure.
  - **Sortie** : un test par ligne des tableaux du § 2 et du § 3 (cible et témoin), avec un vrai serveur pour expulsion, bannissement, déplacement, sortie et canal devenu réservé ; un test que tous les sons sont deux à deux différents ; un test « Sons d'interface » décoché et casque coupé. Essai à l'oreille dans [ESSAIS.md](ESSAIS.md) : les sons se distinguent.
  - **Refusé si** : une allocation ou un verrou dans le rappel audio ; un bandeau ou un son pour un événement hors de mon canal vocal (hors ceux qui me visent).
  - **Dépend de** : T34.
  - **Fait le 05/12/2026** : `app/model/alerts.rs` (fonction pure `alert` : message du serveur et état connu → son et bandeau ; `stop_alert` pour l'expulsion et le bannissement ; `cue_allowed`), branchée dans `events.rs` ; `CueKind` à 18 variantes, mélodies générées dans `audio/cue.rs` ; `audio/playback.rs` (casque coupé : seul « Casque coupé » passe, en entier) ; sons hors vocal par `LoneCue` ; bascules micro et casque : son joué par l'intention, donc au clic comme au raccourci.
  - **Tests du § 2** (`app/model/tests/alerts.rs`) : `row_mic_muted_and_restored_by_an_admin`, `row_moved_by_an_admin`, `row_removed_from_voice`, `row_share_stopped_by_an_admin`, `row_kicked`, `row_banned_permanently_or_until_a_date`, `row_promoted_but_not_by_my_own_token`, `row_demoted_even_when_leaving_a_reserved_channel`, `row_channel_became_reserved`, `one_banner_at_a_time_whatever_the_shown_server`, `a_role_announced_again_raises_nothing`, `my_own_departures_raise_nothing`.
  - **Tests du § 3, témoin** (`app/model/tests/alert_cues.rs`) : `row_arrival`, `row_departure`, `row_moved_into_my_channel`, `row_moved_out_of_my_channel`, `row_mic_muted_and_restored_witnessed`, `rows_removed_kicked_banned_witnessed`, `row_share_started`, `row_share_stopped_by_an_admin_witnessed`, `rows_promoted_demoted_not_witnessed`, `nothing_outside_my_voice_channel`.
  - **Vrai serveur** (`app/runtime/tests/alerts.rs`, `alert_moderation.rs`) : `moves_and_removal_are_heard_and_shown`, `kick_and_ban_are_heard_and_shown`, `a_reserved_channel_and_roles_are_heard_and_shown`, `admin_mute_is_heard_and_shown`, `share_stopped_by_an_admin_is_heard_and_shown` ; chacun vérifie qu'aucun second son ne suit.
  - **Sons** : `every_cue_is_distinct_from_every_other`, `no_cue_when_interface_sounds_are_off`, `only_the_deafened_cue_when_deafened`, `the_deafened_cue_is_played_in_full`, `my_toggles_play_their_cue`. Essai à l'oreille : [ESSAIS.md](ESSAIS.md) (T37), non fait.

### Étape 24 — Icônes, fenêtre du partage (2 agents)

- [x] **T38** — Icônes et état micro/casque. F139 à F141, et l'envoi de `self_voice`.
  - **Fichiers** : `crates/client/assets/icons/` (`mic`, `mic-off`, `headphones`, `headphone-off`, `house`, et la licence), l'`AssetSource` du client, `views/user_panel.rs`, `views/channels.rs`, `client-core/src/app/view/voice.rs`, modèle vocal de `client-core`, README (ligne Lucide).
  - **Contenu** : boutons en icônes ; `join_voice` avec l'état réel et `set_self_voice` à chaque bascule en vocal ; icônes des participants (gris, rouge) ; pourcentage retiré du libellé.
  - **Sortie** : tests de la vue (libellé sans pourcentage, icône de chaque cas) et contre un vrai serveur (l'état d'un client apparaît chez l'autre, à l'arrivée et en direct, et après reconnexion).
  - **Refusé si** : une icône lue sur le disque au lancement ; une couleur hors de `theme.rs`.
  - **Dépend de** : T34.
  - **Fait le 05/12/2026** : cinq SVG Lucide et leur licence (ISC, et MIT pour les icônes issues de Feather) dans `crates/client/assets/icons/`, copiés sans modification du dépôt `lucide-icons/lucide` (commit `2f44fd7`) ; `crates/client/src/icons.rs` (`AssetSource` par `include_bytes!`) ; fonctions pures `control_icons` et `participant_icons` (`client-core/src/app/view/voice.rs`) ; envoi : état choisi dans chaque `join_voice`, puis `set_self_voice` tant que l'état annoncé par le serveur n'est pas celui choisi (`needs_announce`, `servers/link/online/self_voice.rs`) ; `ParticipantView.volume` supprimé.
  - **Tests** : F139 `control_icons_for_every_combination`, `my_buttons_show_crossed_icons`, `my_microphone_is_crossed_when_an_admin_mutes_it`, `every_embedded_icon_loads_from_the_binary` ; F140 `participant_icons_for_every_combination`, `participant_icons_follow_each_case_live`, `participant_icons_are_shown_on_arrival`, `two_toggles_while_changing_channel_converge`, `a_move_by_an_admin_keeps_or_catches_up_the_state`, `nothing_is_sent_outside_the_voice`, et contre un vrai serveur `self_voice_is_seen_on_arrival_and_live`, `self_voice_is_sent_again_after_a_reconnection`, `a_shortcut_toggle_is_seen_by_the_others` ; F141 `participant_label_has_no_volume`. Essais à la main : [ESSAIS.md](ESSAIS.md) (T38), non faits.

- [x] **T41** — Partage dans une fenêtre, curseurs. F154, F155.
  - **Fichiers** : `views/viewer.rs`, `views/viewer_window.rs` (ou un nouveau fichier de fenêtre), `views/controls.rs`, `views/main_area.rs` (rappel « ouvert dans une fenêtre »), modèle et vue du partage de `client-core`, `client-core/src/app/sliders.rs`, préférences (taille et position).
  - **Contenu** : où est regardé le partage (panneau, fenêtre, plein écran) tenu par le modèle ; ouverture, « Ramener », fermeture par le système, changement de partage, fin de regard ; taille et position gardées, écran disparu → centre de l'écran principal. Correctif des cases : la valeur d'une case et l'allumage des cases viennent du même calcul de `client-core`.
  - **Sortie** : tests du modèle pour chaque transition de F154 ; pour chaque curseur, un test par case (la case cliquée est la dernière allumée et la valeur affichée est la sienne). Essais à la main dans [ESSAIS.md](ESSAIS.md) : fenêtre sur un second écran, plein écran depuis la fenêtre, Échap, relance.
  - **Refusé si** : le bug est corrigé pour le seul volume du partage ; la vidéo est décodée deux fois quand la fenêtre est ouverte.
  - **Dépend de** : rien.
  - **Fait le 05/12/2026** : `client-core` : `app/model/share_viewer.rs` (`ViewerPlace` : panneau, fenêtre, plein écran avec son origine ; transitions), `app/viewer_window.rs` (`viewer_window_placement`, règle pure de l'écran), `app/sliders.rs` (`cells`, `cell_value`, `lit_cells` : un seul calcul pour la valeur et l'allumage), place gardée dans `audio.json` et écrite à la fermeture de la fenêtre ; `crates/client` : `views/share_window.rs`, `viewer.rs` (une seule `VideoSurface` à la fois), rappel dans `main_area.rs`.
  - **Cause du bug des curseurs** : la valeur d'une case et l'allumage venaient de deux calculs ; sur le volume du partage, la 10e case envoyait 94,6 %, arrondi à 90 %, sous son propre seuil d'allumage.
  - **Tests F154** (`app/model/tests/share_window.rs`) : `opening_the_window_moves_the_share_out_of_the_panel`, `bringing_back_keeps_watching_in_the_panel`, `closing_the_window_by_the_system_brings_the_share_back`, `fullscreen_from_the_window_returns_to_it`, `fullscreen_from_the_panel_returns_to_the_panel`, `a_window_closed_behind_the_fullscreen_leaves_the_panel`, `another_share_replaces_the_video_in_the_window`, `stopping_watching_closes_the_window`, `the_share_ending_closes_the_window`, `leaving_voice_closes_the_window`, `a_disconnection_closes_the_window`, `the_window_place_survives_a_restart`, `the_window_place_is_kept_when_watching_ends`, `the_reminder_follows_the_window_only` ; écran : `a_missing_screen_brings_the_window_to_the_primary_center`, `a_saved_size_never_exceeds_its_screen`, `an_invalid_window_place_keeps_the_audio_settings`.
  - **Tests F155** (`app/model/tests/sliders.rs`) : `every_share_volume_cell`, `every_user_volume_cell`, `every_cue_volume_cell`, `every_gain_cell`, `every_threshold_cell`. Le client n'a pas été lancé : essais à la main dans [ESSAIS.md](ESSAIS.md) (T41), non faits.

### Étape 25 — Réglages et accueil (2 agents)

- [x] **T39** — Réglages : Raccourcis, Audio simple/avancé, À propos. F142, F146 à F149.
  - **Fichiers** : `views/settings.rs` (découpé si besoin, 400 lignes au plus), nouveaux fichiers de vue pour « Raccourcis » et « À propos », `views/logs.rs`, `crates/client/build.rs`, `SettingsTab` et vues des réglages dans `client-core`, export de débogage dans `client-core`.
  - **Contenu** : onglets dans l'ordre « Audio et micro », « Raccourcis », « Identité », « À propos » ; saisie des raccourcis sur la logique de T36 ; partie avancée repliée, état gardé ; À propos, export `.zip` (choix d'un dossier par le sélecteur du système), triple clic sur la version.
  - **Sortie** : tests du modèle (ordre des onglets, état replié gardé, conflits affichés, contenu du `resume.txt` sans clé ni mot de passe et avec les serveurs, nom du fichier exporté, triple clic) ; test que le `.zip` écrit contient les journaux et `resume.txt`. Essais à la main : sélecteur de dossier sous macOS et Windows, « Ouvrir le dossier », lien GitHub.
  - **Refusé si** : un réglage audio disparaît ; la vue des journaux perd une fonction de F64.
  - **Dépend de** : T36.
  - **Fait le 05/12/2026** : `client-core` : `SettingsTab` à quatre onglets, état replié des réglages avancés gardé dans `audio.json` (lecture tolérante), `app/about.rs` et `app/view/about.rs` (`AboutView`, `ExportStatus`, journaux ouverts par triple clic), `app/debug_export.rs` (fonctions pures du nom du fichier et de `resume.txt`), export écrit par `spawn_blocking` dans une tâche à part, résultat rendu par un canal ; `crates/client` : `views/shortcuts.rs`, `views/audio_settings.rs`, `views/about.rs`, `build.rs` (commit court et date UTC) ; `crates/platform` : `share::system_version()` ; le fichier de journal plafonne `tungstenite` à `info`.
  - **Tests** : F142 `the_tabs_come_in_the_spec_order`, `change_the_key_opens_the_shortcuts_tab`, `a_conflict_is_shown_in_the_shortcuts_tab`, `a_refused_watch_is_explained_in_the_shortcuts_tab`, `a_refused_push_to_talk_key_is_explained_in_the_shortcuts_tab`, `each_tab_accepts_its_own_actions`, `the_key_is_captured_by_pressing_it`, `a_lone_modifier_is_kept_on_release_and_chords_are_refused` ; F146 `the_advanced_audio_settings_are_collapsed_and_their_state_is_saved`, `the_advanced_settings_state_survives_a_restart`, `an_invalid_advanced_state_keeps_the_other_settings`, `collapsing_the_advanced_settings_stops_the_mic_test` ; F147 `the_about_tab_shows_build_system_and_data_dir`, `the_system_line_names_the_system_its_version_and_architecture`, `the_version_label_tells_windows_10_from_11` (Windows seulement) ; F148 `the_archive_name_has_the_date_and_time`, `file_stamp_has_date_and_second`, `the_summary_describes_build_system_audio_and_servers`, `the_archive_holds_the_logs_and_the_summary`, `an_export_is_requested_once_and_its_outcome_is_shown`, `the_export_holds_logs_and_summary_without_secrets` ; F149 (et F64) `a_triple_click_reveals_the_logs_until_the_settings_close`, `the_hidden_logs_view_follows_the_growing_file`. Le client n'a pas été lancé : essais à la main dans [ESSAIS.md](ESSAIS.md) (T39), non faits.

- [x] **T40** — Accueil. F150 à F153.
  - **Fichiers** : `views/sidebar.rs`, `views/main_area.rs`, nouveau `views/home.rs`, vue et modèle de `client-core` (écran d'accueil, sélection du serveur et du canal).
  - **Contenu** : icône « Accueil » (`house`), accueil au lancement, récap, cartes, clic sur une carte. Les chiffres et le tri sont des fonctions pures de `client-core`.
  - **Sortie** : tests purs du récap, du tri des cartes (avec égalités), du choix du canal ; tests contre un vrai serveur : une mention `@tous` et une mention personnelle comptées à part ; lire un canal met l'accueil à jour.
  - **Refusé si** : un serveur hors ligne compte dans les chiffres ; une égalité de tri n'est pas départagée par l'ordre de la barre.
  - **Dépend de** : T34, T38 (icône `house`).
  - **Fait le 05/12/2026** : `client-core` : `app/home.rs` (fonctions pures `summary`, `most_active`, `best_channel`, `in_voice` ; `Activity` dont l'ordre dérivé est l'ordre de tri), `app/view/home.rs` (`MainView::Home`, `ReadingView`, `HomeCardView`), `app/model/home.rs` (`Intent::OpenHome`, `Intent::OpenHomeCard`) ; plus aucun serveur sélectionné au lancement (`selected: None` = accueil) ; `crates/client` : `views/home.rs`, icône et trait dans `views/sidebar.rs`, `user_panel::render` avec `Option<&ServerView>` pour garder la barre vocale, le micro, le casque et « Réglages » sur l'accueil.
  - **Tests** : F150 `the_client_opens_on_home`, `the_home_icon_opens_home`, `home_without_server_invites_to_add_one`, `saved_servers_are_connected_and_listed_at_startup`, `voice_stays_at_hand_on_home`, `the_draft_survives_a_visit_home`, `home_and_cards_wait_for_a_modal` ; F151 `summary_adds_up_connected_servers_only`, `unreachable_servers_never_count_in_the_figures`, `everything_at_zero_is_all_read`, `unreachable_servers_are_left_out_of_the_figures`, `all_read_shows_no_card`, et contre un vrai serveur `home_counts_mentions_apart_and_follows_reading` ; F152 `mention_pills_keep_the_total` ; F153 `cards_rank_personal_then_everyone_then_unread`, `full_ties_keep_the_bar_order`, `cards_need_an_unread_message_and_stop_at_five`, `home_shows_five_cards_at_most`, `best_channel_ranks_like_the_cards`, `best_channel_ties_go_to_the_first_in_the_list`, `cards_are_ranked_and_show_their_figures`, `a_card_opens_the_most_active_channel`, `a_card_breaks_channel_ties_by_list_order`, `a_card_with_nothing_left_opens_like_the_bar`, `a_card_to_a_removed_or_unsynced_server`, et contre un vrai serveur `a_card_tells_who_is_in_voice`. Le client n'a pas été lancé : essais à la main dans [ESSAIS.md](ESSAIS.md) (T40), non faits.

### Étape 26 — Recette (1 agent)

- [x] **T42** — Recette V1.3 et version.
  - **Fichiers** : [RECETTE.md](RECETTE.md) (section « Recette V1.3 »), [ESSAIS.md](ESSAIS.md) (section V1.3, une séance à la main), `Cargo.toml` (version `0.3.0-beta.1`), README.
  - **Contenu** : table exigence → test pour F130 à F155 et les exigences modifiées ; table message du protocole 4 → test d'intégration ; test de charge relancé machine au repos et comparé à la V1.2 ; écarts et limites connus.
  - **Refusé si** : une exigence n'a ni test ni essai à la main nommé ; une mesure est estimée au lieu d'être faite.
  - **Dépend de** : T34 à T41.
  - **Fait le 05/12/2026** : section « Recette V1.3 » de [RECETTE.md](RECETTE.md) (exigence → test pour F130 à F155 et les exigences modifiées, message du protocole 4 → test, mesures, écarts) ; déroulé d'une séance d'essais et liste « Choix à valider (V1.3) » dans [ESSAIS.md](ESSAIS.md) § 7 ; version `0.3.0-beta.1` ; README. Tous les noms de tests cités existent dans le code.
  - **Mesures** (une passe par test, détail et charge de la machine dans la recette) : audio 30 s, 0 perte sur 337 500 trames, relais 0,80 / 2,05 / 6,16 ms (médiane / p95 / max), 44,6 Mio, charge 2,78 ; avec `--screen` 60 s, 0 perte sur 675 000 trames, relais 0,39 / 1,69 / 9,58 ms, 108,3 Mio, charge 2,62. Aucun critère dépassé ; une passe ne démontre ni régression ni son absence. Non mesuré : image Docker, ports ouverts, binaire du client, mémoire et démarrage du client.
  - **Vérification** : `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast` : 1 264 réussis, 0 échec, 1 ignoré (`the_viewer_memory_stays_stable_at_1440p`). Aucun essai à la main n'est fait.

## V1.4 — tâches terminées

### Étape 27 — Prototype du fond, traduction du cœur (2 agents)

- [x] **T43** — Prototype du fond dans GPUI 0.2.2. Risque principal de F157.
  - **Fichiers** : `crates/client/examples/backdrop.rs` (et ses modules), jetable, sur `proto/v1.4`.
  - **Contenu** : les trois pistes du tableau, en clair et en sombre, avec les couleurs et positions de `Main.dc.html` et `MainSombre.dc.html` ; un panneau translucide et un titre en deux tons par-dessus ; mesures écrites sur la sortie standard (temps de calcul, mémoire du processus avant et après, images dessinées au repos sur 10 s, intervalles pendant un redimensionnement piloté par le programme).
  - **Sortie** : le tableau de mesures par piste et par taille, la piste retenue, la façon de l'intégrer (API, fichiers) pour T47, une capture d'écran par thème si le système le permet.
  - **Refusé si** : un chiffre vient d'une estimation ; le repos n'est pas mesuré ; le thème sombre manque.
  - **Dépend de** : rien.
  - **Reste à faire par Bastien** : comparer le rendu à la maquette et l'essayer sous Windows ([ESSAIS.md](ESSAIS.md), § 8).
  - **Fait le 08/12/2026** : `crates/client/examples/backdrop/` sur `proto/v1.4` (commit `04248a7`, non fusionné), quatre pistes (A, B, C, et D ajoutée : taches en ombres floues), mode `--measure` qui se ferme seul. Relu par un agent indépendant. Piste B retenue ; repli « piste C » remplacé par D. Mesures, réserves et consignes pour T47 dans [DECISIONS.md](DECISIONS.md), « V1.4 — mesures du prototype ».
  - **Non mesuré** : une vraie fenêtre de 2560×1440 (pas d'écran externe), un redimensionnement à la souris, Windows. Essais à la main dans [ESSAIS.md](ESSAIS.md) (§ 8, T43), non faits.

- [x] **T44** — Traduction : cœur et réglages d'interface. F161, F162, F186 à F189 (côté `client-core`).
  - **Fichiers** : `client-core/src/i18n/` (nouveau), tout `client-core/src/app/`, les `label()` de `audio/settings.rs` et `input/shortcut.rs`, `client-core/src/app/interface_prefs.rs` (nouveau) ; dans `crates/client` : `main.rs` (langue et apparence du système), `views/settings.rs` et une vue `views/appearance.rs` pour l'onglet. `sys-locale` s'ajoute à `crates/client`.
  - **Contenu** : `Lang`, `LanguageChoice`, `ThemeChoice`, leurs fonctions pures de résolution ; `interface.json` ; onglet « Apparence » avec « Thème » et « Langue » ; tous les textes fabriqués par `client-core/src/app` et les erreurs affichées passent par les catalogues, en français (inchangé) et en anglais ; la langue change à chaud. Le thème choisi est calculé et exposé dans `AppView`, mais le client reste sombre jusqu'à T47.
  - **Sortie** : tests du modèle (résolution de la langue : `fr-FR`, `fr-CA`, `en-US`, `de-DE`, vide ; résolution du thème ; choix gardés après relance ; `interface.json` abîmé toléré ; changer de langue change les textes de la vue sans relance ; un refus du serveur, un pluriel et une heure rendus dans les deux langues) ; les tests existants qui comparent un texte français passent sans être modifiés.
  - **Refusé si** : un texte français existant change ; un test existant est réécrit pour passer ; `admin_tools`, le bot ou le MCP changent de langue ; un catalogue dépasse 400 lignes au lieu d'être découpé par domaine.
  - **Dépend de** : rien.
  - **Fait le 08/12/2026** : `client-core/src/i18n/` (`Lang`, `LanguageChoice`, un type de message par domaine — `admin`, `alerts`, `audio`, `chat`, `connection`, `errors`, `format`, `input`, `servers`, `settings`, `share`, `voice` — avec un fichier par langue, `Translated` pour un message gardé) ; tous les textes de `client-core/src/app` passent par les catalogues ; `app/interface_prefs.rs` (`interface.json` : `ThemeChoice`, `LanguageChoice`, `Appearance`), `app/model/interface.rs`, `Intent::{SetTheme, SetLanguage, SystemAppearance}`, `AppConfig.locale`, `AppView.lang` et `AppView.appearance`, `SettingsTab::Appearance` ; `crates/client` : `views/appearance.rs`, `main.rs` (`sys-locale`, `observe_window_appearance`). Renvoyée une fois après relecture (erreurs du client à moitié en français, journaux dans la langue de l'interface, relance sans test, bandeau du lancement rendu avant la langue du système), puis corrigée. `AudioError::OutOfRange` porte un `BoundedSetting`, `StopReason::Unusable` un `UnusableAddress`, `Purpose::Admin` un `AdminAction`.
  - **Tests** : F186 `the_system_language_is_french_or_english`, `the_choice_wins_over_the_system`, `the_language_follows_the_system_until_chosen`, `language_and_theme_survive_a_restart`, `the_launch_notice_uses_the_system_language` ; F161, F162 `the_theme_follows_the_choice_then_the_system`, `choices_survive_a_restart`, `a_damaged_file_is_tolerated`, `the_theme_follows_the_system_until_chosen`, `the_appearance_tab_shows_both_choices`, `the_tabs_come_in_the_spec_order` ; F187 `switching_language_changes_the_view_without_restart`, `model_messages_use_the_displayed_language`, `a_kept_message_is_shown_in_the_displayed_language` ; F188 `a_server_code_is_translated`, `plurals_follow_the_language`, `dates_and_times_follow_the_language`, `percentages_follow_the_language`, `a_client_error_is_translated`, `audio_settings_errors_are_translated`, `interface_settings_errors_are_translated`, `server_list_errors_are_translated`, `known_servers_errors_are_translated`, `sharing_errors_are_translated`, `out_of_range_settings_are_named`, `an_unusable_address_is_explained`, `a_refused_admin_request_is_named`, `messages_follow_the_language`, `the_error_follows_the_language`, `values_follow_the_language`, `formats_follow_the_language` ; F189 `tools_stay_in_french_when_the_client_is_in_english`.
  - **Tests existants modifiés** : `the_tabs_come_in_the_spec_order` et `each_tab_accepts_its_own_actions` (cinquième onglet) ; quatre constructions de `Purpose::Admin` dans `model/tests/admin.rs` et `moderation.rs` (l'action au lieu de son texte, assertions inchangées). Aucun texte français existant ne change.
  - **Vérification** (sur `main` après fusion) : `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` : 1 295 réussis, 0 échec, 1 ignoré. Le client n'a pas été lancé : essais à la main dans [ESSAIS.md](ESSAIS.md) (§ 8, T44), non faits.

### Étape 28 — Traduction des vues, icône (2 agents)

- [x] **T45** — Traduction : vues du client. F187 (côté `crates/client`).
  - **Fichiers** : `crates/client/src/` (toutes les vues), catalogues de `client-core/src/i18n/`, un test de `client-core` qui lit les sources.
  - **Contenu** : chaque texte écrit dans une vue passe par les catalogues ; le test de F187 parcourt `crates/client/src` et `client-core/src/app` (hors tests et hors `i18n/`) et échoue sur un littéral affichable hors catalogue, avec une liste d'exceptions courte et commentée (identifiants d'éléments, chemins d'icônes, noms de polices, journaux).
  - **Sortie** : le test de F187, et la preuve qu'il échoue quand on remet un texte en dur (essai noté dans le rapport) ; la liste des textes anglais à relire, dans [ESSAIS.md](ESSAIS.md) § 8.
  - **Refusé si** : le test passe par une exception large (un fichier entier, tout littéral avec espace) ; un texte français change.
  - **Dépend de** : T44.
  - **Fait le 08/12/2026** : les 158 textes des vues de `crates/client/src` passent par les catalogues, français inchangé au caractère près ; domaines nouveaux `common` et `identity`, domaines étendus (`settings`, `audio`, `servers` avec `HomeLabel` et `DialogLabel`, `chat`, `voice`, `share` avec `ViewerLabel`, `admin`) ; la langue arrive aux vues par `Ctx.lang`, aux fenêtres du partage et au plein écran par `set_lang`. Le titre d'un écran listé sous Windows (« Écran 1 (principal) — 2560 × 1440 ») n'est plus fabriqué par `crates/platform` : la plateforme rend un `SourceTitle` (`ScreenName` ou titre de fenêtre), le client forme le texte (`ShareText::Screen`). `label()` supprimés : `SettingsTab`, `LogLevelFilter`, `ServerMenuItem`, `Disclosure::toggle_label`, `ShortcutLine`, `NoiseReduction::caveat` ; gardés pour l'export de débogage : `Activation`, `NoiseReduction`, `InputBinding`, `Shortcut`. Renvoyée une fois après relecture (le test sautait du code après un `#[cfg(test)]` posé sur un champ, texte français de `crates/platform`, exemptions trop larges, plein écran figé dans sa langue), puis corrigée.
  - **Test de F187** : `interface_texts_come_from_the_catalogs` lit `crates/client/src` et `client-core/src/app` (hors tests et `debug_export`) et refuse tout littéral qui garde une lettre, sauf une clé (`[a-z0-9-_./]`) hors position d'affichage, une variable d'environnement, une URL ou un nom de la liste (`Disvoice`, `AGPL-3.0-or-later`, `macOS`, `Windows`, `Linux`, `dB`, `dBFS`, `kbit/s`, niveaux de journal, `TextInput`, « rectangle vide »). Exemptés par position : `#[error]`, `#[serde]`, macros de journaux, `key_context`, `.context(` dans `main.rs` seulement, `.font_family("Menlo")`. Prouvé par trois textes remis en dur (`home.rs`, `runtime/mod.rs`, `identity.rs`), chacun signalé avec son `fichier:ligne`.
  - **Tests** : F187 `interface_texts_come_from_the_catalogs`, `cfg_test_skips_only_what_it_marks`, `exemptions_hold_only_at_their_position`, `lowercase_words_are_found_where_they_are_shown` (et les tests de l'analyseur), `common_words_are_translated_once`, `view_texts_take_their_parameters_in_both_languages`, `long_texts_keep_their_words`, `a_listed_screen_is_named_in_both_languages`. Tests existants adaptés sans changer de valeur attendue : `label()` remplacé par `text(Lang::Fr)` dans `model/tests/about.rs`, `audio/settings/tests.rs`, `input/shortcut/tests.rs` ; `SourceTitle::Window(..)` dans `model/tests/share_picker.rs`, `runtime/tests/share.rs` et les tests de `windows/picker.rs`.
  - **Vérification** : `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings`, `cargo test --workspace` : 1 307 réussis, 0 échec, 1 ignoré. Le code propre à Windows (`share/system.rs`, `windows/tests.rs`) n'est compilé que par la CI. Le client n'a pas été lancé : essais à la main dans [ESSAIS.md](ESSAIS.md) (§ 8, T45), non faits.

- [x] **T46** — Icône de l'application. F163.
  - **Fichiers** : `crates/client/assets/app-icon/` (SVG source, `disvoice.icns`, `disvoice.ico`), `crates/client/assets/logo/` (SVG du logo pour le client), `scripts/make-icons.sh`, `crates/client/macos/Info.plist`, `scripts/bundle-macos.sh`, `crates/client/build.rs`, `crates/client/Cargo.toml`, `.github/workflows/ci.yml`.
  - **Contenu** : icône tirée du logo de la maquette (barres sombres et point corail sur une tuile claire arrondie), aux tailles demandées par macOS et Windows ; `CFBundleIconFile` et copie dans `Resources` ; ressource d'icône Windows embarquée sans casser le manifeste de GPUI ; un job de CI qui construit `disvoice-client` sous Windows. Le logo n'est pas encore affiché dans le client (T48).
  - **Sortie** : `scripts/bundle-macos.sh` produit un `.app` qui contient l'icône (vérifié par l'agent sur ce Mac) ; le job Windows passe après le push.
  - **Refusé si** : les fichiers d'icône ne sont pas reproductibles par le script ; le job Windows n'existe pas.
  - **Dépend de** : rien.
  - **Reste à faire par Bastien** : voir l'icône dans le Dock, le Finder, la barre des tâches et l'explorateur Windows ([ESSAIS.md](ESSAIS.md), § 8).
  - **Fait le 08/12/2026** : `assets/app-icon/disvoice.svg` (logo agrandi 22 fois sur une tuile `#F6F5F2`, grille macOS, liseré léger), `disvoice.icns` (16 à 1024) et `disvoice.ico` (16 à 256), produits à l'identique par `scripts/make-icons.sh` (`rsvg-convert`, `iconutil`, `python3`) ; `assets/logo/bars.svg` et `dot.svg` pour T48 ; `CFBundleIconFile` et copie dans `Resources` ; `crates/client/windows/disvoice.rc` (`1 ICON`, l'identifiant que GPUI charge pour ses fenêtres), compilé par `build.rs` pour une cible Windows (`embed-resource` 3.0.12) ; job de CI `client-windows` (construction du client, contrôle de l'icône et du manifeste dans l'exe). Relue par un agent indépendant, sans correction demandée.
  - **Prouvé** : `.app` assemblé sur ce Mac avec l'icône dans `Contents/Resources`, `plutil -lint`, fichiers d'icône reproductibles. **Non prouvé** : tout Windows, tant que le job `client-windows` n'a pas tourné. Essais à la main dans [ESSAIS.md](ESSAIS.md) (§ 8, T46), non faits.

### Étape 29 — Thème (1 agent)

- [x] **T47** — Thème, police, fond et composants. F156 à F160, F161 et F162 (application).
  - **Fichiers** : `crates/client/src/theme.rs` (découpé si besoin), `views/widgets.rs`, `views/controls.rs`, nouvelle entité du fond, toutes les vues pour leur style, `icons.rs` et `assets/fonts/` (Geist et sa licence), `README.md` ; dans `client-core` : la fonction des initiales et des teintes.
  - **Contenu** : `Theme` clair et sombre ; Geist embarquée ; fond selon T43 (piste B, avec les sept consignes d'intégration de [DECISIONS.md](DECISIONS.md), dont le grain à recaler sur la maquette) ; composants communs (panneau, bouton plein, bouton discret, pastille, puce, tuile d'initiales, avatar, onglets, titre en deux tons) ; toutes les vues existantes passent par le thème et ces composants, sans changer de disposition (c'est T48 à T52) ; le thème suit le choix et le système à chaud, fenêtres du partage comprises.
  - **Sortie** : un test de `client-core` qui lit `crates/client/src/views` et échoue sur `rgb(`, `rgba(`, `hsla(`, `px(` avec un littéral ou un raccourci de taille ; tests des teintes (même nom, même teinte ; initiales d'un nom d'un mot, de deux mots, vide, avec accents) ; les mesures du fond reprises dans le client (calcul, mémoire), « non mesuré » pour ce qui ne l'est pas.
  - **Refusé si** : une vue garde une valeur en dur ; le fond se redessine au repos ; une police est lue sur le disque ; un texte devient illisible en sombre faute de couleur du thème (contrôle par relecture des couples fond/encre).
  - **Dépend de** : T43, T45.
  - **Fait le 08/12/2026** : `Theme` clair et sombre dans `crates/client/src/theme/` (`colors.rs`, `metrics.rs`), gardé dans une globale GPUI (`ActiveTheme`) ; `theme::apply` remplace le thème et redessine toutes les fenêtres quand l'apparence change ; les vues le reçoivent par `Ctx.theme`, les fenêtres du partage, le plein écran et l'infobulle par `theme::current(cx)`. Composants dans `views/widgets.rs` (panneau, carte, boutons, lien, pastilles, tuile d'initiales, avatar, titre en deux tons, titres) et `views/controls.rs` (puce, onglets, interrupteur, curseur, vumètre). Geist 1.9.2 (fichiers « Version 1.900 », graisses 400, 500 et 600) embarquée par `include_bytes!` (`fonts.rs`), licence `assets/fonts/OFL.txt` copiée de l'archive, ligne dans le README. Initiales et teintes : `Monogram::of` (`client-core/src/app/monogram.rs`, hachage FNV-1a du nom, cinq teintes). Fond : calcul pur dans `client-core/src/app/backdrop/` (taches, grain), entité `Backdrop` en cache sous la fenêtre principale, les sept consignes de T43 suivies. L'apparence du système est lue avant le démarrage du moteur (`AppConfig.appearance`) : la première vue a déjà le bon thème. Toutes les vues passent par le thème, sans changement de navigation ni de texte ; `admin_lists.rs` coupé en deux (`admin_members.rs`). Renvoyée une fois après relecture (deux textes illisibles au survol en clair, test de style limité à une liste fermée de fichiers, trous de la règle, éclair sombre au lancement, plein écran sans Geist, champs du thème inutilisés), puis corrigée.
  - **Test de style (F156)** : `f156_style` lit tout `crates/client/src/**/*.rs` hors `theme/` et tests, et refuse les fonctions de couleur (`rgb(`, `rgba(`, `hsla(`, `red(`…), les littéraux `Hsla {`, `Rgba {`, `BoxShadow {`, `px(`/`rems(`/`relative(` avec un nombre (sauf `relative(1.)`), `FontWeight`, `Rems(`, `Pixels(`, `.opacity(` avec un nombre, une police écrite, les raccourcis de taille (`.p_2()`, `.rounded_md()`, `.text_sm()`…). Permis : `px(CONSTANTE)` (deux cas : `FOLLOW_MARGIN`, `FALLBACK_SIZE`) et l'arithmétique sur les valeurs du thème. Prouvé par deux valeurs remises en dur dans `views/home.rs`, signalées avec leur `fichier:ligne`.
  - **Tests** : F156 `f156_style` et un test par forme interdite ; F157 statistiques de la tuile de grain dans les deux thèmes, périodicité, effet de l'échelle, positions et couleurs des taches, `tile_spans` ; F158 panneau translucide dans les deux thèmes ; F159 en-tête TrueType, famille « Geist » et graisses des trois fichiers ; F160 même nom même teinte, un mot, deux mots, vide, accents, emoji, répartition ; F161/F162 accent `#E2552F`, fonds `#F6F5F2` et `#101115`, choix du thème selon l'apparence, `the_first_view_uses_the_launch_appearance` ; contrastes WCAG de tous les couples texte/fond et des états survolés (`hovered_states_stay_readable`). Test F187 étendu aux composants qui affichent un texte (`heading`, `two_tone`, `section_label`, `paragraph`…).
  - **Non prouvé** : l'application du thème aux fenêtres ouvertes (`theme::apply`, pas de contexte de test GPUI sans la feature `test-support`), le rendu de Geist et du fond, toute mesure du fond dans le client (calcul, mémoire, démarrage : non mesuré, journaux en place). Essais à la main dans [ESSAIS.md](ESSAIS.md) (§ 8, T47), non faits.
  - **Vérification** : `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings`, `cargo test --workspace` : 1 341 réussis, 0 échec, 1 ignoré. Le client n'a pas été lancé.

### Étape 30 — Navigation (1 agent)

- [x] **T48** — Navigation et barre d'appel. F164 à F166, F182.
  - **Fichiers** : modèle et vue de `client-core` (écran, intents, volume des voix), `crates/client` : `root.rs`, `shell.rs`, `views/main_area.rs`, nouvelles vues de la barre du haut et de la barre d'appel, `views/sidebar.rs` supprimé, `views/user_panel.rs`.
  - **Contenu** : `Screen` ; barre du haut (logo, onglets, « Réglages ») ; « ← Accueil » ; barre d'appel flottante sur tous les écrans ; volume des voix ; l'onglet « Vos serveurs » montre en attendant T50 une liste simple des serveurs, qui les ouvre.
  - **Sortie** : tests du modèle (le client s'ouvre sur l'accueil ; chaque onglet ; ouvrir un serveur et en sortir ; la barre d'appel présente sur chaque écran en vocal et absente sinon ; clic sur le nom du salon ; volume des voix multiplié, borné, gardé après relance, appliqué à un participant qui arrive) ; les tests F150 et F07 existants adaptés à l'écran.
  - **Refusé si** : micro, casque, partage ou « Quitter » ne sont plus atteignables depuis un écran ; le volume des voix touche à la chaîne audio.
  - **Dépend de** : T46, T47.
  - **Fait le 08/12/2026** : `Screen::{Home, Servers, Server(id)}` remplace `selected` (`model/navigation.rs`), intents `OpenServers` et `OpenCall`. Barre du haut (`views/top_bar.rs`) : logo de T46, « disvoice », onglets « Accueil » et « Vos serveurs », engrenage des réglages. Barre des serveurs supprimée (`views/sidebar.rs`, `house.svg`) ; l'accueil n'a plus de colonne de gauche. « Vos serveurs » : liste simple (`views/servers.rs`) avec non-lus, mentions, état et « Ajouter un serveur ». Dans un serveur : pas de barre du haut, « ← Accueil » en haut des salons et de l'écran hors ligne. Barre d'appel (`views/call_bar.rs`) à la racine, sur tous les écrans en vocal sauf les réglages : état de la liaison, « salon / serveur » cliquable hors de la vue d'appel, volume des voix, micro, casque, partage (ou indicateur et « Arrêter »), « Quitter ». `VoiceVolume` (0 à 100 %, `app/voice_volume.rs`), gardé dans `audio.json` (`voice_volume`), multiplié dans le modèle (`audio_plan`). Renvoyée une fois après relecture (texte de l'écran sans serveur devenu faux, code mort, colonne de gauche de l'accueil, voix d'un participant pas encore annoncé jouée à 100 %, « Quitter » hors écran en fenêtre étroite), puis corrigée.
  - **Tests** : F164 `the_client_opens_on_home`, `each_tab_shows_its_screen`, `home_and_cards_wait_for_a_modal` ; F165 `a_server_is_opened_then_left`, `back_to_home_opens_home` ; F166 `the_call_bar_is_on_every_screen_in_voice`, `the_call_place_returns_to_the_call`, `the_call_place_waits_for_a_modal`, `the_call_bar_follows_the_one_voice_channel` (F07), `removing_the_voice_server_drops_the_call_bar`, `voice_stays_at_hand_on_home` (F150) ; F182 `the_voice_volume_scales_every_voice`, `the_voice_volume_holds_without_the_voice_roster`, `the_voice_volume_is_saved`, `the_voice_volume_is_kept_after_a_relaunch`, tests de `voice_volume.rs`, `cells_map_to_bounded_values`. Tests F150 et F07 existants adaptés à l'écran sans assertion retirée.
  - **Non prouvé** : tout le rendu (barre du haut, logo, barre d'appel, liste, fenêtre étroite), en clair comme en sombre. Essais à la main dans [ESSAIS.md](ESSAIS.md) (§ 8, T48), non faits.
  - **Vérification** : `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings`, `cargo test --workspace` : 1 356 réussis, 0 échec, 1 ignoré. Le client n'a pas été lancé.

### Étape 31 — Accueil et Vos serveurs (2 agents)

- [x] **T49** — Accueil. F167 à F172.
  - **Fichiers** : `client-core/src/app/home.rs` et ses voisins (`view/home.rs`, `model/home.rs`), `interface_prefs.rs` (dernière visite), `state/` pour les mentions reçues ; `crates/client/src/views/home.rs` (découpé : accueil, accueil calme).
  - **Contenu** : bonjour et dernière visite ; bande de cinq chiffres ; cartes ; « On parle de vous » ; accueil calme et ses cartes « En direct » ; pastilles ; accueil sans serveur.
  - **Sortie** : tests purs (seuil du calme à 10 et 11 non-lus, avec et sans mention ; phrase de la dernière visite pour aujourd'hui, hier, six jours, huit jours, jamais, dans les deux langues ; tri et contenu des entrées de mentions, avec et sans texte connu ; salons en direct triés ; noms « et n autres ») ; contre un vrai serveur : une mention reçue en direct apparaît avec son texte et disparaît quand le salon est lu ; « Rejoindre » rejoint le salon.
  - **Refusé si** : un serveur hors ligne compte dans un chiffre ; la date de dernière visite sort du dossier du client ou sert à autre chose que la phrase.
  - **Dépend de** : T48.
  - **Fait le 08/12/2026** : accueil refait selon la maquette. Bonjour avec le pseudo et la phrase « Depuis votre dernier passage · aujourd'hui / hier / mardi / 01/12/2026, 21 h 40 » (`app/home/visit.rs`, date gardée dans `interface.json`, champ `last_visit`, écrite au lancement et à la fermeture par `Command::SaveVisit`) ; cinq chiffres ; cartes de serveurs avec le salon vocal le plus peuplé et « Rejoindre » ; colonne « On parle de vous » (trois entrées puis « Voir les n autres mentions », texte de la mention quand elle a été reçue en direct, `ChannelChat::last_mention`) ; accueil calme (aucune mention et 10 non-lus au plus) avec les cartes « En direct », « Rejoindre l'appel » et les pastilles des autres serveurs ; écran sans serveur titré « Bienvenue. ». Intents `OpenHomeChannel`, `JoinFromHome`, `ShowAllMentions`. Vues `views/home.rs`, `home_cards.rs`, `home_calm.rs` ; composant `clickable_card`. Renvoyée une fois après relecture (un clic sur une mention ou « Rejoindre » marquait lu un autre salon du serveur ; test F153 supprimé ; câblage de la dernière visite non prouvé ; bandeau d'écriture qui en remplaçait un autre), puis corrigée.
  - **Tests** : F167 `the_last_visit_reads_as_a_day_and_an_hour` (aujourd'hui, hier, 6, 7 et 8 jours, deux langues), `days_follow_the_calendar_of_the_zone`, `midnight_and_noon_read_well`, `greeting_and_last_visit`, `the_last_visit_is_written_at_launch_and_at_closing`, `the_relaunch_tells_the_previous_visit`, `a_failed_visit_write_keeps_the_launch_notice` ; F168 `unreachable_servers_are_left_out_of_the_figures`, `unreachable_servers_never_count_in_the_figures`, `personal_mentions_are_highlighted_when_there_are_some` ; F169 `cards_are_ranked_and_show_their_figures`, `join_from_a_card_opens_the_server_and_joins`, `joining_from_home_marks_no_text_channel_read`, `a_server_without_unread_opens_on_its_remembered_channel`, et contre un vrai serveur `join_from_home_joins_the_room` ; F170 `entries_are_sorted_by_personal_then_everyone`, `three_entries_then_the_rest_on_demand`, `a_live_mention_shows_its_text_and_opens_its_channel`, `a_mention_entry_marks_only_its_channel_read`, `the_last_mention_is_known_only_for_this_session`, `removing_the_shown_server_folds_the_mentions`, et contre un vrai serveur `a_live_mention_appears_then_goes_once_read` ; F171 `calm_threshold_is_ten_unread_and_no_mention`, `calm_until_ten_unread_without_mention`, `an_unreachable_server_does_not_break_the_calm`, `live_rooms_are_sorted_by_crowd`, `names_end_with_and_n_others`, `live_rooms_come_first_and_others_shrink_to_chips`, `a_live_room_opens_or_joins` ; F172 `home_without_server_invites_to_add_one` (existant).
  - **Non prouvé** : tout le rendu des deux accueils face aux maquettes ; l'écriture de la date à la fermeture réelle de l'application (GPUI la borne à 100 ms). Essais à la main dans [ESSAIS.md](ESSAIS.md) (§ 8, T49), non faits.
  - **Vérification** : `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings`, `cargo test --workspace` : 1 380 réussis, 0 échec, 1 ignoré. Le client n'a pas été lancé.

- [x] **T50** — Vos serveurs. F173 à F179.
  - **Fichiers** : nouveau module de rangement dans `client-core` (type `Library`, fichier `library.json`), ses intents et sa vue ; `crates/client/src/views/` : nouvelle vue de l'onglet et de ses cartes.
  - **Contenu** : sections, cartes, étoile, dossiers (créer, renommer, couleur, replier, supprimer), tri, glisser-déposer, persistance.
  - **Sortie** : tests purs de `Library` (chaque opération, les trois tris avec égalités, favori gardé dans son dossier, serveur retiré ou ajouté, dossier supprimé, dépôt sur une carte en ordre manuel et hors ordre manuel, nom de dossier refusé) ; `library.json` relu après relance, abîmé toléré, entrée d'un serveur inconnu ignorée.
  - **Refusé si** : le rangement est décidé dans une vue ; quelque chose du rangement part vers un serveur ; un serveur peut se trouver dans deux dossiers.
  - **Dépend de** : T48.
  - **Fait le 08/12/2026** : type pur `Library` (`client-core/src/app/library/`) : favoris, dossiers (identifiant, nom de 1 à 32 caractères sur une ligne, teinte parmi cinq, replié), un dossier au plus par serveur, ordre manuel, tri (« Activité » par défaut, « Nom », « Ordre manuel »). Intents `Intent::Library(..)`, état de saisie `Shelf` (renommage, menu). Vue `LibraryView` : sections « Favoris » (absente si vide), dossiers, « Sans dossier », phrase de résumé, cartes (initiales, nom, « n non lus · @ m » ou « À jour » ou état de connexion, « n en vocal », étoile). Vues `views/servers/{mod,card,folder}.rs` : glisser-déposer GPUI (`on_drag`/`on_drop`) vers un dossier, « Sans dossier », une carte en ordre manuel ou la zone qui crée un dossier ; la vue n'envoie que des intents. `library.json` (version 1) à côté de `servers.json`, serveurs repérés par adresse, lecture tolérante, écriture atomique hors Tokio, copie `library.json.bak` d'un fichier illisible. Composant `floating_menu` commun au menu de dossier et au menu du serveur. Renvoyée une fois après relecture (menu de dossier peint sous les cartes, Échap qui jetait le renommage, renommage jamais clos, fichier illisible écrasé au premier clic, tests manquants), puis fusionnée avec T49 par l'agent (dix conflits, les deux côtés gardés).
  - **Tests** : F173 `every_server_has_a_card`, `summary_line` ; F174 `card_lines`, `a_card_opens_its_server` ; F175 `a_favorite_stays_in_its_folder`, `the_star_toggles_a_favorite` ; F176 `folder_names_are_checked`, `folders_are_created_renamed_colored_collapsed_and_deleted`, `a_server_is_in_one_folder_at_most`, `a_new_folder_opens_in_rename`, `the_folder_menu_and_deletion`, `color_and_collapse_are_saved`, `escape_closes_the_menu_before_the_rename`, `leaving_the_tab_ends_the_rename`, `a_modal_or_another_rename_ends_the_rename` ; F177 `activity_puts_mentions_first_and_offline_servers_last`, `activity_ties_fall_back_to_the_name_then_the_list`, `name_sorts_alphabetically`, `manual_order_follows_the_list_then_the_drops`, `the_sort_applies_in_each_section` ; F178 `the_drop_zone_creates_a_folder`, `dropping_on_a_card_outside_manual_order_only_files_it`, `dropping_on_a_card_in_manual_order_places_it_before`, `dropping_on_the_next_card_changes_nothing`, `dropping_on_a_deleted_or_collapsed_folder`, `dropping_on_a_favorite_or_a_vanished_folder_card_does_nothing` ; F179 `the_library_survives_a_restart`, `a_broken_file_gives_an_empty_library`, `a_broken_file_is_kept_aside`, `damaged_entries_are_skipped`, `duplicates_in_the_manual_order_are_dropped`, `removed_and_added_servers`, `a_removed_server_leaves_the_library`, `a_failed_save_shows_a_notice`, `library_errors_are_translated`.
  - **Non prouvé** : tout ce qui se voit ou se fait à la souris (glisser-déposer réel, menu de dossier au-dessus des cartes, focus du champ de renommage, infobulles, rendu clair et sombre). Essais à la main dans [ESSAIS.md](ESSAIS.md) (§ 8, T50), non faits.
  - **Vérification** (T49 et T50 fusionnées) : `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast` : 1 418 réussis, 0 échec, 1 ignoré. Le client n'a pas été lancé.

### Étape 32 — Dans un serveur (1 agent)

- [x] **T51** — Dans un serveur : salons, appel, membres, chat pendant l'appel. F180, F181, F183, F184.
  - **Fichiers** : `client-core` : vue du serveur (`view/voice.rs`, `view/channels.rs`, types), modèle du salon affiché ; `crates/client/src/views/channels.rs`, `chat.rs`, nouvelles vues de l'appel et des membres.
  - **Contenu** : panneau des salons ; vue d'appel (avatars, anneau, pictogrammes, état sous le nom) ; colonne des membres en ligne ; chat d'un salon textuel sans quitter l'appel et retour par le salon vocal ; chat du salon vocal par un bouton.
  - **Sortie** : tests purs de l'état affiché sous un avatar (priorité : coupé par un admin, casque coupé, micro coupé, partage, parle, vous, écoute — ordre à fixer et à noter) ; tests du modèle (ouvrir un chat garde l'appel ; clic sur le salon vocal ramène la vue d'appel ; membres « En vocal · {salon} ») ; contre un vrai serveur : celui qui parle porte l'anneau, un micro coupé se voit.
  - **Refusé si** : une catégorie du serveur disparaît ; le menu du serveur (F65) ou la fiche utilisateur ne sont plus atteignables ; des membres hors ligne sont inventés.
  - **Dépend de** : T48.
  - **Fait le 09/12/2026** : panneau des salons (en-tête du serveur avec initiales, nom, « n en ligne », menu F65 ; catégories gardées ; nombre de participants d'un salon vocal occupé ; participants sous chaque salon vocal ; en bas, avatar, pseudo, rôle, « En vocal · {salon} », engrenage). Vue d'appel au centre quand le salon affiché est le vocal où l'on est (`views/call.rs`, `view/call.rs`) : avatars en grand, anneau corail sur celui qui parle, pictogramme pour un micro ou un casque coupé, un seul état sous le nom, clic sur un avatar pour la fiche, bouton du chat du salon. Colonne des membres en ligne (`views/members.rs`) : « En ligne · n », « En vocal · {salon} », clic pour la fiche ; cachée tant qu'un partage est regardé dans le panneau de droite (règle retirée par T52 avec ce panneau : la colonne reste). Chat pendant l'appel : un salon textuel ouvre son chat sans quitter l'appel, le salon vocal ramène la vue d'appel sans second `JoinVoice`. `ServerView.center` (`CenterView`), `Pane` par serveur, `AppModel::follow_voice`. Renvoyée une fois après relecture (chat du salon vocal affiché sans être marqué lu à la sortie du vocal ; vue d'appel perdue quand un admin déplace ; centre écrasé par le partage et les membres ; fiche inatteignable depuis les membres ; tests manquants), puis corrigée.
  - **État sous un avatar**, le premier vrai l'emporte : coupé par un admin, casque coupé, micro coupé, partage son écran, parle, vous, écoute.
  - **Tests** : F180 `the_channel_panel_keeps_categories_and_counts_voice`, `an_empty_voice_channel_shows_no_count`, `the_server_menu_and_user_card_stay_reachable_from_the_call` ; F181 `each_presence_alone_gives_its_status`, `the_higher_status_wins`, `each_neighbouring_pair_shows_the_stronger`, `admin_mute_hides_everything_else`, `each_status_has_its_tone`, `the_joined_voice_channel_shows_the_call`, `each_avatar_shows_one_live_status`, `a_sharer_is_sharing_their_screen`, et contre un vrai serveur `the_call_view_shows_who_speaks_and_who_is_muted` ; F183 `online_members_say_where_they_talk`, `members_are_sorted_and_open_their_card`, colonne cachée pendant un partage regardé (`share_window.rs`) ; F184 `a_text_chat_keeps_the_call_and_the_voice_channel_brings_it_back`, `the_voice_chat_opens_from_the_call_and_is_read_only_then`, `the_pane_is_kept_per_server`, `the_call_place_returns_to_the_call`, et `model/tests/call_follow.rs` (sortie du vocal, refus, sorti ou déplacé par un admin, vocal rejoint ailleurs, expulsion puis reconnexion, chat caché jamais marqué lu, `joining_keeps_the_voice_chat_unread`).
  - **Non prouvé** : tout le rendu (vue d'appel, anneau, pictogrammes, colonne des membres, en-tête du serveur), en clair comme en sombre. Essais à la main dans [ESSAIS.md](ESSAIS.md) (§ 8, T51), non faits.
  - **Vérification** : `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast` : 1 447 réussis, 0 échec, 1 ignoré. Le client n'a pas été lancé.

### Étape 33 — Partage (1 agent)

- [x] **T52** — Partage dans la vue d'appel. F185.
  - **Fichiers** : `crates/client/src/views/viewer.rs`, `shell.rs`, vue d'appel ; `client-core` : `model/share_viewer.rs`, `view/share*.rs`.
  - **Contenu** : la vidéo au centre, les avatars en petit au-dessus, les commandes de F123 et F154 ; le panneau de droite disparaît ; hors de la vue d'appel, la barre d'appel dit qu'un partage est regardé.
  - **Sortie** : tests du modèle (regarder place le partage au centre ; « Ramener » depuis la fenêtre à part ; ouvrir un chat ne coupe pas le partage ; fin du partage rend les avatars) ; les tests F120, F123 et F154 existants adaptés.
  - **Refusé si** : la vidéo fait redessiner tout l'écran à chaque image ; la fenêtre à part ou le plein écran changent.
  - **Dépend de** : T51.
  - **Fait le 09/12/2026** : un partage regardé prend le centre de la vue d'appel (`views/call_share.rs`) : avatars en petit sur une ligne au-dessus, titre et état du partage, volume, « Plein écran », « Ouvrir dans une fenêtre », « Ne plus regarder », puis l'image. Le panneau de droite disparaît (`ViewerPlace::Panel` devient `Call`, `viewer_column` retiré) ; la colonne des membres reste. `CallView.share` (`CallShareView` : `ShareStage::{Video, Fullscreen, Covered}` et la vue du partage). L'image est une entité sœur de `Root` (`ShareViewer` dans `Shell`), posée sur le rectangle que la vue d'appel réserve (`VideoSlot`). Hors de la vue d'appel, le partage continue et la barre d'appel dit « Vous regardez le partage de {pseudo} ». « Regarder », « Ramener », la fermeture de la fenêtre à part et la sortie du plein écran ramènent la vue d'appel à l'écran. Fenêtre à part et plein écran inchangés. Renvoyée une fois après relecture (« Ramener » hors de la vue d'appel ne montrait plus l'image nulle part ; règle des fenêtres qui masquent l'image écrite deux fois ; état incohérent représentable), puis corrigée.
  - **Tests** : F185 `watching_puts_the_share_in_place_of_the_avatars`, `watching_from_the_voice_chat_shows_the_call_view`, `opening_a_chat_keeps_the_share`, `the_voice_chat_then_back_keeps_the_share`, `the_home_screen_keeps_the_share`, `the_share_ending_gives_the_avatars_back`, `the_sharer_leaving_gives_the_avatars_back`, `leaving_voice_while_watching_ends_it`, `a_move_by_an_admin_ends_the_share`, `another_share_replaces_the_first_in_the_call_view`, `a_popup_covers_the_picture`, `stopping_watching_from_the_call_view`, `the_call_bar_leaves_a_share_in_its_window_to_the_reminder`, `a_refused_watch_leaves_the_call_view_with_its_avatars`, `tests/share_cover.rs` (chaque fenêtre et le sélecteur masquent l'image), `tests/share_back.rs` (« Ramener » depuis l'accueil, un chat, un autre serveur, fermeture par le système, sous une fenêtre bloquante, Échap du plein écran) ; F154 `bringing_back_puts_the_share_in_the_call_view`, `closing_the_window_by_the_system_brings_the_share_back`, `fullscreen_from_the_call_view_returns_to_it`, `opening_the_window_moves_the_share_out_of_the_call_view`, `the_next_share_opens_in_the_call_view` (adaptés, assertions ajoutées) ; F120 et F123 (`share_watch.rs`) inchangés.
  - **Non prouvé** : tout le rendu (image à sa place, suivi du redimensionnement, menus et infobulles au-dessus de l'image) ; le coût par image n'est pas mesuré : la lecture de GPUI 0.2.2 dit que seuls `VideoSurface`, `ShareViewer` et `Shell` se redessinent, aucun test ne le prouve. Essais à la main dans [ESSAIS.md](ESSAIS.md) (§ 8, T52), non faits.
  - **Vérification** : `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast` : 1 468 réussis, 0 échec, 1 ignoré. Le client n'a pas été lancé.

### Étape 34 — Recette (1 agent)

- [x] **T53** — Recette V1.4 et version `0.4.0-beta.1`.
  - **Fichiers** : `Cargo.toml`, `Cargo.lock`, `README.md`, [RECETTE.md](RECETTE.md), [ESSAIS.md](ESSAIS.md) § 8.
  - **Contenu** : version ; tableau F156 à F189 avec le test de chacune ; déroulé de la séance d'essais à la main ; mesures du client (mémoire, démarrage) relevées ou « non mesuré ».
  - **Sortie** : `cargo fmt`, `clippy -D warnings` et `cargo test --workspace` passent ; chaque exigence a son test ou son essai à la main nommé.
  - **Dépend de** : T43 à T52.
  - **Fait le 09/12/2026** : version `0.4.0-beta.1` (`Cargo.toml`, `Cargo.lock` : seuls les huit paquets du workspace changent ; `Info.plist`, scripts et workflows lisent la version de Cargo). README : ce que la 0.4 apporte, section « Client » décrite pour la 0.4 (les binaires publiés sont en 0.3), image Docker du serveur en `0.3.0-beta.1` (publiée ; serveur et protocole inchangés depuis). [RECETTE.md](RECETTE.md), section « Recette V1.4 » : F156 à F189 et les exigences modifiées, avec les tests de chacune (noms contrôlés par script) et les essais à la main pour ce qui ne se prouve qu'à l'écran. [ESSAIS.md](ESSAIS.md) § 8 : déroulé de la séance en tête, tableau des mesures du client C1 à C5 (« non mesuré »), essai T51.11, lignes périmées corrigées. Trous comblés pendant la recette : F180 (micro et casque hors appel : `ServerView.mute_in_panel`, tests `out_of_call_mic_and_headset_are_in_the_channel_panel`, `in_call_mic_and_headset_move_to_the_call_bar`), F167 (`the_greeting_uses_the_first_server_nickname`), F169 et F171 (`see_all_opens_the_servers_tab`, `add_a_server_from_home_opens_the_form`) ; test renommé `full_ties_keep_the_list_order`. Renvoyée une fois après relecture (lignes de recette qui disaient plus que leur test, déroulé dans un ordre infaisable, lignes périmées).
  - **Vérification** : `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast --locked` : 1 473 réussis, 0 échec, 1 ignoré. Le client n'a pas été lancé ; aucun essai à la main n'est fait.

### Étape 35 — Corrections après les essais (1 agent)

- [x] **T54** — Corrections après les essais : R1 à R6 de [ESSAIS.md](ESSAIS.md) § 8, « Retours de la séance ». Maquettes de référence : `Main`, `Appel` et leurs versions `Sombre` dans `docs/design/v1.4/`.
  - **Fichiers** : `crates/client/src/theme/` (taille et style du bouton carré, couleur corail d'un micro coupé), `views/controls.rs`, `top_bar.rs`, `call.rs`, `call_bar.rs`, `channels.rs`, `participants.rs`, la vue qui pose la barre d'appel sous la partie principale, `icons.rs` et `assets/` si une icône manque (engrenage, trois points) ; `client-core` : `view/voice_types.rs` (`IconTone`), `view/server_types.rs` (menu F65), le modèle des curseurs (`view/panel_types.rs` : `SliderView`, `Intent::Slide`), les catalogues de `i18n` pour les textes ajoutés.
  - **Contenu** :
    - **R1** : le bas de la barre d'appel est aligné sur le bas des colonnes des salons et des membres, sur tous les écrans où elle s'affiche.
    - **R2 et R3** : un seul composant de bouton carré, tiré de la maquette (44 px, rayon 14, bordure légère, fond du panneau, icône dessinée de 18 px), dans le thème et `controls.rs`. Accueil : engrenage (« Réglages »), puis l'avatar de l'utilisateur (initiales, teinte, pastille verte), sans action. Vue d'appel : bouton du chat, puis « Plus d'options » (trois points), sans action. Les boutons sans action ont leur infobulle traduite et n'envoient aucun intent.
    - **R4** : « Retirer » quitte l'en-tête du serveur et devient une entrée du menu F65, pour tous les rôles, avec la même action qu'avant (`Intent::RemoveServer`).
    - **R5** : `IconTone` gagne une teinte pour un micro ou un casque coupé par l'utilisateur, rendue en corail (`#F08A68` sombre, `#B23A17` clair) dans la colonne des salons et sur les avatars de la vue d'appel ; coupé par un admin reste `Danger`.
    - **R6** : `slider` devient une barre continue avec une poignée qu'on clique ou fait glisser ; la valeur se calcule dans `client-core` par une fonction pure (position → valeur, bornée et arrondie au pas du curseur). Tous les curseurs du client en profitent ; les boutons − et + disparaissent.
  - **Sortie** : tests purs : chaque tonalité d'icône (micro coupé par soi, casque coupé, coupé par un admin) ; le menu F65 contient « Retirer » pour un membre et pour un admin, et l'en-tête n'a plus ce lien ; position → valeur d'un curseur (bords, milieu, hors de la barre, arrondi au pas) ; un glisser envoie la valeur attendue. Les tests existants des curseurs et du menu adaptés. Captures du client en clair et en sombre (accueil, vue d'appel avec un micro coupé, réglages audio) jointes au rapport, prises sous macOS par l'agent ; à défaut, « non vérifié à l'écran ».
  - **Refusé si** : une couleur ou une taille écrite dans une vue ; un bouton sans action qui envoie un intent ou fait semblant de marcher ; cloche, recherche, « Inviter » ou nombre total de membres ajoutés ; un changement dans `crates/protocol`, `crates/server`, la chaîne audio ou vidéo ; un curseur qui se redessine en continu au repos ; « Retirer ce serveur » de l'écran hors ligne qui change.
  - **Dépend de** : T53.
  - **Fait le 09/12/2026** : R1, la barre d'appel est au bas de la colonne du centre dans un serveur (son bas tombe sur celui des salons et des membres) et reste sous la partie principale ailleurs ; elle cède dans l'ordre état de la liaison, curseur, puis passage sur deux lignes, et la fenêtre a une taille minimale (860 × 600). R2 et R3, un seul `square_button` (`views/controls.rs`, tailles dans le thème) : engrenage dessiné (`settings.svg`) et avatar de l'utilisateur sur l'accueil et « Vos serveurs », bouton du chat et « Plus d'options » dans la vue d'appel ; les boutons sans action n'ont ni clic, ni survol, ni intent, seulement une infobulle traduite. R4, « Retirer ce serveur » est la dernière entrée du menu F65 pour tous les rôles (`ServerMenuItem::Remove` → `Intent::RemoveServer`), le lien de l'en-tête est retiré. R5, `IconTone::SelfMuted` et la couleur `self_muted` du thème (`#B23A17` clair, `#F08A68` sombre). R6, curseur continu (`views/slider.rs`) : `Intent::Slide(Slider, TrackPoint)` applique la valeur calculée par `sliders::value_at`, `Intent::ReleaseSlider` enregistre une seule fois au relâchement ; `Intent::Nudge`, les cases et les boutons − et + ont disparu. Renvoyée une fois après relecture (une écriture disque par pas pendant un glisser, deux fonctions de plus de 50 lignes, barre d'appel qui débordait en fenêtre étroite, bord de la poignée non saisissable, trois points trop fins), puis une fois sur un retour de Bastien (« Quitter » qui sortait de la barre en petite fenêtre).
  - **Tests** : `participant_icons_for_every_combination` ; `server_menu_follows_the_role`, `the_server_menu_removes_the_server`, `the_server_header_has_no_remove_link` ; `the_edges_and_the_middle`, `outside_the_bar_is_the_nearest_bound`, `values_snap_to_the_step`, `the_handle_follows_the_value`, `a_pointer_becomes_a_point_of_the_bar` ; `a_drag_sets_the_value_under_the_pointer`, `a_click_saves_once`, `a_drag_back_to_the_start_saves_nothing`, `a_release_anywhere_saves`, `every_volume_saves_on_release` ; `the_top_bar_shows_my_avatar`, `buttons_without_action_say_so`, `buttons_without_action_send_nothing`.
  - **À l'écran** : captures prises sous macOS par l'agent, en clair et en sombre, comparées à `Main`, `Appel` et leurs versions `Sombre` : accueil (engrenage carré, avatar à pastille verte), vue d'appel avec un micro coupé (barre alignée, boutons carrés, corail dans la colonne des salons et sur l'avatar), menu du serveur, glisser du volume des voix, réglages audio, barre d'appel à 1100, 900 et 860 points de large. **Non vérifié à l'écran** : la dernière version de la barre d'appel (curseur qui part de sa largeur minimale, posée après les captures) ; la barre d'appel pendant un partage, sur l'accueil et sur « Vos serveurs » ; le glisser en sombre ; les infobulles des boutons sans action ; la fenêtre du partage. Les captures ne sont pas dans le dépôt.
  - **Vérification** : `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast` : 1 486 réussis, 0 échec, 1 ignoré.
