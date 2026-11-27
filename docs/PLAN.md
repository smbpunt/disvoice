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
- **Bannissement** : par identité seule. **Licence** : non choisie, pas de fichier LICENSE.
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

- [ ] **T6** — Passe de bout en bout sur les critères de validation de la spec, corrections, README (installation Docker, lancement du client, limites connues), mise à jour de `docs/PROTOCOL.md`.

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
