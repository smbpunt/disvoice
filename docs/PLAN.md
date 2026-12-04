# Disvoice — Plan d'implémentation

La spec est dans [SPEC.md](SPEC.md). Ce fichier ne contient que le travail en cours : l'architecture, l'état de reprise et les tâches qui restent. Une tâche vérifiée et commitée est cochée, puis déplacée dans l'historique.

| Fichier | Contenu |
| --- | --- |
| [HISTORIQUE.md](HISTORIQUE.md) | Tâches terminées (V1, V1.1, V1.2), avec l'architecture de la V1.1 |
| [DECISIONS.md](DECISIONS.md) | Décisions prises en cours de route et mesures des prototypes |
| [ESSAIS.md](ESSAIS.md) | Tout ce que Bastien doit essayer à la main, avec les commandes et les chiffres à relever |
| [RECETTE.md](RECETTE.md) | Recettes V1 et V1.1, et ce qui ne se vérifie pas automatiquement |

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

## V1.2

Exigences F99 à F129 de [SPEC.md](SPEC.md), F01, F20 et F23 modifiées. Choix fonctionnels : `SPEC-V1.2.md`. Changements de protocole prévus : section « V1.2 » de [PROTOCOL.md](PROTOCOL.md).

Les choix techniques viennent de deux études indépendantes (un agent Fable, un agent Opus, même consigne, le 29/11/2026), réconciliées par le chef d'orchestre. Ce qu'aucune ne garantit sans essai est un prototype (T18 à T22), avec un critère chiffré et un repli.

### Reprise — état au 04/12/2026

Le travail est en pause à la demande de Bastien. **Commencer par vérifier T26, puis relire et vérifier T27.**

| Tâche | État | Où |
| --- | --- | --- |
| T19, T22, T23, T24, T25 | cochées | `main`, détail dans [HISTORIQUE.md](HISTORIQUE.md) |
| T26 | implémentée, relue par un agent indépendant, corrigée ; **pas vérifiée par le chef d'orchestre**, les corrections ne sont pas relues | branche `v1.2/t26` (poussée, commit `bd5ffc9`, partie de `9249b40`, avant T25), worktree `.claude/worktrees/t26` |
| T27 | implémentée par l'agent, **ni relue ni vérifiée** | branche `v1.2/t27` (poussée, partie de `c9d2365`), worktree `.claude/worktrees/t27` |
| T21 | relu, corrigé, compilé et lancé (`--help`) par la CI ; **mesures à faire par Bastien** | `proto/v1.2` (poussée), consignes dans [ESSAIS.md](ESSAIS.md) |
| T18 | macOS mesuré ; mesure Windows à faire par Bastien | `proto/v1.2`, consignes dans [ESSAIS.md](ESSAIS.md) |
| T20 | mesuré sans geste humain ; 5 essais à la main à faire par Bastien | `proto/v1.2`, consignes dans [ESSAIS.md](ESSAIS.md) |
| T28 à T33 | pas commencées (T33 ajoutée le 04/12/2026 : réduction de bruit « Avancée ») | — |

Ordre de reprise :

1. **T26** : vérification par le chef d'orchestre (diff, fmt, clippy, tests, `main` fusionnée dans la branche), décisions notées, coche, fusion dans `main`, push, et lecture du résultat de la CI (jobs `linux` et `platform-windows`, jamais lancés).
2. **T27** : relecture indépendante du diff (sans le rapport ci-dessous), corrections, vérification, coche, fusion (après T26 : `Cargo.toml`, `Cargo.lock`, `ci.yml` et `client-core/src/lib.rs` se croisent ; T26 a déplacé `audio/input.rs` en `src/input.rs`), CI (`client-core-windows`, jamais lancé).
3. **T28**, puis **T29** et **T30** (deux agents), **T31**, **T33**, **T32**.
4. À refaire sur une machine au repos : le test de charge de T25 avec `--screen` (une passe sur quatre a dépassé 5 ms, voir « V1.2 — en cours de route » de [DECISIONS.md](DECISIONS.md)).

**Règle levée par Bastien le 29/11/2026** : une tâche peut démarrer sans attendre les mesures à la main du prototype dont elle dépend. On construit sur le choix principal ; Bastien fait tous les essais à la main (Windows T18 et T21, Mac T20, recette) en une seule séance à la fin. Les prototypes T18, T20 et T21 restent non cochés jusqu'à ses mesures, et rien de ce qui se vérifie à la main n'est déclaré vérifié. Si un essai échoue alors, le repli du tableau s'applique à la tâche concernée.

**T26, rapport de l'agent (non vérifié)** :

