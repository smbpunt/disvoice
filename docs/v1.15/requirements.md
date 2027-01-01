# Disvoice V1.15 — Exigences numérotées

Écrites le 30/12/2026 à partir de [spec.md](spec.md) et [server-header.md](server-header.md), qui font foi, après comparaison au code (le § cité entre parenthèses). Choix techniques et choix acceptés : [decisions.md](decisions.md). Tâches : [PLAN.md](../PLAN.md). Les textes entre guillemets sont les textes français ; l'anglais est dans les catalogues (F187).

F569 (rien ne se supprime sans second clic), F586 (un Invisible ne se trahit pas) et F591 (voix) sont **exigées avec leurs tests**.

## Exigences modifiées

- **F40, F41, F65 (modifiées)** — L'administration est une page plein écran (F575), et non plus une fenêtre. On bannit aussi un membre hors ligne, et on lève un bannissement depuis l'onglet « Membres » (F585).
- **F68 (modifiée)** — La page d'administration n'est plus une popup : aucun clic ne la ferme.
- **F165 (modifiée)** — « ← Accueil » disparaît du panneau des canaux et de l'écran d'un serveur hors ligne ; la maison de F589 le remplace.
- **F166 (modifiée)** — La barre d'appel n'est pas non plus sur la page d'administration, qui a son propre bloc vocal (F577).
- **F176 (modifiée)** — Un dossier se renomme par le crayon à droite de son nom ; « Renommer » quitte son menu. « Supprimer le dossier » y devient « Supprimer ? » (F570). Ses serveurs restent. Un dossier neuf s'ouvre toujours en renommage.
- **F180 (modifiée)** — Le panneau des salons commence par l'en-tête du serveur (F590).
- **F251 (modifiée)** — L'onglet « GIF » suit F588. Retirer un GIF demande le second clic.
- **F258 (modifiée)** — Plus de bouton « Appliquer » : une durée choisie s'applique tout de suite, sauf une durée plus courte, qui montre d'abord ce qu'elle effacerait et demande une confirmation.
- **F283, F310 (modifiées)** — Dans la fiche, le pseudo se change par un crayon, la photo, l'accroche et chaque lien se retirent par une corbeille, et « Expulser » demande le second clic. Bannir y garde son étape.
- **F286 (modifiée)** — Un admin peut expulser un Invisible tant qu'il est en vocal, donc visible. Hors vocal, il ne le peut toujours pas.
- **F302 (et son extension de la V1.8), F362, F377 (modifiées)** — « Retirer la photo ? » n'ouvre plus de boîte : la corbeille suit F569, pour ma photo, celle d'un membre et celle du serveur.
- **F379 (modifiée)** — Le crayon d'un groupe ouvre un champ sur place, et non plus une fenêtre. Vide, le groupe n'a pas de nom.
- **F380 (modifiée)** — « Retirer du groupe » n'ouvre plus de boîte : l'entrée du menu devient « Retirer ? » (F570).
- **F394, F395 (modifiées)** — L'aperçu d'un lien se retire depuis le menu du message, « Retirer l'aperçu », qui devient « Retirer ? ». La croix sur la carte disparaît. Droits, effet et annonce ne changent pas.
- **F504, F506 (modifiées)** — Un thème importé et le thème du serveur se retirent par la corbeille, sans la question d'avant.
- **F562 (modifiée)** — « Vider la file » et « Tout arrêter » suivent F570, sans la question d'avant. « Retirer mes demandes » ne change pas : un bouton avec son texte, en un clic.

## Les gestes communs (§ 2 et 6)

