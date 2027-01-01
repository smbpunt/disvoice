# Créer un thème

Un thème change l'habillage de Disvoice : couleurs, ombres, police des titres et fond de la fenêtre. Il ne change ni la disposition, ni les textes, ni la taille ou la forme des éléments, ni les sons.

C'est un simple fichier texte. Aucun outil spécial n'est nécessaire.

## 1. En quatre étapes

1. Copiez l'[exemple complet](#2-lexemple-à-copier) dans un éditeur de texte et enregistrez-le, par exemple sous `mon-theme.toml`.
2. Changez le nom (ligne `name`) et quelques couleurs.
3. Dans Disvoice, ouvrez « Réglages », puis « Apparence », puis « Importer un thème », et choisissez votre fichier.
4. Si le fichier est refusé, corrigez les lignes indiquées et recommencez.

Le thème s'ajoute au menu « Thème » et s'applique ; l'aperçu, à côté, montre ses couleurs et son fond. Disvoice garde sa propre copie du thème et de son image : vous pouvez déplacer ou effacer vos fichiers.

Après une modification, importez le fichier à nouveau : un thème de même nom est remplacé quand vous cliquez sur « Remplacer ». S'il n'a pas changé, Disvoice ne demande rien.

Pour retirer un thème, cliquez deux fois, sans vous presser, sur la corbeille à côté de son nom, sous « Thèmes importés ». S'il était choisi, « Système » le remplace.

Quelques conseils pour l'éditeur :

- Enregistrez en texte brut, en UTF-8. Avec TextEdit (macOS), choisissez d'abord « Format », puis « Convertir au format Texte ».
- Gardez les guillemets droits `"`. Les guillemets « » ou “ ” ajoutés par certains logiciels ne sont pas compris.
- Ce qui suit un `#` en dehors des guillemets est un commentaire : Disvoice l'ignore.

## 2. L'exemple à copier

C'est le thème « Néon » de Disvoice sous un autre nom. Il s'importe tel quel.

```toml
# Mon thème, parti de « Néon » : nuit bleutée, jaune discret, traits fins.
format = 1
name = "Néon perso"

[colors]
# Surfaces
background = "#0E0F13"
panel = "#17181E 86%"
card = "#1B1C22"
raised = "#1B1C22 97%"
field = "#1B1C22"
hover = "#FFFFFF 5%"
selected = "#FFFFFF 9%"
overlay = "#000000 62%"
# Traits
border = "#FFFFFF 7%"
border_strong = "#FFFFFF 13%"
divider = "#FFFFFF 6%"
# Textes
text = "#ECEAE3"
body = "#C6C7CE"
secondary = "#B4B6C0"
muted = "#A9ACB8"
faint = "#989CAC"
placeholder = "#989CAC"
# Bouton principal, non-lus
solid = "#ECEAE3"
on_solid = "#15161A"
# Accent
accent = "#F2D54B"
on_accent = "#15161A"
accent_soft = "#F2D54B 9%"
accent_ink = "#F2D54B"
accent_text = "#F2D54B"
accent_edge = "#F2D54B"
# Anneaux de parole
speaking_ring = "#F2D54B"
priority_ring = "#8FB4FF"
# Bouton « Quitter »
leave = "#ECEAE3"
on_leave = "#15161A"
leave_border = "#ECEAE3"
# Mentions
mention = "#F2D54B"
on_mention = "#15161A"
mention_chip = "#262C40"
mention_ink = "#B9C6F2"
mentioned = "#F2D54B 8%"
target = "#B9C6F2 12%"
# Messages
code = "#FFFFFF 7%"
link = "#F2D54B"
spoiler = "#3A3C46"
spoiler_open = "#FFFFFF 8%"
# États
online = "#5CC98F"
online_text = "#7FD9AB"
pending = "#E0A84A"
pending_soft = "#342A18"
pending_ink = "#EBCB8F"
# Alertes, puis suppression
alert = "#FF6F86"
on_alert = "#15161A"
alert_text = "#FF8A9C"
danger = "#D43E56"
on_danger = "#FFFFFF"
danger_text = "#FF8A9C"
# Le reste
self_muted = "#F0A67A"
selection = "#F2D54B 28%"
on_video = "#C6C7CE"
knob_off = "#A9ACB8"

[avatars]
coral = { fill = "#23242C", ink = "#D9DAE0" }
periwinkle = { fill = "#23242C", ink = "#D9DAE0" }
green = { fill = "#23242C", ink = "#D9DAE0" }
sand = { fill = "#23242C", ink = "#D9DAE0" }
violet = { fill = "#23242C", ink = "#D9DAE0" }

[folders]
coral = "#F4A88E"
periwinkle = "#B7C3F5"
green = "#8FD9B4"
sand = "#E6CE97"
violet = "#D3BDF0"

[fonts]
title = "geist"
section = "geist_mono"

[shadows]
panel = { color = "#000000 0%", y = 0, blur = 0, spread = 0 }
card = { color = "#000000 0%", y = 0, blur = 0, spread = 0 }
floating = { color = "#000000 50%", y = 24, blur = 50, spread = -20 }
speaking = { color = "#F2D54B 28%", y = 0, blur = 16, spread = 4 }

[backdrop]
grain = "none"
grid = { color = "#FFFFFF 0%", step = 48 }
lines = { color = "#FFFFFF 2%", step = 4 }
horizon = { color = "#FFFFFF 0%", bottom = 0 }
vignette = "#000000 0%"

[[backdrop.blobs]]
anchor = "top_right"
x = -120
y = -260
width = 820
height = 560
opacity = 100
blur = 20
drift = 40
stops = [
  { color = "#F2D54B 14%", at = 0 },
  { color = "#F2D54B 7%", at = 50 },
  { color = "#F2D54B 0%", at = 100 },
]
```

