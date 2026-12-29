# Disvoice V1.9 — Décisions et mesures

Partie V1.9 de [DECISIONS.md](../DECISIONS.md).

## V1.9 — relevé du code (21/12/2026)

Deux analyses en lecture seule (serveur ; protocole et client), menées par des agents. L'orchestrateur n'a recoupé dans le code que les points marqués ✔ ; le reste est à confirmer par la tâche qui s'en sert.

Serveur :

- **Chemin d'un message** : `chat/mod.rs` (`post`, `edit`, `delete`) appelle `chat/store.rs` (règles pures, traits `MessageReader` et `MessageWriter`, deux implémentations : `storage/sqlite/chat.rs` et `storage/memory/chat.rs`), puis diffuse par `chat/audience.rs`. `broadcast(context, channel, About::Message(id), …)` choisit déjà les destinataires d'un canal comme d'une conversation : c'est la fonction à réutiliser pour un aperçu. Réactions et épinglés donnent le modèle « un champ du message et un événement à part ». `store::edit` ne rend pas l'ancien texte.
- **Liens** : le serveur dépend déjà de `crates/text` (`code_ranges`, recherche) mais n'analyse aucun lien. `links::find_links` est `pub(crate)` ; aucune fonction publique ne donne le premier lien hors code ni son spoiler. `plain()` (mise en forme désactivée) rend actif un lien entre accents graves. La mise en forme d'un canal est dans `ChannelInfo.formatting`, pas dans `ChannelPolicy`.
- **Fichiers** : blobs par SHA-256 sous `<data>/files/`, table `blobs(hash, size, refs)`, `refs` tenu par déclencheurs (`attachments`, `uploads`, `users`, `settings`). `files::collect` efface ce qui est à `refs = 0`, mais `chat::delete` et `cleanup/apply.rs` ne l'appellent que si le message avait des pièces jointes : un message avec aperçu et sans fichier laisserait son image jusqu'au redémarrage. `stored_bytes` additionne tous les blobs : toute image entre dans le quota total.
- **HTTP** : `hyper` http1 direct, sur le port TLS du WebSocket (`net/http/`). `GET /files/<id>` relit le droit de lire à chaque requête (`files::readable_file`), 404 si refusé ; `AvatarId` est un identifiant aléatoire de 32 caractères. 4 transferts à la fois par session.
- **Le serveur décode déjà des images** ✔ : la première image des GIF du dossier de dépôt (T98, `gifs/deposit/first_frame.rs`, `preview.rs`, `thumbnail.rs`), dimensions lues avant décodage, plafonds de mémoire, `spawn_blocking`, panique rattrapée par `JoinError`. « Le serveur ne décode aucune photo » du plan V1.8 ne valait donc que pour les envois des clients. `image` 0.25.10 n'a que `jpeg` et `png` côté serveur ✔ ; `files/signature.rs` reconnaît GIF, PNG, JPEG et WebP par le contenu.
- **Réglages** : table `settings` à une ligne ; les listes ont leur table (`admin_keys`, `profile_links`). Fichier TOML : `config/document.rs`, `parse.rs`, `vocabulary.rs`, `render/blocks.rs`, `describe.rs`, `diff.rs` (`Change`, `is_deletion` exhaustif), `provisioning/apply/features.rs`. Réglages changés depuis le client par une requête dédiée : nom, mot de passe, canaux, limites de stockage, banque de GIF (`SetGifLibrary`, `touches_config`, diffusion). `[profile]` et `[direct_messages]` ne se changent que par le fichier ou `apply_config`. Dernière migration : `0020` ✔.
- **Bandeau F134** : `ProfileEvent::ProfileModerated { action }`, envoyé à la cible seule, rien de gardé hors ligne. Une suppression de message par un admin n'annonce rien.
- **Débit** : `throttle.rs` (GCRA pur, instant en paramètre) et `auth/limiter.rs` (fenêtre par IP, bornée à 4 096 entrées) ; horloge par trait (`clock.rs`, `ManualClock`). Aucun limiteur par membre.
- **Tâches** : thread SQLite unique, file non bornée ; tâches périodiques « non démarrée → lancée → `stop` » (rétention, dépôt des GIF, miroir) ; rien n'attend une tâche lancée par une requête ; aucune file bornée à N éléments.
- **Dépendances** ✔ : pas de client HTTP ni de `webpki-roots` dans le serveur. Dans `Cargo.lock` : `hyper` 1.13.0, `rustls` 0.23.46, `tokio-rustls` 0.26.6, `webpki-roots` 1.0.12, `url` 2.5.9, `flate2` 1.1.11, `encoding_rs` 0.8.44, `image-webp` 0.2.4, `reqwest` 0.13.5 (bot seulement). Absents : résolveur DNS, analyseur HTML, `brotli`, `zstd`. Aucun `panic = "abort"` ✔. Image Docker `FROM scratch` (musl) : pas de magasin de certificats, DNS par `getaddrinfo`.
- **Sortie réseau** : une seule aujourd'hui, le DNS de sa propre adresse (`announce/resolver.rs`, trait `Resolve`, 5 s).
- **Tests** : `tests/common/mod.rs` démarre un vrai serveur sur un port libre ; `ServerOptions` a des champs publics, bon endroit pour injecter résolveur et connecteur. Pas de faux site HTTP côté serveur (le bot en a un, `bot/tests/providers.rs`).
- **Fichiers au bord de 400 lignes** : `rights.rs` 399 ✔, `protocol/messages/server.rs` 398, `types/text.rs` 395, `config/describe.rs` 393, `server.rs` 392, `chat/store.rs` 391, `view.rs` 391, `messages/client.rs` 390, `provisioning/mod.rs` 390.

