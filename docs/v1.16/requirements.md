# Disvoice V1.16 — Exigences numérotées

Écrites le 31/12/2026 à partir de [spec.md](spec.md), qui fait foi, après comparaison au code (le § cité entre parenthèses). Choix techniques et cas tranchés (X) : [decisions.md](decisions.md). Tâches : [PLAN.md](../PLAN.md). Les textes entre guillemets sont les textes français ; l'anglais est dans les catalogues (F187).

F598 (on n'agit pas sur plus haut que soi), F602 (ce qu'apprend un visiteur), F605 (droits d'un canal), F607 (effet immédiat) et F608 (lire depuis l'accès) sont **exigées avec leurs tests**.

« Un visiteur » désigne ci-dessous toute personne sans le droit « Voir les membres et leur écrire », quel que soit son rôle.

## Exigences modifiées

- **F33, F34 (modifiées)** — Modifier son message demande « Écrire » ; supprimer le sien demande seulement de le lire. Supprimer celui d'un autre : « Modérer les messages ».
- **F40, F575, F579 (modifiées)** — La page d'administration s'ouvre à qui a un droit qui y sert, et se limite à ses onglets (F601).
- **F41, F585 (modifiées)** — Expulser, bannir, lever un bannissement : « Gérer les membres ». Le menu Membre ou Admin devient des pastilles (F616).
- **F54, F55, F56 (modifiées)** — « Depuis l'arrivée » compte à partir de l'accès au canal en lecture (F608), et non plus de la première connexion au serveur. Même en historique complet, ce qui précède l'accès ne compte jamais comme non lu.
- **F73, F74 (remplacées)** — « Réservé aux admins » disparaît ; « Voir et rejoindre » le remplace (F604). Qui ne voit pas un canal n'en apprend rien, comme aujourd'hui.
- **F76, F87 à F90, F262, F475 (modifiées)** — Fichier, MCP et bot : rôles, listes et réglages hérités (F618). Le débit par défaut du serveur devient un réglage de « Tous les canaux ».
- **F108, F109, F111, F477 (modifiées)** — Couper un micro, sortir du vocal, éteindre une webcam : « Modérer le vocal ». La coupure vaut toujours dans tous les canaux.
- **F110 (modifiée)** — Déplacer quelqu'un dans un vocal qu'il ne voit pas lui ouvre ce vocal, sans son chat, le temps du passage. Il y parle toujours, sauf micro coupé par un modérateur ; il partage, allume sa webcam ou lance selon ses rôles (D80).
- **F114 (modifiée)** — `@tous` suit la liste « Mentionner tout le monde » du canal.
- **F119, F236, F469, F541 (modifiées)** — « Tout le monde / admins / personne » devient une liste de rôles (F604). « Personne » n'existe plus.
- **F124, F460 (modifiées)** — Arrêter le partage d'un autre et voir qui regarde : « Modérer le vocal ». Le partageur voit toujours qui le regarde.
- **F199, F258 (modifiées)** — Mise en forme et durées de garde se règlent aussi pour une catégorie et pour le serveur (F611, F614).
- **F210, F217, F395 (modifiées)** — Retirer une réaction pour tous, épingler, retirer l'aperçu d'un autre : « Modérer les messages ».
- **F249 (modifiée)** — Un GIF entre dans la banque s'il est envoyé dans un canal au moins aussi ouvert que « Tous les canaux », ou ouvert à « Tout le monde » (X205).
- **F250 (modifiée)** — Parcourir la banque demande de pouvoir envoyer un fichier quelque part, ou « Gérer les GIF ».
- **F251 (modifiée)** — Importer, renommer, supprimer un GIF : « Gérer les GIF ». Activer ou couper la banque : admins.
- **F283, F296, F302, F312 (modifiées)** — Changer un pseudo, retirer une photo, une accroche ou un lien : « Gérer les membres ».
- **F310 (modifiée)** — La fiche montre les rôles en pastilles, sans les changer ; « Promouvoir » et « Rétrograder » disparaissent. Ses commandes suivent mes droits et F598.
- **F316, F330 (modifiées)** — Un admin n'y retire plus l'aperçu du message d'un autre (X208). Il écrit toujours à qui refuse les messages privés (F339).
- **F321, F375, F378 (modifiées)** — « + », « Amis en ligne » et « Envoyer un message privé » sont absents sans « Voir les membres et leur écrire ».
- **F429 (modifiée)** — Parole prioritaire : « Modérer le vocal » et « Parler ». Son atténuation reste aux admins.
- **F522, F536, F562 (modifiées)** — « Contrôler celle des autres » s'ajoute à la règle de F522 (F606). Vider la file et tout arrêter : « Modérer le vocal ».
- **F543 (modifiée)** — La file est vue de ceux qui sont dans le vocal, et de qui le voit avec « Modérer le vocal ».
- **F580, F581, F583 (modifiées)** — « Tous les canaux » et chaque catégorie ont un engrenage. Un déplacement peut demander confirmation (F609) ou être refusé (F599).
- **F584 (modifiée)** — Liste ouverte à « Gérer les membres » ou « Donner des rôles », limitée aux personnes que l'appelant peut voir (F602) ; les bannis, tous montrés, seulement avec « Gérer les membres » ; avec le filtre « Visiteurs » (F616).