## 3. Comment écrire les valeurs

Le fichier est rangé en **tables**. Une ligne entre crochets, comme `[colors]`, ouvre une table. Les lignes qui suivent lui appartiennent. Chaque ligne est une **clé**, un signe `=`, puis sa valeur.

| Valeur | Comment l'écrire | Exemple |
| --- | --- | --- |
| Couleur pleine | `#`, puis 6 chiffres ou lettres de A à F, entre guillemets (rouge, vert, bleu) | `"#F2D54B"` |
| Couleur transparente | la même, une espace, puis l'opacité de 0 % à 100 % | `"#F2D54B 14%"` |
| Nombre | entier, sans guillemets ni virgule | `-260` |
| Mot d'une liste | entre guillemets, écrit exactement comme dans la liste | `"geist_mono"` |

- Une couleur à `0%` n'est pas dessinée. C'est ainsi qu'on retire un trait, une ombre ou un motif.
- L'opacité s'écrit sans zéro devant : `5%`, pas `05%`.
- Toutes les clés sont obligatoires, sauf la table de l'[image de fond](#5-limage-de-fond). Une clé inconnue est refusée.
- Les tailles sont en points, l'unité de l'écran.

Le fichier fait 16 Kio au plus.

## 4. Toutes les clés

### Le début du fichier

<!-- keys: . -->
| Clé | Valeur | Ce que c'est |
| --- | --- | --- |
| `format` | `1` | Version du format de thème. Écrivez `1`. |
| `name` | texte | Nom affiché dans le menu. |
| `colors` | table | Les couleurs de l'interface. |
| `avatars` | table | Les couleurs des initiales. |
| `folders` | table | Les couleurs des dossiers. |
| `fonts` | table | Les polices des titres. |
| `shadows` | table | Les ombres et le halo. |
| `backdrop` | table | Le fond de la fenêtre. |

Règles du nom :

- de 1 à 64 caractères, sur une ligne ;
- pas d'espace au début ni à la fin, pas de caractère invisible ;
- deux thèmes importés ont le même nom si seuls changent les majuscules, les accents ou les espaces en double : « Été » et « ete » se remplacent ;
- pas le nom d'un thème de Disvoice : Clair, Light, Sombre, Dark, Néon, Neon, Noir et rouge, Black and Red, Lignes de lumière, Light Lines, Système, System. Là non plus, les majuscules, les accents et les espaces en double ne comptent pas ;
- un émoji composé, comme « ❤️ », est refusé : il contient un caractère invisible. Un émoji simple, comme « 🎉 », passe.

### `[colors]` : les surfaces

Les couleurs transparentes laissent voir ce qu'il y a dessous.

