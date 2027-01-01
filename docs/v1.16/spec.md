# V1.16 — Rôles, droits et réglages par catégorie

Choix fonctionnels vus avec Bastien du 29 au 31/12/2026, sur les [maquettes](https://claude.ai/artifact/36X3apjRpfVjVFNqJfYhvP) (lien privé) de l'[écran d'administration](../v1.15/spec.md), dont les gestes et la page servent ici. La suite est en [1.17](../v1.17/spec.md) : invitations, places et journal. Décisions au § 8. Les rôles Modérateur et Raid des maquettes, avec leurs droits, sont des exemples : la spec l'emporte. Codé dans la `0.16.0-beta.1` : voir la [recette](acceptance.md).

## 1. Principe

**Le but : dire simplement qui peut faire quoi, sans que personne n'ait à deviner pourquoi.**

- **Un droit s'ajoute, il ne se retire jamais** : aucun « interdit » à démêler. Avec plusieurs rôles, on a la somme de leurs droits.
- **Deux familles de droits** : ceux du serveur se règlent sur le rôle (§ 3), ceux d'un canal se règlent sur le canal (§ 4).
- **Un admin peut toujours tout faire.**
- **Les rôles et les droits décident, et rien d'autre** : aucune règle à part pour un rôle, visiteur compris.

## 2. Les rôles

| Rôle | Qui l'a | Particularités |
| --- | --- | --- |
| Admin | donné à la main | peut tout ; ne se supprime pas |
| Tout le monde | tous, d'office | la base commune ; ne se supprime pas |
| Visiteur | qui n'a aucun autre rôle, d'office | retiré au premier rôle reçu ; ni donné ni retiré à la main |
| Membre | donné à la main, ou par un lien à partir de la [1.17](../v1.17/spec.md) | existe au départ ; se renomme, se règle et se supprime comme un rôle créé |
| Modérateur, Raid… (exemples) | comme Membre | créés, renommés et supprimés librement par les admins |

- Un rôle a un **nom**, une **couleur** et un **parent**. Il a tous les droits de son parent, en plus des siens. Un rôle ne peut pas hériter de lui-même, même par un détour, ni d'Admin.
- **À l'écran, on n'écrit pas « hérite de » mais « A aussi les droits de : Membre »** : le mot « hériter » ne sert que dans cette spec. Les maquettes disent encore « Hérite de ».
- Un membre peut avoir plusieurs rôles. Un admin en donne et en retire, ainsi que ceux qui ont le droit « Donner des rôles » (§ 3). Seul un admin donne ou retire Admin.
- La couleur et le nom d'Admin, Tout le monde et Visiteur se changent aussi.
- **L'admin range les rôles** en les faisant glisser, ou avec les flèches du clavier, comme les canaux. Admin reste en haut, Visiteur et Tout le monde en bas. Un nouveau rôle se place juste au-dessus de son parent (au-dessus de Visiteur si c'est Tout le monde) ; changer de parent ne le déplace pas. L'ordre ne change que la couleur des pseudos, jamais les droits.
- **Le pseudo prend la couleur du rôle le plus haut**, dans le chat et la liste des membres.

### Le visiteur

- Il n'a que les droits de « Tout le monde ». Dans un canal, il peut faire tout ce qu'on y a ouvert à « Tout le monde » : écrire, réagir, envoyer des fichiers, parler…
- Sans le droit « Voir les membres et leur écrire » (§ 3), il ne voit dans la liste des membres que **les admins et les modérateurs**, c'est-à-dire ceux qui peuvent modérer les messages, modérer le vocal ou gérer les membres. Il ne cherche pas de membres et n'écrit pas en privé, mais il reçoit et lit les messages qu'on lui envoie.
- Dans un canal, il lit normalement le nom et la photo des auteurs, sinon la discussion serait illisible.
- **Un membre qui redevient visiteur** suit la même règle : il lit encore ses messages privés et ses groupes, mais n'y écrit plus.

### Un serveur tout neuf

En plus des trois rôles d'office, seul Membre existe déjà : les admins créent les autres comme ils veulent. Un nouveau venu arrive visiteur, sans droit à lui. Un canal « accueil » est ouvert à « Tout le monde », en lecture et en écriture ; le reste est réservé à Membre.

Au départ, Membre n'a qu'un droit sur le serveur, « Voir les membres et leur écrire ». Les autres (§ 3) ne sont donnés à aucun rôle : seuls les admins les ont.

### Supprimer un rôle

- La corbeille, en deux clics. Les rôles qui en héritaient passent au parent du rôle supprimé.
- Si des membres perdent la vue d'un canal, une fenêtre dit combien perdent le rôle et quels canaux se ferment, avant et après.

