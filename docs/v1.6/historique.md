# Disvoice V1.6 — Tâches terminées

Partie V1.6 de [HISTORIQUE.md](../HISTORIQUE.md).

## V1.6 — tâches terminées

### Étape 47 — Code en anglais

- [x] **T74** — Traduction du code en anglais (`docs/v1.6/spec.md` § 0). Aucune exigence F.
  - **Fait le 10/12/2026** : un agent Sonnet par crate (neuf, trois à la fois), le dernier chargé aussi des fichiers hors des crates. Commentaires, journaux, erreurs internes, messages et noms de tests traduits dans environ 870 fichiers `.rs` ; commentaires de `Cargo.toml`, des `Dockerfile`, de `docker-compose.yml`, de `scripts/` et des workflows GitHub (noms de jobs et d'étapes compris).
  - **Laissé en français** : tout texte lu par une personne hors des catalogues, les erreurs qui remontent à l'écran ou dans `invalid_config`, les données de test. Liste et raisons dans [decisions.md](decisions.md), « T74, code en anglais », à valider par Bastien.
  - **Vérification** par le chef d'orchestre, sans relecture par un sous-agent : chaque diff comparé jeton par jeton, commentaires retirés : aucun changement de code hors du reformatage de `cargo fmt` ; aucun identifiant changé hors de variables de tests (`pastilles` devenu `badges`) ; chaque chaîne changée relue (environ 1 300 : messages d'assertion, journaux, erreurs internes). Sur `main` : `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, clippy de `disvoice-bot` et `disvoice-mcp`, de `client-core` sans features par défaut et avec `deepfilter`, de `disvoice-client` sans features par défaut, `cargo test --workspace --no-fail-fast` : 2 100 réussis, 0 échec, 1 ignoré.
  - **Non vérifié sur le Mac** : le code Windows de `crates/platform` et de `crates/client` (seuls des commentaires et des chaînes y changent ; la CI le compile).
  - **Écart** : trois fichiers de `client-core` croisaient un commit de documentation (chemin `docs/v1.3/spec.md` dans un commentaire) ; conflit résolu à la main par le chef d'orchestre. Un commentaire de `ci.yml` corrigé à la main (« TEST SKIPPED », le texte que le test affiche désormais).
  - **CI** : premier passage rouge sous Windows, une virgule perdue dans `crates/platform/src/share/windows/tests.rs` (code non compilé sur le Mac ; le contrôle jeton par jeton l'avait signalée et le chef d'orchestre l'avait prise pour un reformatage). Corrigée à la main.

### Étape 48 — Prototypes

- [x] **T75** — Prototype : mémoire des images dans GPUI.
  - **Fait le 10/12/2026** par un agent Opus, sur la branche `proto/v1.6` (non fusionnée). Trois passages par cas, chacun dans un processus neuf.
  - **Résultat** : les critères ne tenaient pas tels qu'écrits (une fenêtre qui dessine dépasse 183 Mo sans image ; `malloc` garde environ 45 Mo après la visionneuse). Tranché par Bastien le 11/12/2026 : pic jugé au-dessus d'un témoin (moins de 66 Mo), retour jugé sur la RSS (moins de 20 Mo), mémoire de `malloc` acceptée car bornée, miniatures de 400 px, GIF figés dans le fil et animés au survol et dans la visionneuse, décodés image par image. Chiffres dans [decisions.md](decisions.md), consignes pour T79, T83 et T84 dans [PLAN.md](../PLAN.md).
  - **Vérification** par le chef d'orchestre : chiffres du rapport recoupés avec deux sorties brutes. Les mesures n'ont pas été refaites.
  - **Non mesuré** : Windows, un écran à l'échelle 1, WebP dans une fenêtre, un GIF animé dans la visionneuse. Essais T75.1 à T75.6.
- [x] **T76** — Prototype : HTTP sur le port du WebSocket.
  - **Fait le 10/12/2026** par un agent Opus, sur la branche `proto/v1.6` (non fusionnée). Deux pistes mesurées sur un vrai serveur, trois passages chacune.
  - **Résultat** : les deux pistes tiennent tous les critères mesurés. Piste retenue : A, `hyper` 1.x côté serveur et côté client. Chiffres dans [decisions.md](decisions.md), consignes pour T78 et T81 dans [PLAN.md](../PLAN.md).
  - **Vérification** par le chef d'orchestre : tests du serveur relancés sur l'aiguillage du prototype, piste A : 572 réussis, 0 échec. Les autres chiffres sont ceux de l'agent, non refaits.
  - **Non mesuré** : l'image Docker (Docker ne tourne pas sur la machine), le binaire musl, un vrai réseau, Windows. Le binaire macOS grossit de 331 Ko : l'image est attendue vers 19 Mo, essai T76.1.
  - **Trouvé en route** : l'annulation d'un envoi par un client HTTP écrit à la main n'est pas fiable (9 lentes sur 16, cause non trouvée) ; `cancel_upload` doit couper le `PUT` côté serveur.

### Étape 49 — Protocole

- [x] **T77** — Protocole 6. F229 à F262 (types et messages).
  - **Fait le 11/12/2026** par un agent Opus : tout « V1.6 — prévu (protocole 6) » dans `crates/protocol` (types validés à la construction et à la lecture, `ChatMessage` avec l'invariant « texte ou fichier », messages, erreurs, constantes, `PROTOCOL_VERSION = 6`), corrections mécaniques des `match` dans le serveur, `client-core`, `client-cli`, le bot et le MCP. Le serveur rend les valeurs par défaut et répond `invalid_state` aux requêtes nouvelles. Aucune migration.
  - **Relecture** par un sous-agent Fable : rien de bloquant sur le fond. Un renvoi en correction, huit points : deux fichiers et une fonction trop longs, `apply_cleanup` qui acceptait la cible `retention`, `edit_message` sans champ `body` lu comme « retire le texte », `BoundedInt::constant` publique, constantes absentes de `PROTOCOL.md`, caractères trompeurs dans `FileName`, tests manquants.
  - **Vérification** par le chef d'orchestre, après correction : aucun `_ =>` ajouté, aucun `unwrap()` ni `unsafe` hors tests ; `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, clippy de `disvoice-bot` et `disvoice-mcp`, de `client-core` sans features par défaut ; `cargo test --workspace --no-fail-fast` : 2 137 réussis, 0 échec, 1 ignoré.
  - **Choix faits en route** : dans [decisions.md](decisions.md), « en cours de route », à valider par Bastien.
  - **Laissé** : trois fichiers de tests déjà au-dessus de 400 lignes avant la tâche (`messages/tests.rs` passe de 587 à 595).

