# Disvoice V1.6 — Spec fonctionnelle (choix arrêtés)

Ce fichier rassemble les choix fonctionnels de la V1.6, arrêtés avec Bastien le 10/12/2026. Les exigences numérotées restent à écrire dans `docs/SPEC.md`, les tâches dans `docs/PLAN.md`.

La V1.6 porte sur les fichiers et le stockage : images, pièces jointes, banque de GIF du serveur, vue et nettoyage du stockage, rétention, quotas. Elle ne touche ni à l'audio, ni à la vidéo, ni au partage d'écran.

## Consigne pour les agents

Lis d'abord `CLAUDE.md` et ce fichier. Ce qui n'est pas écrit ici n'est pas dans la V1.6 : en cas de doute, ne pas l'ajouter. Le style visuel est celui de la V1.4. Tous les textes existent en français et en anglais. Les choix faits là où ce fichier ne dit rien sont notés « à valider par Bastien » dans `docs/v1.6/decisions.md`.

## 0. Avant et pendant la V1.6

- **Code en anglais, en tout premier** : avant toute autre tâche de la V1.6, ce qui reste en français dans le code est traduit d'un coup (commentaires, journaux, erreurs internes, noms de tests), comme le demande `CLAUDE.md`. Environ 8 500 lignes de commentaires, réparties sur près de 900 fichiers (client-core 4 100, server 2 100, platform 900, client 700, le reste moins de 200 chacun). Une tâche par crate, en parallèle (les fichiers ne se croisent pas), et aucune autre tâche en route tant qu'elles ne sont pas toutes fusionnées. Rien d'autre ne change : ni le comportement, ni les textes affichés (catalogues `i18n`), ni les messages du protocole, ni le fichier de configuration. Les tests qui lisent un texte traduit suivent.
- Les retours RS5 à RS7 de la séance du 10/12/2026 (boutons du partage qui débordent, boutons de la fenêtre qui flottent, « Plein écran » sans effet sous Windows, voir `docs/v1.5/manual-tests.md`) sont corrigés pendant la V1.6, par une tâche à part, client seul, une fois la traduction fusionnée.

## 1. Transport et stockage

- Les fichiers circulent en HTTPS sur le port TCP du WebSocket, avec un jeton de la session WebSocket. Les ports restent 1 TCP + 1 UDP.
- Le serveur garde les fichiers sur le disque, dans le volume de données, et leurs informations dans SQLite.
- Un fichier suit les droits de son message : on ne télécharge que ce qu'on peut lire (canal réservé aux admins, historique « depuis l'arrivée »). Aucun lien ne fonctionne hors du client.
- Le serveur vérifie taille, nombre, droits et quotas. Il ne décode jamais une image, sauf la première image d'un GIF du dossier de dépôt (R9).

## 2. Envoyer un fichier

- Trois façons de joindre : un bouton « Joindre » dans la saisie, le glisser-déposer sur la fenêtre du chat, et le collage (Ctrl/Cmd+V d'une capture d'écran). Un fichier copié ne se colle pas : il passe par « Joindre » ou le glisser-déposer (tranché par Bastien le 11/12/2026).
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
- **Mémoire** : le client reste sous 150 Mo. Un prototype mesure ce que coûte une image affichée dans GPUI et si cette mémoire est rendue (les emojis ne le sont pas, voir `docs/v1.5/decisions.md`). Relevé du 10/12/2026 dans les sources de GPUI 0.2.2 : contrairement aux emojis, une image peut être libérée, mais seulement par un cache d'images attaché à la vue (`img()` sans cache garde tout jusqu'à la fermeture), et un GIF animé est décodé en entier (400×300 sur 100 images : environ 48 Mo). Le prototype mesure un fil de 200 images parcouru puis quitté, la visionneuse ouverte et fermée 20 fois, et 10 GIF animés visibles à la fois. Replis, dans l'ordre : notre propre cache, qui ne garde que les images visibles et leurs voisines ; miniatures plus petites ; **GIF figés dans le fil, animés seulement au survol ou dans la visionneuse** ; miniatures affichées au clic.
- **Recherche** : le nom d'un fichier se cherche comme un mot du message.
- Un canal sans mise en forme affiche quand même ses images.

## 4. Banque de GIF du serveur

