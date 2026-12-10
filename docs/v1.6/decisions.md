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
- **Erreurs qui remontent à l'écran** : les textes de `MediaError`, `ShareError`, `AudioError`, `VoiceError`, `ConnectionError` et voisins, dans `crates/platform` et `client-core`, que `i18n/errors.rs` insère dans un texte affiché ; les erreurs de validation de `crates/protocol` et celles de l'analyse du fichier de configuration, que le serveur renvoie dans `invalid_config`. Elles ne passent pas par les catalogues : les y faire entrer est un travail à part, noté dans [PISTES.md](../PISTES.md).
- **Données de test** : textes, pseudos et noms de canaux en français.
- **Champ `description` des `Cargo.toml`**, et les fichiers d'exemple (`crates/server/config/disvoice.toml`, `crates/bot/disvoice-bot.example.toml`).

Traduit hors des crates : commentaires de `Cargo.toml` (racine), des `Dockerfile`, de `docker-compose.yml`, des scripts, et des workflows GitHub avec leurs noms de jobs et d'étapes (aucune vérification obligatoire n'y est liée : la branche `main` n'est pas protégée).

Journaux changés qu'un admin connaît peut-être : le jeton admin du premier démarrage s'annonce maintenant par « one-time admin token: … » dans les journaux du serveur (F42).

## V1.6 — mesures des prototypes

T75 : à écrire.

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

Rien encore.
