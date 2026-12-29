# Disvoice V1.6 — Décisions et mesures

Partie V1.6 de [DECISIONS.md](../DECISIONS.md).

## V1.6 — choix du cadrage

Choix faits le 10/12/2026 en écrivant F229 à F265 et le protocole 6, là où `docs/v1.6/spec.md` ne dit rien. **Tous sont à valider par Bastien.** Les choix de `docs/v1.6/spec.md` lui-même ne sont pas rouverts.

Messages et fichiers :

- **Message sans texte (F30)** : un message peut ne porter que des fichiers. Son extrait (message cité, épinglés, résultats, « On parle de vous ») est le nom de son premier fichier.
- **Fichier vide (F234)** : refusé.
- **Fichiers joints (F235)** : affichés au-dessus de la saisie, propres au canal comme le brouillon ; une image y montre sa miniature.
- **Pendant l'envoi (F237)** : une barre par fichier, « Annuler » rend le texte et les fichiers à la saisie, un échec aussi ; la saisie reste utilisable pour le message suivant.
- **Dernier fichier d'un message sans texte (F238)** : le retirer en modifiant est refusé ; il faut écrire un texte ou supprimer le message.
- **Images (F239)** : reconnues par le début du fichier, pas par l'extension. L'orientation de la photo est appliquée avant de retirer les métadonnées (sinon une photo de téléphone s'afficherait couchée). Une image illisible part comme un fichier ordinaire. Un GIF a une miniature fixe, sa première image.
- **Dimensions** : annoncées par le client qui envoie, puisque le serveur ne décode pas ; elles ne servent qu'à réserver la place de la miniature.
- **Fil (F240)** : plusieurs images d'un message se suivent en rangée ; une miniature se charge quand le message approche de la zone visible.
- **Visionneuse (F242)** : un clic à côté ferme aussi ; les touches ← et → doublent les flèches.
- **Téléchargement (F243)** : nom déjà pris → « notes (1).pdf » ; la carte montre la progression puis « Téléchargé » ; le réglage du dossier est dans l'onglet « Apparence ».
- **Fichier retiré par un nettoyage ou la rétention (F247)** : il disparaît du message sans laisser de marque ; un message sans texte qui perd son dernier fichier est supprimé avec lui.

Transport :

- **Jeton (F230)** : donné dans `welcome`, envoyé dans un en-tête, jamais dans l'adresse. Fichier illisible et fichier inconnu : même réponse (404).
- **Envoi non joint (F233)** : effacé au bout de 10 minutes, ou à la fermeture de la session. 10 envois en attente au plus par session.

Banque de GIF :

- **Entrée (F249)** : un GIF est reconnu par ses six premiers octets ; son nom est celui du fichier sans extension ; « ouvert à tous les membres » veut dire « pas réservé aux admins », quel que soit le réglage d'historique du canal. Un GIF retiré par un admin ne rentre pas tout seul (sinon le renvoyer suffirait à le remettre) ; un import le fait rentrer.
- **« Les plus envoyés » (F250)** : chaque envoi du GIF dans un canal ouvert à tous compte.
- **Clic (F250)** : envoie tout de suite un message à part, en réponse si la bande « Réponse à » est affichée ; le brouillon ne bouge pas. Le GIF envoyé compte dans le quota du membre, comme tout fichier.
- **Gestion (F251)** : un onglet « GIF » du menu admin.
- **Banque désactivée (F252)** : son contenu est gardé, et un admin peut encore en retirer.

Stockage :

- **Vue (F255)** : les 20 plus gros fichiers ; un bouton « Actualiser ».
- **Nettoyages (F256)** : « vider un canal » emporte aussi les épinglés (c'est un geste d'admin, confirmé) ; « fichiers de plus de N jours » vaut pour tout le serveur.
- **Sauvegarde (F257)** : la base est sauvegardée avant de vider un canal, comme en F84. Les fichiers ne le sont jamais. La passe horaire de rétention ne sauvegarde rien.
- **Rétention (F258)** : appliquée au démarrage puis toutes les heures ; la raccourcir montre d'abord ce qui part ; par le fichier de configuration, c'est une suppression (refusée sans `allow_deletions`).
- **Quotas (F259)** : la taille maximale d'un fichier va de 1 Mo à 1 Go ; le quota total compte les fichiers et la banque, pas la base ; textes des refus.
- **Alerte (F260)** : le bandeau reste tant qu'on est au-dessus de 80 %, sans bouton pour le fermer.

Bot, MCP, retours :

- **MCP et bot (F262)** : trois outils (lire le stockage, préparer un nettoyage, l'appliquer) ; le bot demande sa confirmation habituelle (F94).
- **RS5 (F263)** : les boutons du partage regardé ne gardent que leur icône quand la place manque.
- **RS6 (F264)** : boutons de 46 × 32 px à 100 %, « fermer » rouge au survol.
- **Ordre** : RS5 à RS7 sont à l'étape 54, à côté de la tâche du bot et du MCP (aucun fichier commun), avant la recette.

## V1.6 — choix techniques

- **Stockage par contenu** : un fichier sur le disque par SHA-256, partagé par les messages et la banque qui le portent, effacé quand plus rien ne le référence. Raison : la banque demande de toute façon de reconnaître un fichier déjà présent, et un GIF renvoyé cent fois ne prend sa place qu'une fois. Le quota par membre compte quand même chaque pièce jointe.
- **Deux canaux** : les demandes sur le WebSocket (typées, droits et quotas décidés là), les octets en HTTP. Le HTTP ne décide rien.
- **Réponses numérotées** : toute réponse nouvelle du protocole 6 porte le `request_id` de sa demande (limite connue de `pins` et `search_results` en V1.5).
- **`config_version`** reste à 2 : les champs de la V1.6 sont facultatifs.

## V1.6 — T74, code en anglais

Fait le 10/12/2026. Règle appliquée : seuls les commentaires, les journaux, les erreurs internes et les noms de tests sont traduits. Restent en français, **à valider par Bastien** :

- **Tout texte lu par une personne hors des catalogues `i18n`** : aide et sorties des outils en ligne de commande (`disvoice-cli`, `disvoice-mcp init`, `disvoice-bot init`, aide `clap` du serveur et du client), textes postés par le bot, invite et outils donnés au LLM, instructions et descriptions du MCP, textes du plan de configuration (« supprime #général et ses 340 messages »), commentaires écrits dans le fichier de configuration, messages des scripts de `scripts/`, notes de version de `release.yml`. Les traduire change ce que voit l'utilisateur : hors de la tâche. Conséquence visible : un outil en ligne de commande affiche son aide en français et ses erreurs internes en anglais.
- **Erreurs qui remontent à l'écran** : les textes de `MediaError`, `ShareError`, `AudioError`, `VoiceError`, `ConnectionError` et voisins, dans `crates/platform` et `client-core`, que `i18n/errors.rs` insère dans un texte affiché ; les erreurs de validation de `crates/protocol` et celles de l'analyse du fichier de configuration, que le serveur renvoie dans `invalid_config`. Elles ne passent pas par les catalogues : les y faire entrer est un travail à part, noté dans [IDEAS.md](../IDEAS.md).
- **Données de test** : textes, pseudos et noms de canaux en français.
- **Champ `description` des `Cargo.toml`**, et les fichiers d'exemple (`crates/server/config/disvoice.toml`, `crates/bot/disvoice-bot.example.toml`).

Traduit hors des crates : commentaires de `Cargo.toml` (racine), des `Dockerfile`, de `docker-compose.yml`, des scripts, et des workflows GitHub avec leurs noms de jobs et d'étapes (aucune vérification obligatoire n'y est liée : la branche `main` n'est pas protégée).

Journaux changés qu'un admin connaît peut-être : le jeton admin du premier démarrage s'annonce maintenant par « one-time admin token: … » dans les journaux du serveur (F42).

## V1.6 — mesures des prototypes

### T75 — mémoire des images dans GPUI 0.2.2

**État : tranché par Bastien le 11/12/2026** (décisions à la fin de cette section). Retenu : notre cache, miniatures de 400 px, GIF figés dans le fil et animés au survol et dans la visionneuse, décodés image par image, allocateur du système.

Mesuré le 10/12/2026 sur un Apple M3 Pro (18 Go, écran intégré à l'échelle 2 et à 120 Hz), fenêtre de 1440×900. Prototype et sorties brutes : `crates/client/examples/proto_images/` (dossier `out/`) de la branche `proto/v1.6`.

Conditions :

- Trois passages par cas, chacun dans un processus neuf, tous rapportés.
- Mémoire lue par le processus : empreinte physique (échantillonnée toutes les 5 ms pour le pic) et RSS.
- Défilement par `ListState::scroll_by` (60 px par image, environ 10 s), ni clic ni frappe.
- Fil de 200 messages, miniatures JPEG et PNG en alternance, place réservée d'après les dimensions.
- « sys » : allocateur du système. « mmap » : allocateur d'essai qui prend et rend directement au système les blocs de 256 Kio et plus (environ 60 lignes d'`unsafe`, hors de ce que CLAUDE.md permet).
- Une partie des passages a tourné pendant que d'autres agents compilaient.

**Deux lectures des critères faites par l'agent** (validées par Bastien le 11/12/2026, avec un seuil de retour porté à 20 Mo ; la colonne « Tenu » garde le seuil d'origine de 10 Mo) :

- **Pic.** Un fil sans aucune image, défilé de la même façon (témoin), monte déjà à 183 à 196 Mo d'empreinte : ce sont les surfaces Metal de la fenêtre pendant qu'elle dessine (environ 100 Mo, rendues au repos). Une fenêtre au repos pèse 63 à 87 Mo. « Pic < 150 Mo » est donc hors d'atteinte tel qu'écrit. L'agent l'a jugé sur le coût des images : pic moins pic du témoin, à tenir sous 66 Mo (150 moins 84 au repos).
- **Retour.** L'empreinte au repos bouge de ±20 à 40 Mo selon l'état des surfaces (le témoin lui-même « revient » entre +4 et +40 Mo). Le retour est jugé sur la RSS, stable (témoin : +3,0 à +3,7 Mo).

La colonne « Tenu » ci-dessous suit ces deux lectures.

| Essai | Mesuré | Tenu |
| --- | --- | --- |
| (a) Cache de GPUI (`RetainAllImageCache`) sur chaque `img`, sys | pic 500,8 / 501,6 / 499,8 Mo ; retour RSS +114,3 / +115,7 / +113,7 ; p95 10,17 / 9,56 / 10,14 ms ; 0 miniature manquante | **non** |
| (a) Même piste, mmap | pic 487,4 / 487,9 / 487,3 ; retour RSS +5,8 / +5,7 / +6,0 | **non** (pic) |
| (a) `image_cache()` autour de la `list` (1 passage) | pic 600,3 ; retour RSS +214 | non |
| (a) `img()` sans cache (1 passage) | pic 493,0 ; retour RSS +215 | non |
| (a) Repli 1 : notre cache, 400 px, sys (6 passages) | pic 203,5 à 216,8 (+25 à +33 sur le témoin) ; retour RSS +8,2 / +12,2 / +12,4 / +12,4 / +11,7 / +11,9 ; p95 10,06 à 10,19 ms ; 0 manquante | **non** (retour, de 2 Mo) |
| (a) Repli 2 : 320 px, sys | pic 209,2 / 210,3 / 209,6 ; retour RSS +11,2 / +10,7 / +10,0 | **non** |
| (a) Repli 2 : 240 px, sys | pic 207,2 / 207,5 / 207,4 ; retour RSS +7,8 / +7,8 / +7,8 ; p95 10,06 / 10,29 / 10,15 ; 0 manquante | **oui** |
| (a) Repli 1, 400 px, mmap (6 passages) | pic 199,5 à 211,9 ; retour RSS +4,9 à +6,2 ; 0 manquante | oui, hors liste |
| (b) Visionneuse 2 560 px, 20 fois, sys | après : RSS +45,5 / +45,9 / +46,0, empreinte +44,6 / +53,2 / +45,1 ; de la 2ᵉ à la 20ᵉ ouverture : +1,6 Mo ; ouverture au plus 48 ms | **non** |
| (b) Même chose, mmap | après : RSS +1,0 / +1,2 / +1,2, empreinte +0,2 / +0,3 / +0,4 | oui, hors liste |
| (c) 10 GIF animés par `img()`, mmap | pic 1 328,8 / 1 328,9 / 1 330,8 ; sortis de la vue : 1 236 à 1 282, rien n'est rendu | **non** |
| (c) Repli 1 : notre cache, GIF animés | pic 1 329,0 ×3 | **non** |
| (c) Repli 3 : GIF figés 400×300, sys | pic 212,9 / 212,2 / 211,3 ; sortis de la vue : RSS +13,5 / +13,1 / +11,9 | **non** (de 2 à 4 Mo) |
| (c) Repli 3 : GIF figés 240 px, sys | pic 203,3 / 202,9 / 203,6 ; sortis de la vue : RSS +8,2 / +7,8 / +8,5 | **oui** |
| (c) Repli 3 : figés 400 px, mmap | pic 210,8 / 210,8 / 211,5 ; RSS +6,7 / +6,9 / +7,3 | oui, hors liste |
| (c) Repli 3 au survol : 9 figés et 1 animé par `img()` | sys 325,5 / 327,2 / 326,4 ; mmap 318,6 / 318,7 / 319,5 : un seul GIF coûte environ +115 Mo | **non** |
| (c) Survol, GIF décodé image par image, sys | pic 225,5 / 225,0 / 227,4 ; RSS +21,6 / +19,9 / +20,6 | non |
| (c) Survol, GIF décodé image par image, mmap | pic 225,1 / 226,4 / 223,4 ; RSS +7,3 / +7,2 / +7,5 | oui, hors liste |
| (c) 10 GIF décodés image par image | mmap 268,5 / 272,5 / 268,8 ; sys 293,9 / 287,6 / 294,5 | non |

Ce que les mesures disent :

- **Images fixes** : le cache de GPUI garde tout. Notre cache (repli 1), posé sur chaque `img`, tient le pic ; avec l'allocateur du système, le retour ne tient qu'en **240 px** (repli 2). En 400 px il dépasse de 2 Mo.
- **Visionneuse** : (b) ne tient sur aucune piste avec l'allocateur du système, et aucun repli de la liste ne la concerne. Ce n'est pas une fuite : `malloc` de macOS garde environ 45 Mo de gros blocs libérés, une fois, sans croissance (+1,6 Mo de la 2ᵉ à la 20ᵉ ouverture ; tas vivant de 6,7 Mo à la fin).
- **GIF** : GPUI décode un GIF en entier, environ 115 Mo pour un seul GIF de 400×300 sur 100 images. Figés dans le fil (repli 3), ils tiennent en 240 px. Une animation au survol ou dans la visionneuse ne tient que décodée image par image, et le retour seulement avec l'allocateur d'essai.

Pièges de GPUI 0.2.2 relevés (pour T83 et T84) :

- Un `list` enveloppé dans `image_cache(...)` contourne le cache : chaque image est décodée deux fois, dont une par le magasin global, jamais libéré. Poser le cache sur chaque `img` (`img(..).image_cache(&cache)`).
- Un cache qui n'évince que dans `load` garde tout quand plus rien n'est demandé. L'éviction se fait dans le `render` de la vue qui possède le cache.
- `drop_image` une seule fois par image, pendant un dessin ou à la libération de la vue.
- `ImageSource::Image(Arc<gpui::Image>)` passe par le magasin global et garde tout.
- Jamais `img()` sur un GIF.

Décodage (crate `image` 0.25, le chemin de GPUI ; mémoire décodée : largeur × hauteur × 4) :

| Côté | Décodé | JPEG q80 : fichier, temps | PNG : fichier, temps | WebP sans perte : fichier, temps |
| --- | --- | --- | --- | --- |
| 400 px | 478 Ko | 19,8 Ko, 0,43 ms | 244 Ko, 0,62 ms | 138 Ko, 1,40 ms |
| 320 px | 306 Ko | 13,4 Ko, 0,28 ms | 157 Ko, 0,40 ms | 92 Ko, 0,90 ms |
| 240 px | 172 Ko | 8,2 Ko, 0,17 ms | 88 Ko, 0,23 ms | 54 Ko, 0,52 ms |

Un GIF de 400×300 sur 100 images (5,7 Mo) : 45,8 Mo décodés en 52 ms. L'image de 2 560×1 600 : 15,6 Mo en 12 ms.

Vérification par le chef d'orchestre : chiffres du rapport recoupés avec deux sorties brutes (visionneuse sys : +44,6 Mo ; `img()` sans cache : pic 493,0 Mo). Les mesures n'ont pas été refaites.

Non mesuré : Windows (essais T75.1 à T75.3), un écran à l'échelle 1, `mimalloc`, WebP affiché dans une fenêtre.

Fenêtre du prototype : environ 30 minutes à l'écran sur 89 lancements, sans clic ni frappe simulés. Deux lancements du début (16 s chacun) ont pu prendre le clavier ; corrigé ensuite (application « accessory », désactivée au premier dessin).

**Tranché par Bastien le 11/12/2026** (les trois questions posées étaient : comment lire « moins de 150 Mo », que faire de la mémoire gardée par `malloc`, miniatures de 240 ou 400 px et GIF animés) :

1. **Pic** : jugé sur le coût des images au-dessus d'un fil témoin sans image, moins de 66 Mo.
2. **Retour après avoir quitté le fil** : jugé sur la RSS, moins de 20 Mo au-dessus du départ.
3. **Mémoire gardée par `malloc`** : acceptée, car bornée. Le critère (b) devient « pas de croissance d'une ouverture à l'autre » : moins de 5 Mo de la 2ᵉ à la 20ᵉ. Allocateur du système, pas d'`unsafe`.
4. **Miniatures en 400 px. GIF figés dans le fil, animés au survol et dans la visionneuse, décodés image par image, jamais par `img()`.** Les pièges de GPUI relevés plus haut deviennent des consignes pour T79, T83 et T84 ([plan.md](plan.md#résultat-de-t75--consignes-pour-t79-t83-et-t84), « Résultat de T75 »).

Les mesures du prototype relues avec ces critères (allocateur du système) :

| Essai | Mesuré | Tenu |
| --- | --- | --- |
| (a) Notre cache, 400 px | pic +25 à +33 Mo sur le témoin ; retour RSS +8,2 à +12,4 Mo ; p95 10,06 à 10,19 ms ; 0 miniature manquante | oui |
| (b) Visionneuse, 20 fois | +1,6 Mo de la 2ᵉ à la 20ᵉ ouverture | oui |
| (c) GIF figés 400×300 | pic 211,3 à 212,9 Mo (témoin : 183 à 196) ; sortis de la vue : RSS +11,9 à +13,5 Mo | oui |
| (c) Survol, un GIF décodé image par image | pic 225,0 à 227,4 Mo (témoin : 183 à 196) ; RSS +19,9 / +20,6 / +21,6 Mo | au ras du seuil : deux passages sur trois dépassent 20 Mo, de 3 % et 8 % |

Le dernier chiffre est celui du prototype ; il est remesuré dans le vrai client par T83. Un GIF animé dans la visionneuse n'a pas été mesuré.

### T76 — HTTP sur le port du WebSocket

Mesuré le 10/12/2026 sur un Apple M3 Pro (11 cœurs, 18 Go, SSD interne), en boucle locale. Sorties brutes : `crates/server/examples/http_port/results-t76.log` de la branche `proto/v1.6`.

Conditions :

- **Machine chargée** : charge de 4 à 8 pendant les mesures, d'autres agents compilaient.
- **Vrai serveur** dans un processus à part, avec un aiguillage provisoire dans `net/session.rs` : après l'acceptation TLS, la première requête part vers la session WebSocket existante ou vers le HTTP.
- **Clients** : vrais clients `client-core` pour le WebSocket ; pour les fichiers, une connexion `tokio-rustls` à l'empreinte épinglée.
- **Jeton** : tiré du pseudo (`welcome.file_token` n'existe pas encore), enregistré à l'authentification, révoqué à la fin de la session.
- **Fichiers** : 100 Mio (104 857 600 octets). Débits en Mo/s (10⁶ octets par seconde).
- **Répétitions** : trois passages par mesure, tous rapportés.
- **Pistes** : A (`hyper` des deux côtés) et B (`httparse`, HTTP écrit à la main des deux côtés).

| Critère | Seuil | A (hyper) | B (httparse) | Tenu |
| --- | --- | --- | --- | --- |
| 1 000 connexions WebSocket (authentification complète) mêlées à 1 000 requêtes HTTP (500 `PUT` de 16 Kio, 500 `GET`) | 0 échec | 0 / 0 / 0 échec (0,6 / 0,6 / 0,5 s) | 0 / 0 / 0 (0,5 / 0,6 / 0,6 s) | oui |
| Tests du serveur sur l'aiguillage | tous passent | 572 / 572 (refait par l'orchestrateur : 572 / 572) | 572 / 572 | oui |
| 100 Mio envoyés puis téléchargés : SHA-256 identique | identique | 3/3 (envoyé = stocké = téléchargé) | 3/3 | oui |
| Débit d'envoi, écriture `tokio::fs` | > 100 Mo/s | 531 / 273 / 501 | 1 125 / 1 166 / 1 122 | oui |
| Débit d'envoi, écriture `spawn_blocking` | > 100 Mo/s | 817 / 711 / 863 | 1 130 / 1 092 / 1 117 | oui |
| Débit de téléchargement | > 100 Mo/s | 1 655 / 959 / 1 774 | 1 106 / 1 134 / 1 049 | oui |
| Mémoire ajoutée au serveur, 5 envois de 100 Mio à la fois (10 vagues), `tokio::fs` | < 32 Mo | +1,5 / +1,7 / +1,5 Mio | +2,7 / +2,5 / +2,2 Mio | oui |
| Même mesure, `spawn_blocking` | < 32 Mo | +1,7 / +1,7 / +1,8 Mio | +6,6 / +5,2 / +6,4 Mio | oui |
| Aller-retour WebSocket (`fetch_pins` → `ack`) pendant ces envois, p95, `tokio::fs` | < 50 ms | 0,46 / 0,51 / 0,47 ms (n ≈ 515) | 2,81 / 0,92 / 9,62 ms (max 25 ms) | oui |
| Même mesure, `spawn_blocking` | < 50 ms | 0,98 / 1,02 / 1,19 ms | 1,16 / 1,16 / 1,39 ms | oui |
| Annulation à mi-envoi : fichier temporaire effacé | < 1 s | client `hyper` : 5,1 / 8,9 / 5,1 ms | client écrit à la main : **2 009 / 2 008** / 2,5 ms ; relancé : 4 lentes sur 6 | A oui ; client écrit à la main non |
| Session WebSocket fermée pendant un envoi | — | envoi coupé en 2,8 / 2,7 / 2,9 ms, temporaire effacé, ancien jeton → `401` | 2,7 / 2,8 / 2,8 ms, même résultat | — |
| En-tête de 9 Kio | refusé, fermé | `431` puis fermeture (3/3) | `431` puis fermeture (3/3) | oui |
| `PUT` sans `Content-Length` | refusé, fermé, rien gardé | `411` (3/3) ; `chunked` aussi `411` | idem | oui |
| `Content-Length` différent de la taille annoncée | refusé, rien gardé | `413`, fermé, rien gardé | idem | oui |
| Corps plus court, puis le client ferme | fermé, rien gardé | temporaire effacé en moins de 1 ms | idem | oui |
| Corps plus long que `Content-Length` | rien de trop gardé | `204` puis `400` sur le surplus ; 1 000 octets stockés | `204`, surplus ignoré ; 1 000 octets stockés | oui |
| Corps muet, délai réel de 30 s | fermé, rien gardé | 30 003 / 30 004 / 30 004 ms | 30 003 / 30 004 / 30 003 ms | oui |
| En-tête muet (délai de 10 s) | fermé | 10 013 / 10 003 / 10 003 ms | 10 001 / 10 004 / 10 003 ms | oui |
| Octets illisibles, `DELETE`, chemin inconnu, `GET /uploads/…`, envoi en double | — | `400`, `405`, `404`, `405`, `409`, toujours fermé | idem | — |
| 5ᵉ transfert simultané d'une session | `503` | `503` | `503` | — |
| Binaire macOS release (LTO, `strip`) | image < 50 Mo | 12 418 624 octets, +331 424 (+2,7 %) | 12 203 344, +116 144 | image **non mesurée** |
| `disvoice-mcp` et `disvoice-bot` : ni chaîne audio ni OpenSSL | aucun | aucun, `hyper` client derrière la feature `files` de `client-core` | — | oui |

**Piste retenue : A, `hyper` 1.x côté serveur et côté client.** Aucun second port, aucun octet de fichier dans le WebSocket.

- A ajoute 6 crates au serveur (`hyper`, `hyper-util`, `http-body`, `http-body-util`, `httpdate`, `atomic-waker`) ; B aucune. En échange, A laisse environ 60 lignes de protocole HTTP à tenir nous-mêmes, B environ 150.
- **Tampon de `hyper` (`max_buf_size`) : 8 192 octets.** C'est la seule valeur qui refuse un en-tête de plus de 8 Kio ; le débit d'envoi reste cinq fois au-dessus du seuil (65 536 : 1 138 Mo/s ; défaut : 1 263 Mo/s).
- **Écriture par `tokio::fs`** pour T78, plus simple ; `spawn_blocking` (+50 % de débit, mémoire égale) si le débit réel déçoit.
- **Annulation** : quand le client écrit à la main lâche sa connexion, le serveur ne voit souvent rien avant le délai de corps (cause non trouvée, `SO_LINGER 0` ne suffit pas). Le client `hyper`, qui interrompt la tâche de connexion, est toujours rapide. Consigne pour T78 : `cancel_upload` reçu par le WebSocket coupe aussi le `PUT` en cours, pour que le critère ne dépende pas du TCP.
- **Mémoire** : mémoire résidente lue par `ps` toutes les 10 ms environ, pas l'empreinte physique.
- **Non mesuré** : l'image Docker (Docker ne tourne pas sur la machine ; 18,7 Mo à la recette V1.5, environ 19 Mo attendus), le binaire musl, le débit sur un vrai réseau, le client Windows. Essai T76.1.

À valider par Bastien :

- Une adresse bloquée par la limite de tentatives reçoit `429` en HTTP, même avec un bon jeton. Chaque jeton refusé compte comme une tentative ratée ; au 6ᵉ refus en une minute l'adresse est bloquée 60 s, WebSocket compris. `429` s'ajoute aux refus de `docs/PROTOCOL.md`.
- `Connection: close` après chaque refus ; connexion gardée ouverte après un succès (fermée au bout de 10 s d'inactivité).
- Lecture des fichiers par morceaux de 64 Kio ; 4 transferts à la fois par session, le 5ᵉ reçoit `503`.
- Une requête HTTP/1.0 reçoit la réponse de `hyper` (`401` sans jeton) au lieu d'un refus.

## V1.6 — en cours de route

### T77 — protocole 6

Choix faits par la tâche ou à sa relecture, là où `PROTOCOL.md` « prévu » ne disait rien. **À valider par Bastien.**

- **Deux types en plus** : `MaxFileSize` (1 Mo à 1 Go, la borne de F259) pour la taille maximale d'un fichier, et `QuotaBytes` (jamais 0) pour les quotas. `FileLimits.max_file_bytes` et `file_too_large.max_bytes` sont des `MaxFileSize`.
- **Sans doublon** : `ChatMessage.attachments` et `edit_message.remove_attachments` refusent deux fois le même fichier. Un message cité porte un texte ou un fichier, au moins l'un des deux.
- **`edit_message.body`** : le champ est obligatoire, `null` compris. Une trame sans ce champ est refusée, pour qu'une trame incomplète ne retire pas le texte d'un message.
- **`apply_cleanup`** : sa cible est un type sans `retention` ; la trame est refusée à la lecture (`malformed_message`), comme `PROTOCOL.md` le demandait.
- **`FileName`** : refuse aussi les séparateurs de ligne U+2028 et U+2029 et les caractères de sens d'écriture (U+202A à U+202E, U+2066 à U+2069), qui permettent un nom trompeur (« exe.gnp » affiché « png.exe »). Les autres textes ne changent pas.
- **Code** : les 15 requêtes nouvelles sont dans un `enum` à part, `FileRequest`, porté par `ClientMessage::Files` (pour garder `client.rs` sous 400 lignes). Le JSON ne change pas. Une trame illisible donne le message d'erreur générique de serde ; le serveur répond `malformed_message` comme avant.
- **Listes** : `GifPage.items`, `StorageReport.channels` et `.largest` ne sont pas bornées par leur type, comme les pages existantes.

### T79 — préparation des images

**Dépendance** : `image` 0.25.10 dans `client-core`, sans features par défaut, avec `gif`, `jpeg`, `png` et `webp`. C'est la version que GPUI tire déjà : aucune crate nouvelle. Facultative, derrière la feature `files` que `share` active ; absente de l'arbre du bot et du MCP, du serveur (hors tests) et de `crates/protocol`.

Choix faits là où la spec ne dit rien. **À valider par Bastien.**

- **Mémoire pendant la préparation** : une image est décodée en entier pour être réduite, jusqu'à 256 Mio décodés (8 000 × 8 000 px passe). C'est un pic, le temps de la préparation, une image à la fois, mais il dépasse les 150 Mo du client. Non mesuré : essai T79.2. Au-delà de 256 Mio, l'image est refusée (« Image trop grande pour être préparée »).
- **Une image lisible ne part jamais avec ses métadonnées** : si elle ne peut pas être préparée (trop grande, échec d'encodage ou de miniature), elle est refusée, pas envoyée brute. Seule une image illisible (tronquée, faux PNG) part comme fichier ordinaire, telle quelle (F239).
- **Réécriture** : JPEG en qualité 90, PNG en PNG, WebP en WebP sans perte (la crate n'a pas d'encodeur WebP avec perte). Le profil de couleur est perdu.
- **Image qui grossit à la réécriture** : une image opaque plus lourde que l'original, ou au-dessus de la limite, est retentée en JPEG qualité 90 et la plus légère est gardée ; son nom prend alors `.jpg`. Une image avec transparence garde son format. Un JPEG très compressé peut grossir et être refusé comme trop volumineux alors que l'original passait.
- **WebP animé et APNG** : envoyés figés sur leur première image. La spec ne parle que des GIF.
- **Miniature** : PNG si l'image a de la transparence, sinon JPEG qualité 80 ; au-dessus de 256 Kio, JPEG 60 puis 40 sur fond blanc.
- **GIF de plus de 32 767 px de côté** : refusé (les dimensions du protocole ne le portent pas).
- **Taille** : jugée sur ce qui sera envoyé (l'image préparée), pas sur l'original.
- **Nom à l'envoi** : le nom d'origine, changé seulement pour être un nom valide du protocole (`.gitignore` reste `.gitignore`).
- **Nom sûr à la réception (F243)** : coupé à 200 octets en gardant l'extension, points et espaces retirés aux bouts, noms réservés de Windows précédés de `_`, nom vide remplacé par `file`, numéros de nom libre jusqu'à 9 999.
- **Doublon** : même chemin, ou mêmes octets collés. Deux fichiers différents de même contenu ne sont pas vus comme doublons.
- **Fichier ajouté en modifiant un message** : refusé, « On ne peut pas ajouter de fichier en modifiant un message. »
- **Textes nouveaux** : « Fichier vide : il n'est pas joint. », « Ce fichier est déjà joint. », « Impossible de lire « … ». », « Préparation… », « Retirer ». Tailles en unités de 1 024 (« 10 Mo », « 1,5 Ko »).
- **Laissé tel quel** : une préparation n'est pas annulée quand son fichier est retiré (son résultat est jeté) ; les fichiers joints restent en mémoire tant que le brouillon existe, sans plafond global ; un décodeur qui panique donne « Impossible de lire ».

### T78 — transport et fichiers des messages

**Dépendances** de `disvoice-server`, celles de T76 : `hyper` 1.13 (`http1`, `server`, sans features par défaut), `hyper-util` 0.1 (`tokio`), `http-body-util` 0.1, et `fs` dans les features de `tokio`.

Choix faits là où la spec ne dit rien. **À valider par Bastien.**

- **Jeton refusé = tentative ratée** (déjà noté pour T76) : au 6ᵉ refus en une minute, l'adresse est bloquée 60 s, WebSocket compris. Cas gênant relevé à la relecture : une session tombe pendant que le client charge des miniatures ; cinq `GET` avec l'ancien jeton reçoivent `401`, et la reconnexion est refusée pendant 60 s, pour tous les clients derrière la même adresse. T81 et T83 doivent arrêter leurs transferts dès que la session tombe ; le choix lui-même reste à valider.
- **Octets en trop d'un `PUT`** : `hyper` lit exactement la longueur annoncée, la suite est lue comme une requête suivante (le plus souvent `400`). Rien de trop n'est gardé. F233 dit « coupé ».
- **Refus d'un `PUT`**, dans l'ordre : `401`, `503`, `411`, `404`, `409` (partie déjà reçue ou en cours), `413`. `404` pour la miniature d'un fichier qui n'en a pas. L'en-tête `Range` est ignoré.
- **Transfert coupé** : session fermée, 30 s sans octet (envoi comme téléchargement), `cancel_upload`. La connexion est fermée sans réponse, ce qui était reçu est effacé.
- **10 minutes d'un envoi** : comptées depuis `begin_upload`, relues à chaque usage ; balayage toutes les 60 s et à chaque `begin_upload`.
- **Message sans texte** : stocké avec un texte vide, pour ne pas reconstruire la table des messages.
- **Disque** : `fsync` du fichier avant le renommage, et du dossier après (Unix). Au démarrage, un fichier inconnu de la base est effacé, un fichier de la base absent du disque est journalisé.
- **Ramassage en échec** après une modification déjà enregistrée : journalisé, repris au ramassage suivant ou au démarrage ; le changement est diffusé quand même.
- **Fichier de configuration** : `files` est toujours écrit, même à sa valeur par défaut.
- **`BlobStore`** : le cycle de vie est générique sur le trait et testé en mémoire ; le contexte du serveur tient le disque concret.

### T87 — retours RS5 à RS7

Choix faits là où la spec ne dit rien. **À valider par Bastien.**

- **F264, hauteur des boutons** : F264 dit à la fois « sur toute la hauteur de la rangée » et « 46 × 32 px ». Retenu : 32 px, collés en haut à droite ; la rangée garde ses 60 px et sert à déplacer la fenêtre sous les boutons.
- **F264, dessins** : chaque icône est agrandie pour que son trait visible fasse environ 10 px, comme sous Windows (réduire 17,1 px, agrandir 13,3 px, restaurer 12 px, fermer 20 px de côté d'icône). Rouge de « fermer » : `#C42B1C`, croix blanche.
- **F263, règle** : les libellés restent tant qu'il reste au moins 160 px au titre du partage ; sinon les boutons ne gardent que leur icône, avec leur texte en infobulle. Icônes Lucide ajoutées : `maximize`, `minimize`, `external-link`.
- **F265** : cause non trouvée. La fenêtre du plein écran s'ouvre cachée puis est activée, sous Windows seulement ; un fond noir opaque est ajouté sur toutes les plateformes. Étapes journalisées au niveau `info` (« full-screen window requested / opened / activated / placed »), refus au niveau `warn`.
- **Fichiers hors de la liste de T87** : la règle « texte ou icône » est dans `client-core/src/app/buttons_fit.rs`, puisque `crates/client` ne contient que de l'interface.

### T80 — quotas, stockage, nettoyage, rétention

**Dépendance** : `rustix` 1.1 (`fs`, `std`), déjà dans l'arbre par `tempfile`, déclarée pour le serveur sous `cfg(unix)` seulement : elle lit la place du disque (`statvfs`) sans `unsafe`. Aucune crate nouvelle.

Choix faits là où la spec ne dit rien. **À valider par Bastien.**

- **Plan périmé** : le protocole 6 n'a pas de garde. L'admin confirme « 312 fichiers » ; si des messages arrivent entre l'aperçu et la confirmation, ils partent aussi, et il ne l'apprend que par `cleanup_applied`. Option, si tu veux la garde : `apply_cleanup` porte le compte attendu et le serveur refuse s'il diverge (changement de protocole).
- **Octets d'un plan** : la somme des pièces jointes visées, pas ce que le disque rendra (miniatures ignorées, un contenu partagé compté alors qu'il reste).
- **Quota juste atteint** : un envoi qui remplit exactement le quota est accepté, un octet de plus est refusé.
- **Ce que comptent les quotas** : le total compte fichiers et miniatures, envois en attente compris ; le quota par membre compte les fichiers de ses messages et ses envois en attente. Contrôles de `begin_upload` dans l'ordre : taille, envois en attente, quota total, quota par membre.
- **Borne d'un quota** : 2^63 − 1 octets au plus (ce que la base porte) ; le type du protocole accepte davantage, le serveur refuse.
- **`apply_cleanup` avec `deletions: "refuse"`** : toujours refusé, même si rien ne partirait.
- **Sauvegarde** : seulement si « vider le canal » retire au moins un message ; une rétention raccourcie par le fichier de configuration passe par la sauvegarde de la configuration ; la passe horaire ne sauvegarde rien.
- **Rétention** : la passe part juste après la réponse à un réglage, pas avant ; par pages de 1 000 messages ; une seule passe à la fois. Une horloge système qui saute en avant fait partir ce que la rétention vise, sans garde-fou.
- **Diffusion** : `history_reset` par canal dès deux messages touchés, à tous ceux qui lisent le canal ; après un nettoyage validé, une diffusion en échec est journalisée et les autres partent.
- **Alerte** : renvoyée à chaque changement de valeur (80 % puis 81 %) ; la ligne de journal seulement au franchissement du seuil ; part arrondie à l'entier inférieur.
- **Place du disque hors Unix** : non lue (0), l'alerte n'a alors que la part du quota. Sans effet sur l'image Docker.
- **Fichier de configuration** : `keep_files` et `keep_messages` toujours écrits ; `[storage]` toujours écrite, en Mio entiers ou décimaux exacts (`max_file_mb`, `total_quota_mb`, `member_quota_mb`). Texte du plan sans séparateur de milliers.
- **Vue du stockage** : canaux triés par poids puis par nombre de messages.

### T81 — envoyer et télécharger

Aucune crate nouvelle : `hyper` (`http1`, `client`), `hyper-util` et `http-body-util`, déjà dans le workspace, facultatives derrière la feature `files` de `client-core`.

Choix faits là où la spec ne dit rien. **À valider par Bastien.**

- **4 transferts à la fois par serveur**, envois et téléchargements confondus. `begin_upload` n'est envoyé que lorsque le fichier obtient sa place.
- **Dossier par défaut** : `<dossier personnel>/Downloads`, sans demander au système son dossier de téléchargements (déplacé sous Windows, traduit sous Linux : il faut alors en choisir un). Un dossier absent est refusé, jamais créé.
- **Fichier en cours de téléchargement** : écrit sous son nom final, effacé en cas d'échec ou d'annulation. Si le client est quitté en plein téléchargement, un fichier incomplet peut rester (un nom provisoire puis un renommage risquerait d'écraser, ou échoue sur une clé USB).
- **Délais** : 15 s pour se connecter, 60 s sans progression pour un envoi comme pour un téléchargement.
- **Envoi** : bloqué tant qu'un fichier joint est en préparation ; « Annuler » disparaît une fois le message en cours d'envoi ; les fichiers rendus au brouillon passent devant, ceux au-delà de 5 sont retirés avec « 5 fichiers au plus » ; le texte rendu passe avant ce qui a été tapé entre-temps.
- **Fichier changé depuis qu'il a été joint** : l'envoi échoue, « le fichier a changé depuis qu'il a été joint, joignez-le à nouveau ».
- **Refus HTTP sans texte** : « refusé par le serveur (413) ».
- **« Joindre »** : caché hors ligne et pendant une modification.
- **Réponse** : sa cible n'est pas rendue quand l'échec arrive alors qu'on a changé de canal.

### T82 — banque de GIF (serveur)

Choix faits là où la spec ne dit rien. **À valider par Bastien.**

- **Règle d'entrée** : un GIF entre s'il est annoncé comme image au format `gif` (miniature et dimensions comprises) et si ses 6 premiers octets sont `GIF87a` ou `GIF89a`. Un vrai GIF envoyé comme simple fichier, ou annoncé PNG, n'entre pas : le serveur ne décode rien.
- **Nom** : le nom du fichier sans sa dernière extension ; « GIF » en secours.
- **Compte d'envois** : un envoi par message et par GIF, dans un canal ouvert, banque activée, par fichier ou par `send_gif`. Un contenu nouveau commence à 1, un import à 0. Un GIF retiré ne compte plus ; réimporté, il reprend son `GifId` et son compte, avec le nouveau nom. Importer un GIF déjà présent ne change rien.
- **Recherche** : triée comme les plus envoyés ; sans mot utilisable, page vide. Elle parcourt toute la banque à chaque requête.
- **Pagination** : par position. Un GIF dont le compte monte entre deux pages peut être sauté. Le curseur n'est pas chiffré : il laisse lire un compte d'envois, jamais un `FileId`.
- **`send_gif` et les quotas** : ni taille maximale ni limite d'envois en attente. Le quota total ne le refuse que si le disque le dépasse déjà (le fichier n'ajoute rien) ; le quota du membre compte sa taille.
- **Ordre des refus** d'un import : `forbidden`, `gif_library_disabled`, `not_a_gif` à l'annonce, puis taille, envois en attente et quota total ; à `import_gif`, `not_a_gif` sur la signature, et l'envoi reste en attente.
- **`set_gif_library`** diffuse `gif_library_changed` même si l'état ne change pas. Lire la banque ne demande aucun droit.
- **Migration `0011`** : elle reconstruit `uploads`, ce qui vide les envois en attente à la mise à jour.

### T83 — miniatures, cartes, visionneuse

Choix faits là où la spec ne dit rien. **À valider par Bastien.**

- **Survol** : un GIF s'anime après 180 ms de survol ; aucun ne s'anime pendant que la visionneuse est ouverte ; un survol arrivé après que l'image a quitté l'écran est ignoré.
- **GIF figé** : un GIF de plus de 262 144 px (512 × 512 ; par exemple 640 × 480) ne s'anime pas dans le fil, seulement dans la visionneuse. C'est une restriction de F241.
- **Plafonds de la visionneuse** : 32 Mo de fichier, 8 192 px de côté, 64 Mo une fois décodée. Au-delà : « Image trop grande pour être affichée ici : « Enregistrer sous… » reste possible ».
- **Miniatures gardées** : 8 Mo au plus au-delà de celles affichées.
- **« Enregistrer sous »** remplace le fichier existant, puisque la boîte du système l'a déjà fait confirmer ; écriture dans un fichier temporaire du même dossier, puis renommage ; le nom temporaire garde 239 octets du nom choisi.
- **Téléchargement fini avant que l'annulation l'atteigne** : affiché « Téléchargé ».
- **Visionneuse** : pas de bouclage après la dernière image.
- **Mémoire absolue** : la visionneuse culmine à 166–168 Mo et revient à environ 150 Mo une fois fermée (départ à 125 Mo). Conforme aux critères tranchés pour T75 (croissance, pas valeur absolue), mais au-dessus de 150 Mo en absolu.

Limites connues, bornées, laissées en l'état :

- Un PNG RGBA 16 bits de 4 096 × 4 096 passe la borne (comptée en RGBA 8 bits) et coûte environ 190 Mo en pointe dans la visionneuse, 64 Mo gardés. Correctif connu : refuser aussi sur `decoder.total_bytes()` (`files/display/still.rs`).
- Un GIF dont les images dépassent le canevas coûte jusqu'à 64 Mo transitoires par image dans la visionneuse.
- « Enregistrer sous » ne fait rien, sans message, si le message n'est plus chargé quand la boîte répond.
- Une miniature refusée par un `429` reste indisponible jusqu'à la session suivante (plausible, non vérifié côté serveur).
- Les miniatures demandées puis sorties de la zone ne sont pas retirées de la file ; un GIF continue de jouer après un défilement à la molette tant que la souris ne bouge pas.
- `PictureCache` (`crates/client`) n'a pas de test ; le code derrière la feature `measure` n'est vu ni par la CI ni par les tests.
- **Mesure** : impossible pendant que Bastien utilise la machine (fenêtre recouverte non dessinée ; panneau flottant qui prend le clavier). À trancher : laisser la fenêtre visible le temps d'une mesure, ou s'en tenir aux essais à la main.

### T84 — onglet GIF et gestion de la banque (client)

Choix faits là où la spec ne dit rien. **À valider par Bastien.**

- **Envoi** : après l'accord du serveur, le sélecteur se ferme et la bande « Réponse à » est consommée ; le brouillon n'est pas touché. Refusé, tout reste.
- **Recherche** : elle réutilise le champ du sélecteur (« Rechercher un GIF ») ; moins de deux caractères : rien n'est demandé. « Réessayer » repart de la première page.
- **Onglet admin** : « Retirer » part sans confirmation ; pas de recherche ; pas d'animation au survol ; liste rechargée depuis la première page après un import, un renommage ou un retrait ; pas d'annulation d'un import en cours ; hauteur de liste fixe.
- **Banque désactivée** : l'onglet admin ne montre que l'état et l'interrupteur (le serveur refuse `fetch_gifs` à tous, point déjà « à trancher » plus bas) ; un admin ne peut donc rien retirer.
- **Import** : nom par défaut = nom du fichier sans extension, coupé à 64 caractères, « GIF » en secours ; un vrai GIF que le client ne sait pas préparer (trop lourd, trop de pixels) n'est pas envoyé et dit sa raison ; un fichier qui n'est pas une image part au serveur, qui répond `not_a_gif`.
- **Miniatures** : les 24 premières sont demandées avec la page, puis seulement celles des GIF dessinés ; une miniature sortie de l'écran est rendue et redemandée à son retour.
- **Hors ligne** : l'onglet reste ouvert sur « chargement ».

Limites connues, laissées en l'état :

- Une miniature en échec (même passager) reste « GIF indisponible » jusqu'à la reconnexion.
- Pas de marge autour des lignes visibles : une ligne qui entre à l'écran est vide le temps d'un téléchargement ; à chaque frappe de recherche, 24 miniatures sont demandées puis une partie annulée.
- Un `send_gif` en attente sur un serveur bloque l'envoi d'un GIF sur un autre ; si l'on change de canal avant l'accord, la bande « Réponse à » du canal d'origine reste.
- Deux `match` gardent un « tout autre cas » (`i18n/gifs.rs` sur `TransferWhy`, `gifs/fetch.rs` sur `ServerMessage`), commentés.

### T85 — stockage, rétention, quotas, alerte (client)

Choix faits là où la spec ne dit rien. **À valider par Bastien.**

- **Aperçu périmé** : un aperçu de plus de 30 s, ou rendu faux par un événement (resynchronisation, nouveau message dans le canal qu'on vide, nouveau fichier, message épinglé ou désépinglé pour une rétention), est recalculé au lieu d'être confirmé. Si le compte a changé, « Confirmer » n'est pris qu'après 1 s, pour qu'un double clic ne confirme pas un compte jamais lu.
- **Suppression envoyée** : elle ne s'annule plus (pas de bouton « Annuler » pendant l'envoi) ; menu fermé, son résultat passe dans le bandeau de notification.
- **Saisie des tailles** : virgule ou point, unités françaises ou anglaises (o, Ko, Mo, Go, To, Kio, Mio…), multiples de 1 024, Mo sans unité ; quota vide = aucun. Le formulaire des limites n'apparaît qu'une fois les valeurs du serveur lues.
- **Rétention** : le choix s'ouvre sous la ligne du canal (onglet Canaux) et reste ouvert jusqu'à ce que le serveur montre les nouvelles valeurs ; une durée allongée s'applique sans aperçu.
- **Bandeau** : son lien ferme le menu admin d'un autre serveur et ouvre celui du serveur affiché.
- **Texte** : « Les messages avec du texte restent » (le serveur supprime un message qui n'avait que des fichiers).

Limites connues, laissées en l'état :

- Un nettoyage long lancé, le menu fermé puis rouvert, et un second nettoyage confirmé avant la réponse du premier : le résultat du premier n'est jamais affiché.
- L'éditeur de rétention se ferme seul si un autre admin modifie un canal alors que le brouillon égale les valeurs du serveur.
- Un clic sur « Confirmer » pendant la seconde de retenue ne fait rien, sans signe ; la retenue se contourne par un troisième clic si l'aperçu est recalculé deux fois avec le même compte.
- « ,5 Go » est refusé à la saisie ; la notice d'un nettoyage fini menu fermé ne nomme ni le serveur ni la cible.
- `answered` (`servers/link/online/pending.rs`) passe à 52 lignes ; trois `match` de `model/storage/replies.rs` attrapent « toute autre réponse » de `ServerMessage` (justifié en tête de fichier) ; la borne 2^63 − 1 d'un quota est recopiée côté client (le serveur revérifie).

### T86 — bot et MCP

Choix faits là où la spec ne dit rien. **À valider par Bastien.** (La règle de confirmation est tranchée : voir « T86 — tranché par Bastien » en fin de fichier.)

- **Fichier nommé à la confirmation** : nom, taille, canal et auteur ne sont connus que si le fichier est parmi les 20 plus gros de `fetch_storage` ; sinon le texte le dit.
- **Noms cités** : guillemets « » ; un guillemet dans un nom devient ‹ ou › ; noms de canaux écrits « #nom » ; dans le contexte du bot, les crochets d'un nom de fichier deviennent ［ ］. Caractères retirés : contrôles, bidi, largeur nulle, caractères « tag », remplissages hangul, sélecteurs de variation (certains émojis changent d'aspect dans un nom cité).
- **Nettoyages de fichiers** (canal, plus de N jours, un fichier) : recomptés à la confirmation sur le compte seul (messages, fichiers, octets) ; compte changé : rien n'est fait, nouveau code ; plus rien à retirer : pas de code.
- **Configuration** : pas de code quand le plan est vide ; un plan sans suppression garde la confirmation.
- **Âge d'un fichier** : une date future s'affiche « aujourd'hui ».
- **Identifiants** : `null` se lit comme absent ; négatif, décimal, texte ou zéro sont refusés en français.

Limites connues : l'horloge de `admin_tools/execute.rs` est lue en direct ; les rapports de nettoyage se rattachent par leur cible, pas par `request_id` ; `heard_event` (`crates/bot/src/run.rs`) fait 58 lignes (table exhaustive sans `_ =>`) ; un kick ou un ban d'un utilisateur absent reçoit quand même un code (antérieur à T86).

### Après T88 — limite connue

- « Enregistrer sous » (visionneuse) : une annulation qui tombe pendant le renommage final peut laisser le fichier remplacé sans que le client le signale. Fenêtre très étroite, trouvée à la lecture, non reproduite, laissée en l'état. **À valider par Bastien.**

### T89 — seuil d'alerte, quota de l'environnement (R2, R5, R6)

Choix faits là où la spec ne dit rien. **À valider par Bastien.**

- **Protocole en version 7, à regarder en premier** : T89 ajoute trois champs obligatoires (`alert_percent`, `threshold`, `total_quota_source`). La version 6 est publiée (`0.6.0-beta.1`, `beta.2`) : la garder aurait donné des échecs sans explication entre un client `beta.3` et un serveur `beta.2`. Avec la version 7, un client `beta.2` est refusé par un serveur `beta.3` avec `unsupported_version`, et inversement. Client et serveur se mettent à jour ensemble, comme pour les versions 3 et 4.
- **Seuil** : entier de 1 à 100 %, 80 par défaut. Il est rangé dans `StorageLimits`, donc envoyé avec `set_storage_limits` ; pas de message à part. Un changement de seuil pendant une alerte la rediffuse aux admins connectés ; hors alerte, le seuil se lit dans `storage`.
- **Variable** : `DISVOICE_TOTAL_QUOTA_MB`, en Mio, mêmes règles que `total_quota_mb` du fichier. Une option `--total-quota-mb` existe aussi, comme pour l'adresse audio publique. Vide : comme absente. Invalide : le serveur ne démarre pas, l'erreur nomme la variable.
- **Variable retirée** : la valeur est écrite en base et dans le fichier miroir au démarrage ; une fois la variable retirée, le quota garde cette valeur et redevient réglable.
- **Quota verrouillé** : `set_storage_limits` accepte la même valeur de quota total (pour changer les autres limites) et refuse toute autre, `null` compris, par `total_quota_locked`. Le fichier de configuration et `apply_config` sont refusés en entier s'ils changent `total_quota_mb`. Un fichier modifié pendant l'arrêt est appliqué au démarrage, puis la variable l'emporte (une ligne de journal).
- **R5** : aucun réglage ajouté. « Toujours » + « toujours » est le défaut d'un canal et vaut « aucun nettoyage automatique » ; T91 le rend lisible dans le client.
- **Message du verrou** dans `invalid_config` : en français, comme les autres messages de configuration du serveur.
- **MCP** : `read_storage` ne dit ni le seuil ni le verrou ; ils se lisent par `read_config` et par le refus.

### T90 — dossier de dépôt de GIF (R9)

Choix de la spec (R9) appliqués tels quels, et choix faits là où elle ne dit rien. **À valider par Bastien.**

- **Miniature grise fixe, à regarder en premier** (**tranché par Bastien le 18/12/2026 : remplacée par une vraie miniature, voir « T98 »**) : le serveur ne décode aucune image et ne lit que six octets, donc il ne peut ni fabriquer une miniature ni connaître la taille d'un GIF déposé. Chaque GIF du dossier reçoit la même miniature (un carré PNG gris de 240 × 240, 520 octets, embarqué dans le serveur) et des dimensions annoncées de 240 × 240. Conséquences, relevées à la lecture, non vues à l'écran : dans l'onglet GIF, tous les GIF du dossier sont des carrés gris tant qu'on ne les survole pas ; dans le fil, le client croit le GIF petit, le télécharge en entier, et s'il dépasse la limite d'animation dans le fil (F241), il reste un carré gris, visible seulement dans la visionneuse. Autres choix possibles : lire aussi la largeur et la hauteur (octets 6 à 9 du fichier, aujourd'hui interdit par « Refus à la relecture ») ; ou faire fabriquer la miniature par le premier client admin qui voit le GIF (changement de protocole).
- **Choix de R9 appliqués** : signature `GIF87a` ou `GIF89a` vérifiée ; taille limite = taille maximale d'un fichier ; un même contenu n'entre qu'une fois ; fichier invalide ignoré ; l'import compte dans le quota total, pas dans celui des membres ; balayage toutes les 30 s, sans observateur de fichiers ; liens symboliques non suivis.
- **Attente d'un balayage** : un fichier n'entre qu'au balayage qui suit celui où il a été vu, s'il n'a pas changé entre-temps, pour ne pas prendre une copie en cours. Délai : un intervalle, environ 30 s.
- **Fichiers cachés** (nom qui commence par « . », comme `.DS_Store`) : ignorés, sans ligne de journal.
- **Journal d'un fichier invalide** (pas un GIF, illisible, trop gros) : une ligne par version du fichier tant que le serveur tourne ; elle revient après un redémarrage. Un fichier trop gros est réexaminé si la taille maximale change.
- **Erreur du serveur** (base, disque plein) : retentée au balayage suivant, une ligne de journal à chaque fois.
- **Ligne de synthèse** (banque désactivée, quota plein) : une par balayage, donc toutes les 30 s tant que des fichiers attendent. Banque désactivée, elle compte tous les fichiers du dossier (« not looked at »), car rien n'est lu.
- **Quota** : le fichier et la miniature comptent à chaque GIF, même si la miniature n'est stockée qu'une fois. Même calcul que pour un envoi.
- **Nom envoyé** : un GIF d'un sous-dossier part dans un message sous le nom de son fichier (`memes/chat` → `chat.gif`), car un nom de fichier ne contient pas de `/`. Nom dans la banque coupé à 64 caractères.
- **Mémoire des imports** : par contenu, dans la banque. Après un redémarrage, chaque fichier du dossier est relu une fois pour son hash, pas recopié.
- **Arrêt du serveur** : le balayage s'arrête entre deux fichiers ; la copie d'un fichier en cours se termine. Durée non mesurée.
- **Pas de migration** : la table `gifs` garde déjà les GIF retirés.
- **Ajout à l'API du serveur** : `ServerOptions.gif_drop_interval` et `RunningServer::gif_drop_sweeps()`, pour les tests.

### T91 — bandeau, seuil, quota verrouillé, débordements (R2, R5, R6, R7)

Choix faits là où la spec ne dit rien. **À valider par Bastien.**

- **Alerte disparue puis revenue** dans les 7 jours, au même seuil : le bandeau reste masqué.
- **Aller-retour du seuil** : bandeau fermé à 80 %, seuil passé à 90 (plus d'alerte), puis remis à 80 dans les 7 jours : le bandeau reste masqué, alors que le seuil a changé deux fois. Le client ne compare que le seuil de la fermeture à celui de l'alerte en cours.
- **Horloge reculée** avant la date de fermeture : le bandeau se réaffiche. **Au bout de 7 jours** : il revient au prochain rafraîchissement de l'écran, pas à la seconde près.
- **Par serveur = par adresse** : les fermetures sont gardées par adresse de serveur dans `interface.json`. Deux serveurs à la même adresse partagent la fermeture ; un serveur qui change d'adresse la perd.
- **Saisie du seuil** : « 80 » ou « 80 % » ; champ vide refusé.
- **R5** : pas de contrôle « aucun nettoyage automatique » ; on choisit « toujours » deux fois dans l'éditeur existant. Aide affichée en permanence dans l'éditeur de rétention.
- **Quota verrouillé** : mention en minuscules sous la valeur ; le champ sort de l'ordre de tabulation.
- **Débordements** : le passage des boutons sous le texte est laissé au retour à la ligne de GPUI, avec une largeur minimale du texte de 160 px ; pas de règle pure. Nom d'un canal : 80 px au moins ; catégorie : 80 px au plus, avec une ellipse.
- **Hors R7, même défaut** : les confirmations de suppression et d'expulsion du menu admin passent par le même cadre.

### T92 — bouton « + », visionneuse, dossier, GIF animés (R1, R3, R4, R8)

Choix faits là où la spec ne dit rien. **À valider par Bastien.**

- **R8, mémoire non mesurée** : les GIF s'animent par défaut dans le fil, ce qui renverse le choix de T75. Rien n'a été mesuré par T92. **La mesure est faite par T93**, avec ses replis (GIF visibles seulement, nombre d'animations plafonné, « au survol » par défaut). À savoir pour T93 : tous les GIF des lignes dessinées jouent, y compris celles dessinées juste hors de l'écran pendant un défilement, sans plafond ; un GIF qui sort de la zone lâche ses octets et les redemande au serveur quand il y revient ; les GIF entiers passent avant les miniatures dans la file des transferts (4 à la fois par serveur).
- **Bouton « + »** : à gauche de l'émoticône ; pas de bouton GIF à part (le GIF est un onglet du sélecteur). Là où le canal n'autorise pas les fichiers, le « + » est absent plutôt que grisé, comme « Joindre » avant lui.
- **Visionneuse** : la barre (« Enregistrer sous », « Fermer ») est placée sous la rangée du haut dessinée par le client (60 px), sur toute la largeur, plutôt que dans cette rangée avec des marges de côté : toute la rangée sert à déplacer la fenêtre.
- **Flèche « Afficher dans le dossier »** : elle n'existe que pour un fichier téléchargé depuis le lancement du client ; après un redémarrage, la carte ne la montre plus. Icône Lucide `arrow-up-right`.
- **Repli sous macOS** : `open -R <dossier>`, donc le dossier est montré sélectionné dans son parent, pas ouvert : `open` sur un dossier qui serait une application la lancerait. Écart voulu à « sinon ouvre son dossier ».
- **Linux** : pas de sélection du fichier, `xdg-open` sur le dossier. **Windows** : le code de retour de l'Explorateur est ignoré (il rend 1 même en cas de succès) ; le repli sur le dossier ne joue que si l'Explorateur ne démarre pas, ou si le chemin contient un guillemet.
- **Fichier et dossier disparus** : rien ne se passe, une ligne de journal, pas de bandeau.
- **`open` et `xdg-open`** sont trouvés par le `PATH` du client, pas par un chemin absolu.
- **GIF du fil arrêtés** pendant que la visionneuse ou l'onglet GIF est ouvert, et hors ligne. Après la fermeture de la visionneuse, un GIF du fil est retéléchargé.
- **Réglage** : valeur inconnue dans `interface.json` lue comme « activé ».

### T95 — curseur clignotant, Tab qui présélectionne (R10, R11)

Choix faits là où la spec ne dit rien. **À valider par Bastien.**

- **Redessin deux fois par seconde** : avec GPUI 0.2.2, chaque bascule du curseur redessine toute la vue racine. Fenêtre active et champ en focus (le cas courant : la saisie du chat a le focus dès qu'un salon est affiché), la fenêtre se redessine donc 2 fois par seconde. C'est une exception assumée au refus de la V1.4 « rien ne se redessine en continu fenêtre au repos » ; la relecture n'a pas trouvé de redessin plus local qui soit simple. Fenêtre en arrière-plan ou sans champ en focus : aucune minuterie, aucun redessin. Consommation non mesurée.
- **Durée** : 500 ms allumé, 500 ms éteint ; après une frappe, le curseur reste plein une phase puis reprend. Le clignotement ne s'arrête pas de lui-même.
- **Pas de curseur pendant une sélection** (comme avant), donc pas de minuterie non plus.
- **Sous le sélecteur de source de partage**, la saisie du chat garde le focus (comportement d'avant) : son curseur clignote sous le calque.
- **Tab qui ne change pas de champ** (formulaire à un seul champ) : rien n'est sélectionné.
- **Champ masqué** (mot de passe) atteint par Tab : tout est sélectionné, taper remplace.

### T94 — recette des retours et version `0.6.0-beta.3`

- **Image du README** : `README.md` montre `smbpunt/disvoice-server:0.6.0-beta.3`, la version du code. Cette image n'existera qu'au push du tag `v0.6.0-beta.3`, que T94 ne pose pas ; d'ici là, l'exemple de `compose.yaml` ne se télécharge pas. Même choix que T88 pour `beta.1`. **À valider par Bastien** (Y1).
- **Choix à valider** : la limite « Après T88 » (« Enregistrer sous » annulé pendant le renommage) n'était pas dans la liste de [manual-tests.md](manual-tests.md) ; ajoutée en V9.

### T96 — envoi de fichiers refusé (B1)

- **Le serveur du 18/12 tournait-il sous Docker ?** La cause corrigée ne joue que sans dossier temporaire inscriptible : c'est le cas de l'image Docker, pas d'un binaire macOS lancé à la main. Si la séance utilisait le binaire natif, B1 a une autre cause, que ni l'agent ni le relecteur n'ont trouvée dans le code. **À valider par Bastien** (Z1) ; l'essai T96.1 le dira.
- **`temp_store = MEMORY`** plutôt qu'un dossier temporaire dans le dossier de données : rien à créer ni à nettoyer. Les journaux et les tris de SQLite restent en mémoire, bornés par une requête ou un point de sauvegarde ; les plus gros sont la suppression d'un canal et les classements de l'onglet « Stockage ». Mémoire sur une grosse base **non mesurée**. **À valider par Bastien** (Z2).
- **Dockerfile non touché** : l'image n'a toujours pas de `/tmp`. SQLite n'en a plus besoin.
- **Test d'intégration** : il vérifie que SQLite n'écrit plus de fichier temporaire pendant 60 envois d'image, pas le refus lui-même (voir [history.md](history.md)).
- **`README.md`** garde l'image `smbpunt/disvoice-server:0.6.0-beta.3` : il n'y a pas de tag `beta.4`, donc pas d'image `beta.4`. À l'inverse du choix Y1. **À valider par Bastien** (Z3).

### T97 — visionneuse ajustée et centrée (B3)

Choix faits là où la spec ne dit rien. **À valider par Bastien.**

- **Jamais agrandie** : une petite image garde sa taille, centrée (Z4).
- **Marges de côté** : la colonne des flèches est gardée de chaque côté, même sans flèche (Z5).
- **Centrage** : dans toute la fenêtre, avec autant de place sous l'image que la barre en prend au-dessus (règle de F268) (Z6).
- **Fenêtre plus petite que les marges** : rien n'est dessiné, plutôt qu'une image sur la barre (Z7).

### T98 — miniature des GIF du dossier de dépôt (B2, X7)

- **X7 tranché par Bastien le 18/12/2026** : le serveur décode la première image des GIF du dossier de dépôt. Raison donnée : ces fichiers sont déposés par l'admin du serveur, qui a déjà la main sur la machine. La règle « le serveur ne décode aucune image » reste vraie pour tout ce qui arrive par le protocole. Pas de rattrapage des GIF déjà importés avec le carré gris.
- **Dépendances ajoutées au serveur** : `gif` 0.14.2 (`default-features = false`, `std`) pour décoder ; `image` 0.25.10 (`jpeg`, `png` seulement) pour réduire et encoder la miniature. Les deux étaient déjà dans `Cargo.lock` par `client-core`, en Rust pur, sans code C. En test seulement : `gif` avec ses features par défaut, pour fabriquer des GIF.
- **Taille du binaire** : avec la première version (tout par `image`), `disvoice-server` en release sur macOS arm64 passait de 19 751 712 à 20 081 520 octets. Après le passage à `gif` en direct : **non mesuré**. Image Docker (musl) : **non mesurée**.

Choix faits là où la spec ne dit rien. **À valider par Bastien.**

- **Bornes** : 8 192 px par côté et 32 Mio de pixels (par exemple 4 096 × 2 048) pour l'écran du GIF et pour sa première image ; 64 Mio en tout pour un décodage ; 1 Mio pour chaque métadonnée (XMP, profil ICC). Au-delà : carré gris (Z8).
- **Miniature** : mêmes règles que le client, recopiées dans le serveur (deuxième occurrence ; rien ne lie les deux copies par un test) (Z9).
- **Journal du repli** : une ligne `warn` à l'import, à la place de la ligne `info` habituelle (Z10).
- **Composition** : la première image est posée à son décalage sur l'écran logique, le reste transparent, ce qui dépasse coupé. Écrite à la main au-dessus de la crate `gif`.
- **Ajout à l'API du serveur** : `RunningServer::gif_drop_decodings()`, pour les tests.

### À trancher par Bastien

- **Collage d'un fichier copié (F235, spec § 2)** : **tranché par Bastien le 11/12/2026, retiré de la V1.6.** Un fichier se joint par le bouton « Joindre » ou le glisser-déposer ; le collage d'une image (capture d'écran) reste. Raison : GPUI 0.2.2 ne donne du presse-papiers qu'un texte ou une image, et le lire nous-mêmes demandait du code système avec de l'`unsafe`, hors de ce que `CLAUDE.md` permet. Reste connu : sous Windows, un Ctrl+V d'un fichier copié écrit son chemin dans la saisie, comme du texte.
- **Capture d'écran sous Windows** : GPUI ne lit ni `CF_DIB` ni `CF_BITMAP`. Une capture par Impr. écran seule pourrait ne pas se coller ; l'Outil Capture est à essayer (essai T81).
- **Banque de GIF hors du quota par membre (F253, T82)** : c'est la spec, et c'est fait ainsi. Conséquence : un membre envoie un gros fichier annoncé GIF (seuls 6 octets sont lus) dans un canal ouvert, puis supprime son message ; son usage revient à zéro, le contenu reste dans la banque, hors rétention et hors nettoyage, et il peut recommencer. Avec un quota total, il le remplit seul. Choix : laisser ainsi (un admin retire les GIF) ; plafonner la banque ; ou compter l'entrée automatique à son auteur.
- **Banque désactivée (F252, T82)** : la spec dit qu'un admin « peut encore en retirer ». Le protocole refuse alors `fetch_gifs` à tous et `/gifs/` répond `404` : l'admin ne peut ni lister ni voir ce qu'il retirerait. Le code suit le protocole. Choix : laisser les admins lister une banque désactivée (changement de protocole) ; ou retirer cette phrase de F252.

## T86 — tranché par Bastien (14/12/2026)

- **Vider un canal par le bot** : pas de recomptage à la confirmation. Tout ce qui est dans le canal au moment où l'admin confirme part, et le résultat dit ce qui est parti. La garde est la durée de vie du code : **2 minutes par défaut** (`limits.confirmation_minutes`, 5 auparavant) ; passé ce délai, le code ne fait plus rien et il faut redemander l'action. Les nettoyages de fichiers (canal, plus de N jours, un fichier) restent recomparés strictement.
- T86, BLOQUÉE après deux renvois en correction, est relancée sur cette décision.