## Les rôles (§ 2)

- **F592** — **Un rôle** a un nom, une couleur et un parent, et a tous les droits de son parent. Nom : 1 à 32 caractères, unique sans tenir compte de la casse. Couleur : l'une des neuf de la palette. Parent : un rôle qui n'est ni lui-même, ni un de ses descendants, ni Admin, ni Visiteur. 50 rôles au plus. À l'écran : « A aussi les droits de : Membre ». *Test* : cycle direct et par détour, deux changements de parent simultanés, 51e rôle.
- **F593** — **Trois rôles d'office** : Admin, Visiteur, Tout le monde. Ils se renomment et changent de couleur, mais ne se suppriment pas et n'ont pas de parent à choisir. Admin peut tout. Visiteur n'a aucun droit propre et n'est coché nulle part. Est visiteur qui n'a aucun autre rôle donné à la main ; cela se calcule, sans jamais se donner ni se retirer.
- **F594** — **Donner et retirer** : par un admin, ou avec le droit « Donner des rôles » ; plusieurs rôles par membre, connecté ou non. Sans être admin, sont refusés : Admin ; un rôle qui a, par lui-même ou par ses parents, un droit sur le serveur que je n'ai pas ; tout changement sur un admin ou sur moi ; retirer un rôle à qui a aussi « Donner des rôles ». Le dernier admin ne perd pas son rôle. Un changement vaut tout de suite. *Test* : membre absent, Invisible ; premier rôle reçu, dernier rôle perdu ; non-admin × chaque refus ; rôle qui gagne un droit pendant qu'on le donne.
- **F595** — **Ordre** : par glisser ou avec les flèches. Admin reste en haut, Visiteur puis Tout le monde en bas. Un nouveau rôle se place juste au-dessus de son parent, ou de Visiteur si le parent est Tout le monde. Changer de parent ne déplace rien. L'ordre ne donne aucun droit.
- **F596** — **Supprimer un rôle** : corbeille (F569). Ses enfants passent à son parent, il quitte toutes les listes, ses porteurs le perdent. Si des membres perdent la vue d'un canal, une fenêtre dit d'abord combien perdent le rôle et quels canaux se ferment, avec les rôles avant et après. *Test* : rôle avec enfants, seul rôle d'une liste, dernier rôle d'un membre.
- **F597** — **Serveur neuf** : les trois rôles d'office et Membre, qui a « Voir les membres et leur écrire ». « Tous les canaux » : les valeurs « Au départ » du § 4 de la spec. « accueil » : « Voir et rejoindre » et « Écrire » à Tout le monde. Un nouveau venu arrive visiteur. *Test* : ce que voit et peut un nouveau venu, action par action.