### Étape 50 — Transport et fichiers des messages

- [x] **T79** — Client : préparation des images et fichiers joints au brouillon. F234, F235 (état), F239, F243 (noms).
  - **Fait le 11/12/2026** par un agent Opus, dans `crates/client-core` seul : image reconnue par sa signature, orientation appliquée, métadonnées retirées (décodage puis réécriture), réduction à 2 560 px, miniature de 400 px, GIF envoyé octet pour octet avec miniature fixe ; nom sûr et nom libre ; fichiers joints au brouillon par canal (5 au plus, taille, vide, doublon, canal sans droit) ; préparation par `spawn_blocking`, une à la fois. Rien sur le réseau, rien dans `crates/client`.
  - **Relecture** par un sous-agent Fable. Un renvoi en correction : aucune limite sur la taille décodée d'une image (un PNG de 100 octets pouvait annoncer 50 000 × 50 000 px), une image lisible qui partait avec ses métadonnées quand sa préparation échouait, la taille jugée sur une réécriture parfois plus lourde que l'original, et neuf points mineurs.
  - **Vérification** par le chef d'orchestre, après correction : aucun `_ =>`, aucun `unwrap()` hors tests, aucun fichier au-dessus de 400 lignes ; `cargo fmt --all --check`, clippy du workspace, de `disvoice-bot` et `disvoice-mcp`, de `client-core` sans features par défaut et avec `files` seule ; `cargo test --workspace --no-fail-fast` : 2 196 réussis, 0 échec, 1 ignoré. `image` absent de l'arbre du bot et du MCP (`cargo tree -i image`).
  - **Non vérifié** : la mémoire pendant la préparation d'une très grande image, une vraie photo de téléphone, les refus « encodage » et « miniature » (non provoqués par une vraie image, seul leur texte est testé). Essais T79.1 à T79.3.
  - **Choix faits en route** : dans [decisions.md](decisions.md), « T79 », à valider par Bastien.

