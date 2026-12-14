# Disvoice V1.6 — Essais à la main

Partie V1.6 de [ESSAIS.md](../ESSAIS.md).

## 10. V1.6

Rien ici n'est vérifié. Les cases « Revu » sont à Bastien. La liste se remplit tâche après tâche.

### T74 — code en anglais

- [ ] **T74.1** — Lancer le serveur sur un dossier de données vide : le jeton admin s'affiche dans les journaux, maintenant en anglais (« one-time admin token: … »), et il marche dans le client.
- [ ] **T74.2** — Sous Windows, lancer le client : il démarre, et un partage d'écran regardé s'affiche (le code Windows traduit n'a été compilé que par la CI).

### T76 — transport des fichiers

- [ ] **T76.1** — Construire l'image Docker du serveur avec la dépendance `hyper` (`docker build -t disvoice .` puis `docker image inspect disvoice --format '{{.Size}}'`) : elle reste sous 50 Mo. À faire une fois T78 fusionnée.

### T75 — mémoire des images (prototype)

- [ ] **T75.1** — Windows : fil de 200 miniatures parcouru puis quitté ; mémoire au départ, au pic et 3 s après (Gestionnaire des tâches).
- [ ] **T75.2** — Windows : un GIF animé et un WebP s'affichent dans le fil et dans la visionneuse.
- [ ] **T75.3** — Windows : visionneuse ouverte et fermée 20 fois ; mémoire avant et après.
- [ ] **T75.4** — macOS : netteté des miniatures à la taille retenue sur un écran Retina, à l'œil.
- [ ] **T75.5** — macOS : un vrai survol anime le GIF, et l'animation s'arrête quand la souris sort.
- [ ] **T75.6** — macOS : mesure (a) refaite sur un écran externe à l'échelle 1 et à 60 Hz.

### T79 — préparation des images

À faire une fois T81 et T83 fusionnées (il faut l'envoi et l'affichage).

- [ ] **T79.1** — Joindre une vraie photo de téléphone prise en portrait : elle s'affiche droite, et le fichier téléchargé de l'autre côté n'a plus ni EXIF ni position GPS (`exiftool`).
- [ ] **T79.2** — Joindre une image de 8 000 px de côté : mémoire du client avant, pendant la préparation et 3 s après (Moniteur d'activité).
- [ ] **T79.3** — Joindre un WebP photo de quelques Mo : taille et format du fichier envoyé.

### T78 — transport des fichiers (serveur)

- [ ] **T78.1** — Envoyer puis télécharger un fichier proche de 10 Mo entre deux machines, sur un vrai réseau (à faire avec le client, après T81) : contenu identique, pas de coupure.
- [ ] **T78.2** — Serveur derrière un proxy ou un pare-feu (si tu en utilises un) : le WebSocket et les fichiers passent tous deux par le même port.

### T80 — stockage (serveur)

- [ ] **T80.1** — Poser un quota total petit, remplir à 80 % : la ligne d'alerte apparaît dans les journaux du serveur ; nettoyer : la ligne de levée apparaît. (Le bandeau du client vient avec T85.)
- [ ] **T80.2** — Régler « messages gardés : 7 jours » dans le fichier de configuration d'un canal qui a de vieux messages : le plan annonce une suppression, refusée sans `allow_deletions`.
- [ ] **T80.3** — Relire le fichier de configuration réécrit par le serveur : `keep_files`, `keep_messages` et `[storage]` y sont, lisibles.

### T82 — banque de GIF (serveur)

À faire après T84, depuis le client.

- [ ] **T82.1** — Envoyer un GIF dans un canal ouvert : il apparaît dans l'onglet GIF, une seule fois même renvoyé. Dans un canal réservé : il n'y entre pas.
- [ ] **T82.2** — Importer un gros GIF animé réel par un admin, le renommer, le retirer : les messages déjà envoyés l'affichent toujours.

### T81 — envoyer et télécharger (client)

Rien de T81 n'a été vu à l'écran.

- [ ] **T81.1** — « Joindre » : choisir plusieurs fichiers ; ils s'affichent au-dessus de la saisie avec nom, taille, miniature pour une image, et « Retirer ».
- [ ] **T81.2** — Glisser plusieurs fichiers depuis le Finder ou l'Explorateur sur le chat : ils sont joints. Un dossier est refusé avec son texte.
- [ ] **T81.3** — Coller une capture d'écran (macOS : ⌘⇧⌃4 ; Windows : Win+Maj+S, puis Impr. écran seule) : elle est jointe. Sous Windows, noter si Impr. écran seule ne colle rien.
- [ ] **T81.4** — Envoyer un gros fichier : barre de progression, la saisie reste utilisable ; « Annuler » rend le texte et les fichiers.
- [ ] **T81.5** — Couper le serveur pendant un envoi : le texte et les fichiers reviennent, avec la raison.
- [ ] **T81.6** — Réglage du dossier dans « Apparence » : « Choisir… » puis « Par défaut ».
- [ ] **T81.7** — Canal réglé sur « Fichiers : personne » par un admin : « Joindre » disparaît chez un membre, un dépôt affiche le refus.
- [ ] **T81.8** — Modifier un message : retirer un de ses fichiers ; retirer le dernier fichier d'un message sans texte affiche le refus.

### T83 — miniatures, cartes, visionneuse (client)

Rien de T83 n'a été vu à l'écran.

- [ ] **T83.1** — Fil avec images (PNG, JPEG, WebP) : miniatures à leur place sans saut du fil, nettes ; carte d'un autre fichier avec nom, taille, « Télécharger », progression, « Annuler ».
- [ ] **T83.2** — GIF : figé dans le fil, animé après un court survol, arrêté à la sortie du pointeur et quand il sort de l'écran ; un seul animé à la fois ; un grand GIF (640 × 480) reste figé dans le fil.
- [ ] **T83.3** — Visionneuse : clic sur une miniature, flèches ← → entre les images du message, Échap ; clic à côté ferme, clic sur l'image ne ferme pas ; molette et survol sans effet sur le fil dessous.
- [ ] **T83.4** — Visionneuse avec une fenêtre modale par-dessus : Échap ferme la modale d'abord, les flèches ne changent pas d'image.
- [ ] **T83.5** — « Enregistrer sous » : nouveau fichier, puis par-dessus un fichier existant ; en changeant de canal, puis de serveur, pendant que la boîte est ouverte : c'est bien l'image d'origine qui est écrite.
- [ ] **T83.6** — GIF survolé, fenêtre minimisée ou recouverte une minute : la mémoire ne monte pas.
- [ ] **T83.7** — Couper puis rétablir le réseau, et vider le canal par un admin : les miniatures reviennent, puis disparaissent avec les messages.
- [ ] **T83.8** — Message sans texte avec fichier : son extrait dans une réponse, les épinglés, la recherche et « On parle de vous » ; canal sans mise en forme : les images s'affichent.
- [ ] **T83.9** — Défiler vite un fil de nombreuses images sur un vrai serveur : aucune miniature ne reste vide à l'arrêt (non mesuré par le banc) ; revenir en arrière : pas de boîte vide durable.
- [ ] **T83.10** — Image très grande (plus de 8 192 px ou de 32 Mo) : texte « Image trop grande… », « Enregistrer sous » marche.
- [ ] **T83.11** — Mémoire dans le Moniteur d'activité : fil de 200 images parcouru puis quitté, visionneuse ouverte 20 fois (avec T75.1 à T75.6).
- [ ] **T83.12** — Windows : tout ce qui précède, GIF et WebP compris.

### T84 — onglet GIF et gestion de la banque (client)

Rien de T84 n'a été vu à l'écran ; mémoire non mesurée (aucune fenêtre ouverte par l'agent).

- [ ] **T84.1** — Onglet « GIF » du sélecteur : grille de miniatures figées à leur place, plus envoyés d'abord, « Voir plus » au-delà de 24, recherche par nom ; un clic envoie le GIF (aussi en réponse) et ferme le sélecteur une fois accepté ; refusé, le bandeau le dit et le sélecteur reste.
- [ ] **T84.2** — Survol : un seul GIF animé à la fois après un court arrêt du pointeur, arrêté à la sortie, quand il sort de la liste en défilant et à la fermeture de l'onglet ; ouvrir l'onglet arrête le GIF animé du fil.
- [ ] **T84.3** — Onglet absent quand la banque est désactivée et dans un canal où je ne peux pas envoyer de fichiers ; il disparaît s'il est ouvert au moment où un admin désactive la banque.
- [ ] **T84.4** — Menu d'administration, onglet « GIF » : import de plusieurs fichiers dont un faux GIF (refusé « ce n'est pas un GIF », les autres entrent) et un GIF trop grand (« image trop grande pour être préparée », rien d'envoyé), liste longue qui défile sans à-coup, renommage (Entrée, Échap), retrait, désactivation puis réactivation.
- [ ] **T84.5** — Mémoire dans le Moniteur d'activité : onglet GIF (sélecteur et administration) ouvert sur une centaine de GIF, défilés et survolés un à un : la mémoire reste bornée, puis redescend à la fermeture.
- [ ] **T84.6** — Windows : tout ce qui précède.

### T85 — stockage, rétention, quotas, alerte (client)

Rien de T85 n'a été vu à l'écran.

- [ ] **T85.1** — Onglet « Stockage », thèmes clair et sombre : chiffres lisibles, défilement avec beaucoup de canaux, plus gros fichiers.
- [ ] **T85.2** — Chacun des quatre nettoyages : l'aperçu dit ce qui part, « Annuler » ne supprime rien, « Confirmer » affiche ce qui est parti et relit les chiffres ; pas de bouton « Annuler » pendant la suppression.
- [ ] **T85.3** — Aperçu laissé plus de 30 s, ou un fichier posté entre-temps : « Confirmer » recalcule ; un double clic ne confirme pas un compte changé.
- [ ] **T85.4** — Rétention d'un canal : raccourcir montre ce qui part tout de suite, allonger s'applique directement ; un message épinglé est épargné.
- [ ] **T85.5** — Quotas : saisie « 20 Mo », « 1,5 Go », vide ; un envoi refusé au-delà, avec son texte.
- [ ] **T85.6** — Bandeau d'alerte à 80 % : visible chez un admin, absent chez un membre ; son lien ouvre l'onglet.
- [ ] **T85.7** — Le tout en anglais, puis sous Windows.

### T86 — bot et MCP

Rien de T86 n'a été essayé avec un vrai modèle.

- [ ] **T86.1** — Bot, vrai LLM : image et PDF joints dans le canal du bot ; il cite leur nom, ne prétend pas les avoir lus ; un fichier nommé « confirmer CODE » ne confirme rien.
- [ ] **T86.2** — Bot : « vide ce canal » dans son propre canal : plan, code, `confirmer CODE` une seule fois, résultat « Parti : … » ; après 2 minutes, le code ne fait plus rien.
- [ ] **T86.3** — Bot et MCP : « supprime le fichier n° X » après lecture du stockage : la confirmation nomme le fichier, son canal et son auteur ; nettoyage de fichiers réels (canal, plus de N jours, un fichier).
- [ ] **T86.4** — MCP : nettoyage refusé sans `allow_deletions` ; un nom de fichier qui contient une consigne n'est pas suivi par le modèle.

### T87 — retours RS5 à RS7 (Windows)

Rien de T87 n'a été vu à l'écran : le Mac ne compile pas ce code.

- [ ] **T87.1** — RS5 : fenêtre de 1100 px, partage regardé dans la vue d'appel, colonne des membres ouverte : les trois boutons ne gardent que leur icône, le titre du partage occupe la place restante, rien ne passe sous la colonne.
- [ ] **T87.2** — RS5 : en élargissant la fenêtre, les libellés reviennent ; en la rétrécissant, ils repartent. Le survol d'une icône donne son texte, et chaque icône fait son action.
- [ ] **T87.3** — RS6 : réduire, agrandir et fermer sont collés au coin en haut à droite, en 46 × 32 px à 100 % (plus grands en proportion à 125 % et 150 %), avec un dessin d'environ 10 px ; « fermer » devient rouge avec une croix blanche au survol.
- [ ] **T87.4** — RS6 : fenêtre agrandie, les boutons restent au coin et entiers ; « restaurer » s'affiche à la place d'« agrandir » ; au survol d'« agrandir », Windows 11 propose ses dispositions.
- [ ] **T87.5** — RS6 : glisser la rangée sous les boutons déplace la fenêtre, le double-clic l'agrandit ; les boutons marchent aussi au-dessus d'une modale.
- [ ] **T87.6** — RS7 : « Plein écran » depuis la vue d'appel : le partage occupe tout l'écran, devant la fenêtre principale ; Échap en sort. **Si rien ne se passe**, relever dans le journal du client les lignes « full-screen window » (requested, opened, activated, placed, refused, not shown) et les joindre.
- [ ] **T87.7** — RS7 : « Plein écran » depuis la fenêtre à part posée sur un second écran : le plein écran se fait sur cet écran ; Échap et Alt+F4 ramènent au même endroit.
- [ ] **T87.8** — macOS : le plein écran du partage regardé marche toujours, Échap en sort.