## Droits sur le serveur (§ 3)

- **F598** — **Sept droits**, cochés sur un rôle, ajoutés entre rôles et parents : gérer les canaux, modérer les messages, modérer le vocal, gérer les membres, donner des rôles (F594), gérer les GIF, voir les membres et leur écrire. Le reste est aux admins. **On n'agit pas sur plus haut que soi** : sans être admin, tout geste qui vise un admin est refusé (sa voix, sa place, sa vidéo, son message, son aperçu, son profil, sa présence), et les gestes de « Gérer les membres » le sont aussi contre qui a ce droit. La cible est jugée absente comme présente. Arrêter ou contrôler une lecture ne vise personne (X203). *Test* : table complète geste × rang de la cible ; admin Invisible ou absent, même réponse ; rang changé pendant le geste.
- **F599** — **Gérer les canaux** : créer, renommer, ranger, supprimer, parmi ce que je vois. Sont refusés, avec la raison : un déplacement ou une suppression de catégorie qui ouvre un canal à plus de monde ; supprimer une catégorie qui contient un canal que je ne vois pas ; créer là où je ne verrais pas le canal. Mon accord n'y change rien. Les réglages et « Qui peut ? » restent aux admins. *Test* : place calculée parmi les seuls canaux visibles ; non-admin qui envoie l'accord de F609, refusé.
- **F600** — **Modérer** ne vaut que dans les canaux que je vois, départ et arrivée compris pour un déplacement. Une personne dans un vocal que je ne vois pas répond comme quelqu'un hors du vocal. Les conversations privées n'en font jamais partie. Couper le micro de quelqu'un hors du vocal reste aux admins.
- **F601** — **La page pour un non-admin** : « Administration » apparaît avec « Gérer les canaux », « Gérer les membres », « Donner des rôles » ou « Gérer les GIF », et ouvre sur le premier de ses onglets. « Canaux » n'a pas d'engrenage ; dans « Membres », les rôles se lisent seulement sans « Donner des rôles », les autres commandes demandent « Gérer les membres », et une ligne sur laquelle je ne peux rien n'a pas d'icône. Onglet perdu : le premier restant s'ouvre et le bandeau le dit ; plus aucun : la page se ferme. *Test* : chaque droit seul ; droit perdu pendant une saisie.

## Le visiteur (§ 2)

- **F602** — **Ce qu'il apprend des membres** : lui-même ; les admins et ceux qui peuvent modérer les messages, modérer le vocal ou gérer les membres, avec leur statut et leur fiche ; le nom et la photo des auteurs qu'il lit, des personnes d'un vocal qu'il voit et des participants de ses conversations ; le nom de ceux qu'un canal lisible cite (X218) ; le rôle affiché des auteurs, pour leur couleur. Rien d'autre ne lui est envoyé : liste, fiche, statut, arrivée, départ, changement de pseudo ou de photo, autres rôles, nombre de membres. Recherche de membres et fiche des autres sont refusées, avec la même réponse pour un inconnu. Dans un vocal, les autres lui apparaissent sans leur statut réel. Une mention d'une personne qu'il ne connaît pas reste du texte. *Test* : tout ce qui est reçu par un visiteur, sur un scénario complet, ne nomme personne d'autre ; un Invisible et un absent donnent les mêmes messages ; droit gagné et perdu à chaud ; modérateur nommé et retiré ; session coupée net.
- **F603** — **Ses messages privés** : il reçoit et lit ses conversations, sans y écrire, réagir, modifier, épingler, envoyer un fichier, ni en ouvrir ou en gérer une. La saisie est remplacée par « Vous ne pouvez pas écrire en privé sur ce serveur. ». Il peut supprimer ses messages, retirer ses réactions, quitter, masquer et bloquer. Un admin peut lui écrire. *Test* : à deux et en groupe ; droit perdu, puis retrouvé.

