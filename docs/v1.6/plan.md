# Disvoice V1.6 — Plan d'implémentation

Partie V1.6 de [PLAN.md](../PLAN.md).

## V1.6

Fichiers et stockage : images, pièces jointes, banque de GIF du serveur, vue et nettoyage du stockage, rétention, quotas. Exigences F229 à F265 de [SPEC.md](../SPEC.md), F30, F33, F34, F61, F76, F83, F84, F87 à F90, F93, F96, F193, F200, F203 et F221 étendues. Choix fonctionnels arrêtés : `docs/v1.6/spec.md`, qui fait foi. Protocole 6 : [PROTOCOL.md](../PROTOCOL.md) (section « prévu » fondue dans le corps par T88). Version visée à la fin : `0.6.0-beta.1`.

La V1.5 est dans [v1.5/plan.md](../v1.5/plan.md).

### Reprise — état au 14/12/2026

**T74 à T88 sont faites.** Le tag `v0.6.0-beta.1` est posé sur `191037c` (fusion de T88, CI verte) et poussé le 14/12/2026 ; sa release est restée incomplète (job macOS Intel en échec dans Homebrew : ni `.dmg` universel ni release GitHub). Version `0.6.0-beta.2`, décidée par Bastien le 14/12/2026 : `beta.1` + le test de téléchargement corrigé + le workflow Release réparé, sans changement du client ni du serveur (voir [historique.md](historique.md)). Le tag `v0.6.0-beta.2` est posé sur `bb1dbd4` (CI verte) et poussé le 14/12/2026 ; sa release est complète : image du serveur (`amd64`, `arm64`) sur Docker Hub, `.dmg` universel et `.zip` Windows sur la release GitHub. Retours d'essais du 15/12/2026 (étape 56) : T89 à T92, T94 et T95 faits, version `0.6.0-beta.3` dans `Cargo.toml`, sans tag, protocole 7 ; T93 (mesure) reste. Recette : [v1.6/recette.md](recette.md). Code des deux prototypes : branche `proto/v1.6`, non fusionnée, à garder pour mémoire.

**Reste à Bastien** :

