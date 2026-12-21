# Disvoice — Plan d'implémentation

La spec est dans [SPEC.md](SPEC.md). Ce fichier ne contient que le travail en cours : l'architecture, l'état de reprise et les tâches qui restent : celles de la V1.9, T140 à T152, préparée le 21/12/2026 et pas encore commencée (la V1.8, T116 à T134, et sa passe de fixes, T135 à T139, sont faites). Une tâche vérifiée et commitée est cochée, puis déplacée dans l'historique.

Les documents de suivi sont rangés par version, dans `docs/v1.x/` : `spec.md` (choix fonctionnels arrêtés avec Bastien), `exigences.md` (exigences F numérotées), `plan.md` (versions passées), `historique.md`, `decisions.md`, `recette.md`, `essais.md`. Les fichiers du même nom à la racine de `docs/` n'en sont que l'index. Les exigences numérotées (F) sont dans `exigences.md` du dossier de leur version ; [SPEC.md](SPEC.md) ne garde que l'objectif, les principes, les choix techniques, les exigences non fonctionnelles et le périmètre. Une tâche de la version en cours ne lit que ce fichier, [SPEC.md](SPEC.md) et le dossier de sa version ; une exigence F d'une version passée se retrouve par une recherche dans `docs/`.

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

## Reprise — état au 21/12/2026

**La V1.9 « Aperçus de liens » est préparée, rien n'est codé** : exigences F381 à F428 ([v1.9/exigences.md](v1.9/exigences.md)), relevé du code, choix techniques et 34 choix de cadrage à valider ([v1.9/decisions.md](v1.9/decisions.md), [v1.9/essais.md](v1.9/essais.md)), plan T140 à T152 (section « V1.9 » ci-dessous). Prochaine étape : l'étape 80 (T140 et T141), quand Bastien lance le développement. La ligne V1.9 de [ESSAIS.md](ESSAIS.md) reste à ajouter (fichier en cours de modification par Bastien le 21/12/2026).