## « Qui peut ? » dans un canal (§ 4)

- **F604** — **Dix actions**, chacune avec une liste de rôles : cinq pour tous les canaux, cinq pour les vocaux. Cocher un rôle vaut pour ses descendants, affichés cochés et grisés ; la ligne dit « Membre +2 ». Liste vide : « Admin seulement ». Visiteur n'est pas proposé. L'interrupteur du serveur (F542) coupe la musique et les vidéos, admins compris. *Test* : table rôle × action × canal.
- **F605** — **Il faut voir un canal pour y agir**, sauf le passage de F110, qui donne aussi « Parler ». « Écrire » couvre l'envoi, la réponse, la modification, et est nécessaire pour un fichier, un GIF, `@tous` et une commande `!`. « Réagir » est à part. Sans « Parler », on écoute : la voix n'est pas relayée, le micro est grisé avec la raison, et les autres voient qu'on écoute seulement. *Test* : chaque chemin d'écriture ; aucune trame relayée sans « Parler ».
- **F606** — **Contrôler celle des autres** donne, dans le vocal où l'on est, les commandes de lecture de F522 et l'ordre de la file. Le demandeur garde la sienne ; tous ceux du canal la contrôlent s'il est parti. *Test* : liste à Membre ([#22](https://github.com/smbpunt/disvoice/issues/22)).
- **F607** — **Effet immédiat**, quelle qu'en soit la cause (rôle, parent, liste, catégorie, suppression, fichier). Perdre « Voir » : sorti du vocal, canal retiré. « Parler » : voix coupée. « Partager » ou « Webcam » : arrêtés. « Lancer » ou « Voir » : mes éléments quittent la file, lecture en cours comprise. « Écrire » ou « Envoyer des fichiers » : envoi en cours coupé. « Modérer le vocal » : parole prioritaire et liste des spectateurs retirées. Si le canal affiché se ferme, le premier visible s'ouvre et le bandeau le dit. *Test* : chaque droit perdu par chaque cause ; rien n'est accepté ni diffusé après la perte, même en envoyant au même moment.
- **F608** — **Lire depuis l'accès.** Le serveur retient depuis quand chacun peut lire chaque canal, absents compris. En « Depuis l'arrivée », rien d'antérieur n'est lisible : pages, recherche, épinglés, citations, fichiers, aperçus. Accès perdu puis retrouvé : on repart du retour. Changer de rôle sans perdre l'accès ne change rien. Un historique complet se lit en entier. *Test* : chaque cause d'accès gagné ou perdu, membre absent compris ; passage de complet à « Depuis l'arrivée ».
- **F609** — **Demander d'abord.** Une fenêtre liste les canaux qui deviennent visibles par plus de rôles, avec « Aujourd'hui » et « Ensuite », avant : un déplacement, une sortie ou une suppression de catégorie, « Voir et rejoindre » d'une catégorie ou du serveur, un changement de parent, une valeur rendue à la catégorie ou au serveur. Choisir les rôles d'un seul canal ne demande rien. Le serveur refuse le changement sans cet accord ; si l'état a changé entre-temps, la fenêtre se met à jour et redemande. *Test* : chaque cas ; canal qui a sa propre liste ; deux admins en même temps.
- **F610** — **Voir comme** : un œil sur chaque rôle, membre et canal, pour les admins. La page dit, pour un canal et un rôle ou un membre, chaque action, oui ou non et pourquoi : « grâce à Raid, réglé dans la catégorie Guilde », « il faut Modérateur, réglé pour tout le serveur ». La raison vient du calcul qui décide. Rien n'est changé ni annoncé. *Test* : pour chaque ligne, la réponse est celle que donne une vraie demande.

## Réglages du serveur et d'une catégorie (§ 5)