- **F568** — **Crayon.** À droite du nom. Un clic change le nom en champ, sur place, texte sélectionné, sans que la ligne change de hauteur. Entrée ou un clic ailleurs enregistre, Échap annule. Un nom inchangé n'envoie rien. Refusé à Entrée ou par le serveur, le champ reste ouvert avec la raison dessous ; un clic ailleurs annule alors, comme il annule un nom invalide. Le clic qui enregistre fait aussi ce qu'il vise, sauf hors d'une fiche (F587). Un seul champ ouvert à la fois. Si la ligne disparaît, le champ se ferme et le bandeau le dit ; si un autre change le nom, ma saisie reste. « Déjà pris » n'existe que pour un pseudo. *Test* : clic dans le vide, sur une autre commande, sur un autre onglet ; refus arrivé après l'ouverture d'un autre champ ; ligne disparue.
- **F569** — **Corbeille.** Premier clic : coche rouge, avec « Supprimer ? » à sa gauche. Second clic au même endroit : supprimé. Elle redevient normale après 4 secondes, avec Échap ou au clic ailleurs ; un clic hors d'un menu ou d'une fiche les ferme comme aujourd'hui, et plus rien n'attend. Un second clic avant 500 ms ne compte pas et la laisse en attente. Une seule en attente dans toute l'application. Le survol dit ce qui sera perdu. Si l'élément disparaît, plus rien n'attend ; déjà supprimé par un autre, ce n'est pas une erreur. *Test* : 499 et 500 ms, 4 s, autre cible, liste réordonnée entre les deux clics, Entrée maintenue.
- **F570** — **Même règle sans corbeille.** Dans un menu, l'entrée change de texte et le menu reste ouvert. Un bouton nommé devient « Vider ? », « Tout arrêter ? », « Rendre public ? ». « Expulser » est une icône, suivie de « Expulser ? ». *Test* : menu ouvert après le premier clic, fermé après le second.
- **F571** — **Croix.** Retire en un clic, sans confirmation, ce qu'on peut refaire aussitôt : fichier pas encore envoyé, fichier retiré d'un message en cours de modification, élément d'une file, raccourci, résultats d'import. L'étoile d'un favori et une réaction ne changent pas.
- **F572** — **Clavier.** Crayon, corbeille et croix s'atteignent avec Tab, avec un cadre visible, et Entrée les déclenche, une fois par appui. Dans l'administration, ils sont toujours visibles ; ailleurs, ils peuvent n'apparaître qu'au survol ou au focus.
- **F573** — **Où renommer** : canal, catégorie, GIF, nom du serveur, pseudo d'un membre (onglet et fiche), dossier, groupe. Tous par F568. Message et profil : inchangés.
- **F574** — **Où supprimer.** Corbeille : canal, catégorie, GIF, les trois photos, accroche ou lien d'un membre, lien de mon profil, thème importé, thème du serveur, domaine d'aperçus. Menu : message, aperçu, dossier, « Retirer du groupe ». Mot : « Vider la file », « Tout arrêter », « Expulser ». Fenêtre gardée : bannir, nettoyages du stockage, durée raccourcie, retirer un serveur, quitter un groupe, remplacer un thème, importer une identité. *Test* : pour chacun, un seul clic n'envoie rien.

## La page d'administration (§ 3)

- **F575** — Page plein écran, réservée aux admins : « Retour au serveur » et les onglets Canaux, Membres, Serveur, GIF, Stockage, Aperçus de liens, Thème à gauche ; le contenu au centre ; les réglages du canal choisi à droite, dans l'onglet « Canaux ». Un message reçu derrière la page n'est pas lu, le fond animé s'arrête (F497), une vidéo YouTube est en pause chez moi (F533). Le bandeau d'information se voit sur la page. *Modifiée en V1.16.*
- **F576** — Les trois colonnes sont côte à côte à partir de 1 140 pixels de large. Le panneau de droite prend 32 % de la fenêtre, entre 400 et 560. En dessous, il s'ouvre par-dessus la liste et se ferme. Aucun texte ni bouton n'est coupé à 860 pixels, le minimum. *Test* : 860, 1 139, 1 140, 1 440 et 1 750 pixels.
- **F577** — En vocal, le nom du canal et les boutons micro et casque sont en bas à gauche, sous les onglets. Le vocal, les partages et les raccourcis continuent.
- **F578** — Échap ferme une seule chose à la fois : liste déroulante, champ, suppression en attente, choix de bannissement, fiche, effacement montré, réglages du canal, puis la page. *Test* : chaque ordre.
- **F579** — La page se ferme si je perds le rôle d'admin, ou si je suis expulsé ou banni. Pendant une reconnexion, elle reste, ses commandes grisées, avec « Reconnexion… » ; elle se met à jour au retour. *Modifiée en V1.16.*

## Onglet « Canaux » (§ 4)

- **F580** — Les canaux sont sous leur catégorie, dans l'ordre de la barre de gauche, ceux sans catégorie d'abord. Canal : poignée, signe, nom, crayon, engrenage, corbeille. Catégorie : la même chose sans engrenage, le signe des couches et un trait fin au-dessus. Supprimer une catégorie garde ses canaux ; le survol le dit. *Modifiée en V1.16.*
- **F581** — On range en faisant glisser : un canal change d'ordre ou de catégorie, une catégorie change d'ordre avec ses canaux. Une ligne montre où il tombe ; la liste défile au bord. Au clavier, les flèches sur la poignée font la même chose, en passant d'une catégorie à la suivante. La place se calcule au lâcher, sur la liste du moment. *Test* : vers le haut, vers le bas, catégorie vide, « sans catégorie », liste changée par un autre admin pendant le geste. *Modifiée en V1.16.*
- **F582** — Créer un canal tient sur une ligne : nom, Texte ou Vocal, catégorie, « Créer ». « Nouvelle catégorie », sous la liste, ouvre un champ.
- **F583** — L'engrenage ouvre les réglages du canal, rangés comme au § 4 de la spec. Un choix s'applique tout de suite (F258). Sans canal choisi : « Ouvrez les réglages d'un canal depuis la liste. ». Si le canal est supprimé, le panneau se vide. *Modifiée en V1.16.*

