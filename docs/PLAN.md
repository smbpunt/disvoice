# Disvoice — Plan

Le travail en cours, et rien d'autre : 200 lignes au plus ([règles](WORKFLOW.md#ranger-les-documents)).

| Pour savoir | Lire |
| --- | --- |
| Ce qui arrive, version par version | [ROADMAP.md](ROADMAP.md) |
| Ce que fera la version en cours | [v1.14/spec.md](v1.14/spec.md), § 11 |
| Comment on travaille | [WORKFLOW.md](WORKFLOW.md) |
| Ce qui reste à essayer à la main | [MANUAL-TESTS.md](MANUAL-TESTS.md) |
| Ce qui est fini | [HISTORY.md](HISTORY.md), et `plan.md` du dossier de chaque version |

## Reprise — état au 29/12/2026

- **Publiée** : `0.14.0-beta.2`, tag sur `16d861f8`. Dernier passage complet sur `415a609e` : 6 584 tests réussis, 0 échec, 5 ignorés, CI verte. [Plan et état de la version](v1.14/plan.md).
- **En cours** : `0.14.0-beta.3`, préparée, aucune tâche commencée.
- **Prochaine étape** : 140.

## `0.14.0-beta.3` — refus de YouTube et retours d'essais

[Spec, § 11](v1.14/spec.md), qui fait foi ; F351, F354, F526 et F565 à F567 de [requirements.md](v1.14/requirements.md) ; [choix techniques](v1.14/decisions.md#v114--choix-techniques-de-la-0140-beta3-29122026) ; choix X146 à X153 et X155 à valider, sans bloquer le code. F531, F533 et F548 restent exigées avec leurs tests.

**Consigne de Bastien (24/12/2026)** : prototype du lecteur d'abord ; un cas fonctionnel non prévu se tranche au plus logique, se note dans `docs/v1.14/decisions.md` et se signale à la fin ; un problème technique critique arrête la tâche et se demande. **Rester simple** : le but est de regarder une vidéo ensemble ; entre deux façons de faire, prendre la plus simple.

**Arrêt prévu** : le tag `v0.14.0-beta.3` attend l'accord de Bastien.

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

**Niveaux** ([définitions](WORKFLOW.md#boucle-de-travail)) : T246 et T247 sensibles ; T248 et T249 normales, l'orchestrateur relit en plus l'`unsafe` de T249 ; T250 simple ; T251, dev senior. T249 passe par une PR brouillon, pour la CI Windows.

**Fichiers proches de 400 lignes**, à découper avant d'y ajouter : `music/ytdlp/mod.rs`, `icons.rs`, `platform/tray/windows/window.rs`, les deux `tests/desktop.rs` de `client-core`. Les autres : [relevé](v1.14/plan.md#ordre-des-tâches).

### Tâches

Causes, choix et valeurs : [decisions.md](v1.14/decisions.md#v114--choix-techniques-de-la-0140-beta3-29122026). Protocole, serveur et base ne changent pas. Les essais Tnnn.k sont à la main et ne bloquent rien.

- [ ] **T246** — Programme de musique : journal des refus (F565, #29). Normale. Une table unique : pour chacun des sept signes de `reason.rs`, le texte cherché et la phrase à écrire ; la phrase va jusqu'à la barrière, qui l'écrit une fois par attente. Message à part pour une attente relue au démarrage. Conseil quand le refus continue, en règle pure, qui nomme la section du guide « Quand YouTube refuse ». Durées de F564 inchangées. *Tests* : ceux de F565, avec horloge injectée ; le programme entier démarré avec un fichier d'attente en cours, puis finie ; attente finie avant le démarrage, réponse, puis refus : pas de conseil. *Fichiers* : `ytdlp/gate.rs`, `gate/rule.rs`, `reason.rs`, `answer.rs`, `health.rs`, `mod.rs` (379 lignes : à découper avant d'ajouter), `sound.rs`. *Essais* : T246.1, redémarrer pendant une attente : le journal dit « before the restart » et le temps restant ; T246.2, au premier vrai refus, noter la phrase écrite, et si le conseil vient quand le refus continue.
- [ ] **T247** — Client : niveau de la musique (F526). Sensible : change le volume entendu. Constante 0,05 dans `heard_level`, pas dans `ListenVolume` ; préférence renommée `music_volume` ; fréquence de la sortie dans le journal du client. *Tests* : ceux de F526 ; marges relatives au niveau attendu dans les tests existants (`audio/music/tests.rs`, `audio/worker/tests/music.rs`, `audio/worker/tests/duck/music.rs`, `app/runtime/tests/music.rs`), où un silence passerait sinon ; baisse prioritaire toujours appliquée une fois ; ancien fichier de réglages : 50 %. *Fichiers* : `audio/music/volume.rs`, `audio/cpal_device.rs`, `app/audio_prefs.rs`, `model/voice.rs`, `model/settings/sliders.rs` et leurs tests. *Essais* : T247.1, à deux, voix normale, musique à 50 % : on la comprend, sinon Bastien fixe un maximum plus bas ; à 100 %, elle peut être couverte (X154) ; puis une voix faible, à noter ; T247.2, un morceau fort et un enregistré doucement, sous Windows et macOS, deux casques ; T247.3, à 100 %, plus de grésillement ; sinon, noter la fréquence écrite dans le journal.
- [ ] **T248** — Client : lignes des files (F567). Normale. Dans l'ordre : largeur de la ligne ; croix à la place de « Retirer » ; pictogrammes retirés des lignes et du titre de la vidéo en cours (`heading` de `playback.rs`), pas de la carte du bot ; bulle selon X155 ; titre qui défile. Les trois premiers points sont livrés même si le dernier demande son repli. Glisser une ligne marche comme avant. *Tests* : règle pure du défilement (débordement, pauses, sortie de la souris, glisser, moins d'animations changé en cours, élément retiré) ; position du bouton avec le vrai moteur de mise en page, titre court et titre le plus long. Si gpui ne peut pas être dessiné dans un test, un test sur le code de la ligne, et le dire. *Mesure*, machine libre, sinon essai T248.4 : dessin pendant le défilement, 16 ms au plus au p95. *Fichiers* : `views/queue.rs`, `views/queue/`, `views/playback.rs`, `views/widgets/`, un module dans `client-core/app` ; `icons.rs` est à 397 lignes. *Essais* : T248.1, titres court et très long, panneau étroit, français et anglais, les deux files : croix visible, elle retire ; T248.2, titre long au survol, molette sous la souris immobile, titre arabe, émojis ; T248.3, glisser une ligne au titre long, puis avec « moins d'animations » : bulle, pas de défilement ; T248.4, client fluide pendant un défilement, avec une vidéo regardée.
- [ ] **T249** — Client : icône près de l'horloge (F351, F354). Normale, PR brouillon pour la CI Windows. `TrayVoice::of` teste d'abord « hors vocal » ; quatre cercles ; hors vocal, icône de l'exe sous Windows, logo dessiné en pixels et d'une couleur sous macOS (géométrie de `client/assets/logo`), qui sert aussi de repli sous Windows ; image refaite à la bonne taille quand l'échelle de Windows change ; `TrayLook::dot`, l'onde, la barre et les symboles de macOS retirés. La pastille du Dock et de la barre des tâches ne change pas. Dessin de l'icône et de la pastille dans deux fichiers. Chaque icône Windows remplacée est libérée. *Tests* : ceux de F351 et F354 ; aucun appel au système si l'état ne change pas. *Fichiers* : `client-core/desktop/tray.rs`, `badge.rs`, `model/desktop.rs`, `platform/tray/`, `platform/Cargo.toml`, tests `desktop.rs` (394 lignes chacun). *Essais* : T249.1, Windows, les cinq images à 100, 125, 150 et 200 %, barres claire et sombre ; T249.2, la même chose sous macOS ; T249.3, couper micro et son hors vocal, puis entrer : l'icône change en moins d'une seconde ; T249.4, relancer l'Explorateur : l'icône revient ; T249.5, un message non lu : pastille seulement.
- [ ] **T250** — Guide d'installation (F566). Simple, documentation. Section « Quand YouTube refuse » de [MUSIC.md](MUSIC.md) complétée, et trois phrases devenues fausses corrigées : « Ne le faites que dans ce cas », « installez le programme sur une autre connexion », et « Rien » dans le tableau du journal ; même correction dans le commentaire de `docker-compose.yml`. Le tableau du journal gagne `YouTube refused this machine before the restart` (#29). Contenu :
  - lignes exactes dans trois cas : à côté du serveur, avec le dépôt, sur une autre machine (adresse inchangée) ; adresse selon le port publié ; pas de `networks:` ni de `ports:` avec `network_mode: host` ;
  - Portainer : Stacks › la pile › Editor › « Update the stack » ; une pile venue de Git se change dans Git ;
  - vérifier : `accepted by the server`, puis plusieurs morceaux différents sans nouveau refus ; un seul morceau qui passe ne prouve rien ;
  - effacer une attente, une fois le réseau changé : `docker compose exec music rm /data/youtube-refused`, puis `docker compose restart music` ; avec le dépôt, `--profile music` après `docker compose` dans toutes les commandes, `up -d` compris, sinon le service est ignoré ; dans Portainer, console `/bin/ash`, puis Restart. « No such file » : pas d'attente. Dire d'abord qu'attendre 30 minutes au plus suffit ;
  - isolement réduit, retour en arrière, et ce réseau n'empêche pas tout refus.

  *Contrôle* : `docker compose config` sur chaque exemple ; les messages cités existent dans le code. *Essais*, sur le NAS : T250.1, suivre le guide avec Compose ; T250.2, avec Portainer ; T250.3, effacer une attente ; T250.4, revenir au réseau Docker.
- [ ] **T251** — Recette et version `0.14.0-beta.3`. Normale. Traçabilité de F351, F354, F526 et F565 à F567 ; F564, F527, F562 et la pastille inchangées ; essais T246 à T250 rangés ; versions dans `Cargo.toml` et MUSIC.md. Issue #29 à fermer après la publication. Le tag attend l'accord de Bastien.

## En attente

**Défauts connus**

- Après environ 90 arrivées dans un canal vocal, ceux qui y sont restés n'entendent plus les nouveaux venus ([historique](v1.14/history.md)). À placer par Bastien.
- La liste d'`unsafe` permis dans `CLAUDE.md` ne cite ni la veille (T187) ni la barre de titre des fenêtres (T191).

**Reste à Bastien** : les essais à la main et les choix à valider ([MANUAL-TESTS.md](MANUAL-TESTS.md)). Liste plus ancienne, non retriée : [V1.10](v1.10/history.md#état-gardé-dans-le-plan-jusquau-29122026).

## Architecture

Workspace Cargo, un crate par responsabilité :

| Crate | Rôle |
| --- | --- |
| `crates/protocol` | Messages WebSocket (serde, JSON), types partagés, constantes. Aucune E/S. |
| `crates/server` | Binaire `disvoice-server` : config TOML, SQLite, WebSocket TLS, auth, canaux, chat, modération, relais vocal str0m. |
| `crates/client-core` | Bibliothèque sans interface : identité, connexion multi-serveurs, reconnexion, chat, transport vocal (str0m côté client), chaîne audio. |
| `crates/theme` | À partir de la V1.13 : format des thèmes et leur vérification, communs au client et au serveur. Aucune E/S. |
| `crates/music` | À partir de la V1.14 : binaire `disvoice-music`, programme de musique facultatif. Dépend de `protocol`, pas de `server`. |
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

Architecture de la musique et des vidéos : [v1.14/plan.md](v1.14/plan.md#architecture-v114).

## Versions

Choix fonctionnels arrêtés avec Bastien le 24/12/2026, dans cet ordre : [V1.12](v1.12/spec.md) (partage d'écran, mosaïque, webcam ; faite, T164 à T187), [V1.13](v1.13/spec.md) (thèmes ; faite, T188 à T201), [V1.14](v1.14/spec.md) (musique et vidéos YouTube ; découpée ci-dessous, T202 à T251). La V1.11 n'existe pas : « Rôles et salons » est repoussée en V1.15.