## 3. Droits sur le serveur

Ils se cochent dans les réglages du rôle. Un droit qui vient du parent est grisé, avec « vient de Membre ».

| Droit | Ce qu'il permet |
| --- | --- |
| Gérer les canaux | créer, renommer, ranger, supprimer un canal ou une catégorie |
| Modérer les messages | supprimer le message d'un autre, épingler, retirer une réaction ou un aperçu de lien |
| Modérer le vocal | couper un micro, déplacer ou sortir quelqu'un, arrêter un partage ou une webcam, parole prioritaire, vider une file, tout arrêter (musique ou vidéo, avec sa file) |
| Gérer les membres | changer un pseudo, retirer une photo, une accroche ou un lien de profil, expulser, bannir, lever un bannissement |
| Donner des rôles | donner un rôle à un membre ou le retirer, sauf Admin |
| Gérer les GIF | importer, renommer, supprimer |
| Voir les membres et leur écrire | voir tous les membres, les chercher, écrire en privé et en groupe à n'importe qui, visiteur compris ; donné à Membre au départ |

**Pour les admins seulement** : créer, régler, ranger et supprimer les rôles, « Qui peut ? » et les autres réglages d'un canal, le stockage, le thème, les aperçus de liens, activer ou couper la banque de GIF, le nom et le mot de passe du serveur, la configuration (fichier, MCP, bot).

Les limites :

- **On n'agit pas sur plus haut que soi** : sans être admin, on ne peut rien contre un admin. Et « Gérer les membres » ne permet rien contre quelqu'un qui a ce même droit.
- **Donner des rôles ne donne pas plus que ce qu'on a** : sans être admin, on ne donne ni ne retire un rôle qui a un droit sur le serveur qu'on n'a pas soi-même. On ne retire rien à quelqu'un qui a aussi « Donner des rôles », et on ne change pas ses propres rôles.
- **Gérer les canaux n'ouvre rien** : on ne voit et ne range que les canaux qu'on voit déjà, et un déplacement qui rendrait un canal visible par plus de monde est refusé, avec la raison.
- **Modérer** ne vaut que dans les canaux qu'on voit. Les messages privés n'en font jamais partie.
- **Déplacer quelqu'un dans un vocal qu'il ne voit pas** reste possible : il y a accès le temps du passage, comme aujourd'hui.

### La page d'administration pour un non-admin

Il l'ouvre s'il a un droit qui y sert, et ne voit que ses onglets : « Canaux », « Membres » ou « GIF ». « Membres » s'ouvre avec « Gérer les membres » ou « Donner des rôles ». Sans ce dernier, les rôles s'y lisent mais ne se changent pas. Les lignes sur lesquelles il ne peut rien n'ont pas d'icône.

## 4. Droits dans un canal : « Qui peut ? »

Pour chaque action, une **liste de rôles** remplace les anciens choix « tout le monde / admins / personne ».

| Action | Canaux | Au départ |
| --- | --- | --- |
| Voir et rejoindre | tous | Membre |
| Écrire | tous | Membre |
| Réagir | tous | Membre |
| Envoyer des fichiers | tous | Membre |
| Mentionner tout le monde | tous | Admin seulement |
| Parler | vocaux | Membre |
| Partager son écran | vocaux | Membre |
| Allumer sa webcam | vocaux | Membre |
| Lancer une musique ou une vidéo | vocaux | Membre |
| Contrôler celle des autres | vocaux | Admin seulement |

