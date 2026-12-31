# V1.15 — Écran d'administration et gestes communs

Choix fonctionnels vus avec Bastien le 29/12/2026, à partir de ses captures et de [maquettes cliquables](https://claude.ai/artifact/36X3apjRpfVjVFNqJfYhvP) (lien privé). Prévu pour la `0.15` (décidé par Bastien le 29/12/2026), avec l'[en-tête du serveur](server-header.md), qui a sa propre spec. Les maquettes montrent aussi la suite : [rôles et réglages par catégorie](../v1.16/spec.md) en 1.16, [invitations, places et journal](../v1.17/spec.md) en 1.17. Décisions au § 9. Codé dans la `0.15.0-beta.1` : voir la [recette](acceptance.md).

## 1. Principe

**Le but : un écran d'administration qui se lit d'un coup d'œil, et les mêmes gestes dans toute l'application.**

- **Moins de texte, des icônes** : une action courante est une icône, son nom s'affiche au survol.
- **Même action, même icône, même geste partout** : renommer ou supprimer se fait pareil pour un canal, un GIF, un dossier ou une photo (§ 2 et § 6).
- **La liste des canaux ressemble à la barre de gauche** : on règle ce qu'on voit.

## 2. Les gestes communs

### Renommer ou modifier : le crayon

- Un **crayon juste à droite du nom**, comme pour les groupes aujourd'hui.
- Un clic change le nom en champ, sur place, texte sélectionné. **Entrée ou un clic ailleurs enregistre, Échap annule.**
- Un nom refusé (vide, trop long, déjà pris) laisse le champ ouvert, avec la raison dessous. Un clic ailleurs annule alors.
- Le même crayon sert à modifier un message.

### Supprimer : la corbeille, en deux clics

- Une **corbeille** au bout de la ligne.
- **Premier clic** : elle devient une coche rouge avec « Supprimer ? ». **Second clic** : c'est supprimé.
- Sans second clic, elle redevient normale au bout de 4 secondes, avec Échap ou dès qu'on clique ailleurs.
- Une seule suppression en attente à la fois. Un double-clic rapide ne suffit pas : le second clic ne compte qu'après une demi-seconde.
- Le survol dit ce qui sera perdu : « Supprimer le canal et tout son historique ».
- Dans un menu, l'entrée « Supprimer » devient « Supprimer ? » de la même façon, et le menu reste ouvert.

### Retirer sans rien perdre : la croix

- Une **croix**, en un clic, sans confirmation : rien n'est perdu et on peut le refaire aussitôt. Exemples : un fichier pas encore envoyé, un morceau de la file.

### Quand une fenêtre reste nécessaire

La fenêtre de confirmation ne sert que s'il y a **quelque chose à choisir ou à lire** avant : la durée d'un bannissement, ce qu'un nettoyage va effacer, ce qu'on perd en quittant un groupe.

### Au clavier

Crayon, corbeille et croix s'atteignent avec Tab, avec un cadre visible ; Entrée les déclenche. Ils restent visibles sans survol dans l'administration ; ailleurs, ils peuvent n'apparaître qu'au survol ou au focus.

## 3. La page d'administration

- Une **page plein écran**, à la place de la fenêtre actuelle.
- **À gauche**, « Retour au serveur », puis les onglets : Canaux, Membres, Serveur, GIF, Stockage, Aperçus de liens, Thème. La page est réservée aux admins.
- **Au centre**, le contenu de l'onglet. **À droite**, les réglages du canal choisi.
- **La vue normale passe avant tout : menu, liste et réglages côte à côte**, tout visible en même temps. Le panneau de droite s'élargit avec la fenêtre, de 400 à 560 pixels.
- **Seule exception, une fenêtre de moins de 1 140 pixels de large** : les réglages s'ouvrent par-dessus la liste, et on les ferme pour la retrouver.
- Échap ferme d'abord ce qui est ouvert (champ, suppression en attente, réglages), puis la page.
- Le vocal continue pendant qu'on est sur la page. En vocal, le nom du canal et les boutons micro et casque sont en bas à gauche, sous les onglets.
- « Serveur », « Stockage », « Aperçus de liens » et « Thème » gardent leur contenu ; seuls les gestes du § 2 y changent.

## 4. Onglet « Canaux »

### La liste

- Les canaux sont sous leur catégorie, dans l'ordre de la barre de gauche. Ceux sans catégorie sont en premier.
- **Une ligne par canal** : poignée, signe (# ou ♪), nom, crayon, engrenage, corbeille. **Une ligne par catégorie**, avec les mêmes icônes sauf l'engrenage, son propre signe (des couches empilées) et un trait fin au-dessus.
- **On range en faisant glisser** : un canal change d'ordre ou de catégorie, une catégorie change d'ordre avec ses canaux. Une ligne rouge montre où il va tomber. Les flèches du clavier, sur la poignée, font la même chose.
- Les flèches ↑ ↓ et le menu « Catégorie » de chaque canal disparaissent.

### Créer

- **Un canal, sur une seule ligne** : nom, Texte ou Vocal, catégorie, « Créer ».
- « Nouvelle catégorie » est un bouton discret sous la liste, qui ouvre un champ.

### Les réglages d'un canal

L'engrenage ouvre le panneau de droite, avec les réglages d'aujourd'hui, rangés par groupe :

| Groupe | Réglages | Canaux |
| --- | --- | --- |
| Accès | qui voit le canal, qui envoie des fichiers | tous |
| Messages | historique, mise en forme | tous |
| Durées de garde | fichiers gardés, messages gardés | tous |
| Vocal | débit | vocaux |
| Partage et médias | partage d'écran, webcams, musique et vidéos | vocaux |

Un choix s'applique tout de suite, sauf une durée de garde plus courte, qui montre d'abord ce qu'elle effacerait (F258). Les rôles et les réglages par catégorie arrivent en [1.16](../v1.16/spec.md).

**Maquette à suivre pour ce panneau** : ouvrir [« 1.15, avant les rôles »](https://claude.ai/code/artifact/10f78303-9cad-42a7-953b-b7e3008ffb10#artboard-Membres-role), puis l'onglet « Canaux » et l'engrenage d'un canal. La maquette principale, « Réglages d'un canal », montre le panneau de la 1.17 (« Qui peut ? », places) : ne pas la suivre ici.

## 5. Onglets « Membres » et « GIF »

### Membres

- La liste montre **tous les membres, connectés ou non**. C'est possible : le serveur garde déjà tous ceux qui sont venus une fois.
- Trois groupes : « En ligne », « Hors ligne » avec la dernière connexion (« il y a 3 jours »), puis « Bannis » avec la fin du bannissement. Cette date est celle du dernier moment où il était connecté : qui vient de partir affiche « à l'instant », même après quatre jours de connexion. Un champ de recherche filtre les trois par pseudo.
- Une ligne : photo, pseudo avec son crayon, son rôle dans un menu (Membre ou Admin, à la place de « Promouvoir » et « Rétrograder »), puis les icônes « Expulser » et « Bannir ». Un clic sur la photo ouvre la fiche.
- « Bannir » ouvre le choix de la durée sous la ligne, avec « Annuler » et « Bannir » : 1 heure, 1 jour, 1 semaine, 30 jours, définitivement, ou « Autre durée », à taper (`45m`, `2h`, `3j`), comme aujourd'hui.
- Sur ma propre ligne, ni crayon, ni rôle à changer, ni action : **on change son pseudo seulement depuis son profil**. Ma fiche ouverte d'ici n'a pas non plus de crayon ni de corbeille.
- « Voir plus », sous « Hors ligne », affiche la suite de la liste, comme pour les GIF.

| Action | En ligne | Hors ligne |
| --- | --- | --- |
| Changer le pseudo | oui | oui |
| Changer le rôle | oui | oui |
| Expulser | oui, en deux clics | non : il n'est pas là |
| Bannir | oui, avec le choix de la durée | oui, avec le choix de la durée |

- **Un membre « Invisible » est dans « Hors ligne »**, même pour un admin (F286), **sauf tant qu'il est en vocal** : il est alors dans « En ligne », comme partout ailleurs, et on peut l'expulser. Il repasse dans « Hors ligne » en quittant le vocal. Sa dernière connexion affichée est celle d'avant : le moment où il est passé en Invisible, comme s'il était parti. Une connexion faite en Invisible ne se voit pas.
- **Bannis** : « Lever le bannissement », en un clic. Le membre repasse dans « Hors ligne » et peut revenir aussitôt. Une identité bannie sans être jamais venue s'affiche par le début de sa clé. Le groupe est absent s'il n'y a personne.
- La liste des membres d'un canal, hors administration, ne change pas : elle ne montre que les connectés.

### GIF

- Sous chaque GIF : nom, **crayon**, **corbeille**. Le formulaire « Renommer » du haut disparaît.
- Supprimer un GIF demande le second clic, ce qui n'est pas le cas aujourd'hui. Les messages déjà envoyés le gardent (F251).
- Un **champ de recherche** au-dessus de la grille filtre par nom, dans toute la banque et pas seulement dans ce qui est affiché. La recherche part peu après la frappe ; une croix la vide ; sans résultat, « Aucun GIF ne correspond. ».
- « Voir plus » reste, et continue la recherche en cours.

## 6. Où ces gestes s'appliquent

Relevé dans le code le 29/12/2026.

### Renommer et modifier

| Endroit | Aujourd'hui | Après |
| --- | --- | --- |
| Canal, catégorie | bouton « Renommer », puis « Valider » | crayon, champ sur place |
| GIF de la banque | bouton « Renommer », formulaire en haut de l'onglet | crayon, champ sur place |
| Nom du serveur | champ et bouton « Renommer le serveur » | crayon, champ sur place |
| Pseudo d'un membre (administration, fiche) | bouton, puis champ dans la fiche | crayon, champ sur place |
| Dossier de serveurs (accueil) | menu « … », « Renommer » | crayon, champ sur place |
| Nom d'un groupe | crayon, puis une fenêtre | crayon, champ sur place ; vide, le groupe n'a pas de nom |
| Message | crayon | inchangé |
| Mon profil (pseudo, accroche) | champs toujours ouverts | inchangé : c'est déjà une page de saisie |

### Supprimer : corbeille, deux clics

| Endroit | Aujourd'hui | Après |
| --- | --- | --- |
| Canal, catégorie | bouton rouge, puis question en haut du menu | corbeille |
| GIF de la banque | « Retirer », **sans confirmation** | corbeille |
| Message | menu, **sans confirmation** | « Supprimer ? » dans le menu |
| Aperçu de lien d'un message | menu, **sans confirmation** | « Retirer ? » dans le menu |
| Dossier de serveurs | menu, **sans confirmation** | « Supprimer ? » dans le menu ; ses serveurs restent |
| Ma photo, photo d'un membre, photo du serveur | fenêtre « Retirer la photo ? » | corbeille |
| Accroche ou lien d'un membre (fiche, admin) | bouton, **sans confirmation** | corbeille |
| Lien de mon profil | bouton, **sans confirmation** | corbeille |
| Thème importé, thème du serveur | bouton, puis question | corbeille |
| Domaine des aperçus de liens | bouton, **sans confirmation** | corbeille |

### Même second clic, mais avec un mot plutôt qu'une corbeille

« Vider la file », « Retirer du groupe » et « Tout arrêter » (sans confirmation aujourd'hui) ne suppriment pas une chose précise : le bouton garde son nom et devient « Vider ? », « Retirer ? », etc. « Expulser » a son icône, suivie de « Expulser ? » au premier clic.

### Croix, un clic

Fichier pas encore envoyé, élément d'une file (F567), favori, réaction, raccourci clavier, résultats d'import. Inchangés, sauf l'icône quand c'est un texte aujourd'hui. « Retirer mes demandes » garde son texte, en un clic : une croix se confondrait avec celle de chaque morceau.

### Fenêtre gardée

Bannir, nettoyages du stockage, durée de garde raccourcie, retirer un serveur de l'accueil, quitter un groupe, remplacer un thème du même nom, importer une identité.

## 7. Voix perdue après de nombreuses arrivées

**Ceux qui restent dans un canal vocal entendent toujours les nouveaux venus, quel que soit le nombre d'arrivées.** Aujourd'hui, après environ 60 arrivées au total dans un canal, moins s'il est peuplé, ceux qui y sont restés ne les entendent plus ([cause](decisions.md#voix-perdue--cause-prouvée)).

## 8. Ce que ça demande techniquement

- **Un seul composant** pour le crayon et son champ, un seul pour la corbeille : toutes les lignes du § 6 s'en servent. Une nouvelle liste les reprend, sans refaire les siens.
- **Membres hors ligne** : une nouvelle demande au serveur, réservée aux admins, qui rend la liste par pages, avec recherche. L'existante ne suffit pas : 25 résultats au plus, coupée avec les messages privés. La même demande rend les bannis ; lever un bannissement existe déjà.
- **Dernière connexion** : le serveur note déjà la date de chaque connexion ; il doit aussi noter les départs, et ne rien noter de ce que fait un Invisible.
- **Recherche de GIF et glisser-déposer** : rien à changer au protocole, le serveur sait déjà chercher par nom et déplacer.

## 9. Décisions

Décidé par Bastien le 29/12/2026 :

- la livraison est la `0.15`, pas la `0.14` ;
- les catégories ont un trait et un signe à elles (§ 4) ;
- les bannis se voient et se débannissent dans l'onglet « Membres » (§ 5) ;
- supprimer un message demande un second clic, comme partout (§ 2 et § 6).

Décidé par Bastien le 30/12/2026, sur les maquettes :

- la durée d'un bannissement peut se taper (§ 5) ;
- le micro et le casque restent accessibles sur la page d'administration (§ 3) ;
- les trois colonnes côte à côte sont la vue à privilégier, avec un panneau de droite plus large ; les réglages par-dessus la liste sont réservés aux petites fenêtres (§ 3) ;
- son propre pseudo ne se change que depuis son profil (§ 5) ;
- « Voir plus » pour les membres hors ligne (§ 5) ;
- un Invisible en vocal est dans « En ligne » (§ 5) ;
- le panneau de réglages suit la maquette « 1.15, avant les rôles » (§ 4) ;
- la correction de la voix perdue fait partie de la livraison (§ 7) ;
- la dernière connexion est la date du départ, pas celle de l'arrivée (§ 5) ;
- « Rendre public », qui efface le mot de passe du serveur, demande un second clic (§ 2) ;
- « Retirer mes demandes » garde son texte (§ 6).

## 10. Hors de cette livraison

Rôles, droits et réglages par catégorie ([1.16](../v1.16/spec.md)), invitations, places et journal ([1.17](../v1.17/spec.md)), membres hors ligne dans la liste d'un canal, sélection de plusieurs canaux ou GIF à la fois, annuler une suppression, nouveau contenu pour les onglets « Serveur », « Stockage », « Aperçus de liens » et « Thème ».
