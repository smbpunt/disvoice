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

Choix faits le 21/12/2026 en écrivant F381 à F428, là où `docs/v1.9/spec.md` ne dit rien ou ne colle pas à l'existant (R1 est le seul qui départage la spec et une exigence existante). **Tous sont à valider par Bastien** ; ils sont repris dans [essais.md](essais.md#choix-à-valider-v19). Les choix de `docs/v1.9/spec.md` ne sont pas rouverts.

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
- **L2** — Décodage : 8 192 px de côté, 16 millions de pixels, 64 Mio décodés. Une photo d'appareil de plus de 16 mégapixels en lien direct n'a pas d'aperçu. Les plafonds du dossier de dépôt des GIF (T98) ne changent pas : ce sont d'autres constantes.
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

À écrire par T140.