## Onglets « Membres » et « GIF » (§ 5)

- **F584** — Trois groupes, avec leur nombre : « En ligne », « Hors ligne » (le dernier parti d'abord, ceux sans date à la fin, 50 à la fois, puis « Voir plus »), « Bannis » (le plus récent d'abord, même « Voir plus » ; absent s'il est vide). Pendant une recherche, le nombre est celui des résultats. Un membre n'est que dans un groupe. La recherche filtre les trois, avec la règle de F321 ; un banni jamais venu se trouve par le début de sa clé. La liste suit seule arrivées, départs, pseudos, rôles et bannissements, même faits par un autre admin ou par le fichier de configuration. La demande est refusée à un membre. *Test* : pages sans trou ni doublon quand la liste bouge. *Modifiée en V1.16.*
- **F585** — Ligne d'un membre : photo (ouvre la fiche), pseudo et crayon, rôle dans un menu (Membre ou Admin), « Expulser » s'il est en ligne, « Bannir ». « Bannir » ouvre sous la ligne la durée, « Annuler » et « Bannir » : 1 heure, 1 jour, 1 semaine, 30 jours, définitivement ou « Autre durée ». Ma ligne n'a ni crayon, ni menu, ni action. « Lever le bannissement » agit en un clic. *Test* : pseudo, rôle et bannissement d'un membre hors ligne. *Modifiée en V1.16.*
- **F586** — **Dernière connexion.** C'est le dernier moment où il était connecté sans être Invisible : son départ, quelle qu'en soit la cause (déconnexion, coupure, expulsion, arrêt du serveur), ou son passage en Invisible, qui se voit comme un départ. Rien de ce qu'il fait en Invisible n'est montré ni enregistré, son départ compris. Si le serveur s'arrête brutalement, il reste la date de sa connexion. Un Invisible hors vocal est dans « Hors ligne », sans rien qui le distingue ; en vocal, il est dans « En ligne ». Venu une seule fois, en Invisible : sa date d'arrivée. Pour un membre d'avant la mise à jour, aucune date n'est affichée tant qu'il n'est pas revenu. Une connexion refusée n'est pas notée. Affichée « à l'instant », « il y a 5 minutes », « il y a 2 heures », « hier », « il y a 3 jours », puis en semaines, mois et années. *Test* : pour un admin, un Invisible et un hors ligne donnent les mêmes messages et la même forme de ligne ; tous les passages d'un statut à l'autre ; départ après une longue connexion ; arrêt du serveur.
- **F587** — Depuis l'administration, la fiche s'ouvre par-dessus la page, sans la fermer. Un clic hors de la fiche enregistre le nom en cours et la ferme, sans agir dessous (F306) ; un nom invalide est abandonné. Si le serveur refuse ensuite, le bandeau le dit. Ma propre fiche n'a ni crayon ni corbeille. *Test* : ma fiche ; clic dehors avec un nom valide, invalide, inchangé.
- **F588** — Les GIF sont dans une grille : image, nom, crayon, corbeille. La recherche filtre toute la banque par nom, peu après la frappe ; une croix la vide ; « Aucun GIF ne correspond. ». « Voir plus » continue la recherche en cours. Renommer ou supprimer garde la place dans la grille. *Test* : réponse d'une ancienne recherche ignorée.

## En-tête du serveur ([server-header.md](server-header.md))

- **F589** — Une maison, « Accueil » au survol, juste à gauche de la recherche, à sa hauteur. La recherche reste centrée. Serveur hors ligne : même place, sans recherche. Elle ne déplace pas la fenêtre. *Test* : 860 pixels, macOS et Windows.
- **F590** — 12 pixels autour de la photo du serveur. Le bandeau du serveur et celui du canal, chat, message privé ou vue d'appel, font 68 pixels : leurs lignes s'alignent.

## Vocal (§ 7)

- **F591** — Qui reste dans un canal vocal entend tous les nouveaux venus, quel que soit le nombre d'arrivées. La voix de l'un n'est jamais prise pour celle d'un autre. Vaut pour 50 personnes dans un canal, avec une musique. *Test* : 100 arrivées sur la négociation, 70 sur un vrai serveur, canal plein dont tout le monde change.

## Exigences non fonctionnelles

Celles de la V1.14 ne changent pas. S'ajoutent :

| Exigence | Cible V1.15 |
| --- | --- |
| Offre d'une session vocale après 1 000 arrivées, une à la fois | moins de 16 Kio (essai : 12,3) |
| Voix d'un nouveau venu entendue par un résident | moins de 500 ms, serveur local |
| Page de membres, 1 000 identités en base | moins de 100 ms |
| Page de 50 membres, pseudos les plus longs | sous 48 Kio |
