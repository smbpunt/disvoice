# Disvoice — Plan d'implémentation

La spec est dans [SPEC.md](SPEC.md). Ce fichier ne contient que le travail en cours : l'architecture, l'état de reprise et les tâches qui restent. Une tâche vérifiée et commitée est cochée, puis déplacée dans l'historique.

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

## V1.6

Fichiers et stockage : images, pièces jointes, banque de GIF du serveur, vue et nettoyage du stockage, rétention, quotas. Exigences F229 à F265 de [SPEC.md](SPEC.md), F30, F33, F34, F61, F76, F83, F84, F87 à F90, F93, F96, F193, F200, F203 et F221 étendues. Choix fonctionnels arrêtés : `docs/v1.6/spec.md`, qui fait foi. Protocole 6 : [PROTOCOL.md](PROTOCOL.md), « V1.6 — prévu (protocole 6) ». Version visée à la fin : `0.6.0-beta.1`.

La V1.5 est dans [v1.5/plan.md](v1.5/plan.md).

### Reprise — état au 11/12/2026

**T75 tranchée par Bastien le 11/12/2026** : « Résultat de T75 » sous l'étape 48. La V1.6 reprend.

**Fait et sur `main`** : T74, T75 (prototype, décisions), T76, les exigences F229 à F265, le protocole 6 (« prévu »), ce plan. Version dans `Cargo.toml` : toujours `0.5.0-beta.2`. Code des deux prototypes : branche `proto/v1.6`, non fusionnée.

**En cours** : vérification de T77 (protocole 6), dans le worktree `.claude/worktrees/agent-a9c35432f627463f9`, sans commit. Ce dossier ne doit pas être supprimé avant la fusion. Ensuite : étape 50 (T78 et T79).

**Reste aussi à Bastien** (rien de cela ne bloque la V1.6) :

- la séance d'essais à la main des versions précédentes : [ESSAIS.md](ESSAIS.md), en commençant par T71.1 à T71.3 ;
- les « choix du cadrage » de la V1.6, tous à valider : [v1.6/decisions.md](v1.6/decisions.md).

**À savoir pour la suite** :

- après chaque fusion : `cargo clippy -p disvoice-bot -p disvoice-mcp --all-targets -- -D warnings`, `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings`, puis `gh run list --branch main`. `cargo test --workspace` ne voit pas ces configurations ;
- un worktree d'agent part de `origin/main`, pas du `main` local : pousser `main` avant de lancer un agent ;
- le code Windows de `crates/platform` et de `crates/client` ne se compile pas sur le Mac : seule la CI le vérifie.

### Architecture V1.6

Pas de nouveau crate, pas de nouveau binaire, pas de nouveau port.

