# Disvoice V1.6 — Spec fonctionnelle (choix arrêtés)

Ce fichier rassemble les choix fonctionnels de la V1.6, arrêtés avec Bastien le 10/12/2026. Les exigences numérotées restent à écrire dans `docs/SPEC.md`, les tâches dans `docs/PLAN.md`.

La V1.6 porte sur les fichiers et le stockage : images, pièces jointes, banque de GIF, vue et nettoyage du stockage, rétention, quotas. Elle ne touche ni à l'audio, ni à la vidéo, ni au partage d'écran.

## Consigne pour les agents

Lis d'abord `CLAUDE.md` et ce fichier. Ce qui n'est pas écrit ici n'est pas dans la V1.6 : en cas de doute, ne pas l'ajouter. Le style visuel est celui de la V1.4. Tous les textes existent en français et en anglais. Les choix faits là où ce fichier ne dit rien sont notés « à valider par Bastien » dans `docs/v1.6/decisions.md`.

## 0. Avant et pendant la V1.6

- Les retours RS5 à RS7 de la séance du 10/12/2026 (boutons du partage qui débordent, boutons de la fenêtre qui flottent, « Plein écran » sans effet sous Windows, voir `docs/v1.5/essais.md`) sont corrigés pendant la V1.6, par une tâche à part, client seul.

## 1. Transport et stockage

- Les fichiers circulent en HTTPS sur le port TCP du WebSocket, avec un jeton de la session WebSocket. Les ports restent 1 TCP + 1 UDP.
- Le serveur garde les fichiers sur le disque, dans le volume de données, et leurs informations dans SQLite.
- Un fichier suit les droits de son message : on ne télécharge que ce qu'on peut lire (canal réservé aux admins, historique « depuis l'arrivée »). Aucun lien ne fonctionne hors du client.
- Le serveur vérifie taille, nombre, droits et quotas. Il ne décode jamais une image.

## 2. Envoyer un fichier

- Trois façons de joindre : un bouton « Joindre » dans la saisie, le glisser-déposer sur la fenêtre du chat, et le collage (Ctrl/Cmd+V d'une capture d'écran ou d'un fichier copié).
- Tout type de fichier est accepté.
- **5 fichiers au maximum par message**, avec du texte possible. **10 Mo par fichier par défaut**, réglable par l'admin.
- **Images** : PNG, JPEG, WebP et GIF sont affichés comme images. Avant l'envoi, le client retire les métadonnées (EXIF, position GPS), réduit l'image à 2 560 px sur son côté le plus long si elle est plus grande, et fabrique la miniature. Les GIF partent tels quels.
- Qui peut envoyer est un réglage par canal, texte ou vocal : « Fichiers : tout le monde / admins / personne », « tout le monde » par défaut. Un admin le règle dans le client et dans le fichier de configuration.
- En modifiant son message, on peut retirer une pièce jointe, pas en ajouter. Un fichier retiré, ou celui d'un message supprimé, est effacé du disque tout de suite.

## 3. Afficher et télécharger

- Dans le fil, une image s'affiche en **miniature** (environ 400 px sur le côté le plus long, chiffre à confirmer par le prototype). Les GIF s'animent. L'image en grand n'est chargée que dans la visionneuse.
- **Visionneuse** : un clic sur une miniature montre l'image en grand dans la fenêtre, avec « Enregistrer sous », des flèches pour passer aux autres images du message, et Échap pour fermer. Pas de zoom.
- Un autre fichier s'affiche en carte : nom, taille, bouton « Télécharger ».
- **Téléchargement** : le fichier va dans le dossier Téléchargements du système. Un réglage du client permet de choisir un autre dossier. Le client n'ouvre jamais un fichier lui-même.
- **Mémoire** : le client reste sous 150 Mo. Un prototype mesure ce que coûte une image affichée dans GPUI et si cette mémoire est rendue (les emojis ne le sont pas, voir `docs/v1.5/decisions.md`). Repli si la cible n'est pas tenue : miniatures plus petites, puis miniatures affichées au clic.
- **Recherche** : le nom d'un fichier se cherche comme un mot du message.
- Un canal sans mise en forme affiche quand même ses images.

## 4. Banque de GIF

- Une banque de GIF publique (un seul fournisseur), interrogée **par le serveur**, jamais par le client : le fournisseur ne voit que l'adresse du serveur.
- La clé d'API vient d'une variable d'environnement du serveur. Elle n'apparaît jamais dans le fichier de configuration (que le MCP lit), ni dans les journaux.
- La banque est active dès qu'une clé est présente. Un réglage du serveur, dans le fichier de configuration, permet de la couper. Sans clé ou coupée, l'onglet GIF n'apparaît pas.
- Un onglet « GIF » dans le sélecteur d'emojis : recherche, puis un clic envoie le GIF dans le canal.
- Le GIF envoyé est **copié sur le serveur** et devient une pièce jointe ordinaire : il reste visible si le fournisseur le retire, le regarder ne contacte rien, et il compte dans les quotas. Le droit d'envoyer des fichiers du canal s'applique.
- C'est la seule adresse extérieure que le serveur contacte, et seulement quand la banque est active.

## 5. Stockage côté admin

- **Onglet « Stockage »** dans le menu admin : taille de la base, des fichiers, place libre sur le disque ; par canal, nombre de messages, de fichiers et leur poids ; les plus gros fichiers.
- **Nettoyage** : vider un canal (messages), supprimer les fichiers d'un canal, les fichiers de plus de N jours, ou un fichier. Chaque action montre d'abord ce qui va partir (« 312 fichiers, 1,4 Go ») et demande une confirmation.
- Les mêmes actions existent dans le MCP, soumises à `allow_deletions` comme les autres suppressions.
- **Rétention automatique**, par canal, dans le client et dans le fichier de configuration : « fichiers gardés » et « messages gardés », chacun « toujours » (par défaut), 7, 30, 90 ou 365 jours. Un message épinglé et ses fichiers sont épargnés.
- **Quotas**, réglés par l'admin, aucun par défaut : taille maximale d'un fichier (10 Mo par défaut), quota total du serveur, quota par membre. Quand un quota est atteint, l'envoi est refusé avec un message clair ; rien n'est supprimé sans un admin. Les admins ne sont pas limités par le quota par membre.
- **Alerte** : à partir de 80 % du quota total ou du disque, un bandeau chez les admins connectés, avec un lien vers l'onglet « Stockage », et une ligne dans les journaux du serveur.

## 6. Bot et MCP

- Le bot IA lit le nom des fichiers (« [image : capture.png] »). Il ne télécharge ni n'envoie de fichier.
- Le MCP lit et règle les réglages de la V1.6 du fichier de configuration (fichiers par canal, rétention, quotas, banque de GIF) et fait les nettoyages de la section 5.

## 7. Droits

- Un membre : envoie des fichiers là où le canal le permet, télécharge ce qu'il peut lire, retire les fichiers de ses messages.
- Un admin : tout cela, plus régler les fichiers d'un canal, la rétention, les quotas et la banque de GIF, voir le stockage et nettoyer.

## Hors V1.6

Spoiler sur une image, zoom dans la visionneuse, réduction des GIF, lecture des images par le bot, lien public vers un fichier, banque de GIF propre au serveur, sauvegarde et restauration, et tout ce que la feuille de route place après la 1.6.