- [x] **T78** — Serveur : transport HTTP et fichiers des messages. F229 à F234, F236, F238, F245 (côté serveur).
  - **Fait le 11/12/2026** par un agent Opus : aiguillage HTTP et WebSocket sur le même port TLS (`hyper` 1.x), jeton de session, `begin_upload`, `cancel_upload`, `PUT` et `GET` au fil de l'eau, stockage par SHA-256 derrière `BlobStore`, migration `0009`, pièces jointes dans les messages et dans toutes les pages, retrait d'un fichier, effacement du disque à la suppression, réglage « Fichiers » du canal (client et fichier de configuration), noms de fichiers dans la recherche. Les requêtes de T80 et T82 répondent `invalid_state`.
  - **Relecture** par un sous-agent Fable. Un renvoi en correction : un téléchargement que le client ne lit pas n'avait aucun délai et survivait à sa session ; un contenu pouvait rester orphelin sur le disque si la connexion tombait entre le renommage et l'inscription en base ; neuf points mineurs (droit d'annuler décidé hors de `rights`, envoi expiré encore joignable avant le balayage, pas de `fsync`, index manquants, tests manquants).
  - **Vérification** par le chef d'orchestre, après correction, puis sur `main` avec T79 : `cargo fmt --all --check`, clippy du workspace, de `disvoice-bot` et `disvoice-mcp`, de `client-core` sans features par défaut ; `cargo test --workspace --no-fail-fast` : 2 213 réussis dans le worktree, 2 272 réussis sur `main` avec T79, 0 échec, 1 ignoré. Aucun `unwrap()` hors tests ; deux `_ =>` ajoutés, l'un sur une valeur lue en base (pas un `enum`), l'autre dans un test.
  - **Écarts** : `Files` et `Context` tiennent le disque concret, pas le trait (le passer en paramètre de type le ferait porter à tout le serveur) ; `layout/plan.rs::plan` fait 52 lignes (58 avant la tâche).
  - **Non vérifié** : un vrai réseau, un proxy devant le port, l'image Docker (essai T76.1), un navigateur qui reçoit un fichier.
  - **Choix faits en route** : dans [decisions.md](decisions.md), « T78 », à valider par Bastien.

### Étape 51 — Quotas et stockage, envoi et téléchargement

- [x] **T80** — Serveur : quotas, stockage, nettoyage, rétention, alerte. F247, F255 à F260 (côté serveur).
  - **Fait le 11/12/2026** par un agent Opus : migration `0010`, `set_storage_limits`, `set_channel_retention`, quotas (total, par membre, admins hors quota par membre) dans la transaction qui réserve, `fetch_storage`, `plan_cleanup` et `apply_cleanup` par la seule fonction pure `cleanup::plan`, tâche de rétention (démarrage, horaire, après un réglage), `history_reset`, `storage_alert` à 80 % et sa ligne de journal, sauvegarde avant de vider un canal, rétention raccourcie vue comme une suppression par le plan de configuration, champs du fichier miroir et section `[storage]`.
  - **Relecture** par un sous-agent Fable : aucun chemin qui supprime à tort. Un renvoi en correction, huit points mineurs : diffusion interrompue par une erreur après que tout est parti, passes de rétention détachées qui pouvaient se chevaucher, verrou de l'alerte tenu pendant la base et `statvfs`, quota au-dessus de 2^63 mal refusé, coût d'un gros nettoyage, règle « toujours » écrite deux fois, tests manquants.
  - **Vérification** par le chef d'orchestre, après correction : `cargo fmt --all --check`, les trois clippy, `cargo test --workspace --no-fail-fast` : 2 320 réussis, 0 échec, 1 ignoré ; aucun `unwrap()` hors tests, aucun `_ =>` hors tests.
  - **Écarts** : `layout/plan.rs::plan` passe de 51 à 60 lignes et `config/describe.rs::describe` de 55 à 56 (toutes deux déjà au-dessus de 50 avant la tâche).
  - **Non vérifié** : l'alerte sur un vrai disque à 80 %, la passe horaire sur un serveur longtemps allumé, la place du disque hors Unix (non lue). Essais T80.1 à T80.3.
  - **Choix faits en route** : dans [decisions.md](decisions.md), « T80 », à valider par Bastien.
  - **Tests fragiles relevés** (existants, sans rapport) : `nothing_is_received_without_watch_share` et `software_delay_of_the_voice_chain_stays_under_80_ms` échouent parfois quand plusieurs compilations tournent ; relancés seuls, ils passent trois fois sur trois.

- [x] **T81** — Client : envoyer et télécharger. F235 à F238, F243 (côté client). Le collage d'un fichier copié est retiré de F235 (tranché par Bastien le 11/12/2026).
  - **Fait le 11/12/2026** par un agent Opus : client `hyper` sur la connexion au certificat épinglé, derrière `FileTransport` ; file de transferts (4 à la fois), progression, annulation ; `begin_upload`, `PUT`, puis `send_message.attachments` ; texte, réponse et fichiers rendus au brouillon en cas d'échec ; bouton « Joindre », glisser-déposer, collage d'une image ; fichiers joints au-dessus de la saisie ; téléchargement vers le dossier choisi, nom sûr et nom libre, taille bornée par celle de la pièce jointe ; réglage du dossier ; réglage « Fichiers » du canal ; retrait d'un fichier en modifiant.
  - **Relecture** par un sous-agent Fable. Un renvoi en correction : annulation jamais testée contre un vrai `PUT`, taille d'un téléchargement non bornée (un serveur pouvait remplir le disque), étapes HTTP sans délai et téléchargement sans annulation, un `401` qui n'arrêtait que son transfert, et sept points mineurs.
  - **Vérification** par le chef d'orchestre, après correction : `cargo fmt --all --check`, clippy du workspace, de `disvoice-bot` et `disvoice-mcp`, de `client-core` sans features par défaut et avec `files` seule ; `cargo test --workspace --no-fail-fast` : 2 325 réussis dans le worktree, 2 331 sur `main` avec T87, 0 échec, 1 ignoré. Le transport n'entre ni dans le bot ni dans le MCP.
  - **Non fait** : la cible d'une réponse n'est pas rendue quand l'échec arrive alors qu'on est sur un autre canal (le texte et les fichiers le sont).
  - **Non vérifié** : tout ce qui est rendu à l'écran, un vrai dépôt, un vrai collage, le refus de taille ou de quota contre un vrai serveur (les réglages arrivent avec T80). Essais T81.1 à T81.8.
  - **Choix faits en route** : dans [decisions.md](decisions.md), « T81 », à valider par Bastien.

### Étape 52 — Banque de GIF

- [x] **T82** — Serveur : banque de GIF. F248 à F254 (côté serveur).
  - **Fait le 11/12/2026** par un agent Opus : trait `GifSource` (vraie banque et source de test), migration `0011`, `GifId` tiré au hasard (32 hexadécimaux), entrée automatique d'un GIF envoyé dans un canal ouvert (reconnu par ses 6 premiers octets, sans décodage), les plus envoyés d'abord, recherche par début de mot, pages de 24 par curseur, `send_gif`, import, renommage et retrait par un admin, banque désactivable (clé `gif_library` du fichier de configuration), routes `/gifs/`, ligne de la banque dans `fetch_storage` et dans le quota total.
  - **Relecture** par un sous-agent Fable : aucun défaut de sécurité bloquant. Un renvoi en correction : GIF inenvoyable quand sa miniature a les mêmes octets que lui, curseur forgé qui répondait `internal`, état de la banque relu dans la transaction de `send_gif`, un même GIF compté une fois par message, une condition morte retirée, tests ajoutés (forme du `GifId`, canal réservé, ordre `ack` puis `gifs`).
  - **Vérification** par le chef d'orchestre, après correction : `cargo fmt --all --check`, les trois clippy, `cargo test --workspace --no-fail-fast` : 2 434 réussis, 0 échec, 1 ignoré ; aucun `unwrap()` hors tests, aucun `_ =>` ajouté, aucun fichier au-dessus de 400 lignes.
  - **Écarts** : `config/describe.rs::describe` (57 → 58 lignes) et `server.rs::start` (51 → 52), déjà au-dessus de 50 avant la tâche.
  - **Non vérifié** : rien n'a été vu dans un client (T84 n'existe pas encore) ; un gros GIF animé réel. Essais T82.1 et T82.2.
  - **Choix faits en route** : dans [decisions.md](decisions.md), « T82 », à valider par Bastien ; deux points à trancher.

