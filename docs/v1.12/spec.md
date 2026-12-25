# V1.12 — Partage d'écran et vidéo

Choix fonctionnels arrêtés avec Bastien le 24/12/2026.

La V1.12 apporte un lanceur de partage revu, la vue de son propre partage, la mosaïque de partages et la webcam. Seuls « membre » et « admin » existent (les rôles sont en 1.15).

## Consigne pour les agents

- **Cas fonctionnel non prévu** : prendre la décision la plus logique, la noter dans `docs/v1.12/decisions.md`, et la signaler à Bastien à la fin du développement.
- **Problème technique critique** : s'arrêter et demander.
- Aucune maquette à faire valider avant de coder.

## 1. Lanceur

Le parcours est celui de TeamSpeak : on choisit la source, puis on règle la qualité, avec l'aperçu en haut dans les deux étapes.

### Ouvrir

- **Un seul bouton** dans la barre d'appel, pour l'écran, une application ou la webcam.
- Il ouvre le lanceur de Disvoice, sous macOS comme sous Windows. **Sous macOS, l'écran ou la fenêtre se choisit dans le sélecteur du système**, comme aujourd'hui : les onglets « Écrans » et « Applications » y ont un bouton « Choisir » à la place des vignettes. On revient ensuite dans Disvoice pour l'aperçu et les réglages. Le lanceur entièrement dessiné par Disvoice attendra une signature Apple payante.
- **Autorisation macOS** : le sélecteur du système évite de demander « Enregistrement de l'écran ». Pour la caméra, si l'autorisation manque ou a été refusée, un message l'explique, avec un bouton qui ouvre directement la bonne page des réglages du Mac.

### Étape 1 : la source

- Trois onglets : **« Écrans »**, **« Applications »** et **« Caméras »**.
- En haut, un **grand aperçu en direct** de la source choisie. En dessous, les vignettes, avec leur nom (sous macOS, le bouton « Choisir » pour les écrans et les applications).
- Sous Windows, « Applications » montre **une vignette par fenêtre** : trois fenêtres Chrome, trois vignettes.
- Les vignettes sont **rafraîchies toutes les quelques secondes**. Seule la source choisie est vraiment en direct.
- Une fenêtre réduite n'est pas affichée. Celles de Disvoice non plus, comme aujourd'hui sous Windows.
- Dans « Caméras », une vignette ne montre que le **nom** de la caméra. **Une caméra ne s'allume qu'au clic sur sa vignette**, jamais à l'ouverture de l'onglet, même s'il n'y en a qu'une : c'est une question de confidentialité.
- Aucun écran, aucune fenêtre ni aucune caméra n'est présélectionné, et aucun historique n'est gardé.
- Un clic choisit la source. Il ne lance jamais le partage.

### Étape 2 : les réglages

- **Écran ou application** : définition, rythme, et partager avec ou sans le son. Le son envoyé ne change pas (F122) : celui de l'application pour une fenêtre, celui du système sans Disvoice pour un écran.
- **Caméra** : définition.
- Ils se choisissent dans des **menus déroulants** et sont **gardés** d'une fois à l'autre.
- Le partage ne part qu'avec le bouton **« Partager »**. Ma webcam n'est donc jamais envoyée sans que j'aie vu mon image.

### Pendant le partage

- On change de source ou de qualité sans arrêter. Les spectateurs n'ont rien à refaire.
- Une même personne peut partager **sa webcam et un écran (ou une application) en même temps**.
- Quand je partage déjà, le bouton ouvre un **petit menu** : « Arrêter l'écran » (ou « Arrêter l'application »), « Arrêter la webcam », « Changer de source ou de qualité », et de quoi ajouter la webcam ou l'écran qui n'est pas encore partagé. Seules les lignes utiles sont affichées.

## 2. Voir son propre partage

- L'aperçu montre **l'image qui part de chez moi**, pas celle qui revient du serveur.
- Il s'affiche **tout seul dans l'appel**, et on peut le masquer. Il n'a pas de son.
- Partager l'écran où se trouve Disvoice répète l'image à l'infini : **on ne fait rien** contre cela.
- **Le partageur et les admins** voient combien de personnes regardent un partage, et lesquelles. Les autres membres ne le voient pas.

## 3. Mosaïque

- Toujours **3 partages au plus** par canal, un par personne. Les webcams ont leur propre limite.
- On les ajoute **un par un** avec « Regarder », ou d'un coup avec **« Tout regarder »**.
- Ils ont tous **la même taille**. Un clic en met un **en grand**, les autres en petit ; un autre clic revient à la grille.
- **Son** : un seul partage s'entend par défaut. Chacun peut activer le son des autres en même temps.
- **Fenêtres à part** : une par partage, chacune pouvant passer en plein écran, par exemple sur deux écrans différents.

### Ce qu'on coupe, et quand

La règle : **on coupe ce que le plein écran cache, on garde ce qui reste visible.**

