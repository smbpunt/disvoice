# Disvoice V1.13 — Exigences numérotées

Écrites le 24/12/2026 à partir de `docs/v1.13/spec.md`, qui fait foi, après comparaison au code (le § cité entre parenthèses). Une exigence modifiée par une version suivante l'est dans le fichier de cette version (« Exigences modifiées »).

## Spécifications fonctionnelles V1.13

La V1.13 s'ajoute à la V1.12 et ne porte que sur l'**apparence**. Les choix techniques et les tâches sont dans [PLAN.md](../PLAN.md), les valeurs des trois thèmes et les choix de cadrage à valider dans [decisions.md](decisions.md). Les textes entre guillemets sont les textes français ; leur traduction anglaise est dans les catalogues (F187).

« Thème du membre » désigne celui que chacun a choisi dans « Apparence » ; « thème du serveur », celui qu'un admin a importé sur son serveur ; « thème intégré », un des cinq de Disvoice.

F493 (« Clair » et « Sombre » ne bougent pas) et F511 (sortir d'un thème illisible) sont **exigées avec leurs tests**.

La version sort en deux livraisons : F490 à F505, puis F506 à F513.

### Exigences modifiées

- **F156 (étendue)** — Le thème unique a autant de variantes que de thèmes. Seuls changent couleurs, fond, traits, ombres, halos et police des titres ; tailles, graisses de Geist, rayons, espacements et formes restent communs à tous.
- **F157 (étendue)** — Le fond décrit vaut pour « Clair » et « Sombre », où rien ne se redessine au repos. Les autres thèmes ont le leur, qui peut bouger (F496).
- **F159 (étendue)** — Deux polices embarquées de plus (F495), licences au même endroit.
- **F160 (étendue)** — L'accent et les teintes des initiales viennent du thème. Corail et cinq teintes en « Clair » et « Sombre » ; gris dans les trois nouveaux (F491).
- **F161 (étendue)** — Le choix du thème passe par un menu déroulant (F494).
- **F176 (étendue)** — Les cinq couleurs de dossier restent cinq couleurs distinctes dans tous les thèmes intégrés, même quand les avatars sont gris.
- **F80, F81 (étendues)** — Exception : le thème du serveur ne se règle pas dans le fichier (F512).
- **F90, F262 (étendues)** — Le MCP et le bot lisent le poids du thème du serveur avec le stockage. Rien d'autre.
- **F171, F181 (étendues)** — L'anneau « corail » prend la couleur d'anneau du thème ; il reste corail en « Clair » et « Sombre ».
- **F255, F259 (étendues)** — La vue du stockage a une ligne « Thème du serveur », comptée dans le quota total (F512).
- **F439 (étendue)** — L'anneau d'un prioritaire a sa propre couleur dans chaque thème, « Clair » et « Sombre » compris (F491). Il reste doublé.

### Les trois thèmes (§ 1 à 3)

- **F490** — « Apparence » propose trois thèmes de plus : « Néon » (« Neon »), « Noir et rouge » (« Black and Red ») et « Lignes de lumière » (« Light Lines »). Ils sont sombres, sans version claire. Un thème s'applique à tous les écrans et à toutes les fenêtres du client. La barre du haut de la fenêtre principale suit le thème (F228) ; celle des fenêtres à part, qui est au système, devient sombre avec un thème sombre si un appel simple du système suffit. Un thème ne change ni la disposition, ni les textes, ni la taille ou la forme des éléments, ni les sons, ni l'icône. « Néon » a un jaune discret et des traits fins ; « Noir et rouge », un rouge rare (salon actif, parole, « Quitter ») ; « Lignes de lumière », une grille discrète et des contours fins cyan. Un halo entoure qui parle, dans la vue d'appel. « Cyberpunk » et « Tron » n'apparaissent ni dans le client, ni dans le code, ni dans la documentation destinée aux utilisateurs.
- **F491** — Dans chaque thème, ont leur propre couleur : l'alerte (erreur, panne, manque de place) et la suppression ; le bouton « Quitter » ; l'anneau de parole et celui de la parole prioritaire ; les couleurs de dossier et les initiales. En « Noir et rouge », les alertes sont orange, « Supprimer » et « Bannir » rouges. Dans les trois nouveaux thèmes, initiales et tuiles de serveur sans image sont grises. Autour d'une vidéo regardée, le fond est noir dans tous les thèmes, y compris un thème importé.
- **F492** — Dans les trois nouveaux thèmes, tout texte a un contraste d'au moins 4,5:1 avec ce qu'il recouvre, le pire endroit du fond compris (taches et vignette ; les traits d'un point, grille, lignes et horizon, ne comptent pas) ; anneaux, pastilles et boutons d'interrupteur, 3:1. *Test* : calcul sur tous les couples du client.
- **F493** — Les cinq thèmes intégrés sont décrits dans le même format qu'un thème importé et lus par le même code. « Clair » et « Sombre » restent exactement ce qu'ils étaient : mêmes couleurs, mêmes ombres, même fond. Seule différence, la couleur de l'anneau d'un prioritaire. *Tests* : chaque valeur comparée sans tolérance à une copie figée des valeurs d'avant ; mêmes octets pour les images du fond.
- **F494** — Le thème se choisit dans un menu déroulant : « Système », les cinq thèmes intégrés, puis les thèmes importés. Il s'applique tout de suite et reste d'un lancement à l'autre. Un seul aperçu, celui du thème choisi, est affiché à côté. « Système » passe de « Clair » à « Sombre » et ne prend jamais un autre thème.
- **F495** — Les titres de « Noir et rouge » sont en serif ; les titres de section de « Néon » et de « Lignes de lumière » sont dans la police à chasse fixe. Aucun titre n'est coupé ni ne change de hauteur de ligne à cause de la police, accents et guillemets français compris. Un titre de section trop long est abrégé par « … ».

### Fond animé (§ 3 et 5)

- **F496** — Le fond des trois nouveaux thèmes bouge légèrement, par défaut : ses taches de couleur dérivent lentement. Grille, lignes et image ne bougent pas : un thème importé sans tache reste donc fixe. « Clair » et « Sombre » ne bougent pas. Le mouvement ne suit jamais la cadence de l'écran : 12 images par seconde au plus.
- **F497** — Le fond s'arrête quand la fenêtre est cachée, réduite ou n'est pas au premier plan, quand les réglages le cachent, et quand le système demande moins d'animations. Il ne demande alors plus aucun dessin. Il reprend là où il en était, sans saut. *Test* : une fonction pure dit s'il doit bouger ; aucune minuterie n'existe quand elle répond non.
- **F498** — « Fond fixe », dans « Apparence », arrête le mouvement pour tous les thèmes, celui d'un serveur compris. Décoché par défaut, gardé d'un lancement à l'autre.

### Thèmes personnalisés (§ 4)

- **F499** — Un thème est un fichier TOML de valeurs : numéro de format, nom, couleurs, ombres, police des titres prise dans une liste, fond. Il ne contient ni code, ni adresse, ni chemin. Toutes les clés de son format sont obligatoires, sauf l'image de fond (pour un format plus ancien, voir F513) ; une clé inconnue est refusée. Il fait 16 Kio au plus. Son nom a de 1 à 64 caractères, sur une ligne, sans caractère invisible, et n'est pas celui d'un thème intégré.
- **F500** — À l'import, le fichier est vérifié en entier. S'il ne va pas, il est refusé et **tous** les problèmes sont listés d'un coup, avec leur ligne et une phrase claire : clé manquante ou inconnue, valeur mal écrite ou hors bornes, police inconnue, image absente ou trop lourde, etc. Au-delà de 50, le reste est compté. Deux cas donnent une seule ligne : un fichier mal formé, et un fichier fait pour une version plus récente de Disvoice. Un import refusé ne change rien.
- **F501** — Un texte à moins de 4,5:1 dans un thème importé donne un avertissement par couleur, avec le pire cas, et n'empêche pas l'import. Le calcul tient compte des fonds translucides, des taches, de la vignette et de l'image, prise à son point le plus clair et le plus sombre sous le voile.
- **F502** — Un thème peut avoir une image de fond : un fichier PNG, JPEG ou WebP posé à côté du fichier du thème, qui la nomme. On ne choisit que le fichier du thème. L'image fait 8 Mio et 32 millions de pixels au plus ; Disvoice la réduit à 2 560 pixels de côté et 1 Mio, sans ses métadonnées. Elle remplit la fenêtre sans être déformée, sous un voile de couleur obligatoire (30 % au moins).
- **F503** — « Importer un thème » ouvre le choix du fichier. Le thème vérifié est copié dans le dossier du client : le fichier d'origine peut disparaître. Il s'ajoute au menu et s'applique. Un thème de même nom et de contenu différent est remplacé, après confirmation. 32 thèmes importés au plus.
- **F504** — Un thème importé se retire, avec confirmation ; s'il était choisi, « Système » le remplace. Un thème importé devenu illisible (fichier abîmé, format plus récent que le client) reste dans le menu, grisé, avec la raison ; s'il était choisi, « Système » s'applique sans effacer le choix. Aucun de ces cas n'empêche le client de démarrer.
- **F505** — Une documentation explique comment créer un thème : chaque clé, ce qu'elle colore, ses bornes, l'image, les erreurs possibles, et un exemple complet à copier. *Test* : l'exemple s'importe sans erreur ni avertissement ; la liste des clés documentées est celle du code.

### Thème de serveur (§ 4)

- **F506** — Un admin importe un thème depuis l'écran d'administration, le remplace ou le retire. Il voit les mêmes erreurs et les mêmes avertissements que dans « Apparence », avant l'envoi. Le changement se voit chez tous, sans reconnexion.
- **F507** — Le serveur ne croit pas le client. Seul un admin peut importer ou retirer. Le serveur vérifie les valeurs avec le même code que le client, puis le poids, le format et la taille annoncée de l'image. Un refus garde l'ancien thème. Chaque client revérifie ce qu'il reçoit : des valeurs invalides sont ignorées et le thème du membre reste ; une image invalide est ignorée et le thème s'applique sans elle. Un thème qui annonce une image sans l'envoyer, ou l'inverse, est refusé.
- **F508** — Le thème du serveur s'applique d'office quand ce serveur est affiché : canaux, appel, messages privés de ce serveur, administration, et fenêtres à part tant que ce serveur est affiché. L'accueil, l'écran « Vos serveurs » et les réglages du client gardent le thème du membre. *Test* : une fonction pure, écran par écran.
- **F509** — Le client garde une copie du thème de chaque serveur : revenir sur un serveur, même hors ligne, montre ses couleurs tout de suite, sans éclair ; son image peut suivre un instant après. Rien n'est retéléchargé si le thème n'a pas changé. L'image n'est demandée que si le serveur est affiché ; quand le thème change en direct, elle arrive jusqu'à 10 secondes après les couleurs, pour ne pas gêner la voix. À la première visite, le thème du membre reste jusqu'à l'arrivée de celui du serveur. Oublier un serveur efface sa copie.
- **F510** — « Ignorer les thèmes des serveurs », dans « Apparence », décoché par défaut : le thème du membre s'applique partout, tout de suite, et plus aucun thème de serveur n'est téléchargé.
- **F511** — Un membre peut toujours sortir d'un thème de serveur illisible : le client s'ouvre sur l'accueil, avec le thème du membre, et les réglages, où se trouve « Ignorer les thèmes des serveurs », ne prennent jamais le thème d'un serveur. *Test* : les deux écrans, avec un thème de serveur dont tous les textes sont invisibles.
- **F512** — Le thème du serveur compte dans le quota total (F259) et dans la vue du stockage, dans aucun quota de membre. Ni la rétention ni les nettoyages n'y touchent. L'ancien est effacé du disque quand il est remplacé ou retiré. Il n'est servi qu'après l'entrée sur le serveur, avec le jeton de la session (F230). Il ne se règle pas dans le fichier de configuration, qui ne le mentionne pas.
- **F513** — Un thème fait pour un format plus ancien, importé ou de serveur, continue de s'appliquer après une mise à jour, sans rien demander à son auteur. Chaque clé ajoutée depuis reprend la valeur d'une clé proche du même thème, désignée dans le code : un texte celle d'un texte, un fond celle d'un fond. Une clé retirée depuis est ignorée. Ajouter, retirer ou changer une clé change le numéro de format et la version du protocole. *Test* : une table de clés fictive avec une clé de plus et une de moins.

### Rôles (ajouts V1.13)

| Action | Membre | Admin |
| --- | --- | --- |
| Choisir, importer, retirer un thème dans son client | Oui | Oui |
| Importer ou retirer le thème du serveur | Non | Oui |
| Ignorer les thèmes des serveurs | Oui | Oui |

### Choix techniques V1.13

| Brique | Choix V1.13 |
| --- | --- |
| Format | TOML, sans nombre à virgule ; couleurs `"#RRGGBB"` ou `"#RRGGBB 72%"` |
| Vérification | Un crate pur `crates/theme`, le même au client et au serveur |
| Fond animé | Taches déjà calculées, déplacées par une minuterie ; pas de moteur d'animation de gpui |
| Polices ajoutées | Instrument Serif 400 et Geist Mono 500 (OFL) |
| Thème de serveur | Valeurs par le WebSocket, image par le transport des fichiers, comme la photo du serveur |

### Exigences non fonctionnelles V1.13

Celles de la V1.12 ne changent pas. Les mesures de consommation sont notées et signalées, avec les replis du plan.

| Exigence | Cible V1.13 |
| --- | --- |
| Fond animé, fenêtre au premier plan | moins de 3 % d'un cœur et de 5 % de la carte graphique en plus |
| Fond animé, fenêtre au second plan ou réduite | aucun dessin |
| Mémoire après 50 changements de thème | stable |
| Changement de thème | moins de 200 ms, sans éclair |
| Voix pendant que 50 membres reçoivent un nouveau thème de serveur, réseau local | inchangée : 0 perte |
| Ports ouverts | inchangé : 1 TCP + 1 UDP |