- Le serveur tient sa propre banque de GIF. Rien d'extérieur n'est contacté : les banques publiques (Klipy, GIPHY, Heypster) interdisent de garder une copie ou de passer par un serveur, ou sont payantes (Heypster, 20 € par mois au moins). Vérifié le 10/12/2026 sur leurs pages officielles.
- **Elle se remplit seule** : un GIF envoyé dans un canal ouvert à tous les membres y entre automatiquement. Un GIF d'un canal réservé aux admins n'y entre pas. Le même fichier n'y est qu'une fois.
- Un admin peut aussi y importer des GIF (plusieurs à la fois), en renommer et en retirer. Un GIF retiré reste dans les messages déjà envoyés.
- Un onglet « GIF » dans le sélecteur d'emojis montre d'abord les plus envoyés, puis cherche par nom (le nom du fichier, sans extension). Un clic envoie le GIF dans le canal, comme une pièce jointe. Le droit d'envoyer des fichiers du canal s'applique.
- La banque compte dans le quota total et dans la vue du stockage (sa propre ligne), pas dans le quota des membres. La rétention d'un canal ne la touche pas.
- Un réglage du serveur, dans le client et dans le fichier de configuration, la désactive. Désactivée, l'onglet GIF n'apparaît pas et rien n'y entre.

**Conception : prévoir une banque externe.** Bastien veut pouvoir brancher un jour une banque publique sans refaire la fonction. C'est une exception voulue à « pas d'abstraction anticipée » de `CLAUDE.md`, bornée à ceci :

- Côté serveur, la recherche passe par un petit trait « source de GIF » (les plus envoyés, recherche, obtenir un GIF), défini côté consommateur. Deux implémentations : la banque du serveur et celle des tests. Ni droits, ni quotas, ni SQLite dans le code qui appelle le trait.
- Dans le protocole, un GIF proposé a un identifiant opaque, propre à sa source : jamais l'identifiant d'un fichier stocké. La recherche est paginée par un curseur opaque. Le client ne suppose rien d'autre de l'origine d'un GIF.
- Le client n'affiche que ce que le serveur lui donne (nom, miniature) et ne sait pas d'où vient le GIF.
- Pas maintenant : aucun code d'une banque externe, aucun client HTTP, aucune clé d'API, aucun réglage qui la prépare, aucun mode « lien ». Un GIF envoyé reste une pièce jointe ordinaire.

## 5. Stockage côté admin

- **Onglet « Stockage »** dans le menu admin : taille de la base, des fichiers, place libre sur le disque ; par canal, nombre de messages, de fichiers et leur poids ; les plus gros fichiers.
- **Nettoyage** : vider un canal (messages), supprimer les fichiers d'un canal, les fichiers de plus de N jours, ou un fichier. Chaque action montre d'abord ce qui va partir (« 312 fichiers, 1,4 Go ») et demande une confirmation.
- Les mêmes actions existent dans le MCP, soumises à `allow_deletions` comme les autres suppressions.
- **Rétention automatique**, par canal, dans le client et dans le fichier de configuration : « fichiers gardés » et « messages gardés », chacun « toujours » (par défaut), 7, 30, 90 ou 365 jours. Un message épinglé et ses fichiers sont épargnés.
- **Quotas**, réglés par l'admin, aucun par défaut : taille maximale d'un fichier (10 Mo par défaut), quota total du serveur, quota par membre. Quand un quota est atteint, l'envoi est refusé avec un message clair ; rien n'est supprimé sans un admin. Les admins ne sont pas limités par le quota par membre.
- **Alerte** : à partir de 80 % du quota total ou du disque, un bandeau chez les admins connectés, avec un lien vers l'onglet « Stockage », et une ligne dans les journaux du serveur.

## 6. Bot et MCP

- Le bot IA lit le nom des fichiers (« [image : capture.png] »). Il ne télécharge ni n'envoie de fichier.
- Le MCP lit et règle les réglages de la V1.6 du fichier de configuration (fichiers par canal, rétention, quotas, banque de GIF activée ou non) et fait les nettoyages de la section 5. Il ne gère pas le contenu de la banque.

## 7. Droits

- Un membre : envoie des fichiers et des GIF de la banque là où le canal le permet, télécharge ce qu'il peut lire, retire les fichiers de ses messages.
- Un admin : tout cela, plus régler les fichiers d'un canal, la rétention et les quotas, gérer la banque de GIF (importer, renommer, retirer, désactiver), voir le stockage et nettoyer.

## 8. Retours d'essais du 15/12/2026

Retours de Bastien après l'essai de `0.6.0-beta.2`. Ils font foi comme le reste de ce fichier ; exigences F266 à F276 de [SPEC.md](../SPEC.md).