Protocole et client :

- **Protocole 9** ✔ (`constants.rs`), figé par trois tests. `ChatMessage` est construit à la main dans une cinquantaine de fichiers, surtout des tests. Événements d'après coup : `MessageEdited` (déjà émis sans changer `edited_at` par un nettoyage), réactions, épinglés. `ServerFeatures { direct_messages, groups, server_photo }` dans `welcome` et `server_features_changed`. `StorageReport` a un champ par ligne. Pages d'historique raccourcies à 48 Kio.
- **Spoilers** : pas d'identifiant ; un spoiler est désigné par son rang dans le document, compté par le client (`client-core/app/view/rich.rs`), et les révélations sont tenues par message dans `app/model/bodies.rs` (`Intent::RevealSpoiler(MessageId, usize)`). Le client analyse un texte où chaque mention est remplacée par un caractère privé ; le serveur analyse le texte brut : avec un pseudo qui contient `||` ou un accent grave, les deux découpages peuvent différer.
- **Fil** : `client/views/message.rs` (`body`) ; une carte se place entre les pièces jointes et les réactions. Toute la chaîne des images (intentions, cache, `Remote::File | Gif`) est indexée par `FileId`. Décodage par `image` 0.25 dans `client-core/files/display/still.rs`, borné (miniature : 1 024 px et 4 Mio ; visionneuse : 8 192 px et 64 Mio), dimensions vérifiées avant. Rien sur le disque.
- **Ouverture d'un lien** ✔ : dans le fil, `views/rich_text.rs` appelle `cx.open_url` sans avertissement (choix de la V1.5). Le seul avertissement est celui des liens de profil (F295, `views/member_card.rs`, `link_warning`), propre à la fiche.
- **« Masquer les photos »** : `client-core/app/interface_prefs.rs` (`ProfilePhotos`), `interface.json`, `FilesIntent::ToggleProfilePhotos`, vue `app/view/appearance.rs`.
- **Extraits** : aucun ne passe par `MessageView` ; « aucun aperçu dans les extraits » est acquis tant que l'aperçu n'entre pas dans `QuotedContent`.
- **Administration** : onglets `Channels, Members, Server, Gifs, Storage`. Aucun écran pour une section de configuration, aucun composant « liste éditable » (le plus proche : les liens du profil, `views/profile/links.rs`). Vue du stockage : `app/view/storage.rs`, `sizes()` à taille fixe.
- **Droits côté client** : `Authority::Participant` dans une conversation, admin compris : il n'y modère rien.
- **`match` exhaustifs** sur `ServerMessage` : ligne de commande (`conversations.rs`, filtre F330, qui a besoin du `channel_id`), bot, et une dizaine de fichiers de `client-core`. Une sous-énumération réduit les retouches.
- **F202 n'a aucun test** (recette V1.5 : « vrai par construction »). GPUI embarque un client HTTP : une image donnée par adresse le ferait charger. Non vérifié : si le client en configure un.
- **Fichiers au bord de 400 lignes** : `client-core` `app/command.rs` 400, `app/model/admin.rs` 400, `app/model/events.rs` 398, `app/model/chat.rs` 396, `app/model/alerts.rs` 390, `app/view/types.rs` 386, `admin_tools/spec.rs` 381.

## V1.9 — invariants révisés

La V1.9 fait tomber des phrases écrites dans le code et les docs ; chaque tâche qui en touche une la corrige :