| Situation | Les autres partages |
| --- | --- |
| Un partage en grand dans l'appel, sans plein écran | en petit, en direct, son selon mon choix |
| Un partage dans une fenêtre à part, Disvoice visible à côté | en direct dans Disvoice, son selon mon choix |
| Un partage en plein écran qui cache Disvoice | plus reçus : image figée, son coupé |
| Un partage en plein écran sur un autre écran, Disvoice encore visible | en direct dans Disvoice, son selon mon choix |

- Tout reprend seul à la sortie du plein écran.
- Les voix ne sont jamais coupées par cette règle.
- Une webcam en plein écran suit la même règle.
- **Veille** : l'écran ne se met pas en veille tant qu'un partage que je regarde est visible.

### Deux qualités

- Aujourd'hui, un partage n'est envoyé qu'en **une seule qualité**.
- Le partageur envoie en plus une **version légère**, seulement quand quelqu'un regarde le partage en petit ou en grille. Le serveur donne à chacun celle qu'il lui faut, sans rien convertir.

## 4. Webcam

### Droits et limites

- Un **droit par canal vocal**, à part de celui du partage : « tout le monde » (par défaut), « admins seulement », « personne ».
- **8 webcams au plus par canal** par défaut ; l'admin règle ce nombre, jusqu'à **16**.
- Définition au choix de chacun : **480p, 720p (par défaut) ou 1080p**, à 30 images par seconde.
- L'admin fixe la **définition la plus haute permise** et le **débit maximal** d'une webcam. Chacun choisit librement en dessous.

### Réglages de l'admin

- **Webcams** : droit par canal, nombre par canal, définition et débit maximaux.
- **Partages d'écran** : définition et rythme maximaux, en plus du droit par canal et du débit, qui existent déjà. Par défaut, rien n'est limité de plus qu'aujourd'hui.
- Un choix au-dessus de la limite n'est pas proposé dans les menus. Une limite baissée s'applique tout de suite aux partages et webcams en cours, sans les arrêter.
- Ils se règlent **dans le client et dans le fichier de configuration**, comme les réglages existants (F80, F81) : un changement dans le client est écrit dans le fichier, un changement du fichier s'applique à chaud.
- **Aucun réglage du fichier n'est perdu au premier démarrage** d'un serveur neuf, qu'il date de la V1.12 ou d'avant.

### Allumer et éteindre

- Changer de canal **éteint** la webcam. Elle ne se rallume jamais seule.
- Un admin peut **éteindre** celle de quelqu'un, qui peut la rallumer.

### Affichage

- En entrant dans l'appel, on **voit tout de suite** les webcams des autres. On peut les masquer.
- La webcam remplace l'avatar rond par un **rectangle**.
- On peut la mettre en grand, dans une fenêtre à part ou en plein écran, comme un partage.
- Je me vois **en miroir** ; les autres me voient à l'endroit.
- Quand je regarde un partage, les webcams de ceux qui ne partagent pas d'écran sont dans la **petite rangée du haut**, à la place de leur photo.
- **Bulle** : quand une personne partage aussi un écran, sa webcam s'affiche en bulle, en bas à droite de son partage. Chaque spectateur peut la **déplacer** et la **masquer**, pour lui seul.

### Sons

- Allumer sa webcam joue **un son dans le canal**, différent de celui du partage d'écran, qui existe déjà (F136).
- Il a son interrupteur et son bouton « Écouter », comme les autres sons (F357).

## 5. Menus déroulants

- Partout dans le client, un bouton sur lequel on clique pour faire défiler des valeurs devient un **menu déroulant**.
- Ceux du partage et de la webcam d'abord, les autres écrans ensuite. Une case à cocher ou un interrupteur ne change pas.

## Consommation

Calculée à partir du débit mesuré par T182 (1,62 Mbit/s par webcam en 720p, réseau compris). **Elle ne bloque rien.** Hypothèse : tout le monde filme et regarde tout le monde.

| Webcams | Reçu par chaque personne | Envoyé par le serveur |
| --- | --- | --- |
| 8 | environ 11 Mbit/s | environ 91 Mbit/s |
| 16 | environ 24 Mbit/s | environ 390 Mbit/s |

En 1080p, compter environ le double.

## Déduit des réponses

Choix faits par Claude en mettant la spec au propre, à corriger s'ils sont faux :

- Si l'admin a réservé les webcams aux admins dans un canal, un membre y voit l'onglet « Caméras » grisé, avec la raison. Même chose pour « Écrans » et « Applications » avec le droit de partager.
- La version légère sert aussi aux webcams affichées en petit.
- La bulle suit le partage partout : grille, fenêtre à part et plein écran.

## Hors de la V1.12

Flou et image de fond, choix des applications dont on partage le son (« Plus tard »), débit choisi à la main par un membre, limite de spectateurs, partage privé, connexion directe entre membres (P2P), webcam et appels en message privé, historique des sources partagées.