- **F611** — **Trois niveaux** : serveur, catégorie, canal, réglage par réglage ; le plus précis l'emporte. Une catégorie et un nouveau canal suivent tout. Un canal sans catégorie suit le serveur. Valent pour les dix listes, l'historique, la mise en forme, les fichiers gardés, les messages gardés et le débit. Une catégorie a aussi les réglages vocaux, même sans vocal. *Test* : chaque réglage à chaque niveau ; liste propre vide, qui n'est pas « suit ».
- **F612** — **Le panneau** a deux volets, « Qui peut ? » et « Autres réglages », avec le nombre de valeurs propres. Valeur suivie : grise, avec son origine. Valeur propre : blanche, avec une flèche qui la rend. Premier choix : « Comme la catégorie (…) » ou « Comme le serveur (…) ». « Tout reprendre de la catégorie » ou « du serveur » rend tout. Un point marque l'engrenage qui a des valeurs propres. Sur une catégorie ou le serveur : « Sauf Salon vocal », « Sauf 3 canaux ». *Test* : largeurs de F576.
- **F613** — **Changer de place** : ce que le canal suivait prend les valeurs du nouvel endroit, ses valeurs propres restent. Même règle pour une sortie ou une catégorie supprimée.
- **F614** — **Garde plus courte** : la confirmation de F258 additionne ce qui part dans tous les canaux qui suivent la catégorie ou le serveur. Elle vaut aussi quand un déplacement, une sortie, une suppression de catégorie ou une valeur rendue raccourcit la garde. *Test* : canal à durée propre exclu du total.

## La page et les pseudos (§ 2 et 6)

- **F615** — **Onglet « Rôles »**, entre « Canaux » et « Membres », pour les admins : création sur une ligne (nom, couleur, parent), liste dans l'ordre choisi avec poignée, crayon, œil, corbeille, et « A aussi les droits de : … ». À droite : couleur, parent, droits (ceux du parent grisés, « vient de Membre ») et porteurs. *Test* : Échap, clavier, rôle supprimé par un autre pendant ses réglages.
- **F616** — **Onglet « Membres »** : les rôles sont des pastilles ; la croix retire en un clic, « + » en ajoute un. Croix et choix du « + » se limitent à ce que F594 permet. Rien à changer sur ma ligne. Un filtre « Tous » ou « Visiteurs », avec leur nombre, connectés et absents. Il se combine avec la recherche et masque les bannis. *Test* : visiteur absent, nombre juste après un rôle donné.
- **F617** — **Couleur des pseudos** : celle du rôle le plus haut, dans le chat et la liste des membres, auteurs absents compris. Un rôle donné, retiré, recoloré ou déplacé se voit sans recharger. Lisible sur tous les thèmes, importés compris.

## Configuration (§ 7)

- **F618** — Le fichier décrit les rôles, « Tous les canaux », et les seules valeurs propres des catégories et des canaux ; une clé absente suit ce qui est au-dessus. Il ne dit pas qui a quel rôle, sauf les admins (X213). Refusés en entier, avec la ligne : rôle inconnu ou en double, cycle, rôle d'office manquant, Admin ou Visiteur dans une liste. Supprimer un rôle suit F89. Le plan montré au MCP et au bot liste les canaux qui deviennent visibles par plus de rôles. *Test* : aller-retour fichier et client pour chaque réglage ; rôle renommé dans le client.

## Exigences non fonctionnelles

Celles de la V1.15 ne changent pas. S'ajoutent :

| Exigence | Cible V1.16 |
| --- | --- |
| Reconstruire tous les droits : 50 rôles, 200 canaux, 1 000 identités | moins de 10 ms |
| Dates d'accès, « Voir et rejoindre » du serveur changé : 1 000 identités, 100 canaux | moins de 500 ms, base sur disque |
| État reçu à la connexion : 100 canaux, 50 connectés, noms les plus longs, emoji compris | sous 128 Kio (D83) |
| Réglages d'une portée avec 50 rôles | sous 32 Kio |
| Coût de « Parler » par paquet audio | aucun calcul de droit |
| Contraste d'un pseudo sur son fond | 4,5 au moins |
