# Disvoice V1.6 — Exigences numérotées

Sorties de `docs/SPEC.md` le 20/12/2026. Une exigence modifiée par une version suivante l'est dans le fichier de cette version (« Exigences modifiées »).

## Spécifications fonctionnelles V1.6

La V1.6 s'ajoute à la V1.5 et porte sur les fichiers et le stockage : images, pièces jointes, banque de GIF du serveur, vue et nettoyage du stockage, rétention, quotas. Les choix fonctionnels viennent de `docs/v1.6/spec.md` (le § cité entre parenthèses) ; les choix techniques, les prototypes et le découpage en tâches sont dans [v1.6/plan.md](../v1.6/plan.md), les changements de protocole (version 6) dans [PROTOCOL.md](../PROTOCOL.md). L'audio, la vidéo et le partage d'écran ne changent pas, à part les trois retours RS5 à RS7 (F263 à F265). Le style est celui de la V1.4. Les textes entre guillemets sont les textes français ; leur traduction anglaise est dans les catalogues (F187). Les choix faits là où `docs/v1.6/spec.md` ne dit rien sont notés « à valider par Bastien » dans [v1.6/decisions.md](../v1.6/decisions.md), section « V1.6 — choix du cadrage ».

Avant toute autre tâche, le code est traduit en anglais (§ 0, tâche T74) : aucune exigence F, le comportement ne change pas.

### Exigences modifiées

- **F30 (étendue)** — Un message porte du texte, des fichiers, ou les deux : 5 fichiers au plus (F234), et un message sans fichier garde au moins un caractère de texte. La limite de 2 000 caractères ne change pas.
- **F33, F34 (étendues)** — En modifiant son message, l'auteur peut en retirer des fichiers (F238). Supprimer un message efface ses fichiers du disque tout de suite.
- **F76 (étendue)** — Le fichier de configuration décrit aussi, pour chaque canal, le droit d'envoyer des fichiers (F236) et la rétention (F258), et pour le serveur les quotas (F259) et l'état de la banque de GIF (F252).
- **F83, F84 (étendues)** — Un canal supprimé perd aussi ses fichiers. La sauvegarde de F84 copie la base, pas les fichiers.
- **F87 à F90, F93 (étendues)** — Le MCP et le bot gagnent les outils de stockage et de nettoyage (F262).
- **F96 (étendue)** — Dans le contexte du bot, un fichier joint se lit par son nom (F261).
- **F193 (étendue)** — L'extrait d'un message sans texte est le nom de son premier fichier.
- **F200 (étendue)** — Un canal sans mise en forme affiche quand même ses images et ses fichiers (F246).
- **F203 (étendue)** — Le sélecteur d'emojis de la saisie a un second onglet, « GIF » (F250).
- **F221 (étendue)** — Le nom d'un fichier se cherche comme un mot du message (F245).
- **F61 (étendue)** — Les réglages du client ont le dossier de téléchargement (F243).

### Transport et stockage (§ 1)

- **F229** — Les fichiers circulent en HTTPS sur le port TCP du serveur, celui du WebSocket, avec le même certificat épinglé. Aucun port n'est ajouté : 1 TCP et 1 UDP.
- **F230** — Chaque requête de fichier porte un jeton donné par le serveur à la session WebSocket, et qui meurt avec elle. Sans jeton valide, rien n'est servi ni reçu. Le jeton ne figure jamais dans une adresse : aucun lien vers un fichier ne fonctionne hors du client.
- **F231** — Le serveur garde les fichiers sur le disque, dans son dossier de données, et leurs informations (nom, taille, message, auteur) dans SQLite. Il ne décode jamais une image et ne contacte aucun site extérieur.
- **F232** — Un fichier suit les droits de son message : on ne télécharge, miniature comprise, que le fichier d'un message qu'on peut lire au moment de la demande (canal réservé aux admins, historique « depuis l'arrivée », invité au vocal d'un canal réservé). Un fichier illisible et un fichier inconnu reçoivent la même réponse.
- **F233** — Le serveur vérifie tout envoi : droit d'envoyer dans le canal (F236), taille (F234), nombre de fichiers, quotas (F259), avant de recevoir le premier octet, puis pendant la réception (un envoi plus long qu'annoncé est coupé). Un fichier reçu qui n'est joint à aucun message dans les 10 minutes, ou dont la session se ferme, est effacé. *Étendue en V1.7.*