- la séance d'essais à la main : [ESSAIS.md](../ESSAIS.md), en commençant par T71.1 à T71.3, puis la section V1.6 ; rien de la V1.6 n'a été vu à l'écran par un humain ;
- les « Choix à valider (V1.6) », à la fin de [v1.6/essais.md](essais.md), dont deux points à trancher sur la banque de GIF (hors quota par membre ; liste refusée à l'admin quand elle est désactivée) et le rendu des trois écarts de la recette corrigés par T88 (essais T88.1 à T88.3) et la mémoire du serveur pendant des envois (T88.4).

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

Code jetable, dans des `examples/` sur une branche `proto/v1.6` qui n'est pas fusionnée. Seules les mesures entrent dans [v1.6/decisions.md](decisions.md). Relevé du 10/12/2026 dans les sources de GPUI 0.2.2 (`docs/v1.6/spec.md` § 3) : une image peut être libérée, mais seulement par un cache d'images attaché à la vue (`img()` sans cache garde tout jusqu'à la fermeture) ; un GIF animé est décodé en entier (400×300 sur 100 images : environ 48 Mo). Le serveur n'a aujourd'hui aucune bibliothèque HTTP ; `httparse` est déjà dans l'arbre par `tungstenite`.

| Prototype | Ce qu'on mesure | Critère de réussite | Repli si le critère n'est pas atteint |
| --- | --- | --- | --- |
| **T75** — mémoire des images dans GPUI | Fenêtre de 1440×900, fil en `list` virtualisée (comme T56). (a) Fil de 200 messages portant chacun une miniature de 400 px (JPEG et PNG mêlés), parcouru de bout en bout par défilement piloté, puis quitté (vue remplacée). (b) Visionneuse ouverte sur une image de 2 560 px puis fermée, 20 fois. (c) 10 GIF animés visibles à la fois (400×300, 100 images chacun). Mémoire lue par le processus lui-même (empreinte physique), avant, pendant, après. | (a) Pic < 150 Mo ; fil quitté : retour à moins de 10 Mo du départ ; intervalle p95 entre deux dessins < 16,7 ms pendant le défilement ; aucune miniature absente d'une capture prise à l'arrêt. (b) Après 20 fois : moins de 10 Mo au-dessus du départ. (c) Pic < 150 Mo avec les 10 GIF animés ; GIF sortis de la zone visible : mémoire rendue. | Dans l'ordre de `docs/v1.6/spec.md` § 3 : (1) notre propre cache, qui ne garde que les images visibles et leurs voisines ; (2) miniatures plus petites (320 px, puis 240 px) ; (3) GIF figés dans le fil (leur miniature fixe), animés seulement au survol ou dans la visionneuse ; (4) miniatures affichées au clic. Aucun repli ne tient : arrêt complet. |
| **T76** — HTTP sur le port du WebSocket | Vrai serveur de test, TLS, boucle locale. Pistes : (A) `hyper` 1.x côté serveur, passage en WebSocket par `hyper::upgrade` vers `tokio-tungstenite` ; (B) lecture de l'en-tête avec `httparse`, WebSocket rendu à `tokio-tungstenite` avec les octets déjà lus, HTTP/1.1 minimal écrit par nous. Côté client : connexion `tokio-rustls` existante (empreinte épinglée), avec `hyper` client (A) ou une requête écrite à la main (B). | 1 000 connexions WebSocket et 1 000 requêtes HTTP mêlées : 0 échec, et les tests d'intégration existants du serveur passent sur l'écoute du prototype. Envoi puis téléchargement de 100 Mo : contenu identique (SHA-256), plus de 100 Mo/s, moins de 32 Mo ajoutés à la mémoire du serveur pendant 5 envois à la fois. Pendant ces 5 envois : aller-retour d'une requête WebSocket p95 < 50 ms. Annulation à mi-envoi : fichier temporaire effacé en moins de 1 s. En-tête de 9 Kio, envoi sans longueur, corps muet 30 s : connexion fermée, rien gardé. Image Docker (musl) < 50 Mo avec la dépendance ; `disvoice-mcp` et `disvoice-bot` se compilent toujours sans chaîne audio ni OpenSSL. | Piste B si la piste A cède sur l'image, la mémoire ou le passage en WebSocket ; piste A si l'on a commencé par B. Aucune des deux ne tient : arrêt complet (un second port ou des fichiers dans le WebSocket sortent de la spec : à trancher par Bastien). |

T75 est mesuré sous macOS par l'agent, fenêtre ouverte le moins longtemps possible, sans clic ni frappe simulés (défilement piloté par le code du prototype). Le rendu sous Windows (GIF, WebP) est un essai à la main ([v1.6/essais.md](essais.md)) : la V1.6 ne l'attend pas, et le repli du tableau s'applique à la tâche concernée si l'essai échoue.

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

Ceux des versions précédentes s'appliquent ([v1.2/plan.md](../v1.2/plan.md) à [v1.5/plan.md](../v1.5/plan.md)), avec `docs/v1.6/spec.md` comme périmètre. S'ajoutent :

- Un port de plus, des octets de fichier dans le WebSocket, un jeton dans une adresse, un fichier servi sans jeton ou sans relire le droit de lire son message.
- Le serveur qui décode une image (sauf la première image d'un GIF du dossier de dépôt, T98, tranché par Bastien le 18/12/2026), lit un fichier envoyé au-delà de sa signature GIF, garde un fichier entier en mémoire, ou contacte un site extérieur ; le client qui contacte autre chose que son serveur pour un fichier ou un GIF.
- Un droit, un quota ou une règle de rétention décidés ailleurs que dans `rights.rs`, `files/quota.rs` et `cleanup::plan`, ou écrits deux fois ; une limite tenue par le client seul (5 fichiers, taille, quotas, droit du canal).
- Un quota vérifié hors de la transaction qui réserve ; un test de limite qui ne tente pas le cas juste au-dessus et juste en dessous.
- Un nom de fichier reçu utilisé comme chemin sans passer par la fonction de nom sûr ; un fichier écrit hors du dossier de téléchargement ; un fichier ouvert ou exécuté par le client.
- Une image envoyée avec ses métadonnées, ou une préparation d'image faite dans `crates/client`.
- Une suppression (nettoyage, rétention raccourcie) faite sans avoir montré ce qui part, ou sans `allow_deletions` dans le MCP ; un message épinglé touché par la rétention.
- Dans le protocole ou le client, un GIF désigné par un `FileId`, ou quoi que ce soit qui dise d'où vient un GIF ; du code d'une banque externe, un client HTTP sortant, une clé d'API, un réglage qui la prépare, un mode « lien ».
- Hors de `docs/v1.6/spec.md` : spoiler sur une image, zoom, réduction des GIF, lecture des images par le bot, lien public, favoris de GIF, sauvegarde et restauration des fichiers, aperçu de PDF ou de vidéo, lecteur audio.
- Une dépendance ajoutée sans ligne dans [v1.6/decisions.md](decisions.md) ; l'image Docker au-dessus de 50 Mo ; le client au-dessus de 150 Mo.
- Une tâche construite sur un prototype sans ses chiffres, ou sur une piste que le prototype a écartée.
- Un essai à la main, un rendu ou une mesure déclarés vérifiés sans l'avoir été ; un clic ou une frappe simulés sur la machine de Bastien.
- Pour T74 seulement : tout changement autre que commentaires, journaux, erreurs internes et noms de tests.

### Étape 47 — Code en anglais

T74 est faite : voir [v1.6/historique.md](historique.md).

### Étape 48 — Prototypes (2 agents)

T75 et T76 sont faites : voir [v1.6/historique.md](historique.md). Mesures dans [v1.6/decisions.md](decisions.md).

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
- Mesure refaite dans le vrai client (T83 ; T84 pour l'onglet GIF) avec les critères ci-dessus, plus p95 entre deux dessins < 16,7 ms et aucune miniature absente. Un seuil dépassé de moins de 20 % : le chiffre est noté « à valider par Bastien » dans [v1.6/decisions.md](decisions.md) et la tâche continue ; au-delà, la tâche est BLOQUÉE.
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

T77 est faite : voir [v1.6/historique.md](historique.md).

À savoir pour les tâches suivantes :

- Les requêtes du protocole 6 sont dans `FileRequest` (`crates/protocol/src/messages/file_requests.rs`), portées par `ClientMessage::Files`. Le serveur répond aujourd'hui `invalid_state` à `ClientMessage::Files(_)` (`net/dispatch.rs`) : T78, T80 et T82 le remplacent par un `match` exhaustif sur `FileRequest`.
- `MessageContent::body_text()` rend `""` pour un message sans texte. Une quinzaine d'appels s'en servent (bot, copie du texte, début de modification, recherche) : T78 (index de recherche, noms de fichiers), T81 et T83 (extraits, modification) les revoient un par un.
- `FileToken` se compare par un `PartialEq` dérivé, pas à temps constant : T78 retrouve la session par une table indexée par le jeton, ou compare à temps constant.

### Étape 50 — Transport et fichiers des messages (2 agents)

T78 est faite : voir [v1.6/historique.md](historique.md). À savoir pour T80, T81 et T82 :

- Le délai sans progression d'un transfert (30 s) se règle en test par `ServerOptions::transfer_idle_timeout`.
- `BlobStore` n'a pas encore de méthode « place libre » : T80 l'ajoute (vrai disque et version mémoire). `Files` et `Context` tiennent un `DiskBlobs` concret ; le cycle de vie (`sweep`, `settle`, `start`) est générique sur le trait.
- Un `PUT` est refusé dans cet ordre : chemin, jeton (`401`), place (`503`), longueur absente (`411`), envoi inconnu ou expiré (`404`), partie reçue ou en cours (`409`), longueur différente (`413`).
- Le ramassage des fichiers que plus rien ne référence passe par une seule porte (`files/lifecycle.rs`) : un nettoyage ou la rétention (T80) l'appellent, ils n'effacent pas eux-mêmes.
- La signature GIF n'est pas lue (T82). La taille maximale n'est pas réglable (T80).

T79 est faite : voir [v1.6/historique.md](historique.md). À savoir pour T81 :

- La préparation est dans `client-core/src/files/` (`picture.rs`, `encode.rs`, `thumbnail.rs`, `attach.rs`, `name.rs`), derrière la feature `files` de `client-core`, que `share` active : T81 y ajoute le transport.
- `free_name`, `Thumbnail::bytes` et `ReadyFile::content` attendent T81 sous un `expect(dead_code)` : à retirer quand ils servent.
- `ComposerView.files` porte déjà les fichiers joints (nom, détail, miniature, « Retirer ») : T81 n'a qu'à les dessiner.
- `upload_name` ne change un nom que pour en faire un `FileName` valide ; `safe_file_name` est la règle de la réception.

### Étape 51 — Quotas et stockage, envoi et téléchargement (2 agents)

T80 est faite : voir [v1.6/historique.md](historique.md). À savoir pour T82, T85 et T86 :

- `cleanup::plan` est la seule fonction qui dit ce qui part ; la passe de rétention est une seule tâche (`cleanup/retention.rs`) qu'on déclenche par `context.retention.request()`, elle travaille par pages de 1 000 messages et part après la réponse à un réglage.
- Pas de garde contre un plan périmé dans le protocole : `apply_cleanup` recalcule, `cleanup_applied` dit ce qui est parti. T85 redemande l'aperçu s'il a vieilli avant de confirmer, et affiche ce qui est réellement parti.
- Les octets d'un plan sont ceux des pièces jointes, pas ceux que le disque rendra.
- `gif_library_bytes` vaut 0 et la clé `gif_library` du fichier de configuration n'existe pas : T82 les branche (ligne de la banque dans `fetch_storage` et dans le quota total).
- Un quota va de 1 octet à 2^63 − 1 octets ; au-delà : `malformed_message`, ou une erreur de validation sur le champ du fichier.

T81 est faite (le collage d'un fichier copié est retiré de la V1.6, tranché par Bastien) : voir [v1.6/historique.md](historique.md). À savoir pour T83, T84 et T85 :

- Une carte de fichier lit `MessageFileView` (`ChatView.files` : message, fichier, nom, taille, `download: Option<DownloadView>`). T83 peut le déplacer dans `MessageView`.
- « Télécharger » envoie `FilesIntent::Download(file)` ; pendant le téléchargement (`running`), « Annuler » envoie `FilesIntent::CancelDownload(file)` ; la barre lit `DownloadView.permille` et `detail`.
- Les miniatures passent par le même `FileTransport` et la même file (4 transferts à la fois par serveur, envois et téléchargements confondus). Un `401` coupe tous les transferts jusqu'au `welcome` suivant : ne rien relancer avec l'ancien jeton.
- `app/model/mod.rs` et `app/model/admin.rs` sont à 400 lignes : toute tâche qui y ajoute une ligne en sort d'abord quelque chose.

### Étape 52 — Banque de GIF, affichage (2 agents)

T82 est faite : voir [v1.6/historique.md](historique.md). À savoir pour T84, T85 et T86 :

- `fetch_gifs` répond un `gifs` après l'`ack`, par pages de 24. Le curseur se renvoie tel quel et ne vaut que pour sa liste (les plus envoyés, ou une recherche donnée) ; ailleurs, `malformed_message`. Rien n'est diffusé quand le contenu de la banque change : redemander une page à l'ouverture de l'onglet.
- Miniature et contenu : `GET /gifs/<id>/thumbnail` et `GET /gifs/<id>`, avec le jeton de fichier ; `404` si le GIF est retiré ou la banque désactivée.
- `send_gif` produit un `message_created` ordinaire, fichier nommé `<nom>.gif`. Refus possibles : `files_not_allowed`, `not_found`, `storage_quota_reached`, `gif_library_disabled`.
- Import par un admin : `begin_upload` de cible `gif_library`, annoncé image au format `gif` avec miniature, les deux parties envoyées, puis `import_gif`. Un fichier qui n'est pas un GIF est refusé par `not_a_gif`.
- Pour qu'un GIF envoyé comme fichier entre dans la banque, le client doit l'annoncer en image au format `gif`, avec sa miniature.
- `gif_library` est dans `welcome` ; `gif_library_changed` est diffusé à tous, même si l'état ne change pas.
- Banque désactivée : `fetch_gifs` est refusé à tous, admins compris (à trancher par Bastien, voir [v1.6/decisions.md](decisions.md)).
- `fetch_storage` : `gif_library_bytes` compte le contenu et la miniature des GIF de la banque, même partagés avec des messages ; `files_bytes` les compte aussi. Les deux lignes ne s'additionnent pas (T85).
- La migration `0011` vide les envois en attente à la mise à jour.

T83 est faite : voir [v1.6/historique.md](historique.md). À savoir pour T84 et T85 :

- Le cache d'images est `PictureCache` (`crates/client/src/views/attachments/cache.rs`), balayé dans `Root::render` ; ce qui est dessiné passe par `near.rs`, qui envoie l'ensemble des images proches au modèle. Le décodage (image fixe, GIF image par image) et la règle de taille (`PictureUse`) sont dans `client-core/src/files/display/`. T84 réutilise tout cela pour l'onglet GIF : pas de second cache.
- Un seul GIF animé à la fois, après 180 ms de survol ; aucun pendant que la visionneuse est ouverte.
- La clé d'une image porte le serveur ; les `FileId` sont propres à chaque serveur : toute intention qui survit à un changement d'écran porte le serveur et le canal (comme `PictureIntent::SaveAs`).
- Le mode de mesure (`--measure-pictures`) est derrière la feature `measure` de `disvoice-client` et de `client-core` ; seul `cargo clippy -p disvoice-client --features measure --all-targets -- -D warnings` le vérifie. **Aucune mesure ne peut tourner pendant que Bastien utilise la machine** : une fenêtre ordinaire recouverte n'est plus dessinée par macOS, et un panneau flottant prend le clavier. La mesure de T84 est donc « non mesuré », avec un essai à la main, sauf si Bastien laisse la fenêtre visible.
- Le banc de mesure sert les images depuis la mémoire : il ne mesure ni la file de transferts ni le réseau.

### Étape 53 — GIF et stockage dans le client (2 agents)

T84 est faite : voir [v1.6/historique.md](historique.md). Mémoire de l'onglet GIF non mesurée (essai T84.5).

T85 est faite : voir [v1.6/historique.md](historique.md). À savoir pour T88 :

- Une demande dont on attend la réponse passe par `Command::Ask` (`servers/replies.rs`, `runtime/asks.rs`, `model/asked.rs`) : la réponse revient rattachée à son numéro. T84 s'en sert aussi.
- L'horloge du modèle passe par `app/clock.rs` (`Clock`, `SystemClock`, `TestClock` en test).

### Étape 54 — Bot et MCP, retours de la séance (2 agents)

T86 est faite : voir [v1.6/historique.md](historique.md).

T87 est faite, en avance (elle ne dépendait de rien) : voir [v1.6/historique.md](historique.md). Rien n'en est vérifié sous Windows : essais T87.1 à T87.8.

### Étape 55 — Recette

- [x] **T88** — Recette V1.6 et version `0.6.0-beta.1`. Faite : voir [v1.6/historique.md](historique.md).
  - **Contenu** : [v1.6/recette.md](recette.md) (traçabilité exigence → test, messages du protocole 6 → test, mesures, relecture de la spec contre le code, écarts) ; section « prévu » de `PROTOCOL.md` fondue dans le corps ; image Docker mesurée ; essais à la main rangés dans [v1.6/essais.md](essais.md) et [ESSAIS.md](../ESSAIS.md), avec les « Choix à valider (V1.6) » ; `README.md` ; version et tag.

### Étape 56 — Retours d'essais du 15/12/2026

Retours R1 à R11 : [v1.6/spec.md § 8](spec.md#8-retours-dessais-du-15122026), exigences F266 à F276. Version `0.6.0-beta.3` à la fin, sans tag.

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 56 | T89 — protocole et serveur : R2, R5, R6 | T90 — serveur : R9 (dossier de GIF) |
| 57 | T91 — client, onglets « Stockage » et « Canaux » : R2, R5, R6, R7 | T92 — client, saisie, visionneuse, cartes, GIF : R1, R3, R4, R8 |
| 57 bis | T95 — client : curseur clignotant (R10) et Tab qui présélectionne (R11), après T92 | — |
| 58 | T93 — mesure de la mémoire des GIF animés (R8) : lancée à part, par son propre `/goal`, machine libre | — |
| 59 | T94 — recette et version | — |

- [x] **T89** — Protocole 7 et serveur : seuil d'alerte, quota total verrouillé par l'environnement (R2, R5, R6 ; F267, F270, F271). Faite : voir [v1.6/historique.md](historique.md).
- [x] **T90** — Dossier de dépôt de GIF (R9, F274). Faite : voir [v1.6/historique.md](historique.md).
- [x] **T91** — Client, onglets « Stockage » et « Canaux » : bandeau fermable, seuil, quota en lecture seule, rétention lisible, débordements (R2, R5, R6, R7 ; F267, F270, F271, F272). Faite : voir [v1.6/historique.md](historique.md).
- [x] **T92** — Client : bouton « + », visionneuse, « afficher dans le dossier », GIF animés par défaut (R1, R3, R4, R8 ; F266, F268, F269, F273). Faite : voir [v1.6/historique.md](historique.md).
- [ ] **T93** — Mesure : mêmes critères et protocole que T75 et T83 (`docs/v1.6/mesures-t83/`), GIF animés par défaut, puis réglage désactivé. Replis dans l'ordre : GIF visibles seulement animés ; nombre d'animations plafonné ; « au survol » par défaut en gardant le réglage (à dire à Bastien). Sans clic ni fenêtre déplacée ; Bastien n'utilise pas la machine pendant la mesure.
- [x] **T95** — Client : curseur clignotant et Tab qui présélectionne (R10, R11 ; F275, F276). Faite : voir [v1.6/historique.md](historique.md).
- [x] **T94** — Recette (T93 faite à part ; sa ligne de recette est complétée quand elle est faite) : traçabilité F266 à F276, essais à la main dans `essais.md` et `ESSAIS.md`, version `0.6.0-beta.3` (pas de tag). Faite : voir [v1.6/historique.md](historique.md).


### Étape 57 — Retours d'essais du 18/12/2026

Retours B1 à B3 de la séance macOS sur `0.6.0-beta.3` : [essais.md](essais.md#retours-du-18122026-séance-macos-060-beta3). Une tâche par retour, en parallèle. Version `0.6.0-beta.4` à la fin, sans tag. B2 (carrés gris de la banque de GIF) était X7 : tranché par Bastien pendant l'étape, tâche T98.

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 57 | T96 — serveur : B1 | T97 — client, visionneuse : B3 |
| 57 | T98 — serveur, dossier de GIF : B2 (X7) | — |

- [x] **T96** — Serveur : envoi de fichiers qui échoue après un premier succès (B1). Faite : voir [v1.6/historique.md](historique.md).
- [x] **T97** — Client : visionneuse qui ne réduit pas et ne centre pas une grande photo (B3). Faite : voir [v1.6/historique.md](historique.md).
- [x] **T98** — Serveur : vraie miniature des GIF du dossier de dépôt (B2, X7 tranché par Bastien le 18/12/2026). Faite : voir [v1.6/historique.md](historique.md).
