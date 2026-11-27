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

## Ce qui ne pourra pas être vérifié automatiquement

- La qualité audio à l'oreille et la latence bouche-oreille réelle (seul le délai logiciel est mesuré).
- Le client sous Windows (développement et tests sur macOS uniquement).
- La latence « Internet France ».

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