- **R1 — Bouton « + »** : « Joindre » quitte sa place actuelle. C'est un petit bouton « + » à côté de l'émoticône et du GIF, dans la saisie.
- **R2 — Alerte de stockage** : l'admin peut fermer le bandeau ; fermé, il reste masqué 7 jours (état gardé par le client, par serveur) et revient avant si le seuil change. Le seuil (80 % jusqu'ici) est réglé par les admins, dans le client, le fichier de configuration et le MCP.
- **R3 — Visionneuse** : image centrée (verticalement et horizontalement). « Enregistrer sous » et « Fermer » restent hors de la barre du haut de la fenêtre : boutons de fenêtre à droite sous Windows, pastilles à gauche sous macOS (zone de sécurité par système). « Enregistrer sous » ne faisait rien : corrigé.
- **R4 — Afficher dans le dossier** : une fois un fichier téléchargé, sa carte montre un petit bouton à flèche qui l'affiche dans l'explorateur du système (Finder, Explorateur Windows) avec le fichier sélectionné, sinon ouvre son dossier. Le client n'ouvre toujours jamais le fichier lui-même.
- **R5 — Nettoyage automatique par canal** : on peut le désactiver sur un canal (« aucun nettoyage automatique »), dans le client, le fichier de configuration et le MCP. La ligne de réglages d'un canal débordait de sa carte (R7), ce qui cachait peut-être la rétention : corriger d'abord l'affichage, n'ajouter un réglage que s'il manque encore.
- **R6 — Quota total par variable d'environnement** : si la variable est définie, elle l'emporte ; le serveur refuse de le modifier par le protocole, et le client affiche la valeur sans champ éditable, avec « défini par l'environnement du serveur ». Le nom suit la convention des variables du serveur.
- **R7 — Débordements** : la confirmation d'un nettoyage dans l'onglet « Stockage » (texte long et boutons) et la ligne de réglages d'un canal dans l'onglet « Canaux » ne dépassent plus de leur cadre, même avec un nom très long ou une fenêtre étroite.
- **R8 — GIF animés par défaut** : les GIF s'animent seuls dans le fil. Un réglage client « Animer les GIF automatiquement » (activé par défaut) ; désactivé, ils ne s'animent qu'au survol. Cela renverse le choix de T75 (GIF figés dans le fil) : la mémoire est remesurée par T93, avec ses replis.
- **R9 — Dossier de dépôt de GIF** : le serveur lit `<données>/gifs/` (créé au démarrage) et y importe les GIF dans la banque, sans le client.
  - Le serveur décode la première image du GIF pour en faire la miniature et lire ses dimensions (tranché par Bastien le 18/12/2026) ; si elle est illisible ou trop grande, le GIF entre avec un carré gris.
  - Le fichier reste dans le dossier après l'import ; le serveur retient ce qu'il a importé (par contenu) pour ne pas recommencer.
  - Un GIF retiré de la banque par un admin ne revient pas : le retrait est mémorisé (par contenu).
  - Les sous-dossiers sont lus aussi. Nom dans la banque : nom du fichier sans extension, précédé du nom du sous-dossier pour la recherche (« memes/chat-qui-danse »).
  - Quota total atteint ou banque désactivée : rien n'entre, une ligne de journal de synthèse par balayage ; les fichiers entrent dès que la place revient ou que la banque est réactivée.
  - À valider par Bastien (choix de l'agent, à noter dans `decisions.md`) : signature GIF vérifiée (six octets), taille limite = taille maximale d'un fichier, un même contenu n'entre qu'une fois, fichier invalide ignoré avec une ligne de journal, l'import compte dans le quota total et pas dans celui des membres, balayage périodique (environ 30 s) plutôt qu'observateur de fichiers, liens symboliques non suivis.
- **R10 — Curseur de saisie** : dans un champ de texte, la barre du curseur clignote (elle reste fixe aujourd'hui). Pas lié à la V1.6, corrigé avec elle. Tous les champs de texte du client, sous macOS et sous Windows ; le clignotement s'arrête pendant la frappe puis reprend, et ne tourne pas quand le champ n'a pas le focus ni quand la fenêtre est en arrière-plan.
- **R11 — Tab présélectionne** : quand Tab ou Maj+Tab (F71) arrive dans un champ qui a déjà une valeur, toute la valeur est sélectionnée, comme dans un formulaire de navigateur ; taper la remplace. Un clic dans le champ place le curseur sans tout sélectionner. Champ vide : rien ne change.

## Hors V1.6

Spoiler sur une image, zoom dans la visionneuse, réduction des GIF, lecture des images par le bot, lien public vers un fichier, banque de GIF publique (Klipy, GIPHY…), favoris de GIF par membre, sauvegarde et restauration, et tout ce que la feuille de route place après la 1.6.