<!-- keys: colors -->
| Clé | Ce qu'elle colore |
| --- | --- |
| `background` | Le fond de la fenêtre, sous tout le reste, et le tour des pastilles d'état. **Couleur pleine obligatoire.** |
| `panel` | Les colonnes et les grands panneaux. |
| `card` | Les cartes : serveurs, accueil, aperçus de liens, fichiers. |
| `raised` | Ce qui flotte : menus, fenêtres de dialogue, info-bulles. Aussi le bloc avec votre pseudo, en bas à gauche. |
| `field` | Les champs de saisie, les boutons discrets, les réactions, le fond d'une barre de progression. |
| `hover` | La ligne sous le pointeur. |
| `selected` | La ligne choisie (canal, conversation, rubrique des réglages), un message en cours de modification, la piste d'un interrupteur éteint ou d'un curseur. |
| `overlay` | Le voile posé derrière une fenêtre de dialogue ou la visionneuse d'images. |

### `[colors]` : les traits

<!-- keys: colors -->
| Clé | Ce qu'elle colore |
| --- | --- |
| `border` | Le contour fin des panneaux, des cartes et des menus. |
| `border_strong` | Le contour des champs et des boutons discrets, la barre d'une citation, le contour d'une carte survolée. |
| `divider` | La ligne qui sépare deux rangées ou un en-tête. |

### `[colors]` : les textes

<!-- keys: colors -->
| Clé | Ce qu'elle colore |
| --- | --- |
| `text` | Le texte principal : titres, noms, curseur de saisie. |
| `body` | Le texte des messages et des paragraphes. |
| `secondary` | Le texte secondaire, les liens d'action au repos. |
| `muted` | Les légendes, les dates, la deuxième phrase d'un titre, les canaux sans nouveauté. |
| `faint` | Les signes discrets : le `#` d'un canal, l'étoile vide. |
| `placeholder` | Le texte d'un champ vide. |

### `[colors]` : l'accent et les boutons

<!-- keys: colors -->
| Clé | Ce qu'elle colore |
| --- | --- |
| `solid` | Le bouton principal, l'onglet ouvert, un petit bouton activé, la pastille des messages non lus, la partie remplie d'une barre de progression. |
| `on_solid` | Le texte posé sur `solid`. |
| `accent` | La couleur qui signe le thème : interrupteur allumé, curseur, coche, étoile de favori, pseudo proposé, repère d'un message qui vous mentionne. |
| `on_accent` | Le texte posé sur `accent`, et le bouton d'un interrupteur allumé. |
| `accent_soft` | Le fond léger du canal vocal où vous êtes, des mentions « en vocal » et du mot trouvé par une recherche. |
| `accent_ink` | Le texte posé sur `accent_soft`. |
| `accent_text` | Le texte en couleur d'accent : un lien d'action survolé, « parle » dans l'appel. |
| `accent_edge` | La petite barre à gauche du canal vocal où vous êtes. |
| `knob_off` | Le bouton d'un interrupteur éteint. |

### `[colors]` : la parole et « Quitter »

<!-- keys: colors -->
| Clé | Ce qu'elle colore |
| --- | --- |
| `speaking_ring` | L'anneau autour de la personne qui parle. |
| `priority_ring` | L'anneau autour d'une personne en parole prioritaire. |
| `leave` | Le fond du bouton « Quitter » de l'appel. |
| `on_leave` | Le texte du bouton « Quitter ». |
| `leave_border` | Le contour du bouton « Quitter ». |

### `[colors]` : les mentions et les messages

<!-- keys: colors -->
| Clé | Ce qu'elle colore |
| --- | --- |
| `mention` | La pastille des mentions et des messages privés non lus. |
| `on_mention` | Le texte de cette pastille. |
| `mention_chip` | Le fond d'un `@pseudo` dans un message. |
| `mention_ink` | Le texte d'un `@pseudo`, et le repère d'un message atteint par un saut. |
| `mentioned` | Le fond d'un message qui vous mentionne. |
| `target` | Le fond d'un message atteint par un saut (recherche, épingle, réponse). |
| `code` | Le fond du code dans un message. |
| `link` | Les liens dans les messages. |
| `spoiler` | Un passage caché (le texte et son fond ont la même couleur). |
| `spoiler_open` | Le fond d'un passage caché une fois révélé. |
| `selection` | Le fond du texte sélectionné dans un champ de saisie. |

### `[colors]` : les états, les erreurs, la suppression

« Alerte » veut dire : quelque chose ne va pas. « Suppression » veut dire : cette action efface ou bannit.