**La V1.8 « Rester joignable » est codée et recettée sur papier** : T116 à T134 faites (étapes 68 à 77), exigences F315 à F378, protocole 9. Version `0.8.0-beta.2` dans `Cargo.toml` depuis la passe de fixes du 20/12/2026 (T135 à T139 : exigences F319, F322, F339, F344, F349, F351, F358 modifiées, F379 et F380 ajoutées ; protocole toujours 9, avec l'état `refused` en plus), **sans tag** : il est posé par Bastien. Recette : [v1.8/recette.md](v1.8/recette.md) ; tâches : [v1.8/historique.md](v1.8/historique.md) ; choix : [v1.8/decisions.md](v1.8/decisions.md) ; plan : [v1.8/plan.md](v1.8/plan.md). Les plans des versions passées sont dans `docs/v1.x/plan.md`.

**Aucun essai à la main n'est fait** : une seule séance à prévoir, liste dans [ESSAIS.md](ESSAIS.md) (section 11 quater) et ordre dans [v1.8/essais.md](v1.8/essais.md) (67 essais). Les 59 « Choix à valider (V1.8) » et ceux pris en route (« à valider par Bastien » dans [v1.8/decisions.md](v1.8/decisions.md)) attendent Bastien.

**Dernier état vérifié** : `main` après la passe de fixes (`0.8.0-beta.2`) : `cargo fmt`, les trois `clippy`, `cargo test --workspace` : 3 753 réussis, 0 échec, 1 ignoré ; CI verte sur `3549e1f` (T135, T137, T138 ; run 50648211716) et sur `2f6eb81` (T136 et version ; run 50651710270). Avant la passe : `main` à `6e76e74` (recette T134) : `cargo fmt`, les trois `clippy`, `cargo test --workspace` : 3 726 réussis, 0 échec, 1 ignoré. CI : verte sur `5a61736` ; en échec sur `800cb9a` (T133) par le seul test `the_autostart_box_reads_and_sets_the_system`, corrigé depuis (`721ea99`) ; en échec sur `6e76e74` par manque de place sur le disque du runner Linux, tests passés ; **verte sur `af7b245`** (run 50580038139), qui libère de la place avant les compilations du job Linux. Recette T134 : voir les résultats de [v1.8/recette.md](v1.8/recette.md#résultats) ; image Docker de 21,3 Mo (arm64).

**Code jamais exécuté** : les notifications et l'icône sous Windows (compilées par la CI seulement) ; aucune notification réelle émise sous macOS ; icône, pastille, fenêtre cachée et lancement au démarrage vus seulement dans les prototypes T116 et T118, pas dans le client livré.

**Tests instables sous charge**, réussis relancés seuls : `software_delay_of_the_voice_chain_stays_under_80_ms`, `a_viewer_switches_from_one_share_to_another`, `the_mic_test_records_the_processed_voice_and_sends_nothing`, `a_cap_changed_by_the_configuration_applies_live`, `advanced_noise_reduction_is_applied_mid_call_by_the_full_engine`, `changed_certificate_raises_the_alert_then_trust_reconnects`. Sur la CI Linux, `a_restart_erases_what_nothing_references` a échoué une fois (run 50543552480 : 2 fichiers au lieu de 3 ; cause non prouvée, course supposée à l'arrêt du serveur). `a_profile_with_100_000_messages_answers_in_less_than_50_ms` était une vraie régression, corrigée (`5a61736`, index couvrant). `the_autostart_box_reads_and_sets_the_system` était un défaut du test (le faux système n'était relu qu'à un nouvel écran), corrigé le 20/12/2026.

**Branche `proto/v1.8`** (exemples des prototypes T116 à T118) : non fusionnée, PR brouillon [smbpunt/disvoice#5](https://github.com/smbpunt/disvoice/pull/5) ; sa dernière CI est verte (run 50504991007, relue le 20/12/2026).

**Limites connues de la V1.8** : listées dans [v1.8/decisions.md](v1.8/decisions.md) et dans « Limites connues (V1.8) » de [PROTOCOL.md](PROTOCOL.md).

**La V1.7** : tag `v0.7.0-beta.1` posé sur son commit de recette ; recette [v1.7/recette.md](v1.7/recette.md). **Tags plus anciens** : `v0.6.0-beta.3` sur `2e4f814` (release complète). `0.6.0-beta.4` n'a jamais eu de tag. **T93** (mémoire des GIF animés, R8 de la V1.6) reste à lancer à part, machine libre. T100 reste ouverte jusqu'à l'essai T114.1.

**Reste à Bastien** :

- poser le tag `v0.8.0-beta.2` (aucun tag `v0.8.0-beta.1` n'a été posé) ;
- les 17 essais de la passe de fixes (T135.1 à T138.4), Windows 11 en « Ne pas déranger » d'abord (T138.1) ;
- la séance d'essais à la main de la V1.8, puis celle de la V1.7 ([v1.7/essais.md](v1.7/essais.md), 60 essais) et la suite des versions précédentes : tout est dans [ESSAIS.md](ESSAIS.md) ;
- les choix à valider de la V1.8, de la V1.7 (X4 à X14 et les 46 choix de cadrage) et des versions précédentes ([ESSAIS.md](ESSAIS.md), « Choix à valider ») ;
- `[profile] photos = false` du fichier : le code l'applique à chaud (`provisioning/apply.rs`, relevé du 19/12/2026), contrairement à la note T108 de [v1.7/decisions.md](v1.7/decisions.md) ; l'essai T108.3 le confirmera pour le fichier ;
- les icônes de site sont dessinées à la main (X8 de la V1.7) : les remplacer par celles de Simple Icons demande son accord pour le téléchargement.

**Script de vérification** de l'orchestrateur : `.claude/verify.sh <worktree> <journal>` (hors dépôt), à lancer par `zsh`.

**À savoir pour la suite** :

- après chaque fusion : `cargo clippy -p disvoice-bot -p disvoice-mcp --all-targets -- -D warnings`, `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings`, puis `gh run list --branch main`. `cargo test --workspace` ne voit pas ces configurations ;
- le worktree d'un dev part de `origin/main`, pas du `main` local : pousser `main` avant de lancer un dev ;
- la CI ne se lance pas pour un push qui ne touche que `docs/` ou des `.md` (`paths-ignore` de `ci.yml`) : la CI à lire est alors celle du dernier commit de code ;
- le code Windows de `crates/platform` et de `crates/client` ne se compile pas sur le Mac : seule la CI le vérifie ;
- aucune mesure du client ne peut tourner pendant que Bastien utilise la machine (fenêtre recouverte non dessinée) ;
- le serveur n'attend pas la fin des sessions à l'arrêt : un test ne doit rien affirmer sur le disque juste après `shutdown()`.

La V1.8 est dans [v1.8/plan.md](v1.8/plan.md). La V1.7 est dans [v1.7/plan.md](v1.7/plan.md).

## Passe de fixes V1.8 (étapes 78 et 79)

Faite le 20/12/2026 : T135 à T139, les six points « À corriger » de la séance Windows. Détail dans [v1.8/historique.md](v1.8/historique.md), choix dans [v1.8/decisions.md](v1.8/decisions.md) (« passe de fixes »), essais T135.1 à T138.4 dans [v1.8/essais.md](v1.8/essais.md).

## V1.9

« Aperçus de liens » : sous un message, la carte ou l'image du premier lien, obtenue par le serveur. Exigences F381 à F428 de [v1.9/exigences.md](v1.9/exigences.md) ; F33, F34, F61, F76, F90, F134, F135, F202, F255, F256, F258 à F260, F262, F316, F330, F340, F367 et F368 étendues ou modifiées. Choix fonctionnels arrêtés : `docs/v1.9/spec.md`, qui fait foi. Choix techniques et choix de cadrage à valider : [v1.9/decisions.md](v1.9/decisions.md). Protocole 10, décrit ci-dessous et écrit dans [PROTOCOL.md](PROTOCOL.md) par T141. Version visée à la fin : `0.9.0-beta.1`.

Le § 8 de la spec (F402 à F428) est exigé : chaque exigence porte ses tests, et une tâche n'est finie que si tous les tests de ses exigences existent et passent.

### Architecture V1.9

Pas de nouveau crate, pas de nouveau binaire, pas de nouveau port ouvert. Le serveur ouvre pour la première fois des connexions sortantes vers des sites.

- **Ce qui existe déjà** (relevé du 21/12/2026, [v1.9/decisions.md](v1.9/decisions.md)) : le serveur n'a ni client HTTP, ni autorités de certification, ni analyseur de liens. Il décode déjà une image dans un seul cas (première image d'un GIF du dossier de dépôt, `gifs/deposit/`), avec dimensions lues avant et panique rattrapée. `chat/audience.rs` sait diffuser « à ceux qui lisent ce message », canal ou conversation. Les blobs sont comptés par déclencheurs. Dans le chat du client, un lien s'ouvre sans avertissement.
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

Code jetable, dans `crates/server/examples/fetch_probe/` sur une branche `proto/v1.9` qui n'est pas fusionnée. Seules les mesures entrent dans [v1.9/decisions.md](v1.9/decisions.md). Les faux sites tournent sur la machine, atteints par un connecteur de test ; aucune fenêtre n'est ouverte.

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

- [ ] **T140** — Prototype : chargement sortant. Voir « Prototype et replis ». Fini quand les sept mesures sont écrites dans les décisions, avec les replis retenus.
- [ ] **T141** — Protocole 10 (sensible). Types, événements, requêtes, `ServerFeatures.link_previews`, `StorageReport.link_previews_bytes`, `PROTOCOL.md` dans le même changement, tests `tests_v10`. `crates/text` : fonction publique du premier lien et de son spoiler (F382). Le serveur répond `invalid_state` aux trois requêtes et n'envoie aucun aperçu. Exigences : F382, F415 à F418 (types), F424 (aucun message d'état). Fini quand un `LinkPreview` hors règles est refusé à la désérialisation.
- [ ] **T142** — Serveur : connexions sortantes (sensible). Module `outbound/`, ses deux traits et les autorités de certification dans `ServerOptions` (le trait `Resolve` de `announce/resolver.rs` est réutilisé s'il convient, sinon le nouveau porte un autre nom), faux site et connecteur de test dans `tests/common/`. Exigences : F402 à F409, F426, et la partie « aucune connexion » de F424. Ne touche pas au chat. Fini quand tous les tests listés sous ces exigences passent.
- [ ] **T143** — Serveur : page, YouTube, texte (sensible). `link_preview/page`, `youtube.rs`, `text.rs` : des octets et un type de contenu en entrée, un aperçu sans image ou rien en sortie. Exigences : F384, F385, F410 (construction de la requête et lecture de la réponse), F415 à F417, F419 (analyse bornée).
- [ ] **T144** — Serveur : images (sensible). `link_preview/picture/`, factorisation de `gifs/deposit`, `image` avec `webp`. Un fichier en entrée, une miniature et une version d'affichage en sortie. Exigences : F386 (formats), F388 (tailles), F411 à F414 (sauf le test de réponse du WebSocket, à T146). Les plafonds des aperçus sont des constantes à part : ceux du dépôt des GIF ne changent pas, et ses tests passent sans changement.
- [ ] **T145** — Client : carte, spoiler, avertissement, « Masquer » (normale). État et vue de l'aperçu, carte sous le message, masquage par spoiler, boîte d'avertissement extraite de la fiche de membre, case « Masquer les aperçus de liens », fonctionnalité désactivée. Exigences : F383, F384, F385, F387, F391 (arrivée en direct), F393, F396, F415, F418, F427 (test de structure).
- [ ] **T146** — Serveur : aperçus dans le chat (sensible). Migration `0021`, `pipeline.rs`, `queue.rs`, `limits.rs`, branchement sur `chat::post`, écriture conditionnelle, diffusion, réutilisation sur 24 heures, `GET /previews`, ramassage des blobs, ligne de stockage, arrêt du serveur. Exigences : F381, F382, F389 à F392, F404 et F410 de bout en bout, F405 (adresses du serveur), F414 (réponse du WebSocket pendant un décodage), F419 (compteur de requêtes), F420 à F425, F428 (lecture).
- [ ] **T147** — Client : images d'aperçu (normale). `Remote::Preview`, miniature de la carte, image directe dans le fil et dans la visionneuse, aucune image demandée quand l'aperçu est masqué. Exigences : F386, F388, F393, F396, F427.
- [ ] **T148** — Serveur : retrait, modification, réglages (sensible). `remove_link_preview`, `link_preview_moderated`, `rights/previews.rs`, modification du premier lien (`store::edit` rend l'ancien texte, pour comparer les deux premiers liens), effacement des textes et des images au retrait, migration `0022`, `[link_previews]` dans tout le chemin de la configuration, requêtes d'admin, désactivation, `domains.rs`. Exigences : F394, F395, F397 à F399, F400 (commentaire du fichier), F428.
- [ ] **T149** — Client : croix de retrait, bandeau (simple). Croix au survol pour l'auteur et pour un admin (dans une conversation, d'après son rôle sur le serveur, pas d'après `Authority::Participant`), événements de retrait, bandeau et son. Exigences : F394, F395.
- [ ] **T150** — Client : onglet d'admin, stockage, bout en bout (normale). Onglet « Aperçus de liens » (interrupteur, deux listes éditables, texte de F400), ligne « Aperçus de liens » du stockage, tests d'intégration client et serveur réels avec le faux site, dans `client-core/tests` : envoi, arrivée, spoiler, retrait, modification, désactivation. Exigences : F389, F398 à F400, F427 (le faux site ne voit aucun client).
- [ ] **T151** — MCP, bot, ligne de commande, documentation (normale). Description de `[link_previews]` et ligne de stockage dans les outils, test « aucun contenu d'aperçu » sur le modèle de `direct_leak_tests.rs`, bot et ligne de commande qui ignorent l'aperçu, `README.md`, `docs/MCP.md`, phrases de « invariants révisés » (le principe de `docs/SPEC.md` est déjà révisé par la préparation). Exigences : F383, F400, F401.
- [ ] **T152** — Recette V1.9 et version `0.9.0-beta.1`. Chaque exigence F381 à F428 rapprochée de ses tests, un par un pour le § 8 ; image Docker construite, taille et résolution de noms vérifiées ; mesure de mémoire du serveur pendant un décodage ; `v1.9/recette.md` ; essais à la main rangés dans [ESSAIS.md](ESSAIS.md).

### Refus à la relecture

Ceux des versions précédentes s'appliquent ([v1.2/plan.md](v1.2/plan.md) à [v1.8/plan.md](v1.8/plan.md)), avec `docs/v1.9/spec.md` comme périmètre. S'ajoutent :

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
- Une dépendance ajoutée sans sa ligne dans [v1.9/decisions.md](v1.9/decisions.md), ou une dépendance en C ; `panic = "abort"` dans un profil.
- Un test du § 8 remplacé par un test plus faible, marqué `ignore`, ou qui contacte un vrai site.
- Hors périmètre : lecture d'une vidéo dans le chat, plusieurs aperçus par message, GIF animé en aperçu, aperçu avant l'envoi, aperçu des liens du profil, intégrations de services au-delà d'Open Graph et de YouTube, réglage de proxy, purge dédiée des aperçus.

## Boucle de travail

Trois rôles : l'**orchestrateur** (session principale, Fable), le **dev senior** (Opus) et le **dev junior** (Sonnet, tâches simples). L'orchestrateur ne code pas les tâches lui-même. Chaque tâche du plan porte un niveau, fixé quand la version est préparée, qui décide du modèle et des relectures :

| Niveau | Quand | Dev | Revue par le dev | Vérification de l'orchestrateur |
| --- | --- | --- | --- | --- |
| **Simple** | Côté client seulement (`client-core`, `client`, catalogues i18n, et dans `crates/platform` une image ou une valeur de plus dans un code qui existe, sans nouvel appel système), le besoin est entièrement décrit et suit un mécanisme qui existe déjà : un bouton déplacé, une confirmation, un texte, un état de plus, un test, la plupart des retours d'essais | Dev junior (Sonnet) | Non ; un agent Opus en effort `medium` lance `code-review` sur son diff, et ce qui est fondé retourne au dev junior | Aucune |
| **Normale** | Côté client, mais avec un mécanisme nouveau ou un choix de conception à faire, ou un nouvel appel système ou un nouveau module dans `crates/platform` | Dev senior (Opus) | `code-review`, axe règles du dépôt | Lit la liste des fichiers modifiés (`git diff --stat`) et le rapport du dev ; build, lint et tests complets ; n'ouvre le diff que si un fichier, le rapport ou un test l'inquiète |
| **Sensible** | Protocole, serveur, droits, base de données ou chaîne audio temps réel touchés | Dev senior (Opus) | `code-review`, axe règles du dépôt | Lit le diff contre les exigences F et « Refus à la relecture » ; build, lint et tests complets |

Chaque vérification ne se fait qu'une fois : le dev vérifie les règles de `CLAUDE.md`, l'orchestrateur vérifie la spec et que tout tient ensemble. Pas d'autre relecture. Le niveau se décide sur le risque, pas sur le nombre de crates ni de lignes. Le côté Sensible est strict : un doute sur le protocole, le serveur, les droits, la base ou l'audio, et la tâche est Sensible. Hors de ce côté Sensible, un doute ne fait pas monter la tâche : si le mécanisme existe déjà, elle est Simple. Une tâche qui sort de son périmètre en cours de route, ou devient nettement plus grosse que prévu, est reprise au niveau au-dessus.

1. L'orchestrateur lance un dev par tâche (deux en parallèle quand l'étape le prévoit), avec la tâche, les exigences F concernées et les fichiers autorisés. Deux tâches simples d'une même étape qui touchent les mêmes fichiers vont au même dev junior.
2. Le dev implémente (pour une tâche simple, la revue est faite par l'agent Opus `medium` lancé par l'orchestrateur, pas par le dev junior), fait passer `cargo fmt`, `cargo clippy` et les tests, lance la revue prévue par le niveau, corrige ce qu'il juge fondé, puis rend la main avec un rapport court : ce qui est fait, ce qui ne l'est pas, les remarques de revue écartées et pourquoi. Il ne commite pas.
3. L'orchestrateur vérifie selon le niveau. Si c'est insuffisant, il renvoie le dev corriger. Les tests complets du workspace et les deux `clippy` à part tournent au moins une fois par étape, même si elle ne contient que des tâches simples.
4. Il coche la tâche, la déplace dans `historique.md` du dossier de la version en cours, note les décisions dans son `decisions.md` et les essais à la main dans son `essais.md`, avec une ligne dans la liste vivante [ESSAIS.md](ESSAIS.md), commite le code et ses documents ensemble, pousse sur `main` une seule fois par tâche (une seule fois par étape quand deux agents travaillent en parallèle), supprime le worktree du dev (`git worktree remove`, la branche reste), puis lance la tâche suivante. Filet de sécurité : `scripts/clean-worktrees.sh`, lancé par un hook Claude local, retire les worktrees propres déjà fusionnés et vide le `target/` des autres après une heure sans activité.