- [x] **T83** — Client : miniatures, cartes, visionneuse. F240 à F244, F246, F247 (côté client), F193 (extrait).
  - **Fait le 14/12/2026** par deux agents Opus (le premier interrompu le 11/12). Miniatures à place réservée chargées près de la zone visible, cache maison (`PictureCache`) qui ne garde que les images dessinées, GIF figés dans le fil et animés au survol (180 ms) ou dans la visionneuse, décodés image par image dans `client-core` ; cartes de fichier ; visionneuse (flèches, Échap, clic à côté, « Enregistrer sous » par fichier temporaire puis renommage) ; extraits des messages sans texte (réponses, épinglés, recherche, mentions) ; rechargement sur `history_reset` et après une reconnexion.
  - **Relecture** par un sous-agent Fable, deux fois. Deux renvois en correction. Premier (13 points) : mémoire d'un GIF quand la fenêtre n'est pas dessinée, souris sous la visionneuse, miniatures vides après reconnexion, GIF trop grand décidé avant téléchargement, mode de mesure derrière une feature, « Enregistrer sous », clé du cache par serveur, course annulation / fin de téléchargement (réelle, corrigée), tests manquants. Second : dimensions réelles d'une image hostile comparées avant décodage, survol et visionneuse sur le même transfert, « Enregistrer sous » résolu dans le fil où la boîte a été ouverte, file relancée après une annulation, Échap et flèches sous une modale.
  - **Vérification** par le chef d'orchestre, sur `main` après fusion : `cargo fmt --all --check`, les trois clippy, clippy du client avec la feature `measure`, `cargo test --workspace --no-fail-fast` : 2 504 réussis, 0 échec, 1 ignoré.
  - **Mesures** (`docs/v1.6/mesures-t83/serie-3/`, médianes de trois essais, client en release) : pic des images au-dessus du témoin 14,9 Mo (seuil 66) ; retour après avoir quitté le fil +13,5 Mo (seuil 20) ; visionneuse +1,0 Mo de la 2ᵉ à la 20ᵉ ouverture (seuil 5) ; GIF survolé rendu à +2,2 Mo ; p95 entre deux dessins 7,71 ms (seuil 16,7, écran à 144 Hz). Aucun seuil dépassé. Elles datent d'avant le second renvoi et n'ont pas été refaites.
  - **Non mesuré** : « aucune miniature absente » (le banc sert les images depuis la mémoire et n'a regardé que 2 images sur 200, à l'arrêt) ; fenêtre de 900 × 860 et non 1440 × 900. Essai T83.9.
  - **Non vérifié** : tout le rendu (rien n'a été vu à l'écran par un humain), Windows. Essais T83.1 à T83.12.
  - **Incident** : la série 3 a été mesurée avec un panneau flottant qui a pris le clavier dans la moitié des essais ; des frappes de Bastien ont pu y arriver (sans effet : pas de serveur dans ce mode). Le panneau est retiré du code.
  - **Choix faits en route et limites connues** : dans [decisions.md](decisions.md), « T83 », à valider par Bastien.

