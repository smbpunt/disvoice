# Disvoice — Performances et taille

Audit du 25/12/2026 sur le commit `618abb3d` (version `0.13.0-beta.1`), et suivi des corrections. Huit agents Opus ont analysé chacun une zone ; trois vérificateurs (Fable, Opus, Sonnet) ont relu chaque point dans le code. Sur 54 points, aucun n'est faux et 39 sont confirmés sans réserve par les trois. Leurs corrections sont déjà intégrées ici.

| Section | Contenu | Points |
| --- | --- | --- |
| [1. D'abord](#1-dabord) | Gain net, peu d'effort | 19 |
| [2. Ensuite](#2-ensuite) | Gain plus petit, effort ou risque plus grand | 11 |
| [3. En attente d'une mesure](#3-en-attente-dune-mesure) | À ne pas commencer sans chiffres | 5 |
| [4. Écartés](#4-écartés) | Ne valent pas la peine | 19 |

**Lire les chiffres**

- **Mesuré** : relevé sur un banc d'essai, Mac M3 Pro, machine partagée. Les comptages sont sûrs, les durées sont à prendre à 20 ou 30 % près.
- **Simulé** : programme qui rejoue la logique du code, sans vrai matériel.
- **Estimé** : calculé à partir du code ou d'une autre mesure.
- Rien n'a été mesuré sous Windows, sur x86_64, sur une vraie carte réseau, ni dans le client réel à l'écran.
- « % d'un cœur » : part d'un seul cœur du processeur. **Effort** : S (moins de 50 lignes), M, L.

Les bancs et prototypes sont dans `/private/tmp/disvoice-perf-audit/` tant que ce dossier temporaire existe.

## Suivi

Travail sur la branche `smbpunt/perf`, livré par une PR vers `main`. Ce fichier remplace `PLAN.md` pour ce travail : un point fini est coché ici, avec le gain relevé ou « non mesuré ».

| Étape | Lot A — serveur et publication | Lot B — audio et vidéo | Lot C — client |
| --- | --- | --- | --- |
| 1 (section 1) | R1, D1, D3, S1 et S2, T1 et T5, T2 | V1, V2 et V4, V3, A1, A2 | M1, M3, I3, D4, D2 |
| 2 (section 2) | S4, T4, R4 | T3, puis A5, A4, A3, V7 | M2, I1, M6 |

**État** (26/12/2026) : terminé, 29 points livrés sur 30. R4 n'est pas livré, après deux essais : l'estimation de débit change, et sa fiche l'interdit.

**Niveaux** (ceux de la « Boucle de travail » de [PLAN.md](PLAN.md)) : R1, D1, D3, S1, S2, S4, R4, A1 à A5 et T3 sont **sensibles** (serveur, base ou audio temps réel). Les autres sont **normaux**.

**Croisements connus**

- `Cargo.toml` et `Cargo.lock` : T1 et T5 à l'étape 1 ; R4 et T4 (lot A), T3 et A4 (lot B) à l'étape 2. Le lot A fusionne en premier.
- `release.yml` et `bundle-macos.sh` : lot A seul.
- `audio/denoise/deepfilter.rs` : T4 (lot A) à l'étape 2 ; le lot B n'y touche pas.
- **Fichiers proches de 400 lignes**, à découper avant d'y ajouter : `client/src/root.rs`, `servers/link/online.rs`, `model/transfers/pictures.rs`, `server/src/net/handshake.rs`, `audio/worker.rs`, `client/src/chat_list.rs`.

**Règles propres à ce travail**

- Aucun point des sections 1 et 2 ne demande de migration ni de nouveau message de protocole.
- Un point est fini quand un test protège le comportement et que le gain est relevé si un banc le permet. Sinon, écrire « non mesuré ».
- Une autre session travaille sur `main` (V1.13 puis V1.14) : ne pas pousser sur `main`, ne pas modifier `PLAN.md` ni les dossiers `docs/v1.13/` et `docs/v1.14/`.
- La publication (T1, T2, T4) se vérifie par un lancement manuel de `release.yml` sur la branche : tout est compilé, rien n'est publié.
- Chaque worktree de dev peut prendre 30 à 70 Go. Sous 100 Go libres, ne pas en ouvrir un de plus.

---

## 1. D'abord

### Lot A — serveur et publication

- [x] **R1 — Réutiliser les pistes de voix** (M). C'est un défaut, pas seulement un coût.
  - **Où** : `crates/server/src/voice/tracks.rs:45` (`open`), `:62` (`stop`), `:91` (`stop_track`) ; `voice/sdp.rs:180` ; `voice/relay/seats.rs:187-191`, `:234` ; `voice/peer.rs:143` ; limite `crates/protocol/src/constants.rs:59`.
  - **Constat** : chaque arrivée ajoute une ligne au SDP de chaque autre membre, et str0m ne recycle pas une ligne arrêtée. À 48 Kio, l'offre n'est plus envoyée (« SDP offer not sent »). Mesuré avec le vrai serveur : A reste, B entre et sort ; après 60 visites, A n'entend plus rien des 10 suivantes. La limite compte aussi les membres présents : à environ 950 caractères par membre, un canal de 50 est déjà presque au plafond.
  - **À faire** : au départ d'un membre, garder la piste négociée dans un état libre au lieu de l'arrêter. À l'arrivée suivante, prendre une piste libre et n'envoyer que `voice_track`, sans offre. Ouvrir les pistes manquantes par groupes de 8.
  - **Protocole** : rien à changer. `docs/PROTOCOL.md:668` prévoit la réutilisation d'un `mid`, et le client suit le dernier `voice_track` (`client-core/src/voice/transport.rs:140`, `:223`). L'étiquette `user-<id>` du SDP garde l'ancien nom : personne ne doit s'y fier.
  - **Attention** : un paquet peut arriver avant son `voice_track` et être attribué un instant à l'ancien occupant.
  - **Tests** : 100 allées et venues avec un vrai serveur, puis la voix est entendue ; aucune trame mal attribuée ; aucune offre au remplacement d'un membre.
  - **Fait** : après 60 comme après 100 visites, une seule offre de 8,5 Ko au lieu de 119 et 120 offres (3 Mo), et la voix du suivant est entendue, ce qui n'était plus le cas (mesuré, vrai serveur en local). Avec 48 autres membres, 6 offres au lieu de 48. Le plafond de 48 Kio par offre reste, vers 50 membres présents.
- [x] **D1 — Limiter les vérifications de mot de passe simultanées** (S).
  - **Où** : `crates/server/src/net/handshake.rs:341-357`, appelé ligne 185 ; `auth/password.rs:46`, `:64`.
  - **Constat** : 19 Mio par calcul Argon2, sans limite. 100 connexions ensemble : 1,6 à 1,9 Gio (mesuré). Cas réel : tout le monde revient après un redémarrage, sur un serveur avec mot de passe.
  - **À faire** : un `tokio::sync::Semaphore` de 4 places dans le contexte du serveur. La place doit suivre le calcul dans le `spawn_blocking`, sinon un client qui se déconnecte la libère alors que le calcul continue. Ne pas changer les paramètres d'Argon2.
  - **Gain** : pic de 79 Mio (mesuré).
  - **Attention** : le délai de connexion du client est de 15 s ; la file doit rester bien en dessous.
  - **Fait** : pic de 1 888-1 927 à 90 Mio pour 100 connexions ensemble avec mot de passe ; le dernier client entre en 420 à 525 ms au lieu de 307 à 325 (mesuré). Un client parti pendant l'attente ne coûte plus de calcul.
- [x] **D3 — Réduire le tampon de lecture WebSocket** (S).
  - **Où** : `crates/server/src/net/transport.rs:26-30` ; `crates/client-core/src/connection.rs:230-232`.
  - **À faire** : `.read_buffer_size(8 * 1024)` des deux côtés, au lieu des 128 Kio par défaut. Les gros messages passent toujours, en plusieurs lectures.
  - **Gain** : 11,8 Mio pour 100 sessions (mesuré).
  - **Fait** : 100 sessions sans mot de passe : 25,6 à 13,5 Mio côté serveur (mesuré). Côté client : non mesuré.
- [x] **S1 — Ne plus recompiler les requêtes SQLite à chaque appel** (S).
  - **Où** : `crates/server/src/storage/sqlite/mod.rs:53-65` ; appels sans cache dans `chat.rs:194, 214, 234, 246`, `chat/read_state.rs:17, 33, 56`, `preview_settings.rs:25`, `mentions.rs` et l'écriture de l'index de recherche.
  - **Constat** : 500 recompilations sur 500 exécutions, même pour des requêtes en cache (mesuré, reproduit par deux vérificateurs). rusqlite efface les valeurs en rendant une requête au cache, ce qui la périme. Le cache ne garde que 16 requêtes. L'option STAT4 n'y est pour rien.
  - **À faire**, les trois ensemble : `set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_QPSG, true)`, `set_prepared_statement_cache_capacity(128)`, et `prepare_cached` aux endroits cités.
  - **Gain** (mesuré) : lire un message de 66 à 4 µs, envoyer de 211 à environ 100 µs.
  - **Attention** : comparer les plans avant et après, surtout la liste des conversations privées.
  - **Fait** : lire un message de 80 à 18 µs, envoyer de 170 à 93 µs, page d'historique de 440 à 130 µs (mesuré, 500 000 messages). Aucun plan différent sur les 209 requêtes comparées.
- [x] **S2 — « Marquer comme lu » sans relire le message** (S, avec S1).
  - **Où** : `crates/server/src/chat/store.rs:338-359` (`require_readable`) ; `chat/place.rs:116-139`.
  - **Constat** : la requête la plus fréquente du chat, une par message et par lecteur, lit tout le message pour son seul canal.
  - **À faire** : une lecture qui ne rend que `channel_id`. Garder `NotFound` pour un message d'un autre canal ou d'avant l'arrivée du membre.
  - **Gain** : de 84 à 6 µs avec S1 (mesuré).
  - **Fait** : marquer comme lu de 84 à 10 µs, avec S1 (mesuré).
- [x] **T1 — Profil de publication du client** (S).
  - **Où** : `Cargo.toml` (aucun profil), `.github/workflows/release.yml:244`, `:354`, `scripts/bundle-macos.sh:47-48`.
  - **Constat** : le client est publié sans LTO et avec ses symboles. Seules les images Docker sont optimisées.
  - **À faire** : un profil `dist` qui hérite de `release`, avec `lto = "fat"`, `codegen-units = 1` et sans symboles dans le binaire livré ; `--profile dist` dans la publication et le script. Les chemins passent à `target/dist/`. Garder le binaire avec symboles en artefact de CI, pour lire les rapports de plantage.
  - **Gain** (mesuré, arm64) : binaire de 68,6 à 44,8 Mo, `.dmg` de 31,0 à 26,5 Mo. Windows : environ 16 % (estimé).
  - **Attention** : l'édition de liens prend 5,1 Gio. Si la CI manque de mémoire ou approche ses 60 minutes, passer à `lto = "thin"` (48,2 Mo).
  - **Fait** : sur Mac arm64, binaire de 68,6 à 44,5 Mo et `.dmg` de 31,0 à 26,5 Mo (mesuré). Les symboles restent dans les artefacts de la CI, 90 jours.
- [x] **T5 — `tract` compilé pour la taille** (S, dans le profil de T1).
  - **À faire** : `opt-level = "s"` sur `tract-core`, `-data`, `-onnx`, `-hir`, `-nnef`, `-pulse`, `-onnx-opl` et `-pulse-opl`. Pas `tract-linalg`, qui contient les calculs.
  - **Gain** (mesuré, après T1) : 44,8 à 41,2 Mo installés. Un bloc audio de 10 ms coûte 3 à 5 % de plus, soit 0,16 ms.
  - **Fait** : binaire de 44,5 à 41,2 Mo, `.dmg` à 24,7 Mo (mesuré, après T1). 5 à 6 % d'instructions de plus par bloc audio, sortie identique au bit près.
- [x] **T2 — `.dmg` au format ULMO** (S).
  - **Où** : `scripts/bundle-macos.sh:100`, remplacer `-format UDZO` par `-format ULMO`.
  - **Gain** (mesuré deux fois) : 31 à 23 Mo seul, 19,3 Mo avec T1 et T5. Demande macOS 10.15, le client exige déjà 11.0.
  - **Fait** : `.dmg` arm64 de 24,7 à 19,2 Mo après T1 et T5 ; l'universel publié en 0.13.0-beta.1 passerait de 64,1 à 44,2 Mo avec ce seul format (mesuré). L'universel produit par `release.yml` avec T1, T5 et T2 fait 40,7 Mo (mesuré).

### Lot B — audio et vidéo

- [x] **V1 — Gamme de couleurs du décodeur Mac** (S).
  - **Où** : `crates/platform/src/share/macos/decoder.rs:219` ; coût payé dans `surface.rs:112-114` et `nv12.rs:126`.
  - **Constat** : le décodeur choisit la gamme limitée pour une vidéo venue de Windows, puis chaque image est convertie octet par octet.
  - **À faire** : ne demander que `FORMAT_FULL_RANGE` et corriger le commentaire. Garder la conversion, encore utile aux caméras.
  - **Gain** (mesuré) : 10,3 à 3,8 % d'un cœur en 1080p60, 16,5 à 5,2 % en 1440p60.
  - **Attention** : écart de couleur de 2 à 4 sur 255 au plus.
  - **Fait** : fait autrement, voir la section 9. En réception 1080p60, 12,8 à 6,1 millions d'instructions par image ; en 1440p60, 22,2 à 10,3 (mesuré). Aucun écart de couleur. Part d'un cœur non mesurée, machine trop chargée.
- [x] **V2 — Réduction d'image par deux** (S).
  - **Où** : `crates/client-core/src/media/sender/reduce.rs:75`, `:110`.
  - **À faire** : quand la taille est exactement divisée par deux, moyenne de quatre pixels `(a + b + c + d + 2) >> 2`, deux lignes à la fois ; sinon le code actuel. Arrondir la taille de capture à un multiple de 4 (`output_size`, `platform/src/share/macos/capture.rs:116` et l'équivalent Windows) pour en faire profiter les écrans de MacBook.
  - **Gain** (mesuré, encodage compris) : 4,0 à 0,9 % d'un cœur en 1080p, 1,9 à 0,7 % pour une webcam 720p.
  - **Test** : résultat identique octet pour octet entre les deux chemins.
  - **Fait** : réduction seule, à 15 images par seconde : 1,55 à 0,08 % d'un cœur en 1080p, 0,68 à 0,04 % en 720p (mesuré).
- [x] **V4 — Couleurs des caméras BT.601** (S, avec V2).
  - **Où** : `crates/platform/src/camera/matrix.rs:33-50`.
  - **À faire** : calculer une ligne de décalages, puis l'ajouter aux deux lignes de luminosité, dans un tampon neuf.
  - **Gain** (mesuré) : 5,6 à 1,2 % d'un cœur en 720p30, pour ces caméras seulement. Résultat identique exigé.
  - **Fait** : 2,6 à 0,47 % d'un cœur en 720p30 (mesuré), résultat identique.
- [x] **V3 — Conversion des couleurs sous Windows** (S).
  - **Où** : `crates/client-core/src/media/bgra.rs:45-79`, appelé par `crates/client/src/views/video.rs:249-251`.
  - **À faire** : calcul sur 16 bits, ligne par ligne, couleur calculée une fois pour deux lignes. **Pas** de réglage `x86-64-v2` : il exclut de vieux PC, c'est à Bastien de le décider.
  - **Gain** (estimé d'après un comptage d'instructions) : 21 à 12 % d'un cœur en 1080p60.
  - **Attention** : écart de 3 sur 255 au plus, donc une tolérance bornée dans les tests de `bgra.rs`.
  - **Fait** : non mesuré sous Windows. Instructions comptées dans le code compilé pour Windows : 18,75 à environ 5,5 par pixel. Écart de 3 sur 255 au plus.
- [x] **A1 — Avance du haut-parleur sous Windows** (S).
  - **Où** : `crates/client-core/src/audio/device.rs:100-101` (`fetch_max`), `:134-136` ; `audio/worker/paths.rs:124-126`.
  - **Constat** : l'avance garde pour toujours le plus gros appel vu. Sous Windows, le premier appel demande tout le tampon (environ 1 056 échantillons, estimé), les suivants 480. Lié à la limite « jusqu'à 200 ms de retard » de `docs/v1.12/decisions.md:220`.
  - **À faire** : un maximum glissant dans `PlaybackSource`. Monter tout de suite, redescendre au maximum de la dernière fenêtre de 1 à 2 s, ignorer le premier appel. Ni verrou ni allocation. Écrire au journal la taille des deux premiers appels, hors du callback.
  - **Gain** (simulé) : 20 ms de latence en moins, et plus de retard permanent après un à-coup.
  - **Tests** : `device.rs` (`period()`), `a_speaker_call_longer_than_its_buffer_does_not_stop_the_voice`.
  - **Fait** : 20 ms de latence en moins, et 85 à 92 ms de moins après un à-coup de 100 ms, qui ne laisse plus de retard permanent (simulé avec le vrai code). Non mesuré sous Windows.
- [x] **A2 — Taille des tampons audio sur Mac** (S).
  - **Où** : `crates/client-core/src/audio/cpal_device.rs:43-44`, `:75-76` ; `audio/jitter.rs:133-136`.
  - **Constat** : macOS donne 512 échantillons (relevé sur ce Mac), qui tombent mal avec les trames de 960. Le tampon de gigue prend ce décalage pour un réseau irrégulier et ajoute de l'attente.
  - **À faire** : sous macOS, tampon fixe de 10 ms au micro et de 5 ms en sortie, **les deux ensemble**, avec repli sur le réglage du système si cpal refuse. Ne rien changer sous Windows.
  - **Gain** (simulé) : 13 à 17 ms de latence en moins. L'audit estime un Mac vers 100 ms avec les réglages par défaut, pour une cible de 80 ms dans [SPEC.md](SPEC.md).
  - **Attention** : garder la marge de sortie de 10 ms.
  - **Fait** : 13 à 18 ms de latence en moins entre deux Mac, et moins de trames masquées (simulé avec le vrai code). Sur ce Mac, la sortie passe bien de 512 à 240 échantillons par appel ; le micro n'a pas été ouvert.

### Lot C — client

- [x] **M1 — Compression des PNG envoyés** (S).
  - **Où** : `crates/client-core/src/files/encode.rs:71` ; `files/thumbnail.rs:105`.
  - **Constat** : `PngEncoder::new` compresse au plus faible. Le PNG dépasse souvent l'original, et la capture part alors en JPEG, avec perte.
  - **À faire** : `CompressionType::Default` aux deux endroits. Le filtre adaptatif est déjà celui par défaut.
  - **Gain** (mesuré sur trois images fabriquées) : 46, 19 et 14 % de moins. 9 à 32 ms de plus par envoi, hors du fil de l'interface.
  - **Fait** : 14 à 57 % de moins sur cinq images, 9 à 78 ms de plus par envoi hors du fil de l'interface (mesuré).
- [x] **M3 — Recherche des images du fil** (S).
  - **Où** : `crates/client-core/src/app/model/transfers/pictures.rs:61-70`, `:350`, `:372` ; `transfers/thread_gifs.rs:100`.
  - **À faire** : une table fichier vers message, construite une fois par passage, au lieu de parcourir tous les messages pour chaque image. Ne rien faire s'il n'y a aucune image.
  - **Gain** (mesuré sur prototype) : 0,57 à 0,015 ms par réveil avec 1 000 messages et 200 images.
  - **Fait** : 0,58 à 0,017 ms par passage avec 1 000 messages et 200 images (mesuré).
- [x] **I3 — Ne rien dessiner derrière la page des réglages** (S).
  - **Où** : `crates/client/src/root.rs:336-342` ; page opaque dans `views/settings.rs:44-55`.
  - **À faire** : ne pas construire `panels` quand la page des réglages est ouverte. Les autres fenêtres ont un voile transparent et gardent le dessin dessous.
  - **Gain** (mesuré) : 2,5 à 0,2 ms par dessin, 20 fois par seconde sur l'onglet Audio.
  - **Attention** : garder la liste des GIF proches, sinon ils sont jetés puis retéléchargés. Vérifier le focus (`root.rs:152`), la position du fil et l'opacité avec un thème importé.
  - **Fait** : dessin de la page Audio de 1,75 à 0,20 ms avec 2 membres, de 3,7 à 0,20 ms avec 100 (mesuré, sans écran). Non vérifié à l'écran.
- [x] **D4 — Voir une coupure réseau plus tôt** (S).
  - **Où** : `crates/client-core/src/servers/link/mod.rs:42-50` ; `link/online.rs:156`, `:164-174`.
  - **Constat** : ping toutes les 10 s, coupure jugée après 30 s de silence mais regardée seulement au ping, donc 30 à 40 s.
  - **À faire** : après chaque ping, armer un délai de 10 s ; si aucune trame n'arrive avant, la connexion est perdue. Toute trame reçue compte. La cadence du ping ne change pas.
  - **Gain** (estimé) : environ 20 s de moins.
  - **Attention** : reconnexions de trop sur un lien très lent. Test avec des réponses en retard mais présentes.
  - **Fait** : coupure vue 10 à 20 s après la dernière trame (temps simulé et vrai serveur). Ancien comportement non mesuré.
- [x] **D2 — Réutiliser les connexions pour les images** (M).
  - **Où** : `crates/client-core/src/files/transfer/http.rs:145-166`, `:252-285` ; `app/runtime/transfers.rs:33`, `:37`.
  - **Constat** : une connexion TCP et TLS neuve par photo, miniature ou GIF. Le serveur accepte déjà plusieurs requêtes par connexion et ferme après 10 s de silence (`docs/PROTOCOL.md:832`).
  - **À faire** : garder au plus 4 connexions de lecture par serveur (adresse et empreinte). Une connexion y revient quand sa réponse est lue en entier, et part après 8 s. Si une connexion gardée se révèle fermée, un seul nouvel essai sur une neuve. Un transfert annulé ou en échec jette la sienne ; les envois gardent la leur. Passer les photos de 2 à 4 à la fois.
  - **Gain** (mesuré, 50 photos à 40 ms d'aller-retour) : 3,4 s à 1,2 s, et 0,7 s à quatre de front.
  - **Tests** : `files/transfer/http_tests.rs`, `runtime/tests/photo_fetches.rs`, annulation, deux empreintes jamais mélangées.
  - **Fait** : 50 photos à 40 ms d'aller-retour : de 3,4 à 0,87 s, avec 3 connexions au lieu de 50 (mesuré). Trois photos de front et non quatre, voir la section 9.

---

## 2. Ensuite

### Lot A — serveur et publication

- [x] **S4 — Rétention** (S). Utile seulement si une durée de conservation est réglée.
  - **Où** : `crates/server/src/cleanup/plan.rs:127-145` ; `storage/sqlite/storage.rs:27-40`, `:100-108`.
  - **Constat** (mesuré, canal de 148 000 messages) : 48 ms par heure quand rien n'est à supprimer ; 1 406 transactions par heure si les fichiers expirent mais pas les messages.
  - **À faire** : `ORDER BY +m.id` pour passer par l'index des dates ; séparer messages expirés et messages dont seuls les fichiers expirent.
  - **Gain** (mesuré) : 48 ms à 17 µs ; 1 406 transactions à une seule.
  - **Attention** : la première purge d'un gros canal retrie à chaque page de 100. Tests : `cleanup/plan/tests.rs`, `storage_cleanup.rs`, `direct_retention.rs`.
  - **Fait** : rien à supprimer : de 33 à 0,05 ms par passage ; si seuls les fichiers expirent, de 1 794 transactions à aucune quand il n'y a rien à faire (mesuré, canal de 179 000 messages). La première purge d'un gros canal garde sa durée, environ 12 s.
- [x] **T4 — Modèle de réduction de bruit en un seul exemplaire** (M).
  - **Où** : `Cargo.toml:39` (`default-model`), `crates/client-core/src/audio/denoise/deepfilter.rs:40`, `release.yml:281` (`lipo`).
  - **Constat** : 7,98 Mo par architecture, donc deux fois dans le binaire universel.
  - **À faire** : sur macOS, une copie dans `Contents/Resources`, lue par `DfParams::new(chemin)`, avec repli sur le modèle embarqué hors du `.app`. Le son ne change pas.
  - **Gain** : environ 8 Mo sur l'universel (calculé).
  - **À ne pas livrer sans écoute** : les poids arrondis à 16 bits (7,98 à 5,09 Mo, mesuré) changent légèrement le son. À ranger dans les essais.
  - **Fait** : modèle livré une fois dans `Disvoice.app`, son identique au bit près (test). `.dmg` universel produit par `release.yml` de 40,7 à 32,4 Mo (mesuré), contre 64,1 pour le 0.13.0-beta.1 publié.
- [ ] **R4 — Rythme d'envoi vidéo de str0m** (S en code, M avec la validation).
  - **Où** : str0m 0.26.0 `src/pacer/leaky.rs:125-143`, appelé par `crates/server/src/voice/link.rs:185`.
  - **Constat** : str0m refait un tour complet de session après chaque paquet vidéo.
  - **À faire** : une copie de str0m épinglée par `[patch.crates-io]`, avec ce changement dans `register_send` :

    ```rust
    // Same queue, still inside the burst: the next packet needs no new pass over the session.
    if self.probe_queue.is_empty() && self.adjusted_bitrate > Bitrate::ZERO {
        let burst = PACING.min(MAX_BURST_SIZE / self.adjusted_bitrate);
        let inside = self.media_debt / self.adjusted_bitrate < burst;
        if let Some(queue) = self.queue_states.iter_mut().find(|q| q.midrid == from) {
            queue.snapshot.packet_count = queue.snapshot.packet_count.saturating_sub(1);
            if inside && queue.snapshot.packet_count > 0 {
                self.next_poll_queue = Some(from);
                self.needs_timeout_before_next_poll = false;
            }
        }
    }
    ```

  - **Gain** (mesuré) : 34 % par paquet ; serveur de 204 à 187 % et de 222 à 177 % d'un cœur à pleine charge vidéo.
  - **Attention** : str0m a posé cette barrière exprès. Lancer ses tests, puis `loadtest` avec un spectateur lent et les sondes de débit (T164, T182, F487). Ne rien livrer si l'estimation de débit change.
  - **Non livré** : l'estimateur de str0m dépend du nombre de passages, donc en supprimer change l'estimation de débit. Après un ralentissement, elle remonte 5,6 % plus bas, et 205 connexions sur 3 000 restent bloquées à un faible débit au lieu de 106 (simulé). Une variante qui redonne à l'estimateur son passage à chaque paquet ne bloque plus personne, mais l'estimation reste 1,2 % plus basse sur un lien large, hors de la variation normale de 0,8 % (simulé, 24 000 connexions). Gain abandonné : 12 % d'instructions en moins au serveur (mesuré).

### Lot B — audio et vidéo

- [x] **T3 — NEON pour l'annulation d'écho sur Mac M** (S, avant A5).
  - **Où** : `Cargo.toml:111-112` ; cause dans `webrtc-audio-processing/meson.build:168-170` ; appels `crates/client-core/src/audio/echo.rs:63`, `:73`.
  - **Constat** : l'option `neon` vaut `auto`, et le script teste `enabled()`, faux pour `auto`. Aucun fichier n'est compilé avec NEON.
  - **À faire** : notre copie de la dépendance déjà épinglée, avec `-Dneon=enabled` pour `aarch64` dans son `build.rs`.
  - **Gain** (mesuré, signal synthétique) : 126 à 46 µs par bloc de 10 ms, soit 0,8 % d'un cœur pendant tout le vocal.
  - **Tests** : ceux d'`echo.rs`, surtout le retard (`DELAY`, ligne 16).
  - **Fait** : bloc d'écho de 10 ms de 160 à 57 µs environ, soit 1 % d'un cœur de moins pendant le vocal (mesuré, signal synthétique). Même écho retiré à 0,1 dB près. Copie épinglée : `smbpunt/webrtc-audio-processing`, commit `c2a3cdc8`.
- [x] **A5 — Casque coupé : ne plus traiter le micro** (M, après T3).
  - **Où** : `crates/client-core/src/audio/capture.rs:275-290` ; `audio/gate.rs:202-212`.
  - **À faire** : casque coupé, hors test du micro et hors onglet Audio, sauter écho, réduction de bruit et niveau, et vider les blocs. **Rien à changer micro coupé** : F443 détecte la voix après réduction de bruit. Rien non plus en push-to-talk relâché.
  - **Gain** (somme de coûts mesurés) : 1,7 à 3,6 % d'un cœur, à rechiffrer après T3.
  - **Tests** : `worker/tests/{closed,reopening,unheard,noise}.rs` ; retour du son juste après la réouverture.
  - **Fait** : casque coupé, par bloc de 10 ms : de 47 à 8 µs sans réduction de bruit, de 95 à 8 en Standard, de 230 à 8-19 en Avancée (mesuré, T3 compris). Soit 0,5 à 4 % d'un cœur ramenés à 0,1 ou 0,2 %.
- [x] **A4 — Priorité des fils audio sous Windows** (M).
  - **Où** : `Cargo.toml:33` ; `crates/client-core/src/audio/engine.rs:352-362`.
  - **À faire** : l'option `realtime` de cpal, qui ne couvre que ses propres fils, **et** la priorité du fil `disvoice-audio`, qui mixe. Sans `unsafe` hors de ce que `CLAUDE.md` permet.
  - **Gain** : moins de coupures quand un jeu occupe la machine, non chiffré.
  - **Attention** : `disvoice-audio` peut allouer et attendre la réduction « Avancée ». Si une priorité élevée pose problème en test, livrer l'option de cpal seule et ranger le reste dans les essais.
  - **Fait** : non mesuré, rien n'a tourné sous Windows avec un jeu. Un test de la CI Windows vérifie que le système accorde la priorité.
- [x] **A3 — Opus en faible délai** (S).
  - **Où** : `crates/client-core/src/audio/codec.rs:28-47`.
  - **À faire** : `Application::LowDelay` à partir de 96 kbit/s, `Voip` en dessous. L'application ne change pas après la première trame : `set_bitrate` recrée l'encodeur au passage du seuil.
  - **Gain** (mesuré) : 4 ms. Rien au débit par défaut (64 kbit/s), où le changement attend une écoute avec pertes.
  - **Fait** : 4,0 ms de moins à partir de 96 kbit/s (mesuré). La qualité n'y perd rien, pertes réseau comprises : 0,73 au lieu de 1,01 d'écart à l'original sans perte, 1,70 au lieu de 1,95 avec 5 % de pertes.
- [x] **V7 — Aperçu de son propre partage à 15 images par seconde** (S).
  - **Où** : `crates/client-core/src/app/runtime/own_images.rs:104-151`.
  - **À faire** : plafonner cette boucle à 15. La webcam en miroir garde sa cadence.
  - **Gain** (estimé) : la moitié à trois quarts d'un coût de 10 à 21 % d'un cœur sous Windows, de 1 à 2 % sur Mac.
  - **À noter** pour Bastien : l'aperçu de soi est moins fluide.
  - **Fait** : sur Mac, 0,2 à 1,3 % d'un cœur de moins pour un partage 1080p60 (calculé à partir du coût mesuré d'une image). Non mesuré sous Windows.

### Lot C — client

- [x] **M2 — Ne plus refabriquer tous les messages à chaque réveil** (M).
  - **Où** : `crates/client-core/src/app/runtime/mod.rs:356-366` ; `runtime/run.rs:100`, `:107` ; `app/view/chat.rs:44-56`, `:128` ; `client/src/chat_list.rs:235`.
  - **Constat** (mesuré) : 0,38 ms par réveil à 300 messages, 1,1 ms à 1 000, jusqu'à 60 ou 120 fois par seconde en défilant.
  - **À faire** : garder le dernier `Arc<[MessageView]>` et le réutiliser pour une liste blanche de réveils qui ne peuvent pas toucher aux messages : `Rows`, `SpeakingChanged`, `Edit` et `Caret` du champ de saisie, niveau du micro et journaux, lecture d'inactivité. Hors de la liste, tout est refait. Raccourci `Arc::ptr_eq` dans `chat_list.rs`.
  - **Ne pas y mettre** : `Near`, la progression des transferts, les accusés de lecture.
  - **Test** : en test, reconstruire quand même et vérifier l'égalité, pour que toute la suite serve de garde-fou.
  - **Gain** (estimé) : 82 % par réveil à 300 messages, 94 % à 1 000.
  - **Fait** : par réveil, de 0,42 à 0,033 ms avec 300 messages et de 1,3 à 0,04 ms avec 1 000 (mesuré, sans le dessin).
- [x] **I1 — Découper la fenêtre en panneaux gardés en cache** (L).
  - **Où** : `crates/client/src/root.rs:192-239`, `:249-297`, `:363-393` ; `shell.rs:82` ; `views/main_area.rs:64-94`.
  - **Constat** (mesuré, sans la carte graphique) : molette, GIF, curseur, parole et survol des salons redessinent toute la fenêtre, 2,3 ms avec 20 membres et 4,1 à 4,4 ms avec 100. Le survol d'un message ne coûte presque rien.
  - **À faire** : une entité par panneau (salons, centre, colonne de droite, barre du haut, barre d'appel), chacune avec `.cached()` et une taille fixe. `Root` n'est plus en cache, car des caches imbriqués ne servent à rien dans GPUI 0.2.2. `show()` compare l'ancienne et la nouvelle vue, et ne notifie que les panneaux changés.
  - **Piège principal** : `PictureCache::sweep` libère ce que le dernier dessin n'a pas demandé (`root.rs:264`, `views/attachments/cache.rs:99-116`). Un panneau rejoué depuis son cache perdrait ses photos : il faut un cache d'images ou un balayage par panneau. `near.after_draw` et `video_places.clear()` (`root.rs:265`, `:270`) sont aussi liés au dessin de la racine.
  - **Gain** (mesuré sur prototype, sans photo) : 0,9 à 1,8 ms par dessin.
  - **Tests** : photos encore affichées après 100 dessins d'un autre panneau, menus flottants, focus.
  - **Fait** : avec 100 membres, molette de 3,32 à 1,13 ms, GIF et curseur de 3,3 à 1,06, parole et survol des salons de 3,3 à 0,8 ; avec 20 membres, de 1,9 à 1,07 et 0,7 (mesuré, sans la carte graphique). Une image de vidéo coûte 0,03 ms de plus.
- [x] **M6 — Garder les derniers GIF** (S à M).
  - **Où** : `crates/client-core/src/app/model/transfers/thread_gifs.rs:113-118` ; `app/model/gifs/pictures.rs:114`, `:137-146`.
  - **Constat** : un GIF sorti de l'écran est jeté, puis retéléchargé en entier au retour.
  - **À faire** : une réserve de 16 Mio pour le canal affiché, le plus ancien part d'abord, vidée au changement de canal. Miniatures de l'onglet GIF gardées jusqu'à sa fermeture, 8 Mio au plus.
  - **Gain** (estimé) : 1,2 s par retour sur un GIF de 3 Mo à 20 Mbit/s.
  - **Attention** : la mémoire du client dépasse déjà sa cible de 150 Mo dans certains cas.
  - **Fait** : non mesuré. Plus aucune requête au retour sur un GIF gardé (testé). 24 Mio de mémoire de plus au pire.

---

## 3. En attente d'une mesure

Ne pas commencer ces points avant la mesure indiquée.

- **R2 — Remplacer l'allocateur mémoire de l'image Docker** (`crates/server/src/main.rs`, `Dockerfile:14`). Gain mesuré : 144 à 99 % d'un cœur à pleine charge vidéo, rien à charge moyenne. Mais 2 passages sur 6 échouent au test de charge avec `mimalloc` (trames mal attribuées, images perdues) et aucun avec l'allocateur actuel. La mémoire passe d'environ 230 à 325 Mio, au-dessus de la cible de 256 Mo. **À comprendre d'abord : ces échecs.**
- **R6 — Garder 500 ms de paquets à renvoyer au lieu de 1 s** (`crates/server/src/voice/screen/peer.rs:41-42`). 40 à 58 Mio de moins à 17 spectateurs (mesuré). Revient sur un choix de T164. **À mesurer : une liaison lente avec pertes.**
- **R3 — Envoi groupé des paquets vidéo sous Linux** (`crates/server/src/voice/outbox.rs:43`, `:85`). Aucun gain net en boucle locale, 17 à 23 % d'un cœur estimés sur un vrai réseau. Faisable sans `unsafe`, en écrivant l'en-tête octet par octet. **À mesurer : un vrai chemin réseau.**
- **V9 — Décoder sur la carte graphique sous Windows** (`crates/platform/src/share/windows/decoder.rs:5-7`). 40 à 60 % d'un cœur en 1080p60, estimé. Gros chantier. **Essais T165.4 et T182.2 d'abord, après V3.**
- **V10 — Envoi sous Windows sans attendre la carte graphique** (`crates/platform/src/share/windows/gpu.rs:216`, `:231`). **À mesurer : la durée de l'attente pendant un jeu.**

R2, R3 et R4 ensemble font passer le serveur de 204-222 % à 68-117 % d'un cœur à pleine charge vidéo (mesuré, deux passages).

## 4. Écartés

- **Gain trop faible**
  - D5 : l'écoute des touches se réveille 4 fois par seconde (0,015 % d'un cœur).
  - S8 : identifiant écrit deux fois dans un index (5 Mo par million de messages).
  - A6 : le fil audio se réveille toutes les 2 ms (1 ms de latence, avec un risque sur le début de la voix).
  - M4 : une vue publiée par événement (inutile après M2).
  - T8 : image Docker en zstd (1,7 Mo, avec un risque sur les vieux Docker).
- **Copie de GPUI à entretenir**
  - D6 : GPUI se réveille à chaque image de l'écran (0,46 % d'un cœur).
  - T7 : formats d'image inutiles (0,46 Mo à télécharger).
- **Mauvais échange**
  - A7 : mixer par 10 ms triple les trames masquées pour 3 à 5 ms.
  - T6 : shaders précompilés, une demi-seconde une seule fois, contre la décision T4 de la V1.
  - V6 et V8 : partager les tampons du système sur Mac, environ 2 % d'un cœur pour un changement de type central.
- **Cas trop rares à l'échelle visée**
  - S3 : non-lus d'un membre très en retard (0,45 s à 400 000 non-lus).
  - S5 : somme des tailles de fichiers (5 ms à 100 000 fichiers).
  - S6 : onglet Stockage (0,4 s de blocage, réservé à l'admin).
  - S9 : écriture d'un fichier sous le verrou des envois (8 à 10 ms).
  - M7 : pas de plafond de messages gardés (visible après des milliers de messages).
  - V5 : redessins de plusieurs vidéos au-delà de 60 Hz.
- **Presque sans objet après I1**
  - I2 : ne construire que les membres visibles.
  - I4 : cadencer ensemble les GIF.

## 5. Vérifié, rien à gagner

- **Serveur** : bibliothèque de chiffrement, `fsync` par message, réglages de cache SQLite, requêtes de réactions, diffusion JSON, recherche de session, compression des messages.
- **Client** : analyse du texte (déjà en cache), fil de messages (déjà virtualisé), fond animé, relais des trames audio, décodage des voix, minuteries du moteur.
- **Taille** : dépendances en double (5 Kio), polices, `panic = "abort"` (casserait le repli de la réduction de bruit), `.dockerignore`.

## 6. Refus à la relecture

- Un comportement visible qui change, hors V7 et des écarts de couleur de V1 et V3.
- Un gain annoncé sans mesure, ou repris de ce fichier comme s'il venait d'être relevé.
- Une migration, un nouveau message ou un changement de version du protocole.
- **R1** : une ligne SDP arrêtée au départ d'un membre ; une offre envoyée au simple remplacement d'un membre.
- **D1** : une place rendue avant la fin du calcul ; des paramètres Argon2 affaiblis.
- **A1, A2** : un verrou, une allocation ou un journal dans un callback audio ; un seul des deux sens changé sur Mac.
- **A5** : un traitement sauté micro coupé ou en push-to-talk.
- **M2** : un réveil ajouté à la liste blanche sans la vérification d'égalité en test.
- **I1** : des photos libérées alors qu'elles sont encore à l'écran.
- **V2, V4** : un résultat différent de l'actuel, même d'une unité.
- Un point des sections 3 ou 4 traité au passage.

## 7. Essais à la main

Aucun ne bloque un point. Une ligne de renvoi va dans [ESSAIS.md](ESSAIS.md) à la fin du travail.

- **A1** (Windows) — Relever au journal la taille des deux premiers appels du haut-parleur ; écouter un vocal de 10 minutes, puis après un gros à-coup.
- **A2** (Mac) — Vocal avec les haut-parleurs intégrés, un casque USB et un casque Bluetooth : ni coupure, ni craquement. Brancher aussi un casque pendant l'appel : macOS change alors la sortie sans prévenir le client, et le micro peut rester seul à 10 ms.
- **A3** — Écouter `LowDelay` à 96 kbit/s, changer le débit du canal pendant que quelqu'un parle, puis à 64 avec des pertes réseau, avant d'étendre le changement à 64.
- **A4** (Windows) — Vocal pendant un jeu qui prend tout le processeur, en « Standard » puis en « Avancée ». Le journal ne doit pas dire « audio thread at normal priority ».
- **T3** (Mac M) — Appel sur haut-parleurs : l'écho est aussi bien retiré qu'avant.
- **A5** — Sur haut-parleurs, couper le casque une minute, le rétablir et parler aussitôt : ni écho, ni souffle, début de phrase entier.
- **T4** — Écouter la réduction « Avancée » avec le modèle arrondi à 16 bits, avant de le livrer.
- **V1, V3** — Regarder un partage Windows depuis le Mac, puis un partage Mac depuis Windows : couleurs justes.
- **V7** — Dire si l'aperçu de son propre partage à 15 images par seconde convient.
- **D4** — Changer de réseau Wi-Fi client ouvert : la coupure est vue en 10 à 20 s ; aucune reconnexion de trop en partage de connexion mobile.
- **I1** — Défiler, survoler, ouvrir menus et photos dans un serveur chargé : rien ne manque, rien ne clignote. Sous Windows : déplacer, agrandir et fermer la fenêtre pendant qu'un GIF ou une vidéo tourne. Pendant une lecture (V1.14) : la bannière et la file avancent, Tab puis Échap reviennent au champ de message.
- **T1, T2** — Installer le `.dmg` et le zip Windows produits par la CI.

## 8. Relevé hors sujet

Un client compilé sur un Mac où Homebrew a installé `abseil` s'y lie, et ne démarre pas sur un Mac qui ne l'a pas. Ni `release.yml` ni `bundle-macos.sh` ne le contrôlent. Vérifié le 25/12/2026 : le `.dmg` publié 0.13.0-beta.1 n'est pas touché, un `.dmg` fait sur le Mac de Bastien l'est.

Plus de cinq personnes derrière la même adresse qui se reconnectent ensemble peuvent recevoir « trop de tentatives ». Cela existait déjà ; le client réessaie seul.

À chaque réouverture du micro, si la voix est déjà là, les autres entendent 6 à 8 dB de trop pendant environ 25 ms (mesuré à 64 et 96 kbit/s). Cela existait déjà ; le mécanisme d'A3 permettrait de le corriger en une ligne dans `VoiceEncoder::reset()`.

Le FEC d'Opus n'a jamais été activé. Avec 5 % de pertes à 64 kbit/s, il ramènerait l'écart à l'original de 2,09 à 1,52 (mesuré), mais il est incompatible avec `LowDelay`.

## 9. Décisions prises en route

- **R1** — Le serveur envoie un ping WebSocket après chaque `voice_track` et ne relaie la voix annoncée qu'au retour du pong : la voix d'un arrivant n'est jamais donnée à l'ancien occupant de la piste. Côté client, 200 ms de trames sont jetées après un changement d'occupant ; un arrivant qui parle déjà peut donc perdre ce début. Si un groupe de 8 pistes ne tient pas dans une offre, elle part avec les seules pistes manquantes.
- **D1** — La limite vaut aussi pour un admin qui change le mot de passe ; le premier démarrage n'y passe pas. `argon2` est optimisé en profil de test.
- **S2** — Marquer un canal comme lu avec un message d'une conversation interdite répond maintenant « introuvable » au lieu du refus.
- **S4** — `ORDER BY +m.id` trie à chaque page et ralentit la première purge : les messages sont lus par date, dans l'ordre de l'index existant. Une page regarde 5 000 messages au plus.
- **T4** — Si `Disvoice.app` est déplacé pendant qu'il tourne, la réduction « Avancée » ne trouve plus son modèle jusqu'au prochain lancement : « Standard » prend le relais. Le script refuse de produire un `.app` sans modèle.
- **R4** — Les critères étaient écrits avant les essais. Au premier, la variante a jugé une connexion lente à tort sur 12 paires, contre aucune à l'origine. Au second, la simulation l'écarte. La copie `smbpunt/str0m` existe, sans changement ; elle peut être supprimée.
- **D2** — Trois photos à la fois au lieu de quatre : quatre auraient pris toutes les places de transfert de la session, et un fichier ou un GIF aurait attendu. Quatre de front feraient 0,69 s au lieu de 0,87.
- **D4** — Le délai part du premier ping resté sans réponse et n'est pas repoussé par les suivants. Une échéance vue en retard (Mac sorti de veille) redonne 10 s. Une demande qui occupe le serveur plus de 10 s, comme un gros nettoyage, serait prise pour une coupure ; il fallait 30 s avant.
- **A5** — Le repos commence après 500 ms de silence casque coupé : le son « casque coupé » finit normalement et une réouverture rapide ne change rien.
- **M2** — Quatre cas refont tout même pour un réveil de la liste : une commande produite, un menu de message qui se ferme, une photo ou un GIF qui change en mémoire.
- **M6** — Un GIF retiré de la banque pendant que l'onglet GIF est ouvert garde sa miniature jusqu'à la fermeture ou une nouvelle recherche.
- **A3** — `LowDelay` ne filtre pas les sons graves : le filtre d'Opus est repris côté client. L'encodeur recréé entend la trame précédente, pour ne pas faire de bosse de volume.
- **A4** — Le fil de la réduction « Avancée » monte aussi en priorité, car `disvoice-audio` l'attend. La priorité est celle des tâches audio de Windows, bornée par le système. L'option de cpal n'est activée que sous Windows.
- **V1** — Ne demander que `FORMAT_FULL_RANGE` est refusé : macOS mélange alors chaque ligne de couleur avec un quart de la suivante, et un bord horizontal de couleur vive s'écarte jusqu'à 42 sur 255 (mesuré, l'audit avait une mire aux couleurs douces). Le décodeur reste tel quel ; la conversion est faite en 16 bits, avec un résultat identique et un gain plus petit.
- **A2** — Si un des deux périphériques refuse, les deux sens reviennent au réglage du système. Un son de mention joué hors vocal ne demande aucune taille, pour ne pas dérégler un vocal qui démarre.
- **V2** — Seule une image réduite est arrondie à un multiple de 4, au plus proche ; une fenêtre qui tient dans la limite garde ses pixels. Un écran de MacBook 16 pouces part en 1672×1080 au lieu de 1670.
- **I1** — Sept panneaux au lieu de cinq : les bandeaux du haut et ce qui couvre la fenêtre (réglages, visionneuse, lanceur) ont le leur. Sous Windows, la barre du haut est redessinée à chaque fois, car GPUI oublie les zones « déplacer, réduire, fermer » d'une vue gardée en cache. Elle fait maintenant 60 points de haut partout ; l'accueil descendait d'un demi-point.
- **I3** — GPUI oublie le défilement d'une colonne qu'il ne dessine pas : le client le garde maintenant lui-même. Les images du bas du fil arrivées pendant que les réglages sont ouverts ne sont demandées qu'au retour.
- **Tests du client** — GPUI en mode test (`test-support`) est ajouté en dépendance de test, sur macOS seulement, pour vérifier I3 et I1 avec un vrai dessin. 91 paquets de plus dans `Cargo.lock`, aucun dans les binaires.
