# Disvoice V1.9 — Plan d'implémentation

Partie V1.9 de [PLAN.md](../PLAN.md). Toutes les tâches sont faites : [historique.md](historique.md).

## V1.9

« Aperçus de liens » : sous un message, la carte ou l'image du premier lien, obtenue par le serveur. Exigences F381 à F428 de [v1.9/exigences.md](exigences.md) ; F33, F34, F61, F76, F90, F134, F135, F202, F255, F256, F258 à F260, F262, F316, F330, F340, F367 et F368 étendues ou modifiées. Choix fonctionnels arrêtés : `docs/v1.9/spec.md`, qui fait foi. Choix techniques et choix de cadrage à valider : [v1.9/decisions.md](decisions.md). Protocole 10, décrit ci-dessous et écrit dans [PROTOCOL.md](../PROTOCOL.md) par T141. Version visée à la fin : `0.9.0-beta.1`.

Le § 8 de la spec (F402 à F428) est exigé : chaque exigence porte ses tests, et une tâche n'est finie que si tous les tests de ses exigences existent et passent.

### Architecture V1.9

Pas de nouveau crate, pas de nouveau binaire, pas de nouveau port ouvert. Le serveur ouvre pour la première fois des connexions sortantes vers des sites.

- **Ce qui existe déjà** (relevé du 21/12/2026, [v1.9/decisions.md](decisions.md)) : le serveur n'a ni client HTTP, ni autorités de certification, ni analyseur de liens. Il décode déjà une image dans un seul cas (première image d'un GIF du dossier de dépôt, `gifs/deposit/`), avec dimensions lues avant et panique rattrapée. `chat/audience.rs` sait diffuser « à ceux qui lisent ce message », canal ou conversation. Les blobs sont comptés par déclencheurs. Dans le chat du client, un lien s'ouvre sans avertissement.
- **Premier lien** (`crates/text`) : une fonction publique rend le premier lien d'un document hors code, avec le rang du spoiler qui le contient. Le serveur s'en sert pour choisir le lien (avec `parse` ou `plain` selon la mise en forme du lieu), le client pour le masquage (F393).
- **Serveur, module `outbound/`** (nouveau, sans rien savoir du chat) : `target.rs` (lien → cible : schéma, port, identifiant, hôte ; analyse par `url`), `address.rs` (règle pure des adresses refusées), `resolve.rs` et `connect.rs` (deux traits, voir « Injection »), `fetch.rs` (une requête HTTP/1.1 sur `hyper`, une connexion par requête, sans réserve), `follow.rs` (redirections à la main), `body.rs` (lecture bornée, `gzip`), `deadline.rs` (échéance unique). TLS par `tokio-rustls` et `webpki-roots`. Aucune variable d'environnement n'est lue.
- **Injection** : `Resolve` (nom, port → adresses) et `Connect` (adresse **déjà vérifiée** → flux) sont des champs de `ServerOptions`. En production : `getaddrinfo` et `TcpStream::connect`. En test : un résolveur écrit à la main et un connecteur qui branche une adresse publique fictive sur un faux site local. La vérification des adresses est entre les deux, dans du code pur : aucun test ne la contourne, et il n'existe aucune exception pour la boucle locale. Les adresses de test sont des adresses publiques ordinaires (jamais contactées, puisque le connecteur est faux), pas les plages de documentation, qui sont refusées.
- **Serveur, module `link_preview/`** (nouveau) : `page.rs` et `page/` (analyseur des balises, jeu de caractères, entités), `youtube.rs` (hôtes reconnus, adresse fixe de l'oEmbed, lecture du JSON), `text.rs` (nettoyage, construit les types bornés du protocole), `picture/` (signature, dimensions, décodage, réduction, réencodage ; le code de `gifs/deposit/first_frame.rs` et `preview.rs` y est factorisé, deuxième usage), `pipeline.rs` (une demande, de bout en bout), `queue.rs` (simultanés, par domaine et par adresse, attente), `limits.rs` (débit par membre, mémoire des échecs ; types purs, instant en paramètre), `domains.rs` (listes autorisée et interdite, fonction pure), `store.rs` (traits de lecture et d'écriture, deux implémentations), `requests.rs` (retrait, réglages).
- **Déroulé** : après la diffusion du message (`chat::post`, `chat::edit` si le premier lien change), le chat dépose une demande (message, lieu, auteur, lien) dans la file et rend la main. La demande passe : réglage activé, listes, débit du membre, mémoire des échecs, réutilisation sur 24 heures, puis chargement, lecture, image, écriture, diffusion. L'écriture est **conditionnelle, dans une transaction** : le message existe encore, son premier lien est toujours celui chargé, il n'a ni aperçu ni retrait, et les aperçus sont toujours activés. Sinon le résultat est jeté. Un seul chargement décide de la suite : les premiers octets du corps aiguillent vers l'image (fichier temporaire, `max_file_bytes`) ou vers la page (mémoire, 1 Mo).
- **Images** : téléchargées dans `files/tmp/` (jamais en mémoire entière), décodées dans `spawn_blocking` derrière un sémaphore à une place, réencodées, écrites dans les blobs existants. Le fichier temporaire est effacé dans tous les cas.
- **SQLite, `0021`** (T146) : `link_previews` (message en clé primaire et `ON DELETE CASCADE`, état `shown` ou `removed` (retiré : seuls le lien et l'état restent), lien, adresse normalisée, hôte, genre, textes, date de chargement, identifiants aléatoires, empreintes et dimensions des deux images), déclencheurs de `refs` sur ses deux colonnes d'empreinte, index sur (lien, date) et sur chaque empreinte. `0022` (T148) : `settings.link_previews` et table `link_preview_domains` (domaine, liste).
- **Ramassage** : `chat::delete`, `cleanup/apply.rs` et les suppressions de lieu appellent `files::collect` aussi quand un aperçu avait une image (`Holding` et `CleanupCount` apprennent les aperçus).
- **Droits** : `rights/previews.rs` (nouveau sous-module, `rights.rs` est à 399 lignes) : lire un aperçu = lire le message ; retirer = auteur, ou admin qui peut lire le message ; régler = admin.
- **HTTP** : `GET /previews/<PreviewPictureId>`, sur le modèle de `GET /files` (jeton, droit relu à chaque requête, 404 sinon).
- **Réglages** : `[link_previews]` (`enabled`, `allowed_domains`, `blocked_domains`) lus, écrits, comparés, planifiés et appliqués à chaud comme la banque de GIF ; `Change::SetLinkPreviews` et `Change::SetLinkPreviewDomains` ; les listes sont lues à part, pas dans `server_settings()` (relu à chaque diffusion).
- **Stockage** : `StorageUsage` et `StorageReport` gagnent `link_previews_bytes` ; le quota total les compte déjà (somme des blobs).
- **Client, état** (`client-core`) : l'aperçu vit avec le message (`state`), mis à jour par les événements. `view/link_preview.rs` (nouveau) construit `LinkPreviewView` : carte, image, ou rien (masqué par spoiler, par le réglage, par la fonctionnalité désactivée). `Remote::Preview(PreviewPictureId)` s'ajoute au transport des fichiers ; les images passent par `decode_still` et ses plafonds.
- **Client, interface** (`crates/client`) : `views/link_preview.rs` (carte, croix), boîte d'avertissement extraite de la fiche de membre dans `views/link_warning.rs` (deuxième usage), onglet `views/admin_previews.rs`, case de l'onglet « Apparence ».
- **Traduction** : `i18n/link_previews.rs`.

### Protocole 10

- **Types** : `LinkPreview { url, address, host, content }` (`url` : le lien tel qu'écrit, pour le retrouver dans le texte ; `address` : sa forme normalisée, en ASCII imprimable, montrée et ouverte) ; `content` = `page { site_name?, title, description?, thumbnail? }`, `video { title, author?, thumbnail? }` ou `image { thumbnail, picture }`. `PreviewPicture { id: PreviewPictureId, width, height }`. Textes en types bornés (`PreviewTitle`, `PreviewDescription`, `PreviewLabel`), validés à la construction et à la désérialisation selon F416 ; `PreviewHost` en ASCII minuscule.
- **Message** : `ChatMessage.link_preview: Option<LinkPreview>`. Il n'entre pas dans `QuotedContent`.
- **Serveur → client**, sous `ServerMessage::LinkPreview(LinkPreviewEvent)` : `link_preview_added { channel_id, message_id, preview }` et `link_preview_removed { channel_id, message_id }` (aux lecteurs du message) ; `link_preview_moderated { channel_id, message_id }` (à l'auteur seul) ; `link_preview_settings { state, allowed_domains, blocked_domains }` (aux admins : réponse et diffusion).
- **Client → serveur** : `remove_link_preview { message_id }` ; `get_link_preview_settings` ; `set_link_preview_settings { state, allowed_domains, blocked_domains }` (remplace les trois).
- **Fonctionnalités** : `ServerFeatures.link_previews`. **Stockage** : `StorageReport.link_previews_bytes`. **HTTP** : `GET /previews/<id>`.
- **Aucun message** ne porte l'état d'un chargement ni la cause d'un échec (F424).

### Adresses refusées (F405)

IPv4 : `0.0.0.0/8`, `10.0.0.0/8`, `100.64.0.0/10`, `127.0.0.0/8`, `168.63.129.16/32`, `169.254.0.0/16`, `172.16.0.0/12`, `192.0.0.0/24`, `192.0.2.0/24`, `192.88.99.0/24`, `192.168.0.0/16`, `198.18.0.0/15`, `198.51.100.0/24`, `203.0.113.0/24`, `224.0.0.0/4`, `240.0.0.0/4` (diffusion comprise).

IPv6 : tout ce qui est hors de `2000::/3`, et dans `2000::/3` : `2001::/23` (Teredo et autres usages spéciaux), `2001:db8::/32`, `2002::/16` (6to4), `3fff::/20`. S'y ajoutent, lues au démarrage et à chaque changement : l'adresse que le serveur annonce et celles où il écoute. Sont donc refusées `::`, `::1`, `::ffff:0:0/96`, `64:ff9b::/96`, `64:ff9b:1::/48`, `100::/64`, `fc00::/7`, `fe80::/10`, `fec0::/10`, `ff00::/8`.

### Prototype et replis

Code jetable, dans `crates/server/examples/fetch_probe/` sur une branche `proto/v1.9` qui n'est pas fusionnée. Seules les mesures entrent dans [v1.9/decisions.md](decisions.md). Les faux sites tournent sur la machine, atteints par un connecteur de test ; aucune fenêtre n'est ouverte.

**T140 — chargement sortant.** Niveau : dev senior.

| | Ce qu'on mesure | Critère de réussite | Repli |
| --- | --- | --- | --- |
| (a) Adresses | La règle de F405 sur une table de 80 cibles refusées (chaque plage, les écritures déguisées de `127.0.0.1` et de `169.254.169.254`) et 20 adresses publiques. Un nom à deux adresses, une publique et une privée. Un résolveur qui change de réponse au second appel. | 80 refus sur 80, 20 acceptées sur 20, 0 connexion vers une cible refusée (compteur du connecteur), exactement 1 résolution par requête. | Aucun : le critère est bloquant. Si `url` laisse passer une écriture déguisée, l'hôte numérique est refusé d'office. |
| (b) Durées | Site à un octet par seconde (en-têtes, puis corps), site muet après connexion, 4 redirections, redirection vers une adresse privée. | Coupé entre 10,0 et 10,5 s dans les trois premiers cas ; échec à la 4e redirection ; 0 connexion vers l'adresse privée. | Client `hyper` incapable de tenir l'échéance : `reqwest` avec `no_proxy()`, redirections coupées, résolveur imposé et connexions non gardées, ligne dans les dépendances. |
| (c) Tailles | Corps sans fin, `Content-Length` menteur, bombe `gzip` de 1 Go, en-têtes de 1 Mo. Mémoire du processus pendant chaque cas. | Lecture arrêtée à 1 Mo (+ un tampon de 64 Kio au plus) ; en-têtes refusés à 16 Kio ; moins de 8 Mio de mémoire en plus dans chaque cas. | Décompression par blocs plus petits ; en-têtes bornés par un lecteur maison placé avant `hyper`. |
| (d) Pages | Analyseur sur quatre entrées hostiles de 1 Mo (que des `<`, 100 000 `meta`, attribut jamais fermé, 10 000 niveaux). Puis 20 pages publiques réelles et 3 vidéos YouTube, chargées une fois chacune (liste écrite dans les décisions avant de lancer). | Moins de 20 ms par entrée hostile, et un temps qui ne fait pas plus que 2,5 fois quand l'entrée double ; titre obtenu sur 16 pages sur 20 au moins et sur les 3 vidéos ; aperçu complet en moins de 3 s au p95. | Moins de 16 pages : `tl`, puis `html5ever` sur l'entrée bornée, ligne dans les dépendances. p95 au-dessus de 3 s : noté, la cible non fonctionnelle est revue avec Bastien. |
| (e) Images | PNG, JPEG, WebP et GIF de 30 000 × 30 000 de quelques Ko ; au plafond (16 millions de pixels, 64 Mio décodés), le pire de chaque format, décodé, réduit, réencodé : JPEG progressif à nombreuses passes, PNG entrelacé avec transparence, WebP sans perte, GIF ; 40 fichiers corrompus ou tronqués et 10 000 mutations d'octets ; JPEG avec EXIF et position ; SVG et HTML servis comme des images. | Refus en moins de 5 ms et moins de 1 Mio de mémoire en plus ; décodage au plafond en moins de 3 s de processeur et moins de 128 Mio en plus, pour le pire format ; 0 plantage et 0 panique non rattrapée ; aucune métadonnée dans les sorties ; miniatures de 256 Kio au plus ; SVG et HTML refusés. | Mémoire ou temps : plafond ramené à 8 millions de pixels, puis format le plus coûteux borné à part. Un format qui fait tomber le processus (pile, arrêt brutal) : ce format est retiré de la V1.9 et noté « à valider par Bastien ». |
| (f) Charge | 200 demandes d'un coup vers un faux site lent. | Jamais plus de 4 connexions, ni plus de 2 par domaine ou par adresse ; 32 en attente ; le reste abandonné en moins de 1 ms chacun. | Aucun : c'est du code du plan. |
| (g) Poids | Taille du binaire `disvoice-server` en `--release`, avant et après les dépendances. | Moins de 4 Mo de plus. | Retirer `encoding_rs` (UTF-8 seulement), puis WebP. |

Les 23 chargements réels de (d) partent de la machine de développement : les sites voient son adresse. C'est le seul trafic réel du prototype ; tout le reste passe par des faux sites. Non couvert par T140, vu à la recette : l'image Docker (musl, `FROM scratch`), sa résolution de noms en IPv6, sa taille.

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 80 | T140 — prototype : chargement sortant | T141 — protocole 10 |
| 81 | T142 — serveur : connexions sortantes | T143 — serveur : page, YouTube, texte |
| 82 | T144 — serveur : images | T145 — client : carte, spoiler, avertissement, « Masquer » |
| 83 | T146 — serveur : aperçus dans le chat | T147 — client : images d'aperçu |
| 84 | T148 — serveur : retrait, modification, réglages, stockage | T149 — client : croix de retrait, bandeau |
| 85 | T150 — client : onglet d'admin, stockage, bout en bout | T151 — MCP, bot, ligne de commande, documentation |
| 86 | T152 — recette V1.9 et version `0.9.0-beta.1` | — |

Les règles des étapes à deux agents s'appliquent (un worktree par agent, branche `v1.9/tNNN` ; les corrections mécaniques des `match` exhaustifs et des `ChatMessage { … }` écrits à la main vont à T141). Aucune tâche ne dépend d'une tâche de sa propre étape. T142 attend les mesures de T140. T140 est un prototype jeté, hors du tableau des niveaux : il va à un dev senior, sans revue. T152 va à un dev senior, l'orchestrateur vérifiant la recette. Croisements connus :

- Étape 80 : aucun (T140 reste sur `proto/v1.9`).
- Étape 81 : `crates/server/Cargo.toml`, `Cargo.lock` et la déclaration des modules dans `lib.rs`. T143 n'écrit que du code pur (octets → aperçu) et n'appelle pas `outbound/`.
- Étape 82 : aucun.
- Étape 83 : aucun. T147 se teste avec le faux transport.
- Étape 84 : aucun. T149 se teste sur le modèle.
- Étape 85 : `client-core/src/i18n/mod.rs` et `admin_tools/` (T150 n'y touche que `storage.rs`, T151 que `spec.rs`).

**Niveaux** : T141, T142, T143, T144, T146 et T148 sont **sensibles**. T145, T147, T150 et T151 sont **normales**. T149 est **simple**. En plus du tableau de « Boucle de travail », les six tâches sensibles passent par le skill `security-review` sur leur diff, lancé par le dev après `code-review` (choix S12, à valider).

### Tâches

T140 à T152 sont faites : [historique.md](historique.md).

### Refus à la relecture

Ceux des versions précédentes s'appliquent ([v1.2/plan.md](../v1.2/plan.md) à [v1.8/plan.md](../v1.8/plan.md)), avec `docs/v1.9/spec.md` comme périmètre. S'ajoutent :

- Une connexion sortante ouverte ailleurs que par `outbound/` ; un `TcpStream::connect` ou une résolution de nom dans `link_preview/` ; une connexion ouverte sur un nom plutôt que sur une adresse vérifiée ; une seconde résolution du même nom dans une requête.
- Une exception à la règle des adresses pour les tests, la boucle locale, un réglage ou une liste d'admin ; un connecteur de test qui reçoit autre chose qu'une adresse vérifiée ; une plage de F405 sans sa ligne dans la table de test.
- Une redirection suivie par la bibliothèque ; une redirection, un `og:image` ou une miniature d'oEmbed chargés sans repasser par toute la vérification.
- Un en-tête sortant hors de la liste de F406 ; un cookie gardé ; une variable d'environnement de proxy lue ; une réserve de connexions.
- Une durée par étape au lieu de l'échéance unique ; une taille tirée de `Content-Length` ; une réponse lue en entier avant d'être bornée ; une décompression non bornée.
- Une adresse d'oEmbed ou toute autre adresse à contacter lue dans une page, hors `og:image` ; une adresse lue dans une page gardée en base, envoyée au client ou ouverte par la carte.
- Un type d'image décidé par `Content-Type` ou par l'extension ; un décodage avant la lecture des dimensions ; un décodage dans une tâche Tokio ou hors du sémaphore ; des octets d'origine écrits dans les blobs ou servis ; un fichier temporaire qui survit.
- Un texte d'aperçu qui passe par la mise en forme, les mentions, les emojis ou la recherche ; un texte gardé sans nettoyage ; un `LinkPreview` construit sans ses types bornés ; un aperçu dans `QuotedContent`, dans une notification ou donné au modèle de langage du bot.
- Un moteur HTML, un script exécuté, une ressource de la page chargée hors la miniature.
- Un message retardé ou refusé à cause d'un aperçu ; un message du protocole, une erreur ou une différence de réponse qui dit qu'un chargement a échoué, pourquoi, ou qu'il est en cours.
- Dans le journal : le texte d'erreur d'une bibliothèque, le chemin ou les paramètres d'un lien, un octet de page ou d'image, un titre, et, pour une conversation, l'adresse ou l'hôte.
- Un droit sur un aperçu décidé hors de `rights` ; une image d'aperçu servie sans jeton ou sans relire le droit sur le message ; un admin qui retire ou voit un aperçu d'une conversation dont il n'est pas participant ; une limite tenue par le client seul.
- Un aperçu écrit sans la condition de la transaction (message présent, même premier lien, ni aperçu ni retrait, aperçus activés) ; un aperçu retiré qui revient, par modification ou par réutilisation ; un texte ou une image gardés après un retrait.
- Un plafond compté par hôte seulement, qu'un sous-domaine neuf contourne ; un nom d'hôte comparé avec son point final.
- Une image d'aperçu comptée dans le quota d'un membre ; un blob d'aperçu qui reste après la disparition de son message.
- Côté client : une image donnée par adresse, une requête vers autre chose que le serveur, un lien d'aperçu ouvert sans la boîte de F387, une image d'aperçu décodée hors de `decode_still`.
- Une dépendance ajoutée sans sa ligne dans [v1.9/decisions.md](decisions.md), ou une dépendance en C ; `panic = "abort"` dans un profil.
- Un test du § 8 remplacé par un test plus faible, marqué `ignore`, ou qui contacte un vrai site.
- Hors périmètre : lecture d'une vidéo dans le chat, plusieurs aperçus par message, GIF animé en aperçu, aperçu avant l'envoi, aperçu des liens du profil, intégrations de services au-delà d'Open Graph et de YouTube, réglage de proxy, purge dédiée des aperçus.