### Étape 53 — GIF et stockage dans le client

- [x] **T84** — Client : onglet GIF et gestion de la banque. F250 à F252, F254 (côté client).
  - **Fait le 14/12/2026** par un agent Opus. Onglet « GIF » du sélecteur d'emojis (plus envoyés, recherche par nom, pages de 24 par curseur, envoi en un clic, aussi en réponse), absent si la banque est désactivée ou si le canal ne permet pas d'envoyer des fichiers. Onglet admin « GIF » : import multiple, renommer, retirer, activer ou désactiver. Miniatures fixes, un seul GIF animé à la fois (fil et onglet confondus), par le cache et le décodage de T83. Un GIF n'est désigné que par son `GifId` opaque. Protocole inchangé, aucune dépendance ajoutée.
  - **Relecture** par un sous-agent Fable, deux fois. Un renvoi en correction : miniatures demandées seulement à l'action suivante (cases grises), liste admin non virtualisée gardant chaque GIF décodé, `cancel_upload` après un échec, vrai GIF trop grand dit « pas un GIF », une demande à la fois par serveur, bande « Réponse à » consommée avant l'accord du serveur, tests (dont un contre un vrai serveur qui obtient une miniature, un GIF entier et le `404`). Puis fusion de `main` (T85) dans la branche par l'agent : 21 fichiers en conflit, les deux côtés gardés ; la signature de `admin::view` est celle de T84 (`model`, `panel`, `states`).
  - **Vérification** par le chef d'orchestre, sur `main` après fusion : `cargo fmt --all --check`, les trois clippy, clippy du client avec `measure`, clippy de `disvoice-platform --features share`, `cargo test --workspace --no-fail-fast` : 2 610 réussis, 0 échec, 1 ignoré.
  - **Non mesuré** : la mémoire de l'onglet GIF (aucune mesure ne peut tourner pendant que Bastien utilise la machine). Borne lue dans le code : seules les miniatures des GIF dessinés sont gardées (24 avant le premier dessin, 256 Kio chacune au plus). Essai T84.5.
  - **Non vérifié** : tout le rendu, Windows ; que le défilement de la liste redessine la fenêtre (sinon les lignes entrantes restent sans miniature : essai T84.1). Essais T84.1 à T84.6.
  - **Choix faits en route et limites connues** : dans [decisions.md](decisions.md), « T84 », à valider par Bastien.