- Cocher un rôle coche ceux qui en héritent : ils s'affichent cochés et grisés, « a aussi les droits de Membre ». La ligne dit « Membre +2 ».
- **Une liste vide veut dire « Admin seulement ».** Le choix « personne, admins compris » disparaît. Pour couper la musique et les vidéos à tous, il reste l'interrupteur du serveur (F542).
- **Il faut voir un canal pour y faire quoi que ce soit** : sans « Voir et rejoindre », les autres droits ne comptent pas.
- « Contrôler celle des autres » s'ajoute à F522 : le demandeur contrôle toujours la sienne, et tous ceux du canal quand il n'y est plus. La cocher pour « Membre » ouvre le contrôle à tous ([#22](https://github.com/smbpunt/disvoice/issues/22)). Elle permet aussi de changer l'ordre de la file, réservé aux admins aujourd'hui (F562).
- Un changement vaut tout de suite : qui perd un droit perd aussi ce qu'il avait en cours (vocal, partage, webcam, lecture).

### Ce qu'on lit des anciens messages

- Dans un canal réglé sur « Depuis l'arrivée », on lit les messages écrits **depuis qu'on a accès au canal en lecture**, et non plus depuis la première connexion au serveur (F54 change). Tom arrive lundi, reçoit le rôle Membre jeudi : il lit « discussion » à partir de jeudi.
- Qui perd l'accès puis le retrouve repart du jour où il le retrouve. Changer de rôle sans perdre l'accès ne change rien.
- Un canal qui montre tout son historique le montre en entier dès qu'on y a accès.

### D'où vient une liste

Serveur, puis catégorie, puis canal : le plus précis l'emporte, action par action. Les valeurs de départ se règlent sur la ligne « Tous les canaux ». Détail au § 5.

### Quand l'application demande d'abord

Si un changement rend des canaux **visibles par plus de monde**, une fenêtre les liste avec les rôles « Aujourd'hui » et « Ensuite ». C'est le cas pour :

- un canal déplacé, sorti de sa catégorie, ou dont la catégorie est supprimée ;
- « Voir et rejoindre » d'une catégorie ou du serveur ;
- le parent d'un rôle.

Changer « Voir et rejoindre » sur un seul canal ne demande rien : on vient de choisir les rôles.

### Voir comme

Un **œil**, sur chaque rôle, chaque membre et chaque canal, ouvre une page qui dit, action par action, oui ou non **et pourquoi** : « grâce à Raid, réglé dans la catégorie Guilde », « il faut Modérateur, réglé pour tout le serveur ». On choisit le canal et le rôle ou le membre. Rien n'est changé, et personne n'en est averti. Pour les admins seulement.

## 5. Réglages du serveur et d'une catégorie

- Une catégorie a **les mêmes réglages qu'un canal**, avec le même engrenage.
- **Par défaut, un canal suit sa catégorie, et la catégorie suit le serveur**, pour tout. Un nouveau canal aussi.
- **Un canal ou une catégorie peut avoir sa propre valeur** pour un réglage, sans toucher aux autres.

Dans l'onglet « Canaux » :

- la ligne d'une catégorie gagne l'engrenage ; en haut, « Tous les canaux » a le sien, qui ouvre les réglages de départ du serveur ;
- **Un canal qui devient visible par plus de monde en changeant de place** : l'application demande d'abord « « stratégie » sera visible par plus de monde », avec les rôles « Aujourd'hui » et « Ensuite », « Annuler » et « Déplacer ». Un canal qui a sa propre liste « Voir et rejoindre » la garde et ne demande rien.
- le panneau de droite a deux volets, « Qui peut ? » (§ 4) et « Autres réglages » (historique, mise en forme, fichiers gardés, messages gardés, débit). Un nombre sur chaque volet dit combien de valeurs sont propres au canal.

Ce qu'on voit :

- valeur **grise** : elle vient de plus haut, et la ligne dit d'où (« serveur » ou le nom de la catégorie) ; valeur **blanche avec une flèche de retour** : elle est propre au canal, et la flèche la rend ;
- le premier choix de chaque menu est « Comme la catégorie » ou « Comme le serveur », avec la valeur actuelle ;
- « Tout reprendre de la catégorie » (ou « du serveur ») efface d'un coup les valeurs propres du canal ;
- un point sur l'engrenage signale un canal qui a des valeurs propres ;
- dans les réglages de la catégorie, « Sauf Salon vocal » ou « Sauf 3 canaux » dit qui ne suit pas.

Les cas particuliers :

- **Canal sans catégorie** : il suit directement le serveur.
- **Canal déplacé dans une autre catégorie** : ce qu'il suivait prend les valeurs de la nouvelle ; ses valeurs propres restent.
- **Canal sorti d'une catégorie, ou catégorie supprimée** : ce qu'il suivait prend les valeurs du serveur ; ses valeurs propres restent. S'il devient visible par plus de monde, l'application demande d'abord (§ 4).
- **Durée de garde raccourcie sur une catégorie** : la confirmation additionne ce qui serait effacé dans tous les canaux qui la suivent. Même chose quand un déplacement raccourcit la durée d'un canal.
- **Catégorie sans canal vocal** : les réglages vocaux sont quand même là, pour les canaux à venir.

## 6. Ce qui s'ajoute à la page d'administration

- **Un onglet « Rôles »**, entre « Canaux » et « Membres » : la liste suit l'ordre choisi par l'admin (§ 2), avec une poignée par rôle qui se range, et chaque ligne dit « A aussi les droits de : Membre ». Les maquettes montrent l'ordre inverse, avec un décalage : ne pas les suivre ici. Un rôle se renomme avec le crayon, se supprime avec la corbeille, et ses réglages s'ouvrent à droite.
- **Dans « Membres »**, les rôles deviennent des pastilles, à la place du menu Membre ou Admin : la croix d'une pastille retire le rôle, un « + » en ajoute un. Rien à changer sur ma propre ligne.
- Un filtre « Tous » ou « Visiteurs » montre d'un clic ceux qui attendent un rôle, avec leur nombre.
- L'œil « Voir comme » est sur les rôles, les membres et les canaux (§ 4).
- **Une fenêtre de confirmation** s'ajoute dans deux cas : des canaux qui deviennent visibles par plus de monde, et un rôle dont la suppression ferme des canaux.

## 7. Ce que ça demande techniquement

- **Un seul calcul des droits**, côté serveur, au même endroit qu'aujourd'hui (`rights`), qui rend la réponse et sa raison. « Voir comme » affiche cette raison, sans la recalculer.
- Le serveur n'envoie à qui n'a pas « Voir les membres et leur écrire » ni la liste complète des membres, ni leurs fiches, ni leurs statuts : masquer dans le client ne suffit pas.
- Rôles et listes : protocole, base, fichier de configuration et MCP. Les anciens réglages d'accès disparaissent, sans conversion.
- Le serveur retient, pour chaque membre et chaque canal, depuis quand il peut le lire : un changement de rôle, de parent, de liste ou de catégorie peut ouvrir ou fermer un canal.
- **Réglages du serveur et de catégorie** : protocole, serveur, base, fichier de configuration et MCP. Pour chaque réglage, un canal ou une catégorie suit ce qui est au-dessus ou donne sa valeur ; le serveur calcule la valeur qui s'applique, le client l'affiche.

## 8. Décisions

Décidé par Bastien le 29/12/2026 :

- un rôle hérite d'un parent ; deux familles de droits ; « Visiteur » est un rôle, sans droits à lui : ceux de « Tout le monde » ;
- un non-admin ouvre la page d'administration et n'y voit que ses onglets ;
- « Gérer les canaux » ne touche pas à « Qui peut ? » ; on n'agit pas sur plus haut que soi ;
- un visiteur ne voit que les admins et les modérateurs, tant qu'on ne lui donne pas plus ;
- « Voir comme » n'est pas un onglet : un œil sur les rôles, les membres et les canaux ; pas de mot de passe par canal : « Voir et rejoindre » suffit ;
- un visiteur va en vocal seulement là où un admin l'a ouvert à « Tout le monde » ; un serveur neuf a un canal « accueil » ouvert à tous (§ 2) ;
- un canal sorti de sa catégorie suit le serveur et garde ses valeurs propres ; s'il devient visible par plus de monde, l'application demande confirmation (§ 5).

Décidé par Bastien le 30/12/2026 :

- les rôles et les droits des canaux font foi, sans exception pour le visiteur ; « Réagir » devient un droit de canal (§ 1, § 2 et § 4) ;
- un membre redevenu visiteur garde ses messages privés en lecture seule (§ 2) ;
- « Depuis l'arrivée » compte à partir de l'accès au canal en lecture (§ 4) ;
- changer l'ordre d'une file va avec « Contrôler celle des autres », tout arrêter avec « Modérer le vocal » (§ 3 et § 4).

Décidé par Bastien le 31/12/2026 :

- au départ, Membre est le seul rôle en plus de ceux d'office ; Modérateur n'existe plus d'avance, les admins créent leurs rôles ; un nouveau venu arrive visiteur, sans droit (§ 2) ;
- les valeurs de départ ne sont que des valeurs de départ : les admins changent tous ces droits dans l'administration ;
- un admin peut écrire en privé à tout le monde, visiteurs compris (§ 2 et § 3) ;
- l'admin range les rôles à la main, et le pseudo a la couleur du plus haut (§ 2 et § 6) ;
- l'application dit « A aussi les droits de » à la place de « hérite de » (§ 2) ;
- donner des rôles est un droit qui se coche sur un rôle, sauf pour donner Admin (§ 2 et § 3).

Décidé en écrivant, à corriger si besoin : les limites de « Donner des rôles » (§ 3), le droit « Voir les membres et leur écrire » (§ 3), la place d'un nouveau rôle dans la liste (§ 2), un visiteur qui reçoit un message privé sans pouvoir répondre (§ 2), l'accès perdu puis retrouvé (§ 4), ce qu'est un « modérateur » pour un visiteur (§ 2), le déplacement refusé (§ 3), la fin de « personne, admins compris » (§ 4).

## 9. Hors de cette livraison

Interdire une action à un rôle ou à une personne, donner un droit à une seule personne, rôle donné pour un temps limité, mentionner un rôle, mot de passe par canal.