### Envoyer un fichier (§ 2)

- **F234** — Tout type de fichier est accepté. Un message porte 5 fichiers au plus, avec ou sans texte. Un fichier pèse 10 Mo au plus par défaut, limite réglable par un admin (F259). Au-delà : « Fichier trop volumineux (maximum {taille}). » et « 5 fichiers au plus par message. », sans rien envoyer. Un fichier vide est refusé.
- **F235** — Trois façons de joindre : le bouton « Joindre » de la saisie, qui ouvre le sélecteur de fichiers du système (plusieurs fichiers à la fois) ; le glisser-déposer sur la fenêtre du chat ; le collage (Ctrl+V, ⌘V) d'une image copiée. Un fichier copié ne se colle pas : il passe par « Joindre » ou le glisser-déposer. Les fichiers joints s'affichent au-dessus de la saisie, chacun avec son nom, sa taille et un bouton pour le retirer ; une image y montre sa miniature. Ils sont propres au canal, comme le brouillon. Depuis F266, « Joindre » est le bouton « + » de la saisie.
- **F236** — Chaque canal, texte ou vocal, a un réglage « Fichiers : tout le monde / admins / personne », « tout le monde » par défaut, pour les nouveaux canaux comme pour les canaux existants. Un admin le change dans le client et dans le fichier de configuration ; un membre est refusé. Le changement s'applique à chaud. Là où je ne peux pas envoyer, le bouton « Joindre » et l'onglet « GIF » sont absents, et un dépôt de fichiers ou le collage d'une image affiche « Ce canal n'accepte pas les fichiers. » (le collage d'un fichier copié est retiré de la V1.6, tranché par Bastien le 11/12/2026 : voir F235). Le serveur refuse de toute façon. *Étendue en V1.8.* *Modifiée en V1.16.*
- **F237** — Entrée envoie le message : les fichiers partent d'abord, avec une barre de progression par fichier, puis le message. « Annuler » arrête l'envoi ; le texte et les fichiers reviennent alors dans la saisie. Un envoi qui échoue (réseau, refus du serveur) les y laisse aussi, avec la raison. Pendant l'envoi, la saisie du canal reste utilisable pour le message suivant.
- **F238** — En modifiant son message, on peut retirer un fichier joint, pas en ajouter. Un fichier retiré est effacé du disque tout de suite. Retirer le dernier fichier d'un message sans texte est refusé : il faut écrire un texte ou supprimer le message.
- **F239** — PNG, JPEG, WebP et GIF sont des images, reconnues par le début du fichier, pas par son extension. Avant l'envoi d'un PNG, d'un JPEG ou d'un WebP, le client applique l'orientation de la photo, retire les métadonnées (EXIF, position GPS), réduit l'image à 2 560 px sur son côté le plus long si elle est plus grande, et fabrique la miniature (F240). Un GIF part tel quel, avec une miniature fixe de sa première image. Une image que le client n'arrive pas à lire part comme un fichier ordinaire.

### Afficher et télécharger (§ 3)

- **F240** — Dans le fil, une image s'affiche en miniature sous le texte du message : 400 px au plus sur le côté le plus long (chiffre retenu après le prototype T75, tranché par Bastien le 11/12/2026). Sa place est réservée avant le chargement, d'après ses dimensions : le fil ne saute pas. Plusieurs images d'un message se suivent en rangée et passent à la ligne. Une miniature se charge quand le message approche de la zone visible.
- **F241** — Les GIF sont figés dans le fil (leur miniature fixe) et s'animent au survol et dans la visionneuse, décodés image par image (repli retenu après le prototype T75, tranché par Bastien le 11/12/2026). L'image en grand n'est chargée que dans la visionneuse. Depuis F273, les GIF s'animent par défaut dans le fil ; ce comportement au survol est celui du réglage désactivé.
- **F242** — Un clic sur une miniature ouvre la visionneuse : l'image en grand dans la fenêtre, à sa taille ou réduite pour tenir, « Enregistrer sous », des flèches (et ← →) pour passer aux autres images du message, Échap ou un clic à côté pour fermer. Pas de zoom. « Enregistrer sous » ouvre la boîte d'enregistrement du système.
- **F243** — Un autre fichier s'affiche en carte : nom, taille, bouton « Télécharger ». Le fichier va dans le dossier Téléchargements du système, ou dans le dossier choisi dans les réglages du client (onglet « Apparence », « Dossier de téléchargement »). Un nom déjà pris reçoit un numéro (« notes (1).pdf »). La carte montre la progression, puis « Téléchargé ». Le client n'ouvre jamais un fichier lui-même, et n'écrit jamais hors du dossier choisi, quel que soit le nom reçu.
- **F244** — La mémoire du client reste sous 150 Mo. Les images sorties de la zone visible sont rendues. Depuis le prototype T75, ces critères se lisent au-dessus d'un fil témoin sans image (tranché par Bastien le 11/12/2026) : le coût des images en pointe reste sous 66 Mo, la mémoire revient à moins de 20 Mo au-dessus du départ une fois le fil quitté, et la visionneuse ne grossit pas d'une ouverture à l'autre (moins de 5 Mo de la 2ᵉ à la 20ᵉ).
- **F245** — Le nom d'un fichier se cherche comme un mot du message (F221) : « capture » trouve le message qui porte « capture-ecran.png ». Un résultat trouvé par un nom de fichier montre ce nom.
- **F246** — Un canal dont la mise en forme est désactivée (F200) affiche ses images et ses fichiers comme les autres.
- **F247** — Un message dont un fichier a été retiré par un nettoyage ou par la rétention (F256, F258) ne montre plus ce fichier, sans marque. Un message sans texte qui perd ainsi son dernier fichier est supprimé avec lui.

### Banque de GIF du serveur (§ 4)

- **F248** — Le serveur tient sa propre banque de GIF. Aucune banque extérieure n'est contactée, ni par le serveur ni par le client.
- **F249** — Elle se remplit seule : un GIF envoyé dans un canal ouvert à tous les membres y entre, sous le nom de son fichier sans extension. Un GIF d'un canal réservé aux admins n'y entre pas. Le même fichier n'y est qu'une fois. Un GIF retiré par un admin n'y rentre pas tout seul. *Étendue en V1.8.* *Modifiée en V1.16.*
- **F250** — Le sélecteur d'emojis de la saisie a un onglet « GIF » : d'abord les plus envoyés, puis une recherche par nom, selon la règle de F221. Les GIF s'affichent en miniature, par pages. Un clic envoie le GIF dans le canal, comme une pièce jointe, dans un message à part (en réponse si une bande « Réponse à » est affichée) ; le brouillon ne bouge pas. Le droit d'envoyer des fichiers du canal s'applique (F236). Banque vide : « Aucun GIF pour l'instant. ». *Modifiée en V1.16.*
- **F251** — Un admin gère la banque depuis le menu admin, onglet « GIF » : importer des GIF (plusieurs à la fois), en renommer, en retirer. Un GIF retiré reste dans les messages déjà envoyés. Un fichier importé qui n'est pas un GIF est refusé. Un membre est refusé. *Modifiée en V1.16.*
- **F252** — Un réglage du serveur, dans le client et dans le fichier de configuration, désactive la banque. Désactivée, l'onglet « GIF » de la saisie n'apparaît pas, rien n'y entre et rien ne s'y importe ; son contenu est gardé, et un admin peut encore en retirer.
- **F253** — La banque compte dans le quota total et dans la vue du stockage, sur sa propre ligne, pas dans le quota des membres. La rétention d'un canal et les nettoyages ne la touchent pas.
- **F254** — Le client ne sait pas d'où vient un GIF proposé : il affiche le nom et la miniature que le serveur lui donne, et désigne un GIF par un identifiant qui n'est jamais celui d'un fichier stocké.

### Stockage côté admin (§ 5)

- **F255** — Le menu admin a un onglet « Stockage » : taille de la base, des fichiers, de la banque de GIF, place libre sur le disque ; les quotas et ce qui en est utilisé ; par canal, nombre de messages, nombre de fichiers et leur poids ; les 20 plus gros fichiers, avec leur canal, leur auteur et leur date. « Actualiser » relit les chiffres. *Étendue en V1.7.* *Étendue en V1.8.*
- **F256** — Nettoyages, depuis cet onglet : vider un canal (tous ses messages, épinglés compris, et leurs fichiers) ; supprimer les fichiers d'un canal ; supprimer les fichiers de plus de N jours, sur tout le serveur ; supprimer un fichier de la liste des plus gros. Chaque action montre d'abord ce qui va partir (« 312 fichiers, 1,4 Go ») et demande une confirmation. Supprimer des fichiers laisse les messages (F247). Un membre est refusé. *Étendue en V1.8.*
- **F257** — Avant de vider un canal, le serveur sauvegarde la base comme en F84. Ceux qui ont le canal ouvert voient le changement sans relancer.
- **F258** — Rétention automatique, par canal, dans le client et dans le fichier de configuration : « Fichiers gardés » et « Messages gardés », chacun « toujours » (par défaut), 7, 30, 90 ou 365 jours. Le serveur l'applique au démarrage puis toutes les heures. Un message épinglé et ses fichiers sont épargnés. Raccourcir une rétention montre d'abord ce qui va partir tout de suite et demande une confirmation ; par le fichier, c'est une suppression au sens de F89. *Étendue en V1.8.* *Modifiée en V1.16.*
- **F259** — Quotas, réglés par un admin dans l'onglet « Stockage » et dans le fichier de configuration : taille maximale d'un fichier (10 Mo par défaut, de 1 Mo à 1 Go), quota total du serveur et quota par membre (aucun par défaut). Le quota total compte les fichiers et la banque de GIF ; le quota par membre compte les fichiers de ses messages. Quand un quota est atteint, l'envoi est refusé avec « Le serveur n'a plus de place pour les fichiers. » ou « Vous avez atteint votre quota de fichiers sur ce serveur. » ; rien n'est supprimé sans un admin. Les admins ne sont pas limités par le quota par membre. *Étendue en V1.7.* *Étendue en V1.8.*
- **F260** — Alerte : à partir de 80 % du quota total, ou du disque du dossier de données, un bandeau « Le stockage du serveur est presque plein. » s'affiche chez les admins connectés, avec un lien « Voir le stockage » vers l'onglet. Le serveur écrit une ligne dans ses journaux quand le seuil est franchi. Le bandeau disparaît quand on repasse sous le seuil. Depuis F267, le seuil de 80 % est une valeur par défaut, réglée par les admins, et le bandeau se ferme.

### Bot et MCP (§ 6)

- **F261** — Le bot lit le nom des fichiers d'un message : « [image : capture.png] », « [fichier : notes.pdf] ». Il ne télécharge ni n'envoie de fichier.
- **F262** — Le MCP lit et règle, par le fichier de configuration, les réglages de la V1.6 (fichiers par canal, rétention, quotas, banque de GIF activée ou non). Il a trois outils de plus : lire le stockage (F255), préparer un nettoyage (ce qui partirait, sans rien toucher) et l'appliquer, refusé sans `allow_deletions` comme les autres suppressions. Le bot a les mêmes outils, avec la confirmation de F94. Ni l'un ni l'autre ne gère le contenu de la banque de GIF. *Étendue en V1.8.* *Modifiée en V1.16.*

### Retours de la séance du 10/12/2026, suite (RS5 à RS7)

- **F263** — Les boutons du partage regardé (« Plein écran », « Ouvrir dans une fenêtre », « Ne plus regarder ») ne débordent jamais de la vue d'appel : quand la place manque, ils ne gardent que leur icône, avec leur infobulle (RS5).
- **F264** — Sous Windows, les boutons de la fenêtre (réduire, agrandir, fermer) sont collés au coin en haut à droite, sans marge, sur toute la hauteur de la rangée, à la taille des boutons de Windows (46 × 32 px à 100 %), « fermer » en rouge au survol (RS6, précise F228).
- **F265** — Sous Windows, « Plein écran » met le partage regardé en plein écran, et Échap en sort (RS7).

### Retours d'essais du 15/12/2026 (R1 à R11)

Choix dans [v1.6/spec.md](../v1.6/spec.md#8-retours-dessais-du-15122026).

- **F266** — « Joindre » est un petit bouton « + » à côté de l'émoticône et du GIF (R1).
- **F267** — Le bandeau d'alerte du stockage se ferme et reste masqué 7 jours, sauf si le seuil change ; le seuil est réglé par les admins (client, fichier de configuration, MCP) (R2).
- **F268** — Dans la visionneuse, l'image est centrée ; « Enregistrer sous » et « Fermer » ne passent pas sous la barre de la fenêtre (Windows, macOS) ; « Enregistrer sous » enregistre le fichier (R3).
- **F269** — Une carte de fichier téléchargé propose d'afficher le fichier dans l'explorateur du système, sinon son dossier ; le client n'ouvre jamais le fichier (R4).
- **F270** — Un canal peut être exclu du nettoyage automatique, et les réglages de rétention d'un canal sont toujours visibles (R5).
- **F271** — Le quota total peut être fixé par une variable d'environnement ; il est alors non modifiable par le protocole et affiché en lecture seule (R6).
- **F272** — Les confirmations de nettoyage et la ligne de réglages d'un canal ne débordent pas de leur cadre (R7).
- **F273** — Les GIF s'animent par défaut dans le fil ; un réglage du client les limite au survol (R8).
- **F274** — Le serveur importe dans la banque les GIF déposés dans `<données>/gifs/` (sous-dossiers compris), selon les règles de R9.
- **F275** — Le curseur d'un champ de texte clignote quand le champ a le focus et que la fenêtre est active (R10).
- **F276** — Tab et Maj+Tab (F71) sélectionnent toute la valeur du champ où ils arrivent quand il n'est pas vide ; un clic place le curseur sans rien sélectionner (R11).

### Rôles (ajouts V1.6)

| Action | Membre | Admin |
| --- | --- | --- |
| Envoyer des fichiers et des GIF de la banque, canal « tout le monde » | Oui | Oui |
| Envoyer des fichiers et des GIF, canal « admins » | Non | Oui |
| Envoyer des fichiers et des GIF, canal « personne » | Non | Non |
| Télécharger les fichiers des messages qu'on peut lire | Oui | Oui |
| Retirer un fichier de son message | Oui | Oui |
| Régler les fichiers et la rétention d'un canal | Non | Oui |
| Régler les quotas et la taille maximale d'un fichier | Non | Oui |
| Importer, renommer, retirer un GIF ; activer ou désactiver la banque | Non | Oui |
| Voir le stockage, nettoyer | Non | Oui |
| Dépasser le quota par membre | Non | Oui |

### Choix techniques V1.6

| Brique | Choix V1.6 |
| --- | --- |
| Transport des fichiers | HTTP/1.1 sur le port TLS du WebSocket, corps envoyé et reçu au fil de l'eau, par `hyper` 1.x côté serveur et côté client (piste A, retenue après le prototype T76) |
| Stockage | Un fichier sur le disque par contenu (nommé par son SHA-256), partagé par les messages et la banque qui le portent ; informations dans SQLite |
| Images côté client | Crate `image` : lecture, orientation, réduction, miniature. Le serveur ne lit que les six premiers octets d'un fichier, pour reconnaître un GIF |
| Affichage | Notre cache d'images (T83), posé sur chaque image et jamais autour du fil, qui ne garde que les images demandées par le dernier dessin ; miniatures de 400 px ; GIF décodés image par image, jamais par `img()` seul (retenu après le prototype T75, tranché par Bastien le 11/12/2026) |
| Banque de GIF | Derrière un trait « source de GIF » du serveur ; identifiants et curseurs opaques dans le protocole |

### Exigences non fonctionnelles V1.6

Celles de la V1.5 ne changent pas. Les cibles marquées « prototype » ont été vérifiées par T75 et T76 de [v1.6/plan.md](../v1.6/plan.md) ; les critères de mémoire du client sont ceux tranchés par Bastien le 11/12/2026 après T75 (voir F244).

| Exigence | Cible V1.6 |
| --- | --- |
| Ports ouverts | inchangé : 1 TCP + 1 UDP |
| Mémoire du client, fil de 200 images parcouru | coût des images au-dessus d'un fil témoin sans image : < 66 Mo (tranché le 11/12/2026, après le prototype) |
| Mémoire du client, fil quitté ou visionneuse fermée | fil quitté : revient à moins de 20 Mo au-dessus du départ ; visionneuse : moins de 5 Mo de croissance de la 2ᵉ à la 20ᵉ ouverture (tranché le 11/12/2026, après le prototype) |
| Fil avec images, défilement | intervalle p95 entre deux dessins < 16,7 ms (prototype) |
| Mémoire du serveur pendant 5 envois de 100 Mo à la fois | moins de 32 Mo ajoutés (prototype) ; < 256 Mo au total |
| Réponse du WebSocket pendant ces envois | p95 < 50 ms (prototype) |
| Image Docker du serveur | inchangée : < 50 Mo (mesurée par T76, puis par T88) |
| Le serveur | ne décode aucune image, ne contacte aucun site |