<!-- keys: colors -->
| Clé | Ce qu'elle colore |
| --- | --- |
| `online` | La pastille « en ligne » ou « connecté », le niveau du micro au-dessus du seuil. |
| `online_text` | Le texte « connecté », « en vocal ». |
| `pending` | La pastille « connexion en cours » ou « absent ». |
| `pending_soft` | Le fond du bandeau de reconnexion. |
| `pending_ink` | Un texte d'attente ou d'avertissement. |
| `alert` | Le fond d'un bandeau d'erreur, le bouton d'un micro coupé, la pastille « hors ligne ». |
| `on_alert` | Le texte ou l'icône posés sur `alert`. |
| `alert_text` | Un message d'erreur. |
| `danger` | Les boutons qui suppriment ou bannissent, la pastille « Ne pas déranger ». |
| `on_danger` | Le texte posé sur `danger`. |
| `danger_text` | Les entrées de menu qui suppriment. |
| `self_muted` | L'icône du micro ou du casque que vous avez coupé vous-même. |
| `on_video` | Le texte posé sur le noir autour d'une vidéo (ce noir ne change dans aucun thème), et celui de la visionneuse d'images, posé sur `overlay`. |

### `[avatars]` : les initiales

Elles servent aux personnes sans photo et aux serveurs sans image. Disvoice donne à chacun une des cinq teintes.

<!-- keys: avatars -->
| Clé | Teinte |
| --- | --- |
| `coral` | Première (« corail » dans les thèmes Clair et Sombre). |
| `periwinkle` | Deuxième (pervenche). |
| `green` | Troisième (vert). |
| `sand` | Quatrième (sable). |
| `violet` | Cinquième (violet). |

Chaque teinte s'écrit sur une ligne, avec deux couleurs **pleines** : `coral = { fill = "#23242C", ink = "#D9DAE0" }`.

<!-- keys: avatars.coral avatars.periwinkle avatars.green avatars.sand avatars.violet -->
| Clé | Ce qu'elle colore |
| --- | --- |
| `fill` | Le fond de la pastille. |
| `ink` | Les initiales. |

Les noms des teintes ne vous obligent à rien : les cinq peuvent être grises, comme dans « Néon ».

### `[folders]` : les dossiers de serveurs

La couleur qu'on choisit pour un dossier, parmi cinq. Des couleurs **pleines**.

<!-- keys: folders -->
| Clé | Ce qu'elle colore |
| --- | --- |
| `coral` | La couleur de dossier « corail ». |
| `periwinkle` | La couleur de dossier « pervenche ». |
| `green` | La couleur de dossier « vert ». |
| `sand` | La couleur de dossier « sable ». |
| `violet` | La couleur de dossier « violet ». |

### `[fonts]` : les polices

Le reste du texte ne change pas, ni la taille des titres. L'épaisseur des lettres dépend de la police et ne se règle pas.

<!-- keys: fonts -->
| Clé | Valeurs possibles | Ce qu'elle change |
| --- | --- | --- |
| `title` | `"geist"`, `"geist_mono"`, `"instrument_serif"` | Les titres des pages, des fenêtres et des dossiers, le nom du canal dans l'appel. |
| `section` | `"geist"`, `"geist_mono"` | Les titres de section en majuscules, les libellés des champs et l'état des groupes de réglages. |

`geist` est la police habituelle, `geist_mono` a des lettres de même largeur, `instrument_serif` a des empattements.

### `[shadows]` : les ombres et le halo

<!-- keys: shadows -->
| Clé | Ce qu'elle entoure |
| --- | --- |
| `panel` | Les panneaux. |
| `card` | Les cartes, les info-bulles, les boutons des curseurs et des interrupteurs. |
| `floating` | Les menus et les fenêtres de dialogue. |
| `speaking` | Le halo de la personne qui parle, dans la vue d'appel. |

Chaque ombre s'écrit sur une ligne : `card = { color = "#000000 30%", y = 10, blur = 30, spread = -18 }`.

<!-- keys: shadows.panel shadows.card shadows.floating shadows.speaking -->
| Clé | Valeur | Ce qu'elle règle |
| --- | --- | --- |
| `color` | couleur | La couleur de l'ombre. À `0%`, pas d'ombre. |
| `y` | −40 à 40 | Décalage vers le bas. Un nombre négatif la remonte. |
| `blur` | 0 à 60 | Le flou. 0 donne un bord net. |
| `spread` | −40 à 20 | Étalement : positif, l'ombre dépasse de l'élément ; négatif, elle se resserre. |