- « aucun service tiers contacté » (`docs/SPEC.md`), « Nothing outside the server is ever contacted » (`crates/server/src/gifs.rs`) ;
- « Only the drop folder is decoded… » (`gifs/deposit/preview.rs`), « nothing is decoded » (`files/signature.rs`) : les envois des clients ne sont toujours pas décodés ; s'ajoutent les images d'aperçu ;
- F202 (« aucun aperçu n'est chargé ») et la ligne « ne contacte aucun site » des exigences non fonctionnelles V1.8.

## V1.9 — choix techniques

- **Pas de `reqwest` dans le serveur** : il apporte proxy du système, redirections automatiques, réserve de connexions et sa propre résolution, quatre choses à couper une par une. Un client écrit sur `hyper` (déjà là) ouvre lui-même le `TcpStream` sur l'adresse vérifiée : F403 tient par construction. Repli du prototype : `reqwest` verrouillé (voir T140) ; il ne borne pas la taille des en-têtes, la mesure (c) serait alors à refaire.
- **Refus du nom entier** (F403) : si une seule des adresses d'un nom est refusée, le nom l'est. Plus strict que « choisir une bonne adresse », et sans cas à départager.
- **IPv6 qui inscrit une IPv4** (F405) : refusée d'office, plutôt que d'en extraire l'IPv4 pour la vérifier.
- **Résolution** : celle du système (`getaddrinfo`), derrière le trait de résolution, bornée par l'échéance du chargement. Pas de résolveur embarqué.
- **Analyseur HTML maison** : on ne cherche que `<title>` et des `<meta>` dans l'en-tête ; un moteur HTML complet (`html5ever`) est une grosse surface pour ce besoin. Repli du prototype : `tl`, puis `html5ever` sur une entrée bornée.
- **Compression** : `gzip` seulement (`flate2`, déjà dans le lock) ; pas de `brotli` ni de `zstd`.
- **Téléchargement d'une image sur le disque**, dans `files/tmp/`, puis décodage depuis le fichier : `max_file_bytes` peut valoir des dizaines de Mo, qu'on ne garde pas en mémoire.
- **Un décodage à la fois** : la mémoire d'un décodage au plafond est du même ordre que la cible de mémoire du serveur.
- **Aperçu retiré** : textes et images effacés, seule la marque et le lien restent ; la réutilisation sur 24 heures ne peut donc pas le redonner.
- **Journal** : une liste fermée de causes ; jamais le texte d'erreur de `rustls`, de `hyper` ou du système, qui peut nommer l'hôte.
- **Autorités de certification injectées** dans les options du serveur (`webpki-roots` en production), pour qu'un test prouve aussi qu'un certificat valide passe.
- **Résolution et échéance** : `getaddrinfo` est bloquant ; à l'échéance, la requête est abandonnée mais son fil peut vivre jusqu'à la fin de l'appel système. Borné par les 4 chargements simultanés.
- **Réutilisation sur 24 heures sans table de cache** : l'aperçu réutilisé est celui du message le plus récent qui porte le même lien, chargé depuis moins de 24 heures. Si ce message a disparu, on recharge.
- **Mémoire des échecs en mémoire vive** : perdue au redémarrage, sans conséquence.
- **Identifiant d'image par aperçu**, tiré au hasard : deux messages qui partagent le même fichier ont deux identifiants, et le droit de lire se vérifie sur le message.
- **Le client décide seul du masquage par spoiler** (F393) : le serveur ne dit pas « dans un spoiler », ce qui évite toute divergence d'analyse entre les deux.
- **Dépendances ajoutées au serveur** (toutes en Rust pur, déjà dans `Cargo.lock`) : `hyper` avec `client`, `webpki-roots`, `url`, `encoding_rs`, `flate2`, `image` avec `webp`. Aucune dépendance en C de plus.
- **Protocole décrit dans le plan** : `docs/PROTOCOL.md` n'est pas touché par la préparation ; T141 l'écrit dans le même changement que `crates/protocol` (règle de `CLAUDE.md`).

## V1.9 — choix du cadrage

Choix faits le 21/12/2026 en écrivant F381 à F428, là où `docs/v1.9/spec.md` ne dit rien ou ne colle pas à l'existant (R1 est le seul qui départage la spec et une exigence existante). **Tous sont à valider par Bastien** ; ils sont repris dans [manual-tests.md](manual-tests.md#choix-à-valider-v19). Les choix de `docs/v1.9/spec.md` ne sont pas rouverts.

Affichage :

- **A1 — « Avertissement habituel » (F387)** : dans le chat, un lien s'ouvre aujourd'hui sans avertissement (V1.5) ; le seul qui existe est celui des liens de profil (F295). La carte reprend celui-là, avec l'adresse entière. Les liens du texte ne changent pas.
- **A2 — Domaine affiché (F418)** : l'hôte du lien écrit, pas celui d'arrivée après redirection ; un nom accentué s'affiche en `xn--`, contre les caractères ressemblants.
- **A3 — Image directe (F386, F388)** : le serveur ne garde pas l'image d'origine mais une version de 1 600 px et 1 Mio au plus, en plus de la miniature. La visionneuse montre donc une image réduite.
- **A4 — Image animée (F386)** : WebP et PNG animés donnent leur première image, comme le GIF.
- **A5 — YouTube (F385)** : quatre hôtes ; si l'oEmbed échoue (vidéo privée, page de chaîne), pas d'aperçu plutôt que la carte de la page.
- **A6 — Sans titre (F384)** : pas d'aperçu, même si la page a une image.
- **A7 — Croix sans confirmation (F394)** : le retrait est immédiat, alors qu'il est définitif.
- **A8 — Mise en forme désactivée (F382)** : le premier lien du texte compte même entre accents graves, puisque le client l'y affiche actif (F200) ; il n'y a alors pas de spoiler, donc pas de masquage.
- **A9 — Où il n'y a pas d'aperçu (F383)** : en plus des extraits nommés par la spec, ni dans le dernier message d'une conversation, ni dans la recherche (le texte d'un aperçu n'est pas cherché), ni dans la ligne de commande, ni dans ce que le bot donne à son modèle.
- **A10 — Adresse montrée et ouverte (F387, F417)** : la forme normalisée de l'adresse écrite (hôte en ASCII, caractères spéciaux encodés), pas le texte brut du lien, qui peut porter des caractères trompeurs.
- **A11 — Lien introuvable chez le client (F393)** : l'aperçu est masqué tant que le message a un spoiler non révélé.

Retrait et modération :

- **R1 — Admin et conversations (F395), à regarder en premier** : la spec dit « un admin peut retirer n'importe quel aperçu », F316 qu'un admin n'a aucun droit en plus dans une conversation, F330 qu'il n'y voit rien s'il n'en est pas participant. Retenu : l'admin retire tout aperçu qu'il peut lire, donc aussi dans une conversation dont il est participant (exception à F316) ; rien dans les autres.
- **R2 — Son du bandeau (F395)** : celui de « Profil modifié par un admin », sans nouveau son ni nouvel interrupteur.
- **R3 — Auteur hors ligne (F395)** : rien ne lui est gardé, comme pour le profil.
- **R4 — Modification sans changement du premier lien (F397)** : un aperçu échoué n'est pas retenté.

Serveur :

- **S1 — Désactivation (F399)** : aperçus cachés, non servis et gardés, comme les autres fonctionnalités (F340) ; réactivés, ils reviennent.
- **S2 — Changement de liste (F399)** : sans effet sur les aperçus déjà affichés ; l'admin les retire un par un s'il le veut.
- **S3 — Portée des listes (F398)** : la liste autorisée s'applique au lien du message ; la liste interdite, à chaque requête (page, redirections, image). Une miniature hébergée ailleurs que sur le domaine autorisé est donc chargée.
- **S4 — Quota total (F389)** : les images d'aperçu y comptent, comme les photos de profil ; quota atteint, plus aucune image d'aperçu n'est écrite. Conséquence à trancher : hors du quota de chaque membre, les aperçus peuvent remplir le quota total, et plus personne n'envoie alors de fichier. Autre choix possible, sans nouveau réglage : une part fixe du quota total réservée aux aperçus.
- **S5 — Pas de nettoyage dédié** : la vue du stockage montre le poids des aperçus mais n'offre pas de les purger.
- **S6 — Adresses du serveur lui-même (F405)** : refusées, en plus de celles de la spec. Sans cela, un lien vers l'adresse publique de la machine atteint ses autres services depuis une adresse interne (Docker), et leur titre fuit dans l'aperçu.
- **S7 — Durée (F408)** : 10 secondes pour la page et ses redirections, 10 secondes pour l'image ; 20 secondes au plus pour un aperçu.
- **S8 — Ports (F402)** : `http` sur 80 et `https` sur 443 seulement ; `http://hôte:443` est refusé.
- **S9 — Journal (F425)** : l'hôte d'un lien de canal est journalisé, jamais son chemin ; rien pour un message privé.
- **S10 — Réutilisation (F392)** : un lien cité dans un message privé puis dans un canal réutilise le même aperçu. Un membre peut en déduire, à la vitesse d'apparition, qu'un lien a déjà été cité sur le serveur depuis moins de 24 heures, sans savoir où ni par qui.
- **S11 — Certificats (F426)** : autorités embarquées dans le binaire ; elles ne se mettent à jour qu'avec une nouvelle version du serveur.
- **S12 — Revue de sécurité des tâches** : les tâches du serveur qui portent le § 8 passent, en plus de `code-review`, par le skill `security-review`. Coût : une relecture de plus sur six tâches.

Limites chiffrées (F388, F412, F416, F420 à F422) :

- **L1** — Miniature : 400 px, 256 Kio (les valeurs des miniatures existantes).
- **L2** — Décodage : 8 192 px de côté, 8 millions de pixels (16 avant T140, voir P2), 64 Mio décodés. Une photo d'appareil de plus de 8 mégapixels en lien direct n'a pas d'aperçu. Les plafonds du dossier de dépôt des GIF (T98) ne changent pas : ce sont d'autres constantes.
- **L3** — Textes : nom du site et chaîne 64, titre 150, description 300 caractères.
- **L4** — Débit : 5 chargements par minute et par membre.
- **L5** — Simultanés : 4 pour le serveur, 2 par domaine et par adresse, 32 en attente, 30 secondes d'attente au plus. Le « domaine » est fait des deux dernières parties du nom, sans liste des suffixes publics : tous les sites en `.co.uk` partagent donc les mêmes 2 places.
- **L6** — Échecs : 5 minutes pour un lien ; 3 échecs en 5 minutes ferment un domaine 5 minutes. Avec le « domaine » de L5, trois liens morts sous `github.io` ou `.co.uk` ferment tout ce suffixe.
- **L7** — Domaines : 100 par liste.

## V1.9 — limites connues à la préparation

- Un membre peut faire grossir la ligne « Aperçus de liens » d'environ 6 Mio par minute au pire (5 images directes de 1,25 Mio), jusqu'au quota total. Les images sont hors de son quota : c'est l'alerte de stockage (F260) qui prévient l'admin.
- Le serveur révèle son adresse à tout site cité, y compris à un site monté par un membre pour la connaître. C'est le principe de la version (F400) ; l'adresse d'un serveur Disvoice est de toute façon connue de ses membres.
- Un décodage lancé ne s'interrompt pas : il est borné par le plafond de pixels, pas par une durée.
- Un dépassement de pile ou un arrêt brutal dans un décodeur ne se rattrape pas comme une panique. Le prototype (lot corrompu, mutations) dit si le risque est réel ; repli noté dans T140.
- Une page qui ne donne son titre que par script n'a pas d'aperçu.
- Charger un lien, c'est le visiter : un lien à usage unique (connexion par lien, désabonnement) est consommé par le serveur, et une page personnalisée par un jeton dans son adresse peut montrer dans l'aperçu ce qu'elle réserve à son destinataire.
- Un serveur qui n'a que de l'IPv6 et passe par un NAT64 n'a aucun aperçu des sites en IPv4 (`64:ff9b::/96` est refusée).
- Un membre peut priver tout le serveur des aperçus d'un suffixe partagé (`github.io`, `.co.uk`) en y citant trois liens morts toutes les 5 minutes : panne d'aperçus seulement, sans fuite.
- Plusieurs identités peuvent occuper les 4 chargements avec des sites lents de domaines différents : les aperçus des autres attendent ou tombent, le chat n'est pas touché.

## V1.9 — mesures du prototype (T140)

Prototype : exemple `crates/server/examples/fetch_probe/`, branche `proto/v1.9` (commit `c43fe5d`, poussée, jamais fusionnée). Mesures du 21/12/2026, en `--release`, sur le Mac de développement. Mémoire : allocateur compteur (octets vivants du tas et pic au-dessus du départ de chaque cas, fils des faux sites exclus), pas le RSS. Processeur : temps du fil qui décode. Faux sites sur la boucle locale, atteints par un connecteur de test qui compte les connexions.

Résultat : (a), (b), (c), (f) et (g) réussis sans repli. **(d) : 15 pages sur 20 au lieu de 16** (voir « tranché » plus bas). **(e) : 211,5 Mio au plafond de 16 millions de pixels au lieu de 128 ; repli appliqué, plafond à 8 millions de pixels.**

**(a) Adresses — réussi.** 82 refus sur 82 et 0 connexion (44 adresses couvrant chaque plage, 15 écritures déguisées de `127.0.0.1`, 7 de `169.254.169.254`, l'adresse du serveur, 15 noms qui résolvent vers une adresse refusée, dont un nom à deux adresses dans chaque famille) ; 21 adresses publiques acceptées sur 21 ; exactement 1 résolution par requête ; 11 refus F402 sur 11. Résolveur qui change de réponse : 1 appel, connexion sur l'adresse publique. `url` ramène toutes les écritures déguisées à une adresse (décimal, octal, hexadécimal, formes courtes, `%31`, chiffres cerclés, point final) : le filet « hôte numérique refusé d'office » n'a jamais servi. Certificat d'un autre nom et autorité inconnue : échec. En-têtes reçus : `host`, `user-agent`, `accept`, `accept-encoding: gzip`, rien d'autre.

**(b) Durées — réussi.** Une échéance unique de 10 s : un octet par seconde dans les en-têtes, puis dans le corps, site muet, résolveur muet : coupés à 10,004 s. 3 redirections aboutissent, la 4e échoue. Redirections vers une adresse privée, un autre port, `file:` : 0 connexion. Repli `reqwest` non utilisé.

**(c) Tailles — réussi.** Corps sans fin coupé à 1 Mo (+1,04 Mio) ; `Content-Length` géant et 10 Mo de corps : coupé à 1 Mo (+1,54 Mio, doublement du tampon) ; bombe `gzip` de 1 Go : coupée à 1 Mo décompressé (+1,17 Mio) ; en-têtes de 1 Mo refusés (+0,03 Mio, borne à 16 Kio par `max_buf_size(16384)` de `hyper`) ; `1xx` sans fin coupés par l'échéance ; extension de bloc et en-têtes de fin de 1 Mo refusés ; `br` et `gzip, gzip` refusés. Pire cas 1,54 Mio pour 8 demandés.

**(d) Pages.** Analyseur maison (une passe linéaire, arrêt à `</head>` ou `<body>` et à 8 192 balises, valeurs plafonnées à 4 Kio) : pire entrée hostile de 1 Mio en 1,95 ms (critère 20 ms), rapport au plus 2,01 quand l'entrée double (critère 2,5). Critère réussi. Pages réelles, chargées une fois chacune, miniature comprise (14 images, autorisées par l'orchestrateur pour mesurer l'aperçu complet : seul trafic réel en plus des 23 adresses) : p95 de 639 ms pour la page seule, 1 110 ms pour l'aperçu complet (maximum 3 256 ms, GitHub) : critère de 3 s réussi. Titres : 3 vidéos sur 3 ; **15 pages sur 20 en appliquant F390 à la lettre, critère de 16 non atteint**. Aucun titre n'est manqué par l'analyseur : 2 sites répondent `403` au serveur (StackOverflow, Légifrance) et 3 pages d'accueil de presse dépassent 1 Mo (Guardian, Figaro, New York Times ; lues sur leur premier Mo, on aurait 18 sur 20). Le repli `tl` / `html5ever` ne s'applique donc pas.

| Adresse | Résultat | Page / aperçu complet |
| --- | --- | --- |
| `https://fr.wikipedia.org/wiki/Rust_(langage)` | titre | 200 / 314 ms |
| `https://en.wikipedia.org/wiki/Voice_over_IP` | titre, pas d'image | 133 / 133 ms |
| `https://github.com/rust-lang/rust` | titre | 639 / 3 256 ms |
| `https://doc.rust-lang.org/book/` | titre | 69 / 69 ms |
| `https://www.lemonde.fr/` | titre (949 Ko) | 108 / 153 ms |
| `https://www.bbc.com/news` | titre | 83 / 136 ms |
| `https://www.theguardian.com/international` | plus de 1 Mo | 58 / 59 ms |
| `https://developer.mozilla.org/en-US/docs/Web/HTML` | titre | 58 / 95 ms |
| `https://docs.python.org/3/` | titre | 46 / 82 ms |
| `https://blog.rust-lang.org/` | titre | 45 / 266 ms |
| `https://news.ycombinator.com/` | titre | 517 / 517 ms |
| `https://www.lefigaro.fr/` | plus de 1 Mo | 125 / 181 ms |
| `https://stackoverflow.com/questions` | `403` | 71 ms |
| `https://www.nytimes.com/` | plus de 1 Mo | 348 / 493 ms |
| `https://arstechnica.com/` | titre | 581 / 667 ms |
| `https://www.legifrance.gouv.fr/` | `403` | 102 ms |
| `https://www.debian.org/` | titre | 256 / 256 ms |
| `https://www.aozora.gr.jp/` | titre (UTF-8) | 1 110 / 1 110 ms |
| `http://lib.ru/` | titre (KOI8-R lu par `<meta>`) | 228 / 228 ms |
| `https://www.service-public.fr/` | titre, 1 redirection | 280 / 377 ms |
| `https://www.youtube.com/watch?v=dQw4w9WgXcQ` | titre et chaîne | 94 / 162 ms |
| `https://youtu.be/jNQXAC9IVRw` | titre et chaîne | 70 / 139 ms |
| `https://www.youtube.com/watch?v=9bZkp7q19f0` | titre et chaîne | 88 / 162 ms |

Hôtes d'images contactés, une fois chacun (`i.ytimg.com` trois fois) : `thumb.wikimedia.org`, `opengraph.githubassets.com`, `asset.lemde.fr`, `ichef.bbci.co.uk`, `developer.mozilla.org`, `docs.python.org`, `www.rust-lang.org`, `i.f1g.fr`, `static01.nyt.com`, `cdn.arstechnica.net`, `www.service-public.gouv.fr`, `i.ytimg.com`.

**(e) Images.** Refus avant décodage des quatre formats en 30 000 × 30 000 : moins de 0,03 ms et moins de 0,15 Mio (réussi). Au plafond de 16 millions de pixels : JPEG progressif CMYK +211,5 Mio, JPEG progressif 4:4:4 +168,4 Mio, PNG entrelacé RGBA et WebP sans perte RGBA +122,8 Mio, GIF +90,4 Mio ; temps au pire 1,08 s (critère 3 s réussi) ; **critère de 128 Mio non atteint**. **Repli appliqué : 8 millions de pixels pour tous les formats** : pire cas +106,0 Mio (JPEG progressif CMYK, 0,68 s), PNG et WebP +92,3 Mio, GIF +62,4 Mio : critère réussi. 40 fichiers corrompus ou tronqués et 10 000 mutations d'octets : 0 plantage, 0 panique ; mais 9 des 40 se décodent quand même (JPEG et GIF tronqués), et 3 967 mutations sur 10 000 donnent une image valide. Métadonnées : EXIF, GPS, commentaire, `tEXt`, `eXIf` et queue polyglotte absents des sorties, orientation appliquée. Miniatures toutes sous 256 Kio. SVG, HTML, PDF, BMP, ICO, TIFF, AVIF et fichier de moins de 12 octets refusés par la signature.

**(f) Charge — réussi.** 200 demandes vers un faux site qui répond en 1,5 s : 4 connexions à la fois au plus (10 domaines), 2 au plus pour 200 sous-domaines d'un même domaine, 2 au plus pour 200 domaines sur une même adresse ; 32 en attente ; 164 à 166 abandonnées, chacune en moins de 0,001 ms.

**(g) Poids — réussi.** `disvoice-server` en `--release`, avec le code du prototype réellement lié : 21 474 464 → 23 553 344 octets (+2,08 Mo ; +1,75 Mo après `strip`), pour 4 Mo demandés.

**Dépendances retenues** (aucune nouvelle crate dans `Cargo.lock`, toutes en Rust pur) : `hyper` 1.13.0 avec `client`, `hyper-util` 0.1.21 (`tokio` seulement, pas de client à réserve), `http-body-util` 0.1.5, `tokio-rustls` 0.26.6, `rustls` 0.23.46 (`ring`), `webpki-roots` 1.0.12, `url` 2.5.9, `encoding_rs` 0.8.44, `flate2` 1.1.11, `image` 0.25.10 avec `webp`, `gif` 0.14.2.

**Tranché par l'orchestrateur après T140** (à valider par Bastien, repris dans [manual-tests.md](manual-tests.md)) :

- **P1 — Page de plus de 1 Mo** : la spec dit « page trop lourde » parmi les échecs (§ 4) ; F390 reste donc telle quelle, pas d'aperçu. Conséquence mesurée : 3 pages d'accueil de presse sur 20 n'ont pas d'aperçu. Autre choix possible : lire le premier Mo et s'y arrêter (le titre y est toujours).
- **P2 — Plafond de décodage à 8 millions de pixels** (repli du plan) : F412 et L2 sont modifiées. Une photo de plus de 8 mégapixels en lien direct n'a pas d'aperçu. Autre choix possible : 16 millions hors JPEG, et le JPEG borné à part.
- **P3 — `Limits::max_alloc` d'`image` ne borne pas la mémoire interne des décodeurs** : le plafond de F412 est calculé avant le décodage, sur les dimensions et le format.
- **P4 — Fichiers tronqués (F414)** : un JPEG sans marqueur de fin et un GIF dont la première image est incomplète sont refusés par une vérification en plus, pour que le lot des 40 donne 40 erreurs. Pour le lot par mutation, « tous une erreur » est impossible (un octet de pixel changé reste une image valide) : le test exige zéro panique, et pour chaque fichier soit une erreur, soit une sortie dans les tailles de F388.
- **P5 — Empreinte du fichier servi (F413)** : le test part d'une image faite par un autre encodeur que celui du serveur ; réencoder sa propre sortie rend les mêmes octets.
- **P6 — Sites qui refusent le serveur** (`403` à `Disvoice/<version>`) : pas d'aperçu, on ne se fait pas passer pour un navigateur.

**À savoir pour T142 à T146** :

- `hyper` : écrire soi-même `Host` (avec `[…]` pour une IPv6) ; mener le futur `conn` dans une tâche annulée avec la requête ; `max_buf_size(16384)` borne les en-têtes ; le corps se compte trame par trame ; ses erreurs sont génériques, la cause de F425 se décide à l'endroit de l'échec.
- `rustls` : passer le fournisseur `ring` au constructeur ; `ServerName::IpAddress` pour un `https` vers une adresse.
- `url` : le port par défaut est effacé (`http://h:80` donne `port() == None`) ; le point final d'un nom reste, à retirer.
- Pages : table d'entités nommées nécessaire (Latin-1 et ponctuation au moins) ; jeu de caractères lu dans l'en-tête HTTP, la marque d'ordre des octets, puis `<meta>`, sinon UTF-8 si valide, sinon windows-1252 ; réserver le tampon du corps d'avance.
- File : la limite par adresse n'est connue qu'après la résolution. Une demande qui attend une adresse rend sa place globale, ou son attente compte dans les 30 s.

## V1.9 — choix pris en route

T141 (protocole 10) :

- **Dépendance** : `unicode-general-category` 1.1 dans `crates/protocol` (déjà dans `Cargo.lock`, Rust pur), pour les catégories Cc, Cf, Zl, Zp et M.
- **Les types refusent, ils ne nettoient pas** : le nettoyage est fait par le serveur (T143), qui réutilise `is_refused_in_preview` et `is_preview_mark` du protocole pour que les deux règles ne divergent pas.
- **Adresse normalisée** : 4 096 caractères au plus, ASCII imprimable, aucun `@` avant le chemin ; `LinkPreview` vérifie que `host` est bien l'hôte de `address`, et qu'une miniature tient dans 400 × 400.
- **Hôte** : minuscules, sans point final, IPv6 entre crochets ; un nom dont la dernière partie n'est faite que de chiffres doit être une IPv4 valide.
- **Identifiant d'image** : 1 à 64 caractères opaques. `link_preview` est un champ obligatoire qui peut valoir `null`.
- **Trame** : le message le plus lourd fait déjà 65 187 octets pour une trame de 65 536, et l'aperçu le plus lourd 14 687 octets. T146 mesure la trame avant d'y joindre l'aperçu.
- **À valider par Bastien** : X1, tout caractère de format est refusé dans un titre, le liant U+200D compris (F416) : un emoji composé d'un titre s'affiche en ses parties ; X2, tout blanc autre que l'espace ordinaire est remplacé par une espace.

T142 (connexions sortantes) :

- **Module public** : `pub mod outbound`, parce que `ServerOptions`, public, porte ses traits et que les tests d'intégration l'appellent.
- **Nouveau trait `ResolveName`** : celui d'`announce` ne s'utilise pas derrière un pointeur `dyn`.
- **Statut** : toute réponse autre que `200`, hors redirection (`301`, `302`, `303`, `307`, `308`), échoue.
- **Adresses d'un nom** : toutes vérifiées, essayées dans l'ordre, sans délai propre à chacune ; une adresse muette consomme l'échéance.
- **L'échéance court dès sa création** : T146 la crée après l'attente dans la file.
- **Faux site sur des tuyaux en mémoire**, pour des tests de durée déterministes en temps Tokio arrêté.
- **À valider par Bastien** : X3, un `Content-Length: 100` suivi de 10 Mo donne une réponse de 100 octets (`hyper` s'arrête à la longueur annoncée, le reste n'est jamais lu) plutôt qu'un échec ; un `Content-Length` géant est bien coupé à la limite des octets reçus. X4, `Content-Encoding: identity` est refusé comme tout encodage non demandé.

T143 (page, YouTube, texte) :

- **Jeu de caractères** : la marque d'ordre des octets passe avant l'en-tête HTTP, comme dans les navigateurs (l'ordre inverse était noté après T140). Une page UTF-16 ou ISO-2022-JP est décodée en entier avant l'analyse.
- **Page de 1 Mio au plus** (1 048 576 octets) : c'est la valeur de « 1 Mo » de F390, à reprendre telle quelle par T146.
- **Lien avec un autre port** : il se normalise, mais `outbound/` le refuse (F402).
- **À valider par Bastien** : X5, un `og:title` vide après nettoyage laisse la place au `<title>` (de même pour la description) ; X6, seule `og:image` est lue, pas `og:image:secure_url` ni `twitter:image` ; X7, un `<meta>` placé hors de l'en-tête dans une page sans `<body>` écrit est lu, dans la limite de 8 192 balises.

T144 (images) :

- **Dépendance** : fonctionnalité `webp` d'`image` (`image-webp` 0.2.4, déjà dans `Cargo.lock`, Rust pur).
- **Preuve « sans décodage »** : le refus se fait dans `check`, seul à construire le `Checked` que `decode` exige ; pas d'allocateur compteur (il faudrait du `unsafe`).
- **Plafond de pixels** : 8 000 000 (2 828 × 2 828 passe, 2 829 × 2 828 non).
- **Miniature d'une carte** : faite à partir de l'image réduite à 1 600 px ; les pixels sont réduits avant d'être tournés selon l'EXIF.
- **WebP avec perte non testé**, faute d'encodeur dans les dépendances ; le lot utilise du WebP sans perte.
- **À valider par Bastien** : X8, « 64 Mio une fois décodée » compte les pixels à leur profondeur plus leur copie en 4 octets par pixel, tenues ensemble pendant la conversion : un PNG 16 bits de plus de 5,6 à 6,7 millions de pixels est refusé. X9, plafonds en plus de F412 : JPEG de 32 Mio et de 100 passes au plus, WebP de 32 Mio au plus, métadonnées d'un WebP de 1 Mio au plus chacune.

T145 (carte client) :

- **Message pas encore analysé** : son aperçu est caché jusqu'à l'analyse du texte (prudent pour F393).
- **Boîte d'avertissement** : un clic dehors la ferme aussi ; une seule boîte par serveur, comme les autres fenêtres.
- **Lien d'aperçu qui n'est pas le premier lien pour le client** : la règle A11 s'applique (caché tant qu'un spoiler du message est fermé).

T146 (aperçus dans le chat) :

- **Chaque saut passe par la file** : lien, redirection, miniature et ses redirections demandent le passage pour leur propre domaine et leurs propres adresses (F421) ; un domaine fermé n'est contacté par aucun saut (F422) ; un site qui ne répond pas est compté contre le domaine réellement contacté.
- **Trame trop lourde** : un aperçu n'est écrit et joint que si le message avec son aperçu tient dans une trame moins 1 Kio ; sinon le message n'a pas d'aperçu. Cas rarissime (message le plus lourd 65 187 octets, aperçu le plus lourd 14,7 Ko).
- **Images d'un aperçu non écrit** (quota atteint, message supprimé entre-temps) : enregistrées sans référence puis effacées par le ramassage qui suit, sous le même verrou.
- **Deux horloges** : celle du serveur pour le débit, les échecs et les 24 heures ; celle de Tokio pour la file et l'échéance, comme dans `outbound`.
- **Limite connue** : une échéance atteinte pendant la résolution du nom d'une redirection est comptée contre le domaine qui a renvoyé la redirection.
- **À valider par Bastien** : X10, `GET /previews` sans jeton répond `404`, pas `401`, pour ne jamais dire si une image existe ; X11, le débit de F420 est pris à l'entrée en file : une demande abandonnée après 30 secondes d'attente compte quand même.

T147 (images côté client) :

- **`PictureId`** : une seule chaîne d'images pour les fichiers et les aperçus ; le survol des GIF reste par `FileId`.
- **Plafond de 1 Mio de la version d'affichage** : constante du client (`MAX_PREVIEW_PICTURE_BYTES`), le protocole n'en a pas.
- **Double décodage** : chaque image d'aperçu est décodée une fois dans le moteur (pour garantir « carte sans miniature » si elle est illisible), puis par l'interface.
- **À valider par Bastien** : X12, miniature à droite de la carte, 80 pt au plus ; X13, une image directe a pour nom le domaine du lien, et sa visionneuse n'a que « Fermer ».

T148 (retrait, modification, réglages) :

- **Ordre des refus au retrait** : message qu'on ne lit pas → `not_found` ; aperçu d'un autre par un membre → `forbidden` ; puis l'état.
- **Domaine invalide** : `malformed_message` (le client affiche « Domaine invalide. »).
- **`link_preview_moderated`** : envoyé seulement si l'auteur est connecté et lit encore le lieu ; jamais à un admin qui retire l'aperçu de son propre message.
- **Changement de lien** : la ligne de l'aperçu est supprimée ; un retrait la garde à l'état `removed`, sans textes ni images.
- **Premier démarrage** : la section `[link_previews]` du fichier s'applique à une base neuve (`empty_like` part d'aperçus activés et de listes vides).
- **À valider par Bastien** : X14, retirer un aperçu qui n'existe pas, pas encore chargé, déjà retiré ou désactivé répond `ack` sans effet (comme `unpin_message`), et un retrait pendant un chargement ne l'empêche pas d'arriver ; X15, modifier le premier lien pendant que les aperçus sont désactivés efface l'ancien aperçu sans rien annoncer.

T149 (croix et bandeau) :

- **Refus du serveur** : bandeau « Retrait de l'aperçu impossible : … », comme pour une suppression refusée.

T150 (onglet d'admin) :

- **Nom accentué** : converti en `xn--` côté client par la même lecture que le serveur (`url` devient une dépendance de `client-core`).
- **Changements rapprochés** : le second part des réglages envoyés par le premier ; le champ se vide à l'accord du serveur s'il contient encore le texte envoyé.
- **À valider par Bastien** : X16, un domaine déjà listé est refusé avec « Ce domaine est déjà dans la liste. » ; X17, compteur « n sur 100 » toujours affiché ; X18, réglages redemandés à chaque ouverture de l'onglet.

T151 (MCP, bot, ligne de commande) :

- **À valider par Bastien** : X19, la ligne de commande n'affiche aucun événement d'aperçu, canal compris (`link_preview_settings` reste affiché).

T152 (recette) :

- **À valider par Bastien** : X20, la référence de mémoire au plafond de décodage reste le tas (+97,9 Mio, comme T140) ; la mémoire résidente atteint +145,2 Mio pour un JPEG progressif CMYK. Options : garder le tas comme référence (choix pris), borner à part ce format, ou accepter le dépassement.