- [x] **T85** — Client : stockage, rétention, quotas, alerte. F255 à F260 (côté client).
  - **Fait le 14/12/2026** par un agent Opus. Onglet admin « Stockage » (base, fichiers, banque de GIF non additionnée, place libre, poids par canal, plus gros fichiers) ; quatre nettoyages avec aperçu puis confirmation, résultat lu dans `cleanup_applied` et chiffres relus ; rétention par canal avec aperçu quand elle raccourcit ; quotas ; bandeau d'alerte à 80 % chez les seuls admins, avec son lien. Protocole inchangé, aucune dépendance ajoutée.
  - **Relecture** par un sous-agent Fable, deux fois ; aucun chemin où une suppression part sans aperçu ni vers une autre cible. Un renvoi en correction : « Annuler » qui masquait une suppression déjà envoyée, aperçu périmé confirmable au double clic (retenue de 1 s quand le compte a changé), quotas effacés par un « Enregistrer » avant la lecture des limites, horloge lue en direct dans le modèle (trait `Clock`), numéros de demande, textes, tests contre un vrai serveur (canal vidé, rétention raccourcie, quotas).
  - **Vérification** par le chef d'orchestre, sur `main` après fusion : `cargo fmt --all --check`, les trois clippy, clippy du client avec `measure`, clippy de `disvoice-platform --features share`, `cargo test --workspace --no-fail-fast` : 2 544 réussis, 0 échec, 1 ignoré.
  - **Non fait** : consommation par membre (le protocole ne la donne pas).
  - **Non vérifié** : tout le rendu, Windows. Essais T85.1 à T85.7.
  - **Choix faits en route et limites connues** : dans [decisions.md](decisions.md), « T85 », à valider par Bastien.

### Étape 54 — Retours de la séance

- [x] **T86** — Bot et MCP. F261, F262.
  - **Fait le 14/12/2026** par deux agents Opus. Bot : noms des fichiers dans le contexte (« [image : capture.png] »), contexte oublié sur `history_reset`, nettoyages confirmés par code. MCP : outils `read_storage`, `plan_cleanup`, `apply_cleanup` (soumis à `allow_deletions`), réglages de la V1.6 par la configuration. Noms de fichiers, pseudos et noms de canaux livrés au modèle entre guillemets, sans caractères invisibles ; le texte posté à l'humain ne porte aucune consigne destinée au modèle. Étape de CI « No file transfer in the MCP and the bot ».
  - **Relecture** par un sous-agent Fable, deux fois : aucun chemin où un nettoyage part sans `allow_deletions` (MCP) ou sans code de confirmation (bot). Deux renvois en correction, puis **BLOQUÉE** (identifiant `null` refusé, règle de confirmation à trancher). **Tranché par Bastien le 14/12/2026** : code valable 2 minutes par défaut, pas de recomptage pour vider un canal ; relancée, quatre derniers points faits.
  - **Vérification** par le chef d'orchestre, sur `main` après fusion : `cargo fmt --all --check`, les trois clippy, clippy de `disvoice-platform --features share`, l'étape de CI lancée à la main (code 0), `cargo test --workspace --no-fail-fast` : 2 585 réussis, 0 échec, 1 ignoré. Dans le worktree, le test de délai de la chaîne vocale avait échoué une fois sous charge ; relancé seul trois fois, il passe.
  - **Non vérifié** : un vrai LLM ; un nettoyage de fichiers réels par le bot ou le MCP (seul « vider un canal » est joué contre un vrai serveur : le bot ne sait pas envoyer de fichier). Essais T86.1 à T86.4.
  - **Choix faits en route** : dans [decisions.md](decisions.md), « T86 », à valider par Bastien.

