# Disvoice V1.13 — Décisions et mesures

Partie V1.13 de [DECISIONS.md](../DECISIONS.md).

## V1.13 — ce que l'analyse a trouvé (24/12/2026)

Lecture seule, par deux sous-agents (interface ; serveur et protocole), puis relecture des points critiques par la session principale. Aucun build, test ni client lancé. Tout ce qui suit a été lu dans le code, dans la source de gpui 0.2.2 ou dans une page officielle ; ce qui est déduit ou supposé est signalé.

**Client**

- **Aucune couleur n'est écrite dans une vue** (test `client-core/tests/f156_style.rs`). Le travail est dans `client/src/theme/`, le fond et les endroits où une clé porte deux sens. 65 fichiers hors `theme/` lisent une couleur.
- **Cinq clés portent deux sens.** `danger` sert à la suppression et à l'alerte ; « Quitter » (`views/call_bar.rs`) est un bouton principal ordinaire ; parole et parole prioritaire ont la même couleur d'anneau (`widgets.rs`, `speaking_ring`) ; `tints` sert aux initiales, aux tuiles et aux couleurs de dossier (`servers/folder.rs`) ; le bouton d'un interrupteur éteint a la couleur du texte posé sur l'accent, invisible avec un accent jaune (1,29:1, calculé).
- **Endroits où `danger` veut dire alerte**, à passer à `alert` (relevé avant la V1.12, à refaire) : `main_area.rs:106`, `admin_storage.rs:324`, `widgets.rs` (bouton d'icône en alerte, pastille hors ligne, `error_text`), `composer.rs:115`, `controls.rs:248`, `call_bar.rs:109`, `call.rs:133`, `member_card.rs:81`, `logs.rs:102`, `participants.rs:72`, `search_results.rs:210`. Restent `danger` : `controls.rs:83`, le bouton de suppression, `message_actions.rs:170`, `members.rs:109`, `servers/folder.rs:200`, la pastille « Ne pas déranger ».
- **gpui redessine toute la fenêtre à chaque image**, sous Metal comme sous DirectX, même si une seule entité change. `request_animation_frame` et `with_animation` suivent la cadence de l'écran.
- **Fenêtre couverte** : macOS ne la dessine plus, Windows oui, sauf réduite. D'où la règle sur la fenêtre active.
- **`drop_image` appelé deux fois** pour une même image peut libérer une texture encore utilisée : la clé reste dans l'atlas tant que d'autres images partagent la texture (`metal_atlas.rs`, `remove`).
- **Le thème appliqué est global**, le même pour toutes les fenêtres (`ActiveTheme`).
- **`AppModel::selected()` rend le serveur pendant que les réglages sont ouverts** : la règle de F508 doit regarder aussi le panneau.
- **Le client s'ouvre toujours sur l'accueil**, et aucun raccourci clavier n'ouvre les réglages.
- **« Clair » et « Sombre » ont trois couleurs sous 4,5:1** (`faint` 3,14, `placeholder` 3,68, blanc sur corail 3,77, calculés). Ils ne changent pas : la spec demande des ajustements pour les textes de la maquette seulement.
- **Impossible avec gpui 0.2.2** : lettres espacées, texte lumineux, ombre intérieure, flou derrière un panneau. La maquette en montre, la spec n'en demande pas.

**Serveur**

- **Une trame fait 64 Kio au plus dans les deux sens**, et `view_refreshed` renvoie tout l'instantané : les valeurs d'un thème n'y ont pas leur place.
- **Modèle le plus proche** : la photo du serveur (V1.8). Trois différences : l'image n'est pas carrée, elle dépasse les 256 Kio de `GET /avatars/`, et les valeurs sont un texte (`ConfigText`).
- **Table `uploads`** : sa contrainte nomme les cibles permises ; il faut la reconstruire, comme en `0020`.
- **Ordre des annonces** : celles de la photo ne sont pas ordonnées ; celles de l'atténuation le sont (`Announcements::in_turn`, où `view_refreshed` attend aussi).
- **serde s'arrête à la première erreur**, et la configuration du serveur aussi : la liste complète de F500 demande un parcours clé par clé.
- **Le serveur décode déjà des images**, pour les aperçus de liens et le dossier de GIF, jamais pour un envoi.
- **`backups/` ne copie que la base** : une base restaurée peut nommer une image absente, comme pour la photo.

## V1.13 — choix techniques

**Format et vérification**

- **Nouveau crate pur `crates/theme`** (`disvoice-theme`), sur le modèle de `crates/text` : clés, types validés, lecture, liste des problèmes, contraste, bornes de l'image, les cinq thèmes en `include_str!`. Dépendances : `toml_edit` et `thiserror`, déjà dans `Cargo.lock`. Ni gpui, ni `image`, ni serde, aucune E/S. Pris en option par `client-core`, donc absent du MCP et du bot. `crates/protocol` ne le connaît pas : il transporte un texte borné.
- **Opacités en pourcentage** (`"#20212A 72%"`), pas en `#RRGGBBAA`, où 72 % deviendrait 72,16 %. Toutes les opacités actuelles des couleurs, des ombres et des arrêts de taches sont des pourcentages entiers, et `n / 100` en `f32` est exactement le littéral du code (vérifié pour 0 à 99). C'est ce qui permet F493. Les taches de « Sombre » sont celles de « Clair » à moitié opaques (`opacity()` de `backdrop/blobs.rs`, 37,5 % par exemple) : la tache a donc sa propre clé `opacity`, 100 en « Clair », 50 en « Sombre », et le calcul reste celui du code.
- **Aucun nombre à virgule** dans le format : ni `NaN` ni infini.
- **Graisse déduite de la police** (Geist 600, Geist Mono 500, Instrument Serif 400) : pas de combinaison invalide.
- **Image à côté du fichier**, nommée sans chemin (`file = "fond.png"`). Écartés : archive (dépendance et surface d'attaque au serveur), base64 dans le TOML.
- **Numéro de format obligatoire** (`format = 1`). Chaque clé ajoutée plus tard porte dans le code son format d'arrivée et la clé existante qu'elle reprend ; un fichier plus ancien est complété ainsi à la lecture. Exception à « pas de compatibilité », voulue par Bastien (24/12/2026) : un thème appartient à son auteur. Une couleur de secours unique est écartée : un texte et son fond pourraient la prendre tous les deux. Un test figé lie la liste des clés et des bornes à `PROTOCOL_VERSION` ; il vit dans `crates/server`, qui connaît les deux crates.

| Table | Contenu | Bornes |
| --- | --- | --- |
| racine | `format = 1`, `name` | F499 |
| `[colors]` | les clés du tableau ci-dessous, sauf `avatar`, `avatar_ink` et `shadow` | couleur |
| `[avatars]` | `coral`, `periwinkle`, `green`, `sand`, `violet` = `{ fill, ink }` | couleurs pleines |
| `[folders]` | les cinq mêmes noms | couleurs pleines |
| `[fonts]` | `title` : `geist`, `geist_mono`, `instrument_serif` ; `section` : `geist`, `geist_mono` | liste fermée |
| `[shadows]` | `panel`, `card`, `floating`, `speaking` = `{ color, y, blur, spread }` | y −40 à 40, flou 0 à 60, étalement −40 à 20 ; 0 % = pas d'ombre |
| `[backdrop]` | `grain` : `none`, `light`, `dark` ; `grid` et `lines` = `{ color, step }` ; `horizon` = `{ color, bottom }`, trait d'un point fondu aux deux bouts ; `vignette` : couleur des bords | pas 4 à 200 ; `bottom` 0 à 1 000 ; 0 % = absent |
| `[[backdrop.blobs]]` | `anchor` (quatre coins, `top_center`, `bottom_center`), `x`, `y`, `width`, `height`, `opacity`, `blur`, `drift`, trois arrêts `{ color, at }` | 0 à 4 taches ; `x`, `y` −2 000 à 2 000 (distance au bord ancré, ou écart au centre) ; côtés 100 à 2 000 ; `opacity` 0 à 100 ; flou 0 à 60, 0 = aucun flou, à traiter à part (`blur()` diviserait par zéro) ; dérive 0 à 60 ; `at` de 0 à 100, strictement croissants |
| `[backdrop.image]` | facultative : `file`, `veil` | nom simple ; voile de 30 % au moins |

Non réglables, écrits dans la documentation : noir autour d'une vidéo, tailles, graisses, rayons, espacements, formes.

**Client**

- **« Clair » et « Sombre » d'abord** : T190 fait passer le client sur les fichiers de thème **sans aucun changement visible**, avant tout le reste. Une régression se voit alors seule.
- **`Appearance { Light, Dark }` ne désigne plus que le thème du système.** Le modèle publie le thème à appliquer, la vue ne décide rien.
- **Clés ajoutées** : `alert`, `on_alert`, `alert_text`, `leave`, `on_leave`, `leave_border`, `speaking_ring`, `priority_ring`, `knob_off`, `accent_edge` (barre fine du salon où l'on est), dossiers à part des initiales.
- **Fond animé** : les taches, déjà calculées en images, sont déplacées de 40 points au plus sur 24 secondes par une minuterie à 12 images par seconde, sur le modèle de `text_input/blink.rs`. Position : fonction pure du temps de mouvement **cumulé** (il ne court pas pendant un arrêt, sinon le fond saute à la reprise), dans `client-core`. Grille, lignes, grain et image ne bougent pas : gpui arrondit au pixel, une grille mobile sauterait.
- **Grain** calculé pour chaque thème, sur sa couleur de fond (`backdrop/grain.rs` en dépend déjà), et non plus une fois pour deux.
- **Fenêtre active** (`is_window_active`) : couvre cachée, réduite et au second plan, sur les deux systèmes.
- **Moins d'animations** : `accessibilityDisplayShouldReduceMotion` sous macOS, `SPI_GETCLIENTAREAANIMATION` sous Windows, les deux déjà dans nos dépendances (l'option `NSWorkspace` d'`objc2-app-kit` est à activer). Relu à chaque retour au premier plan : changer ce réglage oblige à quitter Disvoice, donc aucun observateur. Que l'interrupteur « Effets d'animation » de Windows 11 pilote cette valeur est supposé, à essayer.
- **Halo de parole** sur les grands avatars de l'appel seulement ; dans la liste des canaux, il déborderait sur les voisins.
- **Image de fond** décodée par `files/display/still.rs`, une seule texture (environ 15 Mo en 16:9, 26 Mo en carré, comptés deux fois). `crates/theme` ne la décode pas : `client-core` lui donne la couleur la plus claire et la plus sombre de l'image réduite, pour F501. Libérée une seule fois, par la vue qui la dessine, sur le modèle de `attachments/cache.rs`.
- **Deux fonds prêts** pour les taches et motifs, celui du membre et celui du dernier serveur affiché ; **une seule image de fond en mémoire**, celle du thème appliqué, pour tenir la cible de 150 Mo du client.
- **Import** dans `themes/<id>/`, `id` tiré du contenu, écriture dans un dossier temporaire puis renommage. Remplacé par X18.

**Serveur**

- **Protocole 13, migration `0025`.** L'instantané ne porte qu'un identifiant ; les valeurs se demandent, l'image se télécharge.
- **La liste des problèmes ne passe pas par le protocole.** Le client de l'admin vérifie avec le même code avant d'envoyer ; le serveur revérifie et ne rend qu'un code. Une version de protocole différente est déjà refusée à la connexion, donc les deux codes sont toujours les mêmes.
- **Image préparée par le client de l'admin**, PNG ou JPEG seulement sur le réseau. Le serveur lit le poids, la signature et l'en-tête, pas les pixels. Une image tronquée peut donc passer : les membres ont alors le thème sans son image. Repli plus strict : le décodeur borné des aperçus de liens.
- **Annonces dans le même tour que l'atténuation**, puisque l'instantané porte le thème.
- **Rôle relu dans le registre** (`current_role`), pas celui de la session.
- **Débit** : 50 membres × 1 Mio au même moment prendraient environ 4 secondes à 100 Mbit/s et 42 à 10 Mbit/s (calculé), au détriment de la voix. L'image n'est demandée que si le serveur est affiché, après une attente au hasard de 0 à 10 secondes quand le thème change en direct.

**Dépendances ajoutées** : aucune nouvelle dans `Cargo.lock` ; `toml_edit` arrive dans `client-core`. **Polices à télécharger** : Instrument Serif 400 (environ 70 Ko) et Geist Mono Medium (environ 150 Ko, même dépôt que Geist).

**Écarté** : CSS ; un thème par fenêtre (89 fichiers à toucher) ; fondu entre deux thèmes ; couche du système sous la fenêtre pour l'animation ; outil MCP ou bot pour le thème.

## V1.13 — valeurs des trois thèmes

Point de départ, relevé sur la maquette puis ajusté : 352 couples par thème calculés, sur le fond nu et sur la tache la plus forte, tous à 4,5:1 pour les textes et 3:1 pour les pastilles et anneaux. Les traits d'un point (grille, lignes, horizon) ne sont pas comptés : là où un texte discret croise un trait de la grille de « Lignes de lumière », le contraste tombe à 4,15 (3,69 aux croisements). À régler à l'œil sans descendre sous ces seuils. Couleurs de dossier dans les trois : `#F4A88E`, `#B7C3F5`, `#8FD9B4`, `#E6CE97`, `#D3BDF0`. `avatar` et `avatar_ink` valent pour les cinq teintes ; `shadow` est la couleur des ombres.

| Clé | Néon | Noir et rouge | Lignes de lumière |
| --- | --- | --- | --- |
| `background` | #0E0F13 | #0B0A0B | #05070C |
| `panel` | #17181E 86% | #151314 90% | #080C14 82% |
| `card` | #1B1C22 | #181617 | #0B111B |
| `raised` | #1B1C22 97% | #1B1819 97% | #0D1420 97% |
| `field` | #1B1C22 | #181617 | #0B111B |
| `hover` | #FFFFFF 5% | #FFFFFF 5% | #5FDFFF 6% |
| `selected` | #FFFFFF 9% | #FFFFFF 8% | #5FDFFF 11% |
| `overlay` | #000000 62% | #000000 62% | #000000 62% |
| `border` | #FFFFFF 7% | #FFFFFF 6% | #6ED7FF 22% |
| `border_strong` | #FFFFFF 13% | #FFFFFF 12% | #6ED7FF 34% |
| `divider` | #FFFFFF 6% | #FFFFFF 6% | #6ED7FF 14% |
| `text` | #ECEAE3 | #EFE9E4 | #E4EEF5 |
| `body` | #C6C7CE | #C9C1BC | #BCCAD6 |
| `secondary` | #B4B6C0 | #BAB1AB | #ABBBC9 |
| `muted` | #A9ACB8 | #A39A95 | #9AABBA |
| `faint` | #989CAC | #9A918C | #8A9BAC |
| `placeholder` | #989CAC | #9A918C | #8A9BAC |
| `solid` | #ECEAE3 | #EFE9E4 | #E4EEF5 |
| `on_solid` | #15161A | #161314 | #0A111A |
| `accent` | #F2D54B | #D7303D | #5FDFFF |
| `on_accent` | #15161A | #FFFFFF | #06121A |
| `accent_soft` | #F2D54B 9% | #D7303D 12% | #5FDFFF 7% |
| `accent_ink` | #F2D54B | #F5EFEA | #9BEBFF |
| `accent_text` | #F2D54B | #F2707A | #7FE6FF |
| `speaking_ring` | #F2D54B | #D7303D | #5FDFFF |
| `priority_ring` | #8FB4FF | #F5EFEA | #FFC46B |
| `leave` | #ECEAE3 | #D7303D | #FF7B5C 0% |
| `on_leave` | #15161A | #FFFFFF | #FFB4A2 |
| `leave_border` | #ECEAE3 | #D7303D | #FF7B5C 60% |
| `mention` | #F2D54B | #D7303D | #5FDFFF |
| `on_mention` | #15161A | #FFFFFF | #06121A |
| `mention_chip` | #262C40 | #2C2826 | #14233C |
| `mention_ink` | #B9C6F2 | #E6DAD0 | #A9C8FF |
| `mentioned` | #F2D54B 8% | #D7303D 10% | #5FDFFF 8% |
| `target` | #B9C6F2 12% | #E6DAD0 11% | #A9C8FF 13% |
| `code` | #FFFFFF 7% | #FFFFFF 7% | #6ED7FF 9% |
| `link` | #F2D54B | #F58790 | #7FE6FF |
| `spoiler` | #3A3C46 | #3B3634 | #2A3A4B |
| `spoiler_open` | #FFFFFF 8% | #FFFFFF 8% | #6ED7FF 10% |
| `online` | #5CC98F | #62B58C | #56D6A0 |
| `online_text` | #7FD9AB | #84CBA6 | #7BE3B8 |
| `pending` | #E0A84A | #D8C48A | #F2B45A |
| `pending_soft` | #342A18 | #2C2719 | #2C2413 |
| `pending_ink` | #EBCB8F | #E2D3A6 | #F3CF92 |
| `alert` | #FF6F86 | #E9A23B | #FF7B5C |
| `on_alert` | #15161A | #161314 | #14100E |
| `alert_text` | #FF8A9C | #E9A23B | #FF8D72 |
| `danger` | #D43E56 | #C42B37 | #CF402C |
| `on_danger` | #FFFFFF | #FFFFFF | #FFFFFF |
| `danger_text` | #FF8A9C | #F2707A | #FF8D72 |
| `self_muted` | #F0A67A | #D8C48A | #F3CF92 |
| `selection` | #F2D54B 28% | #D7303D 38% | #5FDFFF 28% |
| `on_video` | #C6C7CE | #C9C1BC | #BCCAD6 |
| `shadow` | #000000 | #000000 | #50C8FF |
| `avatar` | #23242C | #221F20 | #0E1622 |
| `avatar_ink` | #D9DAE0 | #DED6D1 | #D6E4EE |
| `knob_off` | #A9ACB8 | #A39A95 | #9AABBA |
| `accent_edge` | #F2D54B | #D7303D | #5FDFFF |

Fonds, en points :

| | Néon | Noir et rouge | Lignes de lumière |
| --- | --- | --- | --- |
| Tache | haut −260, droite −120, 820 × 560, `#F2D54B` 14 % vers 0, flou 20 | bas centré, bas −320, écart +70, 1 000 × 620, `#961420` 32 % vers 0, flou 30 | bas centré, bas −380, écart 0, 1 150 × 600, `#3CAAFF` 22 % vers 0, flou 24 |
| Motif | lignes `#FFFFFF` 2 %, pas 4 | vignette noire 45 % | grille `#5FDFFF` 5 %, pas 48 ; horizon `#5FDFFF` 40 %, à 140 du bas |
| Halo de parole | `#F2D54B` 28 %, flou 44, étalement 8 | `#D7303D` 32 %, idem | `#5FDFFF` 38 %, idem |
| Ombre des panneaux (`panel`) | aucune | aucune | `#50C8FF` 7 %, flou 24 |
| Ombre des cartes (`card`) | aucune | `#000000` 30 %, y 10, flou 30, étalement −18 | `#50C8FF` 10 %, flou 30 |
| Ombre des menus (`floating`) | `#000000` 50 %, y 24, flou 50, étalement −20 | idem | idem |
| Grain | aucun | aucun | aucun |
| Taches : opacité, dérive, arrêts | 100 % ; 40 ; à 0, 50 et 100, celui du milieu à la moitié de l'opacité | idem | idem |
| Titres / sections | Geist / Geist Mono | Instrument Serif / Geist | Geist / Geist Mono |

Les taches de la maquette sont placées en pourcentage de la largeur ; l'ancrage centré en est l'équivalent à 1 440 points.

« Clair » et « Sombre » prennent pour les clés ajoutées les valeurs qui donnent l'image d'aujourd'hui, sauf `priority_ring` : `#2E3C82` et `#B7C3F5`, la pervenche déjà présente.

Écarts voulus avec la maquette :

- **Noir et rouge** : le rouge `#D7303D` ne fait que 3,89:1 en texte ; les textes rouges prennent `#F2707A`, les liens `#F58790` (X1). « En attente » passe au sable, sinon il se confond avec les alertes orange.
- **`faint` et `placeholder`** éclaircis : la maquette ne tenait pas sur une ligne survolée ou choisie.
- **Néon** : tache à 14 % au lieu de 16 %, pour que le rouge de « Ne pas déranger » reste à 3:1.
- **Lignes de lumière** : le contour du salon où l'on est devient la barre fine de gauche, comme dans les deux autres.
- **Titre serif** : 34 points, comme aujourd'hui, et non 42 ; la taille ne change pas.

## V1.13 — choix de cadrage

Faits en découpant, là où la spec ne disait rien. Présentés à Bastien le 24/12/2026 : C9 et C12 sont changés par ses réponses, les autres sont gardés sans objection. Il a aussi accepté le téléchargement d'Instrument Serif 400 et de Geist Mono Medium.

- **C1** — L'image de fond est un second fichier, posé à côté du fichier du thème, qui la nomme. On ne choisit que le premier (F502).
- **C2** — Tuiles de serveur sans image grises elles aussi dans les trois thèmes ; les couleurs de dossier restent (F491).
- **C3** — L'anneau d'un prioritaire devient pervenche en « Clair » et « Sombre » : seule différence visible dans ces deux thèmes. La spec le demande « dans chaque thème » (F493).
- **C4** — L'écran d'administration et les messages privés d'un serveur prennent son thème (F508).
- **C5** — Une fenêtre de partage à part suit la fenêtre principale : elle change de thème si l'on passe à un autre serveur ou à l'accueil (F508).
- **C6** — Le thème du serveur n'a aucune clé dans `disvoice.toml`, contre l'habitude « client et fichier » (F80, F81) : une image n'y tient pas, et la spec exclut un dossier de dépôt. Le MCP et le bot n'y touchent pas (F512).
- **C7** — Importer un thème de même nom le remplace, après confirmation : pratique pour qui met le sien au point (F503).
- **C8** — Un thème importé s'applique dès l'import (F503).
- **C9 (changé)** — Un thème fait pour un ancien format continue de marcher : une clé ajoutée depuis reprend une clé proche du même thème (F513).
- **C10** — Bornes : fichier de 16 Kio, image de 8 Mio réduite à 1 Mio, 32 thèmes (F499, F502, F503).
- **C11** — Pas de confirmation particulière pour un thème de serveur peu lisible : l'admin a l'avertissement, le membre a F511.
- **C12 (changé)** — La barre du haut de la fenêtre principale, dessinée par le client depuis la V1.5 (F228), suit le thème. Les fenêtres à part gardent la barre du système, sombre avec un thème sombre si un appel simple suffit ; sinon elle reste comme aujourd'hui, et c'est noté. Les boîtes de fichier suivent le système.
- **C13** — Une version à la fin de chaque livraison : `0.13.0-beta.1`, puis `0.13.0-beta.2`.

- **C14** — La grille, les lignes et l'image ne bougent pas : un thème importé sans tache reste fixe (F496).
- **C15** — Titres de section de « Lignes de lumière » en police à chasse fixe, comme « Néon » ; la spec ne la donne qu'à « Néon », la maquette aux deux (F495).
- **C16** — Le thème du serveur compte dans le quota total (F512), et son image peut arriver 10 secondes après les couleurs (F509).
- **C17** — Une image de fond abîmée n'empêche pas les couleurs du thème (F507).
- **C18** — « Vos serveurs » garde le thème du membre, comme l'accueil (F508).

## V1.13 — limites connues d'avance

- **Coût du fond animé** : estimé à 2 % d'un cœur sur ce Mac, par déduction ; jamais mesuré sous Windows. Replis dans le plan.
- **Accents d'Instrument Serif** : la fiche de la police annonce latin et latin étendu, le fichier n'a pas été ouvert. Un test de couverture le garantira ; sinon, une autre serif sous licence OFL.
- **Première visite d'un serveur à thème** : le thème du membre se voit un instant.
- **Restauration d'une sauvegarde** : le thème peut revenir sans son image.

## V1.13 — choix pris en route

- **X1** (T189) — Lien de « Noir et rouge » : `#F58790` au lieu de `#F2707A`, illisible dans un message qui me mentionne.
- **X2** (T189) — « Système » et « System » sont aussi des noms réservés ; la comparaison ignore la casse, les accents et les espaces doubles.
- **X3** (T189) — `background` est une couleur pleine ; `backdrop.blobs` est obligatoire même sans tache (`blobs = []`).
- **X4** (T189) — Un nom d'image ne contient aucun caractère interdit sous Windows et n'est pas un de ses périphériques (`NUL`, `COM1`).
- **X5** (T189) — Contraste : un texte plus clair qu'un endroit du fond et plus sombre qu'un autre est signalé. Les pastilles d'état ne sont pas jugées sur une ligne survolée ou choisie, leur bord les détache.
- **X6** (T189) — Un nom de thème avec un émoji composé (« ❤️ ») est refusé : il contient un caractère invisible, ce que F499 interdit à la lettre.

- **X7** (T190) — Un thème intégré illisible est écarté au lancement, avec ses problèmes au journal ; celui du système le remplace. Si aucun ne se lit, le client ne démarre pas et le dit comme ses autres échecs de lancement.

### Prototype T188 : fond animé

Mac M3 Pro, écran à 120 Hz, fenêtre presque en plein écran, version optimisée, salon de 200 messages et 50 membres, d'autres compilations en cours.

| Mesure | Attendu | Mesuré |
| --- | --- | --- |
| Processeur, 12 images par seconde contre fixe | moins de 3 % d'un cœur | +1,3 point en moyenne sur 14 séries, de −0,3 à +3,7 |
| Carte graphique | moins de 5 % | +2,3 points, 2,6 au pire |
| Second plan, réduite, masquée | aucune image | aucune ; reprise sans saut |
| Active mais recouverte par une fenêtre toujours au-dessus | aucune image | environ 12 par seconde, **non tenu**, accepté |
| Vidéo 1080p à 60 images par seconde | aucune image perdue de plus | aucune |
| 50 changements de thème avec image | mémoire stable | stable |
| Mémoire du client avec image | moins de 150 Mo | **non tenu** : 143 Mo sans image, 168 en 1 920 × 1 080, 188 en 2 560 × 1 440, 245 en 2 560 × 2 560 |

Pour T192 :

- Entité `Backdrop` à part, en cache, sœur de `Root` ; la minuterie ne notifie qu'elle : `Root` n'est pas redessinée. Une tâche `background_executor().timer(1/12 s)`, supprimée quand le fond ne bouge pas.
- **Un seul `window.paint_layer`** autour des taches, motifs et image : un rectangle par ligne sans calque coûte 7 points de processeur. `request_animation_frame` : 120 images par seconde, carte à 30 %.
- Tache : une image calculée une fois, dont on déplace le rectangle ; masque rentré d'un demi-texel. Position : fonction pure du temps de mouvement cumulé (essayé : ellipse de 40 × 24 points en 24 s).
- Arrêt : `is_window_active()` avec `observe_window_activation`. Changement d'image : `drop_image` une fois, et `cx.notify()` dans le même tour.

- **X8** (T188) — Image de fond préparée : 2 560 pixels de côté au plus **et** la surface d'un 2 560 × 1 440 (3 686 400 pixels) ; une image carrée est donc réduite à 1 920. Jugée sur ce qu'elle ajoute au client (44 Mo, sous les 66 Mo de T75) et non sur les 150 Mo, qu'un salon chargé atteint presque sans image.
- **X9** (T188) — Fenêtre active recouverte par une autre toujours au premier plan : le fond continue de bouger.

- **X10** (T191) — Halo de parole des trois thèmes : flou 16, étalement 4, au lieu de 44 et 8. GPUI diffuse environ deux fois plus que la maquette ; le halo teintait les voisins.
- **X11** (T191) — « Lignes de lumière » : textes effacés (`faint`, `placeholder`) en `#8A9BAC` au lieu de `#8294A5`, faute de contraste.
- **X12** (T191) — La police de titre sert aux pages, aux fenêtres, aux dossiers et au nom du canal de l'appel ; les noms de personnes et de serveurs restent en Geist. La police de section sert aussi aux libellés de champs et aux états.
- **X13** (T191) — Le halo a la même couleur pour un prioritaire, seul l'anneau change. « Ne pas déranger » garde la couleur de suppression.
- **X14** (T191) — Avec un thème clair, la barre d'une fenêtre à part suit le système.

- **X15** (T192) — Le fond n'est pas dessiné dans un seul calque comme le conseillait T188 : GPUI y mettrait le voile sous l'image. Seuls les traits partagent un calque.
- **X16** (T192) — L'image de fond reste en mémoire sous sa forme préparée (1 Mio au plus) et se décode hors du fil de l'interface. Sont gardées les images de « Clair », de « Sombre » et des deux derniers autres thèmes affichés.
- **X17** (T192) — Le fond s'arrête derrière la page des réglages, opaque, mais pas derrière une fenêtre posée par-dessus, qui le laisse voir. Un pas en retard compte pour 250 ms au plus : le fond ralentit au lieu de sauter.

- **X18** (T194) — Un thème importé est un seul fichier `themes/<id>.theme` (texte, image, empreinte) au lieu d'un dossier `themes/<id>/` : un seul renommage, donc jamais de moitié de thème ni d'image orpheline. `id` vient du nom, pas du contenu : un thème remplacé reste le thème choisi.
- **X19** (T194) — « Même nom » : la casse, les accents et les espaces répétés ne comptent pas. Contenu identique : aucune question, le fichier est réécrit, ce qui le répare au besoin.
- **X20** (T194) — Les thèmes illisibles comptent dans les 32, et ne sont jamais effacés seuls.
- **X21** (T194) — Quitter l'onglet n'arrête pas un import : sa question ou son résultat y attend.

- **X22** (T195) — La liste « Thèmes importés » a un bouton « Retirer » par thème, illisibles compris. Import et retrait sont désactivés pendant un import.
- **X23** (T195) — Si le fichier du thème choisi a disparu, le menu affiche « Thème importé » avec la raison, et « Système » s'applique.
- **X24** (T195) — Dans l'aperçu, les taches sont immobiles ; les traits et le grain gardent leur taille réelle.
- **X25** (T195) — Dans une phrase, le nom d'un thème est coupé à 32 caractères.

- **X26** (correctif avant la bêta 1) — Connexion lente : l'estimation repart de sa dernière valeur après 2 sondes sans réponse si rien ne part, 8 sinon.

- **X27** (T197) — La surface de l'image de fond (3 686 400 pixels, X8) est bornée par le protocole, et `crates/theme` refuse aussi les caractères U+0080 à U+009F : un thème qui s'importe peut toujours partir vers un serveur.
- **X28** (T197) — `server_theme_bytes` et le quota comptent l'image seule ; les valeurs sont dans le poids de la base.

- **X29** (T198) — Sur un serveur presque plein, il faut retirer le thème avant d'en importer un autre : l'image en place compte jusqu'à son remplacement. Une sauvegarde restaurée sans l'image sert le thème sans elle.

- **X30** (T194, T197) — Si la lecture de l'image du thème choisi échoue une fois, recliquer ce thème ne la relance pas : il faut en choisir un autre puis y revenir.
- **X31** (T199) — Réglages ouverts par-dessus un serveur : thème du membre partout, fenêtres à part comprises, car un seul thème s'applique à la fois.
- **X32** (T199) — Les couleurs sont demandées à tous les serveurs connectés, l'image seulement à celui affiché. « Ignorer » garde les copies : décocher remet les thèmes tout de suite.
- **X33** (T199) — Une image refusée n'est pas redemandée pour le même thème ; après une panne, elle l'est au retour sur le serveur.

- **X34** (T200) — « Donner au serveur ? » est toujours demandé, avec l'aperçu. Menu fermé, l'envoi continue et son résultat attend dans l'onglet, sans bandeau.
- **X35** (T200) — Un thème refusé pour quota reste prêt pendant qu'on retire celui en place. La question de retrait se ferme si un autre admin change le thème entre-temps.
- **X36** (T200) — Le menu d'administration passe de 640 à 730 px pour loger sept onglets.
