# Disvoice V1.6 — Essais à la main

Partie V1.6 de [MANUAL-TESTS.md](../MANUAL-TESTS.md).

## 10. V1.6

Une séance, à faire sur la V1.6 complète, avec les retours du 15/12/2026 et du 18/12/2026 (`0.6.0-beta.4`, sans tag : binaires à construire depuis `main`). Client et serveur dans la même version : le protocole est en version 7 depuis `beta.3`, un client `beta.2` est refusé. Rien ici n'est vérifié : aucun essai n'a été fait, ni par les tâches T74 à T95, ni par les recettes (T88, T94). Les cases « Revu » sont à Bastien. Essais rangés par tâche ; à la fin, les « Choix à valider (V1.6) ».

### T74 — code en anglais

- [ ] **T74.1** — Lancer le serveur sur un dossier de données vide : le jeton admin s'affiche dans les journaux, maintenant en anglais (« one-time admin token: … »), et il marche dans le client.
- [ ] **T74.2** — Sous Windows, lancer le client : il démarre, et un partage d'écran regardé s'affiche (le code Windows traduit n'a été compilé que par la CI).

### T75 — mémoire des images (prototype)

- [ ] **T75.1** — Windows : fil de 200 miniatures parcouru puis quitté ; mémoire au départ, au pic et 3 s après (Gestionnaire des tâches).
- [ ] **T75.2** — Windows : un GIF animé et un WebP s'affichent dans le fil et dans la visionneuse.
- [ ] **T75.3** — Windows : visionneuse ouverte et fermée 20 fois ; mémoire avant et après.
- [ ] **T75.4** — macOS : netteté des miniatures à la taille retenue sur un écran Retina, à l'œil.
- [ ] **T75.5** — macOS : un vrai survol anime le GIF, et l'animation s'arrête quand la souris sort.
- [ ] **T75.6** — macOS : mesure (a) refaite sur un écran externe à l'échelle 1 et à 60 Hz.

### T76 — transport des fichiers

- [ ] **T76.1** — Construire l'image Docker du serveur avec la dépendance `hyper` (`docker build -t disvoice .` puis `docker image inspect disvoice --format '{{.Size}}'`) : elle reste sous 50 Mo. À faire une fois T78 fusionnée. **Mesuré par T88 le 14/12/2026 sur le Mac (image arm64)** : 20 055 119 octets ; reste à refaire sur une machine x86_64 si tu veux le chiffre de l'image publiée.

### T78 — transport des fichiers (serveur)

- [ ] **T78.1** — Envoyer puis télécharger un fichier proche de 10 Mo entre deux machines, sur un vrai réseau (à faire avec le client, après T81) : contenu identique, pas de coupure.
- [ ] **T78.2** — Serveur derrière un proxy ou un pare-feu (si tu en utilises un) : le WebSocket et les fichiers passent tous deux par le même port.

### T79 — préparation des images

À faire une fois T81 et T83 fusionnées (il faut l'envoi et l'affichage).

- [ ] **T79.1** — Joindre une vraie photo de téléphone prise en portrait : elle s'affiche droite, et le fichier téléchargé de l'autre côté n'a plus ni EXIF ni position GPS (`exiftool`).
- [ ] **T79.2** — Joindre une image de 8 000 px de côté : mémoire du client avant, pendant la préparation et 3 s après (Moniteur d'activité).
- [ ] **T79.3** — Joindre un WebP photo de quelques Mo : taille et format du fichier envoyé.

### T80 — stockage (serveur)

- [ ] **T80.1** — Poser un quota total petit, remplir à 80 % : la ligne d'alerte apparaît dans les journaux du serveur ; nettoyer : la ligne de levée apparaît. (Le bandeau du client vient avec T85.)
- [ ] **T80.2** — Régler « messages gardés : 7 jours » dans le fichier de configuration d'un canal qui a de vieux messages : le plan annonce une suppression, refusée sans `allow_deletions`.
- [ ] **T80.3** — Relire le fichier de configuration réécrit par le serveur : `keep_files`, `keep_messages` et `[storage]` y sont, lisibles.

### T81 — envoyer et télécharger (client)

Rien de T81 n'a été vu à l'écran.

- [x] **T81.1** — « Joindre » : choisir plusieurs fichiers ; ils s'affichent au-dessus de la saisie avec nom, taille, miniature pour une image, et « Retirer ». — **fait le 18/12/2026 sur macOS : OK.**
- [x] **T81.2** — Glisser plusieurs fichiers depuis le Finder ou l'Explorateur sur le chat : ils sont joints. Un dossier est refusé avec son texte. — **fait le 18/12/2026 sur macOS : OK.**
- [x] **T81.3** — Coller une capture d'écran (macOS : ⌘⇧⌃4 ; Windows : Win+Maj+S, puis Impr. écran seule) : elle est jointe. Sous Windows, noter si Impr. écran seule ne colle rien. — **fait le 18/12/2026 sur macOS : OK.**
- [ ] **T81.4** — Envoyer un gros fichier : barre de progression, la saisie reste utilisable ; « Annuler » rend le texte et les fichiers. **18/12/2026 (macOS) : écart.** Un premier envoi d'image a marché, puis plus aucun ; côté serveur `ERROR disvoice_server::net: internal error: SQLite error: cannot rollback - no transaction is active`, côté client « refusé par le serveur (internal) » (voir B1).
- [ ] **T81.5** — Couper le serveur pendant un envoi : le texte et les fichiers reviennent, avec la raison. 18/12/2026 : pas essayé.
- [x] **T81.6** — Réglage du dossier dans « Apparence » : « Choisir… » puis « Par défaut ». — **fait le 18/12/2026 sur macOS : OK.**
- [x] **T81.7** — Canal réglé sur « Fichiers : personne » par un admin : « Joindre » disparaît chez un membre, un dépôt affiche le refus. — **fait le 18/12/2026 sur macOS : OK.**
- [x] **T81.8** — Modifier un message : retirer un de ses fichiers ; retirer le dernier fichier d'un message sans texte affiche le refus. — **fait le 18/12/2026 sur macOS : OK.**

### T82 — banque de GIF (serveur)

À faire après T84, depuis le client.

- [ ] **T82.1** — Envoyer un GIF dans un canal ouvert : il apparaît dans l'onglet GIF, une seule fois même renvoyé. Dans un canal réservé : il n'y entre pas.
- [ ] **T82.2** — Importer un gros GIF animé réel par un admin, le renommer, le retirer : les messages déjà envoyés l'affichent toujours.

### T83 — miniatures, cartes, visionneuse (client)

Rien de T83 n'a été vu à l'écran.

- [x] **T83.1** — Fil avec images (PNG, JPEG, WebP) : miniatures à leur place sans saut du fil, nettes ; carte d'un autre fichier avec nom, taille, « Télécharger », progression, « Annuler ». — **fait le 18/12/2026 sur macOS : OK.**
- [ ] **T83.2** — GIF : figé dans le fil, animé après un court survol, arrêté à la sortie du pointeur et quand il sort de l'écran ; un seul animé à la fois ; un grand GIF (640 × 480) reste figé dans le fil.
- [ ] **T83.3** — Visionneuse : clic sur une miniature, flèches ← → entre les images du message, Échap ; clic à côté ferme, clic sur l'image ne ferme pas ; molette et survol sans effet sur le fil dessous. **18/12/2026 (macOS) : écart.** La visionneuse n'est pas centrée : une grande photo dépasse de l'écran (voir B3) ; flèches non testées, plus aucun envoi possible (B1).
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

### T88 — écarts trouvés par la recette, corrigés

Relevés par la relecture de la spec ([acceptance.md](acceptance.md), « Écarts et limites connus ») et corrigés dans T88. La logique est testée ; le rendu ne l'est pas.

- [ ] **T88.1** — Joindre une image (bouton, dépôt ou collage) : sa miniature s'affiche dans sa case au-dessus de la saisie, à gauche du nom (F235). La retirer, ou envoyer le message : la case et la miniature disparaissent.
- [ ] **T88.2** — Envoyer « voici les journaux » avec `capture-ecran.png`, puis chercher « capture » : le résultat montre « voici les journaux · capture-ecran.png » (F245). Le séparateur « · » et la place du nom conviennent-ils ?
- [ ] **T88.3** — Avec un quota atteint (onglet « Stockage »), envoyer un fichier : le refus dit « Le serveur n'a plus de place pour les fichiers. » ou « Vous avez atteint votre quota de fichiers sur ce serveur. » (F259), en français comme en anglais.

- [ ] **T88.4** — Mémoire du serveur livré pendant des envois : envoyer 5 fichiers de 100 Mo à la fois (`max_file_mb` de la section `[storage]` relevé à 100), en suivant la mémoire du processus `disvoice-server` (`ps -o rss` ou `docker stats`). Cibles de `SPEC.md` : moins de 32 Mo ajoutés, moins de 256 Mo au total. Seul le prototype T76 l'a mesurée.

### T89 — seuil d'alerte, quota de l'environnement (serveur)

Rien n'est vérifié à la main. La partie client est dans T91.

- [ ] **T89.1** — Lancer le serveur avec `DISVOICE_TOTAL_QUOTA_MB=200` (Docker : `-e`) : le quota total vaut 200 Mio, et le fichier de configuration réécrit le montre. Avec une valeur invalide (« beaucoup ») : le serveur ne démarre pas et l'erreur nomme la variable.
- [ ] **T89.2** — Variable définie, changer `total_quota_mb` dans le fichier de configuration : refusé, avec un message qui nomme la variable. Retirer la variable et redémarrer : le quota garde sa valeur et se règle de nouveau.
- [ ] **T89.3** — `[storage] alert_percent = 50` dans le fichier de configuration, puis par le MCP (`read_config`, `plan_config`, `apply_config`) : l'alerte part à 50 %. Un client `0.6.0-beta.2` sur ce serveur : refus clair (version du protocole).

### T90 — dossier de dépôt de GIF (serveur)

Rien n'est vérifié à la main. La logique est testée sur un vrai serveur de test.

- [ ] **T90.1** — Déposer deux GIF dans `<données>/gifs/` et un dans `<données>/gifs/memes/` : en une minute environ, ils sont dans l'onglet GIF ; chercher « memes » trouve le troisième. Les fichiers sont toujours dans le dossier. Redémarrer le serveur : aucun doublon.
- [ ] **T90.2** — Regarder ces GIF dans l'onglet GIF et dans le fil : depuis T98 (`beta.4`), leur miniature est la première image du GIF (voir T98.1) ; avant, un carré gris. Envoyer un grand GIF déposé (800 × 600 par exemple) : dit-on assez clairement ce que c'est ? S'anime-t-il ?
- [ ] **T90.3** — Retirer un GIF déposé depuis le client (admin) : il ne revient pas, même après un redémarrage, tant que le fichier reste dans le dossier.
- [ ] **T90.4** — Banque désactivée, déposer un GIF : rien n'entre, une ligne dans les journaux par balayage ; la réactiver : il entre. Même essai avec un quota total atteint, puis relevé. Sous Docker : le dossier `gifs` du volume `/data`.

### T91 — bandeau, seuil, quota verrouillé, débordements (client)

Rien n'est vérifié à l'écran.

- [ ] **T91.1** — Bandeau d'alerte : « Fermer » le fait disparaître ; il reste absent après un redémarrage du client.
- [ ] **T91.2** — Bandeau fermé, un admin change le seuil (autre client ou MCP) : le bandeau revient.
- [ ] **T91.3** — Deux serveurs en alerte : fermer le bandeau de l'un laisse celui de l'autre.
- [ ] **T91.4** — Onglet « Stockage » : le champ du seuil est prérempli ; 0 et 101 donnent une erreur ; 75 est enregistré puis relu.
- [ ] **T91.5** — Serveur lancé avec `DISVOICE_TOTAL_QUOTA_MB` : le quota total s'affiche sans champ, avec « défini par l'environnement du serveur » ; enregistrer les autres limites passe.
- [ ] **T91.6** — Nettoyage d'un canal au nom très long, sans espace : le texte de la confirmation se replie dans son cadre, les boutons passent dessous. Confirmation courte (un fichier) : les boutons restent à droite.
- [ ] **T91.7** — Onglet « Canaux », canal vocal au nom très long et catégorie longue : ellipse, boutons sous le nom, tous les réglages visibles, rétention comprise.
- [ ] **T91.8** — Canal dont fichiers et messages sont gardés « toujours » : le bouton dit « Rétention : aucun nettoyage automatique » ; est-ce assez clair sans réglage à part ?
- [ ] **T91.9** — Suppression d'un canal et expulsion d'un membre au long pseudo : rien ne déborde.
- [ ] **T91.10** — Les mêmes écrans en anglais et sous Windows.

### T92 — bouton « + », visionneuse, dossier, GIF animés (client)

Rien n'est vérifié à l'écran, ni sous macOS ni sous Windows. La mémoire des GIF animés n'est pas mesurée (T93).

- [ ] **T92.1** — macOS : le « + » à côté de l'émoticône ouvre le choix de fichiers ; infobulle « Joindre » ; absent dans un canal sans droit de fichiers.
- [ ] **T92.2** — Windows : même essai.
- [ ] **T92.3** — macOS : dans la visionneuse, l'image est centrée ; « Enregistrer sous… » ouvre la fenêtre du système et écrit le fichier ; « Fermer » ferme ; rien ne passe sous les pastilles de la fenêtre. **18/12/2026 : écart** — image non centrée, voir B3 (capture gardée par Bastien).
- [ ] **T92.4** — Windows : même essai, rien sous les boutons de la fenêtre.
- [ ] **T92.5** — macOS : fichier téléchargé, flèche sur sa carte : le Finder s'ouvre avec le fichier sélectionné. Fichier supprimé avant : le dossier est montré. Le fichier ne s'ouvre jamais.
- [ ] **T92.6** — Windows : même essai avec l'Explorateur, et un nom avec une virgule et des espaces (« a, b c.txt »).
- [ ] **T92.7** — macOS : les GIF s'animent seuls dans le fil ; réglage « Animer les GIF automatiquement » décoché (Réglages, « Apparence ») : au survol seulement ; un grand GIF reste figé ; le réglage tient après un redémarrage.
- [ ] **T92.8** — Windows : même essai.
- [ ] **T92.9** — Réglages, « Apparence », dossier de téléchargement : « Choisir… » prend effet, « Par défaut » aussi (les deux systèmes).

### T95 — curseur clignotant, Tab qui présélectionne (client)

Rien n'est vérifié à l'écran. À faire sous macOS et sous Windows.

- [ ] **T95.1** — Un champ qui a le focus clignote, environ 0,5 s allumé et 0,5 s éteint : saisie du chat, ajout d'un serveur, un champ du menu admin.
- [ ] **T95.2** — Pendant la frappe, le curseur reste plein ; il reprend environ 0,5 s après la dernière touche.
- [ ] **T95.3** — Fenêtre passée en arrière-plan : plus de curseur. Retour au premier plan : il revient allumé.
- [ ] **T95.4** — Clic hors du champ : le curseur disparaît.
- [ ] **T95.5** — Avec du texte sélectionné : pas de curseur, seule la sélection est dessinée.
- [ ] **T95.6** — Formulaire d'ajout de serveur rempli : Tab et Maj+Tab sélectionnent toute la valeur du champ d'arrivée ; taper la remplace.
- [ ] **T95.7** — Tab vers un champ vide : rien de sélectionné, le curseur clignote.
- [ ] **T95.8** — Clic dans un champ rempli : le curseur se place au clic, rien n'est sélectionné.
- [ ] **T95.9** — Tab dans une fenêtre à un seul champ (mot de passe du serveur) : la sélection ne change pas. Champ masqué atteint par Tab : tout est sélectionné.
- [ ] **T95.10** — Client laissé ouvert au premier plan sur un salon, sans rien faire : la consommation du processeur convient-elle (la fenêtre se redessine 2 fois par seconde, non mesuré) ?

### T94 — retours du 15/12/2026 rejoués tels que décrits

Ajoutés par la recette T94 pour que chaque retour R1 à R11 ait au moins un essai qui le rejoue. Rien n'est vérifié.

- [ ] **T94.1** — R2 : bandeau d'alerte fermé, avancer l'horloge du système de 8 jours (ou attendre) et relancer le client : le bandeau revient. Avant 7 jours, il reste masqué.
- [ ] **T94.2** — R5 : sur un canal qui avait une rétention de 30 jours, remettre « toujours » pour les fichiers et pour les messages, une fois par le fichier de configuration (`keep_files = "forever"`, `keep_messages = "forever"`), une fois par le MCP (`plan_config`, `apply_config`) : dans l'onglet « Canaux », la ligne du canal dit « Rétention : aucun nettoyage automatique », et rien ne part à la passe suivante.
- [ ] **T94.3** — R7 : fenêtre réduite à sa largeur minimale, onglet « Stockage », confirmation d'un nettoyage d'un canal au nom très long, puis onglet « Canaux », ligne de ce canal : rien ne dépasse de son cadre, les boutons restent cliquables.

### Retours du 18/12/2026 (séance macOS, `0.6.0-beta.3`)

Séance menée question par question. Faits : T81.1, T81.2, T81.3, T81.6, T81.7, T81.8, T83.1. Écarts ci-dessous ; rien d'autre n'a été essayé ce jour-là (T81.5, T83.2 et suivants, T84, T85, T88, T91, T92, T94, T95 restent à faire).

- **B1 — envoi de fichiers qui échoue après un premier succès** (T81.4) : serveur `SQLite error: cannot rollback - no transaction is active`, client « refusé par le serveur (internal) ». Bloque T81.5, T83.3 (flèches) et tous les essais d'envoi.
- **B2 — banque de GIF : que des carrés gris** (T84.1, T90.2, X7) : GIF déposés dans `data/gifs/`, l'onglet GIF n'affiche que des carrés gris identiques (capture gardée par Bastien), sur macOS et Windows. Le clic envoie bien le GIF. C'est le comportement prévu pour les GIF déposés (X7) : le point à trancher est de le laisser ou non, pas un plantage.
- **B3 — visionneuse non centrée** (T83.3, T92.3) : une grande photo (`IMG_8529.jpeg`) dépasse de l'écran, ni ajustée ni centrée, sous les boutons « Enregistrer sous… » et « Fermer ». Suspicion : l'image n'est pas réduite à la fenêtre.

**Corrigés le 18/12/2026 dans `0.6.0-beta.4`, à rejouer** : B1 par T96, B3 par T97, B2 par T98 (X7 tranché). Rien n'en est vérifié à l'écran.

### T96 — envoi de fichiers après B1

Rien n'est vérifié à la main. L'image Docker n'a pas été construite.

- [ ] **T96.1** — Dire d'abord comment tournait le serveur du 18/12 (image Docker ou binaire macOS). Puis, sur ce même montage en `beta.4` et sur les données de la séance : envoyer une image, puis une autre, puis un gros fichier : tout passe, rien dans les journaux du serveur. Si l'envoi échoue encore, relever la ligne `ERROR` du serveur : elle donne maintenant la vraie erreur.
- [ ] **T96.2** — Serveur sous Docker, base neuve : envoyer 50 images ou plus d'affilée dans le même canal : toutes passent.
- [ ] **T96.3** — Rejouer T81.4, T81.5 et T83.3 (flèches), que B1 bloquait.

### T97 — visionneuse ajustée et centrée

Rien n'est vérifié à l'écran, ni sous macOS ni sous Windows.

- [ ] **T97.1** — Ouvrir `IMG_8529.jpeg` (portrait) dans la visionneuse : la photo entière est visible, centrée ; « Enregistrer sous… » et « Fermer » restent visibles et répondent.
- [ ] **T97.2** — Même essai avec une grande photo en paysage, puis une petite image : elle garde sa taille, centrée.
- [ ] **T97.3** — Visionneuse ouverte, agrandir puis réduire la fenêtre : l'image se réajuste à chaque fois.
- [ ] **T97.4** — Clic sur l'image : rien. Clic à côté : ferme. Échap ferme. ← et → changent d'image.
- [ ] **T97.5** — GIF animé dans la visionneuse : il s'anime, centré.
- [ ] **T97.6** — Windows : mêmes essais ; rien sous les boutons de la fenêtre.

### T98 — miniature des GIF du dossier de dépôt

Rien n'est vérifié à l'écran. Les GIF déjà importés gardent leur carré gris : partir d'une banque vide (données neuves).

- [ ] **T98.1** — Déposer dans `<données>/gifs/` quelques vrais GIF (un petit, un très large, un avec transparence, un grand de 1 000 px ou plus) : dans l'onglet GIF, chacun montre sa première image, aux bonnes proportions, plus de carré gris.
- [ ] **T98.2** — Envoyer le grand dans un canal : sa miniature montre l'image, ou il s'anime.
- [ ] **T98.3** — Déposer un faux GIF (des octets quelconques après `GIF89a`) : il entre avec le carré gris ; une ligne « with a grey thumbnail » dans les journaux, une seule fois.
- [ ] **T98.4** — Déposer un GIF plus grand que 4 096 × 2 048 (ou 8 192 px sur un côté) : carré gris, et une ligne qui dit qu'il n'a pas été décodé à cause de sa taille.
- [ ] **T98.5** — Onglet « Stockage » : la place de la banque après l'ajout puis le retrait d'un GIF.

### Choix à valider (V1.6)

Tous les choix marqués « à valider par Bastien » ou « à trancher par Bastien » dans [decisions.md](decisions.md), encore ouverts, une ligne chacun. Le détail est dans decisions.md. Cocher, ou écrire la réponse dans la case. Les points déjà tranchés (critères de T75, collage d'un fichier copié, code de confirmation du bot de 2 minutes) n'y sont pas.

À trancher d'abord (en tête, les trois points des retours du 15/12/2026) :

| N° | Choix | Revu |
| --- | --- | --- |
| X6 | **Protocole en version 7** (T89) : trois champs obligatoires ajoutés (`alert_percent`, `threshold`, `total_quota_source`) ; un client `beta.2` est refusé par un serveur `beta.3`, et inversement. Client et serveur se mettent à jour ensemble. | |
| X7 | **Miniature grise des GIF du dossier de dépôt** (T90, F274). **Tranché par Bastien le 18/12/2026** : le serveur décode la première image et fabrique la vraie miniature (T98). | tranché 18/12 |
| X8 | **Redessin deux fois par seconde** (T95, F275) : fenêtre active et champ en focus, toute la fenêtre se redessine 2 fois par seconde pour le curseur ; consommation non mesurée (essai T95.10). | |
| X1 | **Banque de GIF hors du quota par membre** (F253, T82) : un membre peut remplir la banque avec de gros fichiers annoncés GIF. Laisser, plafonner la banque, ou compter l'entrée à son auteur. | |
| X2 | **Banque désactivée** (F252, T82, T84) : l'admin ne peut ni lister ni voir ce qu'il retirerait. Laisser les admins lister (changement de protocole), ou retirer la phrase de F252. | |
| X3 | **Capture d'écran sous Windows** (T81) : GPUI ne lit ni `CF_DIB` ni `CF_BITMAP` ; Impr. écran seule pourrait ne rien coller (essai T81.3). | |
| X4 | **Mesures du client** (T83, T84) : laisser la fenêtre visible le temps d'une mesure, ou s'en tenir aux essais à la main. | |
| X5 | **Écarts de la recette, corrigés par T88** : nom du fichier trouvé après l'extrait d'un résultat, séparé par « · » (F245) ; miniature de 48 px dans la case d'un fichier joint (F235). | |

Choix du cadrage (F229 à F265) :

| N° | Choix | Revu |
| --- | --- | --- |
| K1 | Message sans texte : son extrait est le nom de son premier fichier (F30). | |
| K2 | Fichier vide refusé (F234). | |
| K3 | Fichiers joints au-dessus de la saisie, propres au canal, image avec sa miniature (F235). | |
| K4 | Pendant l'envoi : une barre par fichier, « Annuler » et un échec rendent texte et fichiers, saisie utilisable (F237). | |
| K5 | Retirer le dernier fichier d'un message sans texte est refusé (F238). | |
| K6 | Images reconnues par leur début ; orientation appliquée avant de retirer les métadonnées ; image illisible envoyée comme fichier ; GIF à miniature fixe (F239). | |
| K7 | Dimensions annoncées par le client, pour réserver la place seulement. | |
| K8 | Images d'un message en rangée ; miniature chargée près de la zone visible (F240). | |
| K9 | Visionneuse : clic à côté ferme ; ← et → doublent les flèches (F242). | |
| K10 | Téléchargement : « notes (1).pdf », progression puis « Téléchargé », réglage du dossier dans « Apparence » (F243). | |
| K11 | Fichier retiré par un nettoyage : disparaît sans marque ; message sans texte supprimé avec lui (F247). | |
| K12 | Jeton dans `welcome`, envoyé dans un en-tête ; fichier illisible et inconnu : même `404` (F230). | |
| K13 | Envoi non joint effacé après 10 minutes ou à la fin de la session ; 10 en attente au plus (F233). | |
| K14 | Entrée dans la banque : six premiers octets, nom sans extension, « ouvert » = non réservé aux admins ; un GIF retiré ne rentre que par un import (F249). | |
| K15 | « Les plus envoyés » : chaque envoi dans un canal ouvert compte (F250). | |
| K16 | Clic sur un GIF : message à part tout de suite, en réponse si la bande est affichée ; compte dans le quota du membre (F250). | |
| K17 | Gestion de la banque dans un onglet « GIF » du menu admin (F251). | |
| K18 | Banque désactivée : contenu gardé, un admin peut encore retirer (F252 ; voir X2). | |
| K19 | Vue du stockage : 20 plus gros fichiers, bouton « Actualiser » (F255). | |
| K20 | « Vider un canal » emporte les épinglés ; « plus de N jours » vaut pour tout le serveur (F256). | |
| K21 | Base sauvegardée avant de vider un canal ; fichiers jamais ; passe horaire sans sauvegarde (F257). | |
| K22 | Rétention au démarrage puis toutes les heures, aperçu quand elle raccourcit, suppression par le fichier (F258). | |
| K23 | Taille maximale de 1 Mo à 1 Go ; quota total = fichiers et banque, pas la base ; textes des refus (F259). | |
| K24 | Bandeau d'alerte sans bouton pour le fermer (F260). | |
| K25 | MCP et bot : trois outils ; confirmation habituelle du bot (F262). | |
| K26 | RS5 : boutons du partage réduits à leur icône (F263). | |
| K27 | RS6 : boutons de 46 × 32 px, « fermer » rouge (F264). | |
| K28 | Ordre des tâches : RS5 à RS7 à l'étape 54. | |

T74 et prototypes :

| N° | Choix | Revu |
| --- | --- | --- |
| A1 | T74 : textes lus par une personne hors des catalogues laissés en français (aides des outils, textes du bot et du MCP, plan de configuration, scripts). | |
| A2 | T74 : erreurs qui remontent à l'écran (`MediaError`, `ShareError`…, validation du protocole, `invalid_config`) laissées en français. | |
| A3 | T74 : données de test en français. | |
| A4 | T74 : `description` des `Cargo.toml` et fichiers d'exemple en français. | |
| A5 | T76 : une adresse bloquée reçoit `429`, même avec un bon jeton ; chaque jeton refusé compte. | |
| A6 | T76 : `Connection: close` après un refus ; connexion gardée 10 s après un succès. | |
| A7 | T76 : morceaux de 64 Kio ; 4 transferts par session, le 5ᵉ reçoit `503`. | |
| A8 | T76 : une requête HTTP/1.0 reçoit la réponse de `hyper` (`401`). | |

T77 — protocole 6 :

| N° | Choix | Revu |
| --- | --- | --- |
| P1 | Types `MaxFileSize` (1 Mo à 1 Go) et `QuotaBytes` (jamais 0). | |
| P2 | Pas de doublon dans `attachments` et `remove_attachments` ; message cité avec texte ou fichier. | |
| P3 | `edit_message.body` obligatoire, `null` compris. | |
| P4 | `apply_cleanup` refuse la cible `retention` à la lecture. | |
| P5 | `FileName` refuse aussi U+2028, U+2029 et les contrôles de sens d'écriture. | |
| P6 | Requêtes nouvelles dans un `enum` à part, `FileRequest`. | |
| P7 | Listes de `GifPage` et `StorageReport` non bornées par leur type. | |

T78 — transport et fichiers des messages :

| N° | Choix | Revu |
| --- | --- | --- |
| S1 | Jeton refusé = tentative ratée : une reconnexion peut être bloquée 60 s pour toute l'adresse. | |
| S2 | Octets en trop d'un `PUT` lus comme la requête suivante. | |
| S3 | Ordre des refus d'un `PUT` ; `404` pour la miniature d'un fichier qui n'en a pas ; `Range` ignoré. | |
| S4 | Transfert coupé sans réponse ; ce qui était reçu est effacé. | |
| S5 | 10 minutes depuis `begin_upload`, balayage toutes les 60 s. | |
| S6 | Message sans texte stocké avec un texte vide. | |
| S7 | `fsync` avant renommage ; au démarrage, fichier inconnu effacé, fichier absent journalisé. | |
| S8 | Ramassage en échec journalisé et repris plus tard. | |
| S9 | `files` toujours écrit dans le fichier de configuration ; `BlobStore` générique, disque concret dans le contexte. | |

T79 — préparation des images :

| N° | Choix | Revu |
| --- | --- | --- |
| I1 | Jusqu'à 256 Mio décodés pendant la préparation (au-dessus des 150 Mo du client) ; au-delà, refusée. | |
| I2 | Une image lisible qui ne peut pas être préparée est refusée, jamais envoyée brute. | |
| I3 | Réécriture : JPEG qualité 90, PNG, WebP sans perte ; profil de couleur perdu. | |
| I4 | Image opaque qui grossit : retentée en JPEG, nom en `.jpg`. | |
| I5 | WebP animé et APNG envoyés figés. | |
| I6 | Miniature PNG si transparence, sinon JPEG 80, puis 60 et 40 au-dessus de 256 Kio. | |
| I7 | GIF de plus de 32 767 px refusé. | |
| I8 | Taille jugée sur l'image préparée. | |
| I9 | Nom à l'envoi : celui d'origine, changé seulement pour être valide. | |
| I10 | Nom sûr à la réception : 200 octets, noms réservés de Windows, `file` par défaut, jusqu'à 9 999. | |
| I11 | Doublon : même chemin ou mêmes octets collés. | |
| I12 | Fichier ajouté en modifiant : refusé avec son texte. | |
| I13 | Textes nouveaux et tailles en unités de 1 024 ; préparation non annulée, fichiers joints sans plafond global. | |

T80 — quotas, stockage, nettoyage, rétention :

| N° | Choix | Revu |
| --- | --- | --- |
| Q1 | Plan périmé : pas de garde dans le protocole (option : compte attendu dans `apply_cleanup`). | |
| Q2 | Octets d'un plan = pièces jointes, pas ce que le disque rendra. | |
| Q3 | Quota juste atteint accepté, un octet de plus refusé. | |
| Q4 | Ce que comptent les quotas, envois en attente compris ; ordre des contrôles. | |
| Q5 | Quota de 2^63 − 1 octets au plus. | |
| Q6 | `apply_cleanup` avec `refuse` toujours refusé. | |
| Q7 | Sauvegarde seulement si un message part ; rien pour la passe horaire. | |
| Q8 | Rétention après la réponse, par pages de 1 000, une passe à la fois ; pas de garde contre une horloge qui saute. | |
| Q9 | `history_reset` dès deux messages ; diffusion en échec journalisée. | |
| Q10 | Alerte renvoyée à chaque changement, journal au franchissement, arrondi vers le bas. | |
| Q11 | Place du disque non lue hors Unix. | |
| Q12 | Champs du fichier toujours écrits, en Mio ; canaux triés par poids. | |

T81 — envoyer et télécharger :

| N° | Choix | Revu |
| --- | --- | --- |
| E1 | 4 transferts à la fois par serveur ; `begin_upload` quand le fichier a sa place. | |
| E2 | Dossier par défaut `<dossier personnel>/Downloads` ; dossier absent refusé. | |
| E3 | Téléchargement écrit sous son nom final ; un fichier incomplet peut rester si le client est quitté. | |
| E4 | Délais : 15 s pour se connecter, 60 s sans progression. | |
| E5 | Envoi bloqué pendant une préparation ; « Annuler » disparaît une fois le message en route ; fichiers rendus en tête. | |
| E6 | Fichier changé depuis qu'il a été joint : l'envoi échoue. | |
| E7 | Refus HTTP sans texte : « refusé par le serveur (413) ». | |
| E8 | « Joindre » caché hors ligne et pendant une modification. | |
| E9 | Cible d'une réponse non rendue si l'on a changé de canal. | |

T82 — banque de GIF (serveur) :

| N° | Choix | Revu |
| --- | --- | --- |
| G1 | Entrée seulement si annoncé image `gif` et signature `GIF87a`/`GIF89a`. | |
| G2 | Nom sans la dernière extension, « GIF » en secours. | |
| G3 | Compte d'envois : un par message et par GIF ; import à 0 ; réimport garde l'identifiant et le compte. | |
| G4 | Recherche triée comme les plus envoyés, toute la banque parcourue. | |
| G5 | Pagination par position, curseur non chiffré. | |
| G6 | `send_gif` sans taille maximale ni limite d'envois en attente. | |
| G7 | Ordre des refus d'un import. | |
| G8 | `gif_library_changed` diffusé même sans changement ; lire la banque ne demande aucun droit. | |
| G9 | Migration `0011` qui vide les envois en attente. | |

T83 — miniatures, cartes, visionneuse :

| N° | Choix | Revu |
| --- | --- | --- |
| V1 | GIF animé après 180 ms de survol, aucun pendant la visionneuse. | |
| V2 | GIF de plus de 512 × 512 figé dans le fil (restriction de F241). | |
| V3 | Plafonds de la visionneuse : 32 Mo, 8 192 px, 64 Mo décodés. | |
| V4 | 8 Mo de miniatures gardées au-delà de celles affichées. | |
| V5 | « Enregistrer sous » remplace le fichier existant, par fichier temporaire puis renommage. | |
| V6 | Téléchargement fini avant l'annulation : « Téléchargé ». | |
| V7 | Pas de bouclage dans la visionneuse. | |
| V8 | Visionneuse à 166–168 Mo en absolu (critères tranchés jugés sur la croissance). | |
| V9 | Après T88 : une annulation pendant le renommage final d'« Enregistrer sous » peut laisser le fichier remplacé sans que le client le dise (non reproduit, laissé en l'état). | |

T84 — onglet GIF et gestion de la banque :

| N° | Choix | Revu |
| --- | --- | --- |
| H1 | Envoi : sélecteur fermé et bande « Réponse à » consommée après l'accord du serveur. | |
| H2 | Recherche dans le champ du sélecteur, deux caractères au moins ; « Réessayer » repart de la première page. | |
| H3 | Onglet admin : « Retirer » sans confirmation, pas de recherche, pas d'animation, pas d'annulation d'import. | |
| H4 | Banque désactivée : l'onglet admin ne montre que l'état et l'interrupteur. | |
| H5 | Import : nom par défaut, GIF impossible à préparer non envoyé, fichier non image laissé au serveur. | |
| H6 | Miniatures : 24 avec la page, puis celles des GIF dessinés. | |
| H7 | Hors ligne : l'onglet reste sur « chargement ». | |

T85 — stockage, rétention, quotas, alerte (client) :

| N° | Choix | Revu |
| --- | --- | --- |
| C1 | Aperçu de plus de 30 s ou rendu faux : recalculé ; retenue de 1 s si le compte a changé. | |
| C2 | Suppression envoyée : plus d'annulation, résultat dans le bandeau. | |
| C3 | Saisie des tailles : unités françaises ou anglaises, multiples de 1 024, vide = aucun quota. | |
| C4 | Rétention : choix sous la ligne du canal ; durée allongée sans aperçu. | |
| C5 | Lien du bandeau qui ouvre le menu admin du serveur affiché. | |
| C6 | Texte « Les messages avec du texte restent ». | |

T86 — bot et MCP :

| N° | Choix | Revu |
| --- | --- | --- |
| B1 | Fichier nommé à la confirmation seulement s'il est parmi les 20 plus gros. | |
| B2 | Noms cités entre « », caractères invisibles retirés. | |
| B3 | Nettoyages de fichiers recomptés à la confirmation (compte changé : nouveau code). | |
| B4 | Pas de code pour un plan de configuration vide. | |
| B5 | Date future affichée « aujourd'hui ». | |
| B6 | Identifiants : `null` lu comme absent ; négatif, décimal, texte ou zéro refusés. | |

T87 — retours RS5 à RS7 :

| N° | Choix | Revu |
| --- | --- | --- |
| W1 | F264 : boutons de 32 px de haut, collés en haut à droite, rangée de 60 px. | |
| W2 | F264 : dessins d'environ 10 px ; rouge `#C42B1C`. | |
| W3 | F263 : libellés tant qu'il reste 160 px au titre ; icônes `maximize`, `minimize`, `external-link`. | |
| W4 | F265 : fenêtre du plein écran ouverte cachée puis activée (Windows), fond noir, étapes journalisées. | |
| W5 | Règle « texte ou icône » dans `client-core`. | |

T89 — seuil d'alerte, quota de l'environnement (en premier : X6) :

| N° | Choix | Revu |
| --- | --- | --- |
| N1 | Seuil : entier de 1 à 100 %, 80 par défaut, envoyé avec `set_storage_limits` ; un changement pendant une alerte la rediffuse. | |
| N2 | Variable `DISVOICE_TOTAL_QUOTA_MB`, en Mio, et option `--total-quota-mb` ; vide = absente ; invalide = le serveur ne démarre pas. | |
| N3 | Variable retirée : le quota garde la valeur écrite au démarrage et redevient réglable. | |
| N4 | Quota verrouillé : même valeur acceptée avec d'autres limites, toute autre refusée (`total_quota_locked`) ; fichier et `apply_config` refusés en entier ; fichier modifié pendant l'arrêt appliqué, puis la variable l'emporte. | |
| N5 | R5 : aucun réglage ajouté, « toujours » + « toujours » vaut « aucun nettoyage automatique ». | |
| N6 | Message du verrou dans `invalid_config` en français. | |
| N7 | MCP : `read_storage` ne dit ni le seuil ni le verrou (lus par `read_config` et par le refus). | |

T90 — dossier de dépôt de GIF (en premier : X7) :

| N° | Choix | Revu |
| --- | --- | --- |
| D1 | Choix de R9 appliqués : signature `GIF87a`/`GIF89a`, taille maximale d'un fichier, un contenu une fois, fichier invalide ignoré, quota total seul, balayage de 30 s, liens symboliques non suivis. | |
| D2 | Un fichier n'entre qu'au balayage suivant, s'il n'a pas changé (environ 30 s d'attente). | |
| D3 | Fichiers cachés (`.DS_Store`…) ignorés sans journal. | |
| D4 | Fichier invalide : une ligne de journal par version du fichier, de nouveau après un redémarrage ; fichier trop gros réexaminé si la taille maximale change. | |
| D5 | Erreur du serveur (base, disque plein) : retentée au balayage suivant, une ligne à chaque fois. | |
| D6 | Ligne de synthèse toutes les 30 s tant que des fichiers attendent ; banque désactivée : tous les fichiers comptés, rien n'est lu. | |
| D7 | Quota : fichier et miniature comptés pour chaque GIF, même miniature partagée. | |
| D8 | GIF d'un sous-dossier envoyé sous le nom de son fichier (`chat.gif`) ; nom dans la banque coupé à 64 caractères. | |
| D9 | Mémoire des imports par contenu ; après un redémarrage, chaque fichier relu une fois pour son hash. | |
| D10 | Arrêt du serveur : balayage arrêté entre deux fichiers, copie en cours terminée (durée non mesurée). | |
| D11 | Pas de migration : la table `gifs` garde déjà les GIF retirés. | |
| D12 | API du serveur : `ServerOptions.gif_drop_interval` et `RunningServer::gif_drop_sweeps()`, pour les tests. | |

T91 — bandeau, seuil, quota verrouillé, débordements (client) :

| N° | Choix | Revu |
| --- | --- | --- |
| L1 | Alerte disparue puis revenue dans les 7 jours, au même seuil : bandeau masqué. | |
| L2 | Seuil changé puis remis à sa valeur de la fermeture dans les 7 jours : bandeau masqué. | |
| L3 | Horloge reculée avant la fermeture : bandeau réaffiché ; au bout de 7 jours, il revient au prochain rafraîchissement. | |
| L4 | Fermetures gardées par adresse de serveur : deux serveurs à la même adresse la partagent, un changement d'adresse la perd. | |
| L5 | Saisie du seuil : « 80 » ou « 80 % », champ vide refusé. | |
| L6 | R5 : pas de contrôle à part, aide affichée en permanence dans l'éditeur de rétention. | |
| L7 | Quota verrouillé : mention sous la valeur, hors de l'ordre de Tab. | |
| L8 | Débordements laissés au retour à la ligne de GPUI (texte de 160 px au moins) ; nom d'un canal 80 px au moins, catégorie 80 px au plus avec ellipse. | |
| L9 | Confirmations de suppression et d'expulsion passées par le même cadre (hors R7). | |

T92 — bouton « + », visionneuse, dossier, GIF animés (client) :

| N° | Choix | Revu |
| --- | --- | --- |
| M1 | R8 : GIF animés par défaut sans mesure de mémoire ; mesure par T93, avec ses replis. | |
| M2 | « + » à gauche de l'émoticône, pas de bouton GIF à part ; absent (et non grisé) sans droit de fichiers. | |
| M3 | Barre de la visionneuse sous la rangée du haut (60 px), sur toute la largeur. | |
| M4 | Flèche « Afficher dans le dossier » seulement pour un fichier téléchargé depuis le lancement du client ; icône `arrow-up-right`. | |
| M5 | Repli sous macOS : dossier montré sélectionné dans son parent (`open -R`), pas ouvert. | |
| M6 | Linux : dossier ouvert sans sélection ; Windows : code de retour de l'Explorateur ignoré, repli si l'Explorateur ne démarre pas ou si le chemin contient un guillemet. | |
| M7 | Fichier et dossier disparus : rien, une ligne de journal, pas de bandeau. | |
| M8 | `open` et `xdg-open` trouvés par le `PATH` du client. | |
| M9 | GIF du fil arrêtés sous la visionneuse, l'onglet GIF et hors ligne ; retéléchargés après la visionneuse. | |
| M10 | Valeur inconnue du réglage dans `interface.json` lue comme « activé ». | |

T95 — curseur clignotant, Tab qui présélectionne (en premier : X8) :

| N° | Choix | Revu |
| --- | --- | --- |
| U1 | 500 ms allumé, 500 ms éteint ; plein une phase après une frappe ; ne s'arrête pas de lui-même. | |
| U2 | Pas de curseur ni de minuterie pendant une sélection. | |
| U3 | Sous le sélecteur de source de partage, la saisie du chat garde le focus et son curseur clignote. | |
| U4 | Tab qui ne change pas de champ : rien de sélectionné. | |
| U5 | Champ masqué (mot de passe) atteint par Tab : tout sélectionné. | |

T94 — recette :

| N° | Choix | Revu |
| --- | --- | --- |
| Y1 | `README.md` montre l'image `smbpunt/disvoice-server:0.6.0-beta.3`, qui n'existera qu'au tag `v0.6.0-beta.3`. | |

T96 à T98 — retours du 18/12/2026 :

| N° | Choix | Revu |
| --- | --- | --- |
| Z1 | **Le serveur du 18/12 tournait-il sous Docker ?** (T96) La cause corrigée de B1 ne joue que sans dossier temporaire, donc sous Docker ; sur un binaire macOS natif, B1 aurait une autre cause, non trouvée. | |
| Z2 | SQLite garde ses temporaires en mémoire (`temp_store = MEMORY`), plutôt qu'un dossier temporaire dans les données ; mémoire sur une grosse base non mesurée. | |
| Z3 | `README.md` garde l'image `0.6.0-beta.3` tant qu'il n'y a pas de tag `beta.4`. | |
| Z4 | Visionneuse : une petite image n'est jamais agrandie. | |
| Z5 | Visionneuse : la colonne des flèches est gardée de chaque côté, même sans flèche. | |
| Z6 | Visionneuse : image centrée dans toute la fenêtre, autant de place dessous que la barre en prend dessus. | |
| Z7 | Visionneuse : fenêtre plus petite que les marges, rien n'est dessiné. | |
| Z8 | GIF déposés : décodés jusqu'à 8 192 px par côté et 32 Mio de pixels ; au-delà, carré gris. | |
| Z9 | GIF déposés : règles de miniature du client recopiées dans le serveur. | |
| Z10 | GIF déposés : le repli sur le carré gris est une ligne `warn` à l'import. | |