- [x] **T87** — Retours RS5 à RS7. F263 à F265. Client seul. Faite en avance, pendant l'étape 51.
  - **Fait le 11/12/2026** par un agent Opus. RS5 : la rangée du partage regardé passe aux icônes quand les libellés ne tiennent plus, et le titre reprend la place (règle pure `ButtonsFit::for_width` dans `client-core`, élément `views/fit.rs`). RS6 : boutons de la fenêtre sous Windows de 46 × 32 px collés en haut à droite, « fermer » rouge au survol. RS7 : la fenêtre du plein écran s'ouvre cachée puis est activée (mise devant, avec le clavier), et chaque étape est journalisée.
  - **Relecture** par un sous-agent Fable, ligne à ligne contre les sources de GPUI 0.2.2 pour le code Windows : aucune erreur de compilation trouvée à la lecture. Un renvoi en correction : le correctif de RS7 passe par la même fonction de GPUI que l'ancien chemin, le titre ne reprenait pas la place libérée, une fenêtre restée cachée n'était pas signalée, dessins des boutons trop petits, tests de limite.
  - **Vérification** par le chef d'orchestre, après correction : `cargo fmt --all --check`, les trois clippy, `cargo test --workspace --no-fail-fast` : 2 202 réussis, 0 échec, 1 ignoré, sur le Mac. Le code `#[cfg(windows)]` n'est compilé que par la CI.
  - **Non vérifié** : tout le rendu sous Windows. **La cause de RS7 n'est pas trouvée** : la correction ne vaut que si la fenêtre s'ouvrait derrière la principale ou sans le clavier ; sinon, le journal du client dira où ça s'arrête (essai T87.6).
  - **Choix faits en route** : dans [decisions.md](decisions.md), « T87 », à valider par Bastien.

### Étape 55 — Recette

- [x] **T88** — Recette de la V1.6 et passage en `0.6.0-beta.1`.
  - **Fait le 14/12/2026** par un agent Opus. [recette.md](recette.md) : traçabilité de F229 à F265 et des exigences étendues (465 noms de tests cités, chacun retrouvé dans son fichier par un script), messages du protocole 6 reliés à leurs tests, mesures de T75, T76 et T83 reprises, relecture de chaque puce de [spec.md](spec.md) § 1 à § 7 contre le code. `PROTOCOL.md` : section « V1.6 — prévu » fondue dans le corps, avec onze corrections d'après le code (liste dans la recette). Image Docker mesurée : 20 055 119 octets (arm64, sur le Mac), image supprimée, rien poussé. [essais.md](essais.md) rangé par tâche, essais T88.1 à T88.3 ajoutés, « Choix à valider (V1.6) » (132 lignes) ; `ESSAIS.md` à jour. README (apports de la V1.6, version). Version `0.6.0-beta.1` dans `Cargo.toml` et `Cargo.lock`. Partie V1.6 de `PLAN.md` déplacée dans [plan.md](plan.md), nouveau bloc « Reprise » ; index `RECETTE.md` complété.
  - **Résultats** dans le worktree, après les corrections : `cargo fmt --all --check`, les trois clippy, clippy du client avec `measure`, clippy de `disvoice-platform --features share` : code 0 ; `cargo test --workspace --no-fail-fast` : 2 613 réussis, 0 échec, 1 ignoré.
  - **Écarts trouvés puis corrigés** (complément de T88 demandé par le chef d'orchestre) : miniature d'une image jointe dessinée par le cache d'images (F235, `client/src/views/composer_files.rs`) ; nom du fichier trouvé montré dans un résultat de recherche (F245, `client-core/src/app/view/excerpt.rs`, `search.rs`, deux tests du modèle) ; textes des refus de quota de F259 mot pour mot (`client-core/src/i18n/files/transfer.rs`, un test) ; `SPEC.md` F236, F240, F241, F244 alignés sur les décisions du 11/12/2026 ; numéros F de quatre commentaires de tests corrigés.
  - **Non vérifié** : tout le client à l'écran, Windows, l'image Docker x86_64, la CI. Tag `v0.6.0-beta.1` non posé.