- **Deux canaux, un port** : le WebSocket porte les demandes (typées dans `crates/protocol`, droits décidés par `rights.rs`, quotas compris) ; le HTTP ne porte que des octets, sur le même port TLS. Après la poignée de main TLS, `net/` lit l'en-tête de la première requête et aiguille : passage en WebSocket vers la session existante, sinon vers `net/http/` (nouveau). Le HTTP ne connaît qu'un jeton, un identifiant et une longueur ; il demande au hub « cette session peut-elle lire ce fichier, écrire cet envoi ? » et ne décide rien lui-même.
- **Fichiers sur le disque** (`crates/server/src/files/`, à côté de l'actuel `files.rs`) : `<données>/files/` porte un fichier par contenu, nommé par son SHA-256 (deux premiers caractères en sous-dossier), écrit d'abord dans `<données>/files/tmp/` puis renommé. Derrière un trait `BlobStore` défini côté consommateur (écrire au fil de l'eau, ouvrir, effacer, place libre), avec le vrai disque et une version de test. Les appels au disque passent par `spawn_blocking` ou `tokio::fs`, jamais dans la tâche de la base.
- **SQLite** : `0009` (T78) : `blobs` (hash, taille, nombre de références), `uploads` (envois en attente), `attachments` (message, rang, nom, taille, genre, blob, blob de la miniature), colonne `files` des canaux, noms de fichiers dans l'index de recherche. `0010` (T80) : colonnes `keep_files` et `keep_messages` des canaux, réglages `max_file_bytes`, `total_quota_bytes`, `member_quota_bytes`. `0011` (T82) : `gifs` (identifiant, nom, blob, miniature, envois, retiré ou non), réglage `gif_library`. Un blob n'est effacé du disque que quand plus rien ne le référence, dans le même geste que la transaction qui retire la dernière référence (transaction d'abord, disque ensuite ; un fichier orphelin trouvé au démarrage est effacé, un blob sans fichier est une erreur journalisée).
- **Le serveur ne décode rien** : il calcule un SHA-256 et lit six octets (signature GIF). Dimensions, format et miniature viennent du client et ne servent qu'à l'affichage.
- **Droits** : `rights.rs` reste le seul endroit qui décide : qui envoie des fichiers dans un canal, qui lit un fichier (c'est la règle « peut lire le message », réutilisée, pas réécrite), qui règle, qui nettoie, qui gère la banque. Les quotas sont une fonction pure (`files/quota.rs` : usage, réservations en attente, limites → accepté ou refusé avec sa portée), appelée dans la transaction qui réserve.
- **Rétention et nettoyage** : une seule fonction pure dit ce qui part (`cleanup::plan` : cible, horloge, épinglés → messages et fichiers visés) ; `plan_cleanup`, `apply_cleanup`, la passe horaire et le plan de configuration l'appellent tous. L'horloge passe par le trait `Clock` existant.
- **Banque de GIF** : trait `GifSource` (`gifs/source.rs`) : `popular(curseur, limite)`, `search(requête, curseur, limite)`, `get(identifiant)`. Il ne prend et ne rend que des types de GIF (identifiant opaque, nom, dimensions, curseur, référence au contenu) : ni droits, ni quotas, ni SQLite dans le code qui appelle le trait. Deux implémentations : la banque du serveur (SQLite) et celle des tests. Droits et quotas sont appliqués par l'appelant, comme pour un envoi ordinaire. C'est l'exception voulue de `docs/v1.6/spec.md` § 4 à « pas d'abstraction anticipée », et elle s'arrête là.
- **Fichier miroir** : champs facultatifs par canal (`files`, `keep_files`, `keep_messages`) et section `[storage]` ; `config_version` reste à 2.
- **Client, logique** (`client-core`) : `files/` (nouveau, à côté de `files.rs`) : préparation d'une image (reconnaissance par signature, orientation, métadonnées, réduction, miniature : fonctions pures sur des octets, crate `image`), nom de fichier sûr et nom libre dans un dossier (fonctions pures), transferts (client HTTP au certificat épinglé, file d'envois, progression, annulation) derrière un trait `FileTransport` (le vrai et celui de test). État par canal des fichiers joints au brouillon, états d'un envoi et d'un téléchargement : des `enum`, dans `state/` et `app/`. Le MCP et le bot ne transfèrent rien : le transport de fichiers est derrière une feature de `client-core` qu'ils n'activent pas.
- **Client, interface** (`crates/client`) : `views/attachments.rs` (miniatures, cartes), `views/image_viewer.rs`, `views/composer_files.rs` (fichiers joints, « Joindre », dépôt, collage), `views/gif_picker.rs`, `views/admin_storage.rs`, `views/admin_gifs.rs`. Le cache d'images est celui que T75 retient.
- **Traduction** : un catalogue par domaine (`i18n/files.rs`, `gifs.rs`, `storage.rs`), pour que deux tâches parallèles ne se croisent que sur `i18n/mod.rs`.

### Prototypes et replis

Code jetable, dans des `examples/` sur une branche `proto/v1.6` qui n'est pas fusionnée. Seules les mesures entrent dans [v1.6/decisions.md](v1.6/decisions.md). Relevé du 10/12/2026 dans les sources de GPUI 0.2.2 (`docs/v1.6/spec.md` § 3) : une image peut être libérée, mais seulement par un cache d'images attaché à la vue (`img()` sans cache garde tout jusqu'à la fermeture) ; un GIF animé est décodé en entier (400×300 sur 100 images : environ 48 Mo). Le serveur n'a aujourd'hui aucune bibliothèque HTTP ; `httparse` est déjà dans l'arbre par `tungstenite`.

| Prototype | Ce qu'on mesure | Critère de réussite | Repli si le critère n'est pas atteint |
| --- | --- | --- | --- |
| **T75** — mémoire des images dans GPUI | Fenêtre de 1440×900, fil en `list` virtualisée (comme T56). (a) Fil de 200 messages portant chacun une miniature de 400 px (JPEG et PNG mêlés), parcouru de bout en bout par défilement piloté, puis quitté (vue remplacée). (b) Visionneuse ouverte sur une image de 2 560 px puis fermée, 20 fois. (c) 10 GIF animés visibles à la fois (400×300, 100 images chacun). Mémoire lue par le processus lui-même (empreinte physique), avant, pendant, après. | (a) Pic < 150 Mo ; fil quitté : retour à moins de 10 Mo du départ ; intervalle p95 entre deux dessins < 16,7 ms pendant le défilement ; aucune miniature absente d'une capture prise à l'arrêt. (b) Après 20 fois : moins de 10 Mo au-dessus du départ. (c) Pic < 150 Mo avec les 10 GIF animés ; GIF sortis de la zone visible : mémoire rendue. | Dans l'ordre de `docs/v1.6/spec.md` § 3 : (1) notre propre cache, qui ne garde que les images visibles et leurs voisines ; (2) miniatures plus petites (320 px, puis 240 px) ; (3) GIF figés dans le fil (leur miniature fixe), animés seulement au survol ou dans la visionneuse ; (4) miniatures affichées au clic. Aucun repli ne tient : arrêt complet. |
| **T76** — HTTP sur le port du WebSocket | Vrai serveur de test, TLS, boucle locale. Pistes : (A) `hyper` 1.x côté serveur, passage en WebSocket par `hyper::upgrade` vers `tokio-tungstenite` ; (B) lecture de l'en-tête avec `httparse`, WebSocket rendu à `tokio-tungstenite` avec les octets déjà lus, HTTP/1.1 minimal écrit par nous. Côté client : connexion `tokio-rustls` existante (empreinte épinglée), avec `hyper` client (A) ou une requête écrite à la main (B). | 1 000 connexions WebSocket et 1 000 requêtes HTTP mêlées : 0 échec, et les tests d'intégration existants du serveur passent sur l'écoute du prototype. Envoi puis téléchargement de 100 Mo : contenu identique (SHA-256), plus de 100 Mo/s, moins de 32 Mo ajoutés à la mémoire du serveur pendant 5 envois à la fois. Pendant ces 5 envois : aller-retour d'une requête WebSocket p95 < 50 ms. Annulation à mi-envoi : fichier temporaire effacé en moins de 1 s. En-tête de 9 Kio, envoi sans longueur, corps muet 30 s : connexion fermée, rien gardé. Image Docker (musl) < 50 Mo avec la dépendance ; `disvoice-mcp` et `disvoice-bot` se compilent toujours sans chaîne audio ni OpenSSL. | Piste B si la piste A cède sur l'image, la mémoire ou le passage en WebSocket ; piste A si l'on a commencé par B. Aucune des deux ne tient : arrêt complet (un second port ou des fichiers dans le WebSocket sortent de la spec : à trancher par Bastien). |

T75 est mesuré sous macOS par l'agent, fenêtre ouverte le moins longtemps possible, sans clic ni frappe simulés (défilement piloté par le code du prototype). Le rendu sous Windows (GIF, WebP) est un essai à la main ([v1.6/essais.md](v1.6/essais.md)) : la V1.6 ne l'attend pas, et le repli du tableau s'applique à la tâche concernée si l'essai échoue.

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 47 | T74 — code en anglais (un agent Sonnet par crate, trois à la fois) | — |
| 48 | T75 — prototype : mémoire des images | T76 — prototype : HTTP sur le port du WebSocket |
| 49 | T77 — protocole 6 | — |
| 50 | T78 — serveur : transport, fichiers des messages | T79 — client : préparation des images, fichiers joints au brouillon |
| 51 | T80 — serveur : quotas, stockage, nettoyage, rétention | T81 — client : envoyer et télécharger |
| 52 | T82 — serveur : banque de GIF | T83 — client : miniatures, cartes, visionneuse |
| 53 | T84 — client : onglet GIF et gestion de la banque | T85 — client : stockage, rétention, quotas, alerte |
| 54 | T86 — bot et MCP | T87 — RS5 à RS7 |
| 55 | T88 — recette V1.6 et version 0.6.0-beta.1 | — |

Les règles des étapes à deux agents s'appliquent : un worktree par agent (branche `v1.6/tNN`), les corrections mécaniques des `match` exhaustifs à la tâche qui touche `crates/protocol` (T77), seuls `Cargo.toml` (racine) et `Cargo.lock` peuvent se croiser, et le chef d'orchestre fusionne le second après le premier. Une tâche qui crée un module le déclare dans le fichier parent et ajoute l'envoi de ses requêtes dans `servers/` : ces lignes font partie de ses fichiers. Croisements connus :

- Étapes 50 à 52 : aucun, un agent est sur le serveur et l'autre sur le client. T79 n'a besoin d'aucun serveur ; T81 et T83 ont besoin de T78 fusionnée pour leurs tests d'intégration.
- Étape 53 : `app/intent.rs`, `i18n/mod.rs`, `app/model/events.rs`, `views/admin.rs` (un onglet ajouté par tâche).
- Étape 54 : aucun (T86 : `crates/bot`, `crates/mcp`, `client-core/admin_tools` ; T87 : `crates/client`, `crates/platform`).

### Refus à la relecture

Ceux des versions précédentes s'appliquent ([v1.2/plan.md](v1.2/plan.md) à [v1.5/plan.md](v1.5/plan.md)), avec `docs/v1.6/spec.md` comme périmètre. S'ajoutent :

- Un port de plus, des octets de fichier dans le WebSocket, un jeton dans une adresse, un fichier servi sans jeton ou sans relire le droit de lire son message.
- Le serveur qui décode une image, lit un fichier au-delà de sa signature GIF, garde un fichier entier en mémoire, ou contacte un site extérieur ; le client qui contacte autre chose que son serveur pour un fichier ou un GIF.
- Un droit, un quota ou une règle de rétention décidés ailleurs que dans `rights.rs`, `files/quota.rs` et `cleanup::plan`, ou écrits deux fois ; une limite tenue par le client seul (5 fichiers, taille, quotas, droit du canal).
- Un quota vérifié hors de la transaction qui réserve ; un test de limite qui ne tente pas le cas juste au-dessus et juste en dessous.
- Un nom de fichier reçu utilisé comme chemin sans passer par la fonction de nom sûr ; un fichier écrit hors du dossier de téléchargement ; un fichier ouvert ou exécuté par le client.
- Une image envoyée avec ses métadonnées, ou une préparation d'image faite dans `crates/client`.
- Une suppression (nettoyage, rétention raccourcie) faite sans avoir montré ce qui part, ou sans `allow_deletions` dans le MCP ; un message épinglé touché par la rétention.
- Dans le protocole ou le client, un GIF désigné par un `FileId`, ou quoi que ce soit qui dise d'où vient un GIF ; du code d'une banque externe, un client HTTP sortant, une clé d'API, un réglage qui la prépare, un mode « lien ».
- Hors de `docs/v1.6/spec.md` : spoiler sur une image, zoom, réduction des GIF, lecture des images par le bot, lien public, favoris de GIF, sauvegarde et restauration des fichiers, aperçu de PDF ou de vidéo, lecteur audio.
- Une dépendance ajoutée sans ligne dans [v1.6/decisions.md](v1.6/decisions.md) ; l'image Docker au-dessus de 50 Mo ; le client au-dessus de 150 Mo.
- Une tâche construite sur un prototype sans ses chiffres, ou sur une piste que le prototype a écartée.
- Un essai à la main, un rendu ou une mesure déclarés vérifiés sans l'avoir été ; un clic ou une frappe simulés sur la machine de Bastien.
- Pour T74 seulement : tout changement autre que commentaires, journaux, erreurs internes et noms de tests.

### Étape 47 — Code en anglais

T74 est faite : voir [v1.6/historique.md](v1.6/historique.md).

### Étape 48 — Prototypes (2 agents)

T75 et T76 sont faites : voir [v1.6/historique.md](v1.6/historique.md). Mesures dans [v1.6/decisions.md](v1.6/decisions.md).

#### Résultat de T75 — consignes pour T79, T83 et T84

Tranché par Bastien le 11/12/2026. Le code du prototype est sur la branche `proto/v1.6` (`crates/client/examples/proto_images/`) : à lire, pas à fusionner.

Critères, tels qu'ils se lisent désormais (ils remplacent ceux de la ligne T75 du tableau) :

- **Pic** : coût des images au-dessus d'un fil témoin sans image, défilé de la même façon : moins de 66 Mo. C'est ainsi que se lit « le client sous 150 Mo » pour une fenêtre qui dessine.
- **Retour après avoir quitté le fil** : RSS à moins de 20 Mo au-dessus du départ.
- **Visionneuse** : pas de croissance d'une ouverture à l'autre, moins de 5 Mo de la 2ᵉ à la 20ᵉ. La mémoire que `malloc` garde une fois (environ 45 Mo) est acceptée, car bornée.
- **Allocateur** : celui du système. Pas d'allocateur maison, pas d'`unsafe`.

Piste retenue :

- **Cache** : le nôtre (repli 1), qui ne garde que les images visibles et leurs voisines.
- **Miniatures** : 400 px sur le côté le plus long.
- **GIF** : figés dans le fil (leur miniature fixe), animés au survol et dans la visionneuse, décodés image par image. Jamais par `img()`.

T79 :

- Miniature à 400 px sur le côté le plus long, proportions gardées ; une image plus petite n'est pas agrandie.
- Miniature fixe d'un GIF : sa première image, à 400 px.

T83 et T84 :

- Le cache se pose sur chaque image (`img(..).image_cache(&cache)`), jamais autour de la `list` : un `list` enveloppé dans `image_cache(...)` décode chaque image deux fois, dont une par le magasin global, jamais libéré.
- L'éviction se fait dans le `render` de la vue qui possède le cache, pas seulement dans `load` (sinon tout reste quand plus rien n'est demandé).
- `drop_image` une seule fois par image, pendant un dessin ou à la libération de la vue.
- Pas de `ImageSource::Image(Arc<gpui::Image>)` : il passe par le magasin global et garde tout.
- Jamais `img()` sur un GIF : GPUI le décode en entier (environ 115 Mo pour 400×300 sur 100 images). Une animation ne garde qu'une image décodée à la fois ; le décodage image par image est de la logique, il vit dans `client-core`.
- Un seul GIF animé à la fois dans le fil (celui survolé) ; l'animation s'arrête et sa mémoire est lâchée quand la souris sort. Dans l'onglet GIF (T84), même règle : miniatures fixes, animation au survol.
- Mesure refaite dans le vrai client (T83 ; T84 pour l'onglet GIF) avec les critères ci-dessus, plus p95 entre deux dessins < 16,7 ms et aucune miniature absente. Un seuil dépassé de moins de 20 % : le chiffre est noté « à valider par Bastien » dans [v1.6/decisions.md](v1.6/decisions.md) et la tâche continue ; au-delà, la tâche est BLOQUÉE.
- Point à surveiller : dans le prototype, le GIF animé au survol revient à +19,9 / +20,6 / +21,6 Mo de RSS, au ras du seuil de 20 Mo.

#### Résultat de T76 — consignes pour T78 et T81

Piste A : `hyper` 1.x des deux côtés. Le code du prototype est sur la branche `proto/v1.6` (`crates/server/examples/http_port/router/`, `crates/client-core/examples/file_bench/`) : à lire, pas à fusionner.

Serveur (T78) :

- Dépendances de `disvoice-server` : `hyper` (`http1`, `server`, sans features par défaut), `hyper-util` (`tokio`), `http-body-util`, et `fs` dans les features de `tokio`. Coût mesuré : +331 Ko sur le binaire.
- L'acceptation TLS reste sous le délai d'ouverture de 10 s ; l'aiguillage HTTP est **hors** de ce délai, sinon un transfert de plus de 10 s est coupé.
- `http1::Builder` : `timer(TokioTimer)`, `header_read_timeout(10 s)` (ferme aussi les connexions inactives), `max_buf_size(8192)` (répond `431` au-delà de 8 Kio), `max_headers(32)`, `serve_connection(...).with_upgrades()`.
- Requête `Upgrade: websocket` : vérifier `GET`, `Sec-WebSocket-Version: 13` et la clé, répondre `101` avec `derive_accept_key`, garder `hyper::upgrade::on`, puis `WebSocketStream::from_raw_socket(TokioIo::new(upgraded), Role::Server, ...)` sous 10 s. L'adresse IP se lit sur le `TcpStream` avant TLS.
- Toute autre requête va aux fichiers. Chaque refus porte `Content-Length: 0` et `Connection: close`.
- `PUT` : `Content-Length` obligatoire (`411`, `chunked` compris), égal à la taille annoncée (`413`) ; chaque morceau lu sous 30 s, en `select!` avec la révocation de la session ; SHA-256 et écriture au fil de l'eau par `tokio::fs` ; renommage depuis `tmp/` à la fin ; le fichier temporaire s'efface au `Drop` si l'envoi n'a pas fini.
- `GET` : morceaux de 64 Kio par `StreamBody`, révocation vérifiée à chaque morceau.
- 4 transferts à la fois par session (`Semaphore`, `try_acquire_owned`), sinon `503`.
- Jeton : 32 octets tirés à la poignée de main, gardés par le hub avec un `watch` qui tombe au départ de la session. Le HTTP demande au hub « quelle session tient ce jeton ? », puis à la tâche de la base, par `rights.rs`, « cet utilisateur peut-il lire ce fichier, écrire cet envoi ? ». Le code HTTP ne décide rien.
- Jeton inconnu : une tentative ratée pour la limite par IP ; adresse bloquée : `429` (à valider par Bastien).
- `cancel_upload` reçu par le WebSocket coupe le `PUT` en cours de cet envoi (un `watch` par envoi), il ne se contente pas d'effacer ce qui est reçu.

Client (T81) :

- Feature `files` de `client-core` (`hyper` avec `http1` et `client`, `hyper-util`, `http-body-util`), tirée par le client graphique, jamais par le MCP ni le bot.
- Connexion : le `client_config` épinglé existant, `TlsConnector`, puis `hyper::client::conn::http1::handshake`. La tâche de connexion est interrompue quand son garde tombe. Une connexion par transfert, 4 au plus à la fois.
- Envoi : `StreamBody` sur des lectures de 256 Kio, progression comptée au passage, `Content-Length` explicite, jeton dans `Authorization: Bearer`.
- Annulation : lâcher la requête, interrompre la tâche de connexion (moins de 10 ms mesurés) **et** envoyer `cancel_upload`. Ne pas écrire le client HTTP à la main : son annulation n'était pas fiable (9 lentes sur 16).
- Téléchargement : itérer sur `body.frame()`, écrire dans le dossier choisi.

### Étape 49 — Protocole

- [ ] **T77** — Protocole 6. F229 à F262 (types et messages).
  - **Fichiers** : `crates/protocol/` ; corrections mécaniques des `match` dans `crates/server`, `client-core`, `client-cli`, `bot`, `mcp` ; `docs/PROTOCOL.md` (« Ordre de livraison »).
  - **Contenu** : tout « V1.6 — prévu (protocole 6) » : types validés à la construction, `ChatMessage.body` facultatif avec l'invariant « texte ou fichier », messages, erreurs, constantes, `PROTOCOL_VERSION = 6`. Le serveur rend les valeurs par défaut et répond `invalid_state` aux requêtes nouvelles ; migration des colonnes par défaut laissée aux tâches du serveur.
  - **Tests** : aller-retour JSON de chaque type et message ; bornes de chaque type (juste dedans, juste dehors) ; message sans texte ni fichier refusé ; `FileName` (séparateurs, `..`, contrôle, 255 et 256 caractères) ; `GifId` et `GifCursor` (caractères, longueurs) ; client en version 5 refusé.
  - **Refusé si** : un `_ =>` ajouté ; un état invalide représentable (miniature sans image, quota à 0, message vide).
  - **Dépend de** : T74.

### Étape 50 — Transport et fichiers des messages (2 agents)

- [ ] **T78** — Serveur : transport HTTP et fichiers des messages. F229 à F234, F236, F238, F245 (côté serveur).
  - **Fichiers** : `crates/server/` : `net/` (aiguillage, `net/http/`), `files/` (disque, envois, quota sans limites réglables), `chat/` (pièces jointes dans l'écriture, les pages, la suppression, l'index), `rights.rs`, `hub/`, `layout/` et `config/` (champ `files` du canal), migration `0009` ; `docs/PROTOCOL.md`.
  - **Contenu** : piste retenue par T76 ; `begin_upload` (cible `channel`), `cancel_upload`, `PUT` et `GET` au fil de l'eau, jeton de session, envois effacés à 10 minutes et à la fermeture ; `send_message.attachments`, `edit_message.remove_attachments`, effacement du disque à la suppression d'un message ou d'un canal ; `attachments` dans toutes les pages (comptés dans `MAX_PAGE_BYTES`) ; `set_channel_files` et le champ du fichier ; taille maximale par défaut ; noms de fichiers cherchés.
  - **Tests** (vrai serveur) : envoyer puis télécharger, contenu identique ; sans jeton, jeton d'une session fermée ; fichier d'un canal réservé demandé par un membre, d'un message sous le plancher, par un invité : `404` identique à un fichier inconnu ; taille juste au-dessous et juste au-dessus ; corps plus long et plus court qu'annoncé ; 5 fichiers acceptés, 6 refusés ; envoi d'une autre session, d'un autre canal, incomplet ; canal « admins » et « personne » ; fichier retiré par son auteur, par un autre, dernier fichier d'un message sans texte ; message supprimé : fichier absent du disque ; deux messages portant le même contenu, l'un supprimé : l'autre se télécharge toujours ; envoi abandonné effacé (horloge de test) ; 11ᵉ envoi en attente ; recherche par nom de fichier, droits compris ; en-tête trop long, méthode inconnue, corps muet ; WebSocket toujours servi sur le même port.
  - **Refusé si** : un corps gardé en mémoire ; un `GET` qui ne relit pas les droits ; un chemin de disque construit depuis un nom reçu.
  - **Dépend de** : T76, T77.
- [ ] **T79** — Client : préparation des images et fichiers joints au brouillon. F234, F235 (état), F239, F243 (noms).
  - **Fichiers** : `crates/client-core/` : `files/` (image, noms), `state/` et `app/` (fichiers joints d'un brouillon, leurs erreurs), `i18n/files.rs`, `i18n/mod.rs`, `Cargo.toml`.
  - **Contenu** : reconnaissance par signature ; orientation, retrait des métadonnées, réduction à 2 560 px, miniature à la taille retenue par T75, miniature fixe d'un GIF ; image illisible rendue comme fichier ordinaire ; nom sûr et nom libre dans un dossier ; état des fichiers joints (5 au plus, taille, doublon, canal sans droit) ; rien sur le réseau, rien dans `crates/client`. La préparation tourne hors de la tâche de l'interface.
  - **Tests** : JPEG avec EXIF et GPS : plus aucune métadonnée dans le résultat, orientation appliquée (les 8 valeurs) ; 2 560 px laissé, 2 561 px réduit, proportions gardées ; PNG avec transparence ; WebP ; GIF inchangé octet pour octet, miniature fixe ; fichier tronqué, faux PNG ; noms `../x`, `C:\x`, `CON`, vide, 300 caractères, `a.png` déjà pris trois fois ; sixième fichier, fichier trop gros, fichier vide.
  - **Refusé si** : une dépendance de décodage ajoutée au serveur ou à `crates/protocol` ; la mémoire d'une image de 8 000 px gardée après la préparation.
  - **Dépend de** : T75, T77.

### Étape 51 — Quotas et stockage, envoi et téléchargement (2 agents)

- [ ] **T80** — Serveur : quotas, stockage, nettoyage, rétention, alerte. F247, F255 à F260 (côté serveur).
  - **Fichiers** : `crates/server/` : `files/quota.rs`, `cleanup/` (nouveau), `storage/`, `hub/`, `rights.rs`, `config/` et `mirror/` (champs du canal, section `[storage]`, plan), migration `0010` ; `docs/PROTOCOL.md`.
  - **Contenu** : `set_storage_limits`, `set_channel_retention`, quotas dans la transaction qui réserve, `fetch_storage`, `plan_cleanup`, `apply_cleanup`, passe de rétention (démarrage, horaire, après réglage), `history_reset`, `storage_alert` et sa ligne de journal, sauvegarde avant de vider un canal, rétention raccourcie vue comme une suppression par le plan de configuration.
  - **Tests** (vrai serveur, horloge de test) : quota total et quota par membre, juste au-dessous et juste au-dessus ; deux envois simultanés sous un quota qui n'en accepte qu'un ; admin hors quota par membre ; chaque cible de nettoyage : plan égal à ce qui part ; message sans texte qui perd son dernier fichier ; épinglé épargné par la rétention, pas par « vider » ; rétention de 7 jours à 6 jours 23 h et à 7 jours 1 h ; `history_reset` reçu par un lecteur et pas par un membre d'un canal réservé ; alerte à 79 % et à 80 %, levée ensuite ; `deletions: "refuse"` ; membre refusé partout ; champs du fichier relus et réécrits, plan d'une rétention raccourcie.
  - **Refusé si** : la règle de ce qui part écrite deux fois ; la place du disque lue dans la tâche de la base.
  - **Dépend de** : T78.
- [ ] **T81** — Client : envoyer et télécharger. F235 à F238, F243 (côté client).
  - **Fichiers** : `crates/client-core/` : `files/transfer/`, `servers/`, `state/`, `app/` ; `crates/client/` : `views/composer_files.rs`, `views/composer.rs`, `views/chat.rs` (dépôt), `views/appearance.rs` (dossier), `views/channels.rs` ou la fenêtre du canal (réglage « Fichiers ») ; `i18n/files.rs`.
  - **Contenu** : piste retenue par T76 côté client ; `begin_upload` puis `PUT` avec progression et annulation, `send_message.attachments` ; retour du brouillon en cas d'échec ; « Joindre », dépôt, collage ; fichiers joints au-dessus de la saisie ; téléchargement vers le dossier choisi avec nom libre ; réglage du dossier ; réglage « Fichiers » du canal ; retrait d'un fichier en modifiant.
  - **Tests** : contre un vrai serveur : envoi de 1 et 5 fichiers, image préparée reçue sans métadonnées, annulation à mi-envoi, serveur coupé pendant l'envoi (brouillon rendu), refus du serveur (taille, droit) avec son texte ; téléchargement, nom déjà pris, dossier absent ; transport de test pour les états d'un envoi. Modèle : bouton absent là où je ne peux pas envoyer, texte du dépôt refusé.
  - **Refusé si** : un envoi qui bloque la tâche de l'interface ; un fichier lu en entier en mémoire pour l'envoyer ; une règle (droit, limite) recopiée dans `crates/client`.
  - **Dépend de** : T78, T79.

### Étape 52 — Banque de GIF, affichage (2 agents)

- [ ] **T82** — Serveur : banque de GIF. F248 à F254 (côté serveur).
  - **Fichiers** : `crates/server/` : `gifs/` (nouveau : `source.rs`, banque, source de test), `hub/`, `rights.rs`, `net/http/` (routes `/gifs/`), `config/` (`gif_library`), `cleanup/` et `files/quota.rs` (ligne de la banque), migration `0011` ; `docs/PROTOCOL.md`.
  - **Contenu** : trait `GifSource` et ses deux implémentations ; entrée automatique ; `fetch_gifs`, `send_gif`, `import_gif`, `rename_gif`, `remove_gif`, `set_gif_library` ; compteur d'envois ; la banque dans `fetch_storage` et dans le quota total.
  - **Tests** (vrai serveur) : GIF d'un canal ouvert : entre ; d'un canal réservé : n'entre pas ; même fichier deux fois : une entrée ; faux GIF (extension seule) ; GIF retiré puis renvoyé : ne rentre pas, importé : rentre ; ordre « les plus envoyés » ; recherche pliée, par début de mot ; pagination par curseur sur 60 GIF, curseur illisible ; `send_gif` : pièce jointe ordinaire, droits du canal, quota du membre ; GIF retiré : le message envoyé se télécharge toujours ; banque désactivée ; membre refusé ; les mêmes parcours contre la source de test, par le code appelant.
  - **Refusé si** : le code appelant qui connaît SQLite, ou le trait qui connaît les droits ; un `GifId` qui laisse lire un `FileId`.
  - **Dépend de** : T80.
- [ ] **T83** — Client : miniatures, cartes, visionneuse. F240 à F244, F246, F247 (côté client), F193 (extrait).
  - **Fichiers** : `crates/client-core/` : `state/chat.rs`, `app/thread/`, `app/view/`, `files/` (miniatures chargées) ; `crates/client/` : `views/attachments.rs`, `views/image_viewer.rs`, `views/message.rs`, `views/replies.rs`, `views/pins.rs`, `views/search_results.rs`.
  - **Contenu** : cache retenu par T75 ; miniatures à place réservée, chargées près de la zone visible ; GIF selon T75 ; cartes et téléchargement ; visionneuse (flèches, Échap, « Enregistrer sous ») ; extraits des messages sans texte ; `history_reset`.
  - **Tests** : modèle : place réservée d'après les dimensions (bornées), ordre des images de la visionneuse, extrait d'un message sans texte, fichier retiré par `message_edited`, rechargement sur `history_reset`, canal sans mise en forme. Mesure : celle de T75 (a) et (b) refaite dans le vrai client par un point d'entrée de test, sans clic simulé ; sinon « non mesuré » et un essai à la main.
  - **Refusé si** : `img()` sans le cache retenu ; l'image en grand chargée hors de la visionneuse.
  - **Dépend de** : T75, T81.

### Étape 53 — GIF et stockage dans le client (2 agents)

- [ ] **T84** — Client : onglet GIF et gestion de la banque. F250 à F252, F254 (côté client).
  - **Fichiers** : `crates/client-core/` : `app/` (état de l'onglet), `servers/`, `i18n/gifs.rs` ; `crates/client/` : `views/gif_picker.rs`, `views/emoji_picker.rs`, `views/admin_gifs.rs`, `views/admin.rs`.
  - **Contenu** : onglet « GIF » (plus envoyés, recherche, pages), envoi par un clic ; onglet admin « GIF » (import multiple, renommer, retirer, activer ou désactiver).
  - **Tests** : contre un vrai serveur : page, recherche, envoi en réponse, import de 3 GIF dont un faux ; modèle : onglet absent (banque désactivée, canal sans droit), une demande à la fois rattachée par son `request_id`.
  - **Dépend de** : T82, T83.
- [ ] **T85** — Client : stockage, rétention, quotas, alerte. F255 à F260 (côté client).
  - **Fichiers** : `crates/client-core/` : `app/` (état de l'onglet, aperçu d'un nettoyage), `servers/`, `i18n/storage.rs` ; `crates/client/` : `views/admin_storage.rs`, `views/admin.rs`, la fenêtre du canal (rétention), bandeau d'alerte.
  - **Contenu** : onglet « Stockage » ; quatre nettoyages avec aperçu et confirmation ; rétention par canal avec aperçu quand elle raccourcit ; quotas ; bandeau et son lien.
  - **Tests** : contre un vrai serveur : chiffres lus, nettoyage confirmé, annulé ; modèle : tailles affichées (octets, Ko, Mo, Go, en français et en anglais), bandeau montré aux seuls admins, aperçu périmé redemandé.
  - **Dépend de** : T80, T81.

### Étape 54 — Bot et MCP, retours de la séance (2 agents)

- [ ] **T86** — Bot et MCP. F261, F262.
  - **Fichiers** : `crates/bot/`, `crates/mcp/`, `crates/client-core/src/admin_tools/` ; `docs/MCP.md`, `docs/BOT.md`.
  - **Contenu** : noms de fichiers dans le contexte du bot ; outils « stockage », « préparer un nettoyage », « appliquer un nettoyage » (`allow_deletions`) ; réglages de la V1.6 par la configuration.
  - **Tests** : contexte d'un message avec image et fichier ; nettoyage refusé sans `allow_deletions`, fait avec ; confirmation du bot avant un nettoyage ; identité non admin refusée ; aucun transfert de fichier dans l'arbre de dépendances du bot et du MCP.
  - **Dépend de** : T80.
- [ ] **T87** — Retours RS5 à RS7. F263 à F265. Client seul.
  - **Fichiers** : `crates/client/` (`views/call_share.rs`, `views/window_controls.rs`, `views/viewer.rs`, `views/viewer_window.rs`), `crates/platform/` si le plein écran sous Windows le demande.
  - **Contenu** : boutons du partage réduits à leur icône quand la place manque ; boutons de la fenêtre sous Windows ; plein écran sous Windows.
  - **Tests** : règle pure « texte ou icône selon la largeur » ; métriques des boutons Windows. Le reste est un essai à la main sous Windows ([v1.6/essais.md](v1.6/essais.md)) : non vérifiable sur le Mac.
  - **Refusé si** : `crates/protocol` ou `crates/server` touchés ; RS2 ou l'écran d'administration touchés.

### Étape 55 — Recette

- [ ] **T88** — Recette V1.6 et version `0.6.0-beta.1`.
  - **Contenu** : [v1.6/recette.md](v1.6/recette.md) (traçabilité exigence → test, messages du protocole 6 → test, mesures, relecture de la spec contre le code, écarts) ; section « prévu » de `PROTOCOL.md` fondue dans le corps ; image Docker mesurée ; essais à la main rangés dans [v1.6/essais.md](v1.6/essais.md) et [ESSAIS.md](ESSAIS.md), avec les « Choix à valider (V1.6) » ; `README.md` ; version et tag.

## Boucle de travail

Le chef d'orchestre (session principale) ne code pas les tâches lui-même :

1. Il lance un agent Opus par tâche (deux en parallèle quand l'étape le prévoit), avec la tâche, les exigences F concernées et les fichiers autorisés.
2. L'agent implémente, fait passer `cargo fmt`, `cargo clippy` et `cargo test`, lance le skill `code-review` sur ses changements (depuis `HEAD`), corrige ce qu'il juge fondé, puis rend la main avec un rapport : ce qui est fait, ce qui ne l'est pas, les remarques de revue écartées et pourquoi. Il ne commite pas.
3. Pour une grosse tâche seulement (protocole, serveur ou droits touchés, plusieurs crates, ou plus de 300 lignes de diff), un sous-agent Fable relit le diff sans voir ce rapport : exigences F, `CLAUDE.md`, « Refus à la relecture » de la version en cours. Ce qu'il trouve de fondé retourne à l'agent Opus. Sinon, le chef d'orchestre passe directement au point 4.
4. Le chef d'orchestre vérifie : relit le diff, relance build, lint et tests lui-même, compare aux exigences F. Si c'est insuffisant, il renvoie l'agent corriger.
5. Il coche la tâche, la déplace dans `historique.md` du dossier de la version en cours, note les décisions dans son `decisions.md` et les essais à la main dans son `essais.md`, avec une ligne dans la liste vivante [ESSAIS.md](ESSAIS.md), commite, pousse sur `main`, supprime le worktree de l'agent (`git worktree remove`, la branche reste), puis lance la tâche suivante. Filet de sécurité : `scripts/clean-worktrees.sh`, lancé par un hook Claude local, retire les worktrees propres déjà fusionnés et vide le `target/` des autres après une heure sans activité.