Pour le halo, un grand flou ou un grand étalement teinte les voisins. Réglage conseillé : `blur = 16`, `spread = 4`.

### `[backdrop]` : le fond de la fenêtre

Sur la couleur `background`, on peut ajouter des taches de couleur, des motifs et une image.

<!-- keys: backdrop -->
| Clé | Valeur | Ce que c'est |
| --- | --- | --- |
| `grain` | `"none"`, `"light"`, `"dark"` | Une texture fine. `light` pour un fond clair, `dark` pour un fond sombre. |
| `grid` | table | Un quadrillage. |
| `lines` | table | Des lignes horizontales. |
| `horizon` | table | Un trait horizontal, fondu aux deux bouts. |
| `vignette` | couleur | La teinte des bords de la fenêtre. À `0%`, rien. |
| `blobs` | 0 à 4 tables | Les taches de couleur. Sans tache, écrivez `blobs = []`. |
| `image` | table, facultative | Une image de fond : voir [plus bas](#5-limage-de-fond). |

Le grain `dark` ne se voit pas si l'une des trois composantes de `background` vaut 0 (par exemple `#000000` ou `#001020`).

Le quadrillage et les lignes :

<!-- keys: backdrop.grid backdrop.lines -->
| Clé | Valeur | Ce qu'elle règle |
| --- | --- | --- |
| `color` | couleur | La couleur des traits. À `0%`, rien. |
| `step` | 4 à 200 | La distance entre deux traits. |

Le trait d'horizon :

<!-- keys: backdrop.horizon -->
| Clé | Valeur | Ce qu'elle règle |
| --- | --- | --- |
| `color` | couleur | La couleur du trait. À `0%`, rien. |
| `bottom` | 0 à 1000 | La distance au bas de la fenêtre. |

### `[[backdrop.blobs]]` : les taches de couleur

Une tache est un ovale flou, dont la couleur va du centre vers le bord. Chaque tache commence par sa propre ligne `[[backdrop.blobs]]`, à doubles crochets. Quatre au plus.

<!-- keys: backdrop.blobs -->
| Clé | Valeur | Ce qu'elle règle |
| --- | --- | --- |
| `anchor` | `"top_left"`, `"top_right"`, `"bottom_left"`, `"bottom_right"`, `"top_center"`, `"bottom_center"` | Le coin ou le milieu de bord auquel la tache est accrochée : haut gauche, haut droite, bas gauche, bas droite, milieu du haut, milieu du bas. |
| `x` | −2000 à 2000 | Depuis un coin : distance au bord gauche ou droit. Depuis un milieu : décalage vers la droite. Un nombre négatif sort de la fenêtre (coin) ou va à gauche (milieu). |
| `y` | −2000 à 2000 | Distance au bord du haut ou du bas. Un nombre négatif sort de la fenêtre. |
| `width` | 100 à 2000 | La largeur. |
| `height` | 100 à 2000 | La hauteur. |
| `opacity` | 0 à 100 | L'opacité de toute la tache, en plus de celle de ses couleurs. |
| `blur` | 0 à 60 | Le flou. 0 : aucun. |
| `drift` | 0 à 60 | La distance dont la tache peut se déplacer, lentement. 0 : elle reste immobile. |
| `stops` | 3 tables | Les trois couleurs du dégradé. |

Les trois couleurs du dégradé s'écrivent ainsi :

```toml
stops = [
  { color = "#F2D54B 14%", at = 0 },
  { color = "#F2D54B 7%", at = 50 },
  { color = "#F2D54B 0%", at = 100 },
]
```

<!-- keys: backdrop.blobs.stops -->
| Clé | Valeur | Ce qu'elle règle |
| --- | --- | --- |
| `color` | couleur | La couleur à cet endroit. |
| `at` | 0 à 100 | La place : 0 au centre, 100 au bord. Les trois nombres doivent aller en augmentant. |

Seules les taches bougent. Le quadrillage, les lignes et l'image restent fixes : un thème sans tache ne bouge pas. « Fond fixe », dans « Apparence », arrête les taches de tous les thèmes.

## 5. L'image de fond

Posez l'image **dans le même dossier que le fichier du thème**, puis, dans l'exemple, remplacez tout le bloc `[[backdrop.blobs]]`, jusqu'à la fin du fichier, par ceci :

```toml
blobs = []

[backdrop.image]
file = "fond.png"
veil = "#0E0F13 90%"
```

Sans tache et avec ce voile, les textes de l'exemple restent lisibles sur n'importe quelle image. Vous pouvez garder la tache ou alléger le voile si l'image est sombre ; sinon, Disvoice affichera des [avertissements](#6-garder-les-textes-lisibles).

<!-- keys: backdrop.image -->
| Clé | Valeur | Ce que c'est |
| --- | --- | --- |
| `file` | nom de fichier | Le nom de l'image, sans dossier ni adresse. |
| `veil` | couleur, 30 % au moins | Un voile posé sur l'image, pour que les textes restent lisibles. |

- Formats acceptés : PNG, JPEG ou WebP.
- Au plus 8 Mio et 32 millions de pixels.
- Disvoice réduit l'image : 2 560 pixels de côté au plus, et pas plus de surface qu'une image de 2 560 × 1 440 (une image carrée est donc réduite à 1 920 × 1 920). La copie gardée pèse 1 Mio au plus, sans les métadonnées (date, lieu de la photo).
- Une image transparente est posée sur la couleur `background`.
- L'image remplit la fenêtre sans être déformée. Ses bords peuvent donc être coupés.
- Le nom du fichier ne doit contenir aucun de ces caractères : `/ \ : * ? " < > |`. Certains noms réservés par Windows (`CON`, `NUL`, `COM1`…) sont refusés.

On ne choisit que le fichier du thème : Disvoice va chercher l'image à côté. Il ne suit pas un lien symbolique : posez l'image elle-même.

## 6. Garder les textes lisibles

À l'import, Disvoice mesure le contraste de chaque texte avec ce qu'il recouvre : panneaux transparents, ombres, halo, taches, vignette et image compris. En dessous de 4,5 pour 1, il affiche un avertissement par couleur, avec l'endroit le plus défavorable. Le thème s'importe quand même.

Les couleurs des rôles ne se règlent pas : Disvoice les adapte au thème pour que les pseudos restent lisibles, au mieux si aucune couleur n'atteint 4,5 pour 1.

Pour corriger un avertissement :

- éclaircissez le texte sur un fond sombre, assombrissez-le sur un fond clair ;
- baissez l'opacité des taches, ou celle du halo (`speaking`) ;
- épaississez le voile de l'image (par exemple `90%`).

## 7. Quand le fichier est refusé

Disvoice affiche par exemple « Le thème n'est pas importé, rien n'a changé. 1 problème à corriger dans le fichier. », puis tous les problèmes d'un coup, chacun avec sa ligne et sa clé (« Ligne 12, colors.text »). Au-delà de 50, il compte les autres.

| Message | Précisions |
| --- | --- |
| Le fichier dépasse 16 Kio. Retirez des commentaires. | Signalé seul. |
| Le fichier est mal écrit ici : guillemet, crochet ou accolade oublié, clé écrite deux fois, texte sur plusieurs lignes, ou fichier qui n'est pas enregistré en UTF-8. | Signalé seul : les autres problèmes apparaissent une fois celui-ci corrigé. |
| Ce thème a été fait pour une version plus récente de Disvoice. Mettez Disvoice à jour. | Signalé seul. Le numéro est celui de la ligne `format`. |
| Cette clé manque. Ajoutez-la avec sa valeur. | L'exemple montre où. La ligne indiquée est celle de la table. |
| Disvoice ne connaît pas cette clé. Vérifiez son orthographe et sa place dans le fichier. | Une clé écrite dans la mauvaise table est inconnue elle aussi. |
| Il faut un texte, entre guillemets droits. | Les couleurs aussi s'écrivent entre guillemets. |
| Il faut un nombre entier, sans guillemets ni virgule. | |
| Il faut un groupe de clés, et non une valeur seule. | Une table : `[colors]`, ou `{ color = "#000000 0%", step = 48 }`. |
| Il faut une liste de groupes de clés, entre crochets. | Les taches et leurs couleurs. Sans tache : `blobs = []`. |
| Couleur mal écrite. Écrivez-la comme "#F2D54B" ou "#F2D54B 72%", avec une seule espace. | |
| Cette couleur doit être pleine : retirez le pourcentage. | `background`, les initiales et les dossiers. |
| Le voile posé sur l'image est trop léger : mettez au moins 30 %. | |
| Ce nombre doit être compris entre -40 et 20. | Avec les bornes de la clé en cause. |
| Il en faut entre 0 et 4. | Les taches. |
| Il en faut 3. | Les couleurs d'une tache. |
| Mot inconnu. Choisissez parmi : geist, geist_mono. | Police, ancrage ou grain, avec la liste de la clé en cause. |
| Les nombres « at » doivent augmenter d'une couleur à la suivante. | |
| Le nom du thème doit faire de 1 à 64 caractères. | |
| Le nom du thème contient un caractère invisible, ou commence ou finit par une espace. | Un émoji composé contient un caractère invisible. |
| Ce nom est celui d'un thème de Disvoice. Choisissez-en un autre. | |
| Écrivez seulement le nom du fichier de l'image, sans dossier, sans adresse et sans caractère interdit. | |
| Image introuvable ou illisible. Posez-la à côté du fichier du thème, sous ce nom exact ; un raccourci vers elle ne suffit pas. | |
| Ce fichier n'est pas une image PNG, JPEG ou WebP, ou il est abîmé. | |
| Cette image dépasse 8 Mio. | |
| Cette image dépasse 32 millions de pixels. | |

D'autres refus ne viennent pas du contenu du fichier :

- « Le thème n'est pas importé, rien n'a changé. Disvoice n'arrive pas à lire ce fichier » : vérifiez qu'il existe encore et que vous avez le droit de l'ouvrir.
- « Le thème n'est pas importé, rien n'a changé. Ce que vous avez choisi n'est pas un fichier. »
- « Le thème n'est pas importé, rien n'a changé. Vous avez déjà 32 thèmes importés, le maximum. Retirez-en un, puis recommencez. » Remplacer un thème reste possible.
- « Le thème n'est pas importé, rien n'a changé. Disvoice n'a pas réussi à le préparer ; le fichier n'est pas en cause. Réessayez. »
- « Le thème n'est pas importé, rien n'a changé. Disvoice n'a pas pu l'enregistrer sur le disque » : il est plein ou protégé. L'ancien thème de même nom, s'il y en a un, reste en place.

## 8. Quand un thème importé ne marche plus

Un thème importé peut devenir illisible plus tard. Il reste dans le menu, grisé, avec la raison. S'il était choisi, « Système » s'applique en attendant, et votre choix est gardé.

| Dans le menu | Sous « Thèmes importés » |
| --- | --- |
| Fichier abîmé | Le fichier gardé par Disvoice est abîmé ou illisible. Importez ce thème à nouveau, ou retirez-le. |
| Fichier trop lourd | Le fichier gardé par Disvoice est anormalement lourd. Importez ce thème à nouveau, ou retirez-le. |
| Version plus récente | Ce thème a été importé par une version plus récente de Disvoice. Mettez Disvoice à jour, ou retirez-le. |
| Un thème de trop | Il y a plus de 32 thèmes importés, le maximum. Retirez-en un, puis relancez Disvoice. |

## 9. Le thème d'un serveur

Un serveur peut avoir son propre thème. Il s'applique tant que ce serveur est à l'écran, avec les fenêtres à part. L'accueil, « Vos serveurs » et les réglages gardent toujours le vôtre.

Pour garder votre thème partout, cochez « Ignorer les thèmes des serveurs », dans « Apparence ».

### Donner un thème à votre serveur

Il faut être admin du serveur.

1. Cliquez sur le nom du serveur, puis sur « Administration », onglet « Thème ».
2. Cliquez sur « Importer un thème » et choisissez votre fichier `.toml`, son image à côté. S'il a des problèmes, ils s'affichent comme au point 7 et rien n'est envoyé.
3. Regardez l'aperçu, puis cliquez sur « Donner au serveur ». Tous les membres connectés le voient aussitôt.

« Remplacer le thème » en donne un autre. La corbeille « Retirer le thème », en deux clics, rend à chacun le sien.

Donner un thème au serveur ne l'ajoute pas à vos thèmes importés.

| Ce que dit Disvoice | Que faire |
| --- | --- |
| Le serveur n'a plus de place pour l'image | Retirez d'abord le thème en place : son image compte tant qu'elle n'est pas remplacée. Puis cliquez sur « Réessayer ». |
| La connexion a été coupée | Regardez quel thème est en place, puis cliquez sur « Réessayer » s'il le faut. |
