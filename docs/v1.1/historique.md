# Disvoice V1.1 — Tâches terminées

Partie V1.1 de [HISTORIQUE.md](../HISTORIQUE.md).

## V1.1

Exigences F53 à F98 de [SPEC.md](../SPEC.md), F50 à F52 modifiées. Changements de protocole prévus : section « V1.1 » de [PROTOCOL.md](../PROTOCOL.md).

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