- fmt, clippy et tests annoncés verts sous macOS ; deux tests chronométrés (`software_delay_of_the_voice_chain_stays_under_80_ms`, `eight_clients_on_two_channels_pass_the_load_test`) ont échoué une fois chacun sous charge, puis passé seuls. Code Windows : typé et passé à clippy depuis macOS avec un compilateur C factice ; rien n'est lié ni lancé, ses tests n'ont jamais tourné.
- Décisions à noter à la coche : le lien passe par des fonctions libres choisies par `#[cfg]`, sans trait (F129 : pas de trait sans faux utile) ; `audio/input.rs` déplacé en `client-core/src/input.rs` pour que `platform` se compile sans la chaîne audio, `KeyState::is_down()` public ; un lien cliqué est ignoré avec une notice si une fenêtre bloquante est ouverte ou si un ajout est déjà saisi ; un lien (cliqué ou collé) vers un serveur listé l'ouvre, ou affiche l'alerte si l'empreinte diffère, et l'empreinte connue passe toujours avant celle du lien ; adresse affichée raccourcie par le début au-delà de 60 caractères ; relâchement garanti par une relecture de l'état réel toutes les 250 ms (et de l'autorisation sous macOS) ; Windows : Raw Input inscrit seulement pendant l'écoute, modificateurs suivis côté par côté, instance unique par dossier de données, canal nommé réservé à l'utilisateur (2048 octets, lecture bornée à 2 s), accès refusé au mutex = « déjà lancé », registre réécrit seulement s'il change ; macOS : une touche caractère est apprise par son code au premier appui.
- Fichiers hors liste : `client-core/src/input.rs`, `app/view/modal_types.rs`, `app/model/tests/invite.rs`, `tests/common/mod.rs`, `tests/invite.rs`, `platform/src/input/{keymap.rs, macos/*, windows/*}`, `platform/src/url/windows/registry.rs`, `.github/workflows/ci.yml` (job `platform-windows`).
- Essais à la main de T26 : dans [ESSAIS.md](ESSAIS.md), à reporter dans la recette (T32).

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

Les prototypes sont du code jetable, dans des `examples/` sur une branche `proto/v1.2` qui n'est pas fusionnée. Seules leurs mesures entrent dans [DECISIONS.md](DECISIONS.md). Les mesures Windows sont faites par Bastien sur sa machine.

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
  - **Reste à faire par Bastien** : les mesures et essais à la main, décrits dans [ESSAIS.md](ESSAIS.md), section T18.

### Étape 14 — Prototypes macOS et DeepFilterNet (2 agents)

- [ ] **T20** — Prototype macOS : capture, son, encodeur, touche, lien.
  - **Fichiers** : squelette de `crates/platform` et ses `examples/macos_*.rs`, jetables.
  - **Contenu** : `SCContentSharingPicker`, ScreenCaptureKit en NV12 avec curseur, VideoToolbox en encodage et décodage sans images B, son d'un écran et d'une fenêtre avec exclusion du processus, `CGEventTap` en écoute seule (touches et boutons de souris), `CFBundleURLTypes` et `on_open_urls` dans un bundle signé ad hoc.
  - **Sortie** : mesures de T20, versions exactes des crates à épingler (`screencapturekit`, liaisons VideoToolbox), autorisations demandées par macOS et leur tenue après une seconde version.
  - **Refusé si** : le son d'une fenêtre n'est pas vérifié avec une autre application qui joue du son en même temps ; l'essai de la touche n'est pas fait dans un jeu en plein écran.
  - **Dépend de** : T18 (affichage par `surface`).
  - **Reste à faire par Bastien** : les mesures et essais à la main, décrits dans [ESSAIS.md](ESSAIS.md), section T20.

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
  - **Reste à faire par Bastien** : les mesures et essais à la main, décrits dans [ESSAIS.md](ESSAIS.md), section T21.

### Étape 17 — Relais d'écran, touche et lien (2 agents)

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

- [ ] **T32** — Sur le modèle de T17 (après T33) : passe de bout en bout sur F99 à F129 et F01, F20, F23 ; table de traçabilité exigence → test dans une section « Recette V1.2 » de [RECETTE.md](RECETTE.md) ; chaque message du protocole a un test d'intégration ; non-régression des mesures V1.1 ; mesures nouvelles (critères de T18 à T22 refaits sur le produit, mémoire du client en partage, charge du serveur avec vidéo) ; essais à la main de [ESSAIS.md](ESSAIS.md) et de [RECETTE.md](RECETTE.md), avec Bastien pour Windows ; mise à jour de `README.md` (versions de système, débit sortant du serveur, autorisations macOS) et de `docs/PROTOCOL.md` (état d'implémentation).

## Boucle de travail

Le chef d'orchestre (session principale) ne code pas les tâches lui-même :

1. Il lance un agent Opus par tâche (deux en parallèle quand l'étape le prévoit), avec la tâche, les exigences F concernées et les fichiers autorisés.
2. L'agent implémente, fait passer `cargo fmt`, `cargo clippy` et `cargo test`, lance le skill `code-review` sur ses changements (depuis `HEAD`), corrige ce qu'il juge fondé, puis rend la main avec un rapport : ce qui est fait, ce qui ne l'est pas, les remarques de revue écartées et pourquoi. Il ne commite pas.
3. Le chef d'orchestre vérifie : relit le diff, relance build, lint et tests lui-même, compare aux exigences F. Si c'est insuffisant, il renvoie l'agent corriger.
4. Il coche la tâche, la déplace dans [HISTORIQUE.md](HISTORIQUE.md), note les décisions dans [DECISIONS.md](DECISIONS.md) et les essais à la main dans [ESSAIS.md](ESSAIS.md), commite, pousse sur `main`, puis lance la tâche suivante.
