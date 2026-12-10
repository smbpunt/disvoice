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

À écrire par T75 et T76.

## V1.6 — en cours de route

Rien encore.
