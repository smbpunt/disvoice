# Disvoice V1.13 — Essais à la main

Partie V1.13 de [MANUAL-TESTS.md](../MANUAL-TESTS.md), mise en ordre de séance par la recette T201 ([acceptance.md](acceptance.md)). Premier avis de Bastien sous Windows le 26/12/2026 ([retour](#retour-du-26122026-windows)) ; aucun essai ci-dessous n'est fait en entier. Les numéros sont ceux de la tâche qui a demandé l'essai ; deux numéros sur une ligne sont deux essais qui se font du même geste.

## Retour du 26/12/2026 (Windows)

Client `0.13.0-beta.2`. Les trois thèmes sont là, **mais Bastien n'est pas satisfait** : trop proches de « Clair » et « Sombre », trop loin des maquettes. Il attendait des thèmes gaming, plus agressifs.

### À reprendre (relevé le 26/12/2026, pas encore pris en charge)

- [ ] **De vrais thèmes gaming**, plus agressifs et plus proches des maquettes. À cadrer avec Bastien : la spec (§ 1) interdit à un thème de changer la disposition, la taille et la forme des éléments, et prend la maquette comme simple direction. gpui 0.2.2 ne sait pas faire les lettres espacées, le texte lumineux, l'ombre intérieure ni le flou derrière un panneau ([decisions.md](decisions.md)).
- [ ] **Le fond animé ne se voit pas** : Bastien ne voit aucun mouvement, « Fond fixe » coché ou non ; c'est, avec l'écart aux maquettes, ce qui l'a le plus agacé. « Effets d'animation » était coupé dans Windows, ce qui arrête le fond (F497) ; réactivé, toujours rien de visible. Le réglage est relu dès que Disvoice revient au premier plan, sans redémarrage, et la lecture du code n'a montré aucun blocage. Cause la plus probable, non prouvée : un mouvement trop faible pour être vu (dans « Néon », une seule tache à 14 % d'opacité, déplacée de 40 points au plus en 24 secondes). En plus, le fond passe derrière des panneaux opaques à 82 à 90 % : il ne se voit franchement que dans les espaces entre eux. Seul l'écran d'appel est posé directement dessus ; Bastien l'a regardé là aussi, sur conseil (« Noir et rouge », lueur rouge en bas), sans impression de mouvement ; à l'œil, sans mesure, donc une panne sous Windows reste possible. À vérifier d'abord à la reprise, sous Windows : le fond bouge-t-il vraiment ? Dans les réglages, rien ne bouge de toute façon : la page cache le fond (X17) et l'aperçu est immobile (X24), donc la case n'a aucun effet visible là où on la coche. Attendu : un mouvement qui se remarque.
- [ ] **Les trois thèmes actuels** : « sympas », peut-être à garder sous d'autres noms, à côté des nouveaux. À décider avec Bastien.
- [ ] **Halo autour de qui parle** : très apprécié (vu dans « Néon »), force à garder telle quelle. Idée de Bastien : le mettre dans tous les thèmes. Aujourd'hui, « Clair » et « Sombre » n'en ont pas.

### Bon

Thème gardé après relance.

### Pas encore répondu

Lisibilité des textes sur tous les écrans, « Clair » et « Sombre » inchangés.

## Préparation

- **Client et serveur en `0.13.0-beta.2`** (protocole 13). macOS : `scripts/bundle-macos.sh`. Windows : artefact `client-windows` du workflow « Release ».
- **Un client `0.12.0-beta.1`** à côté, avec son propre `--data-dir`, pour T190.1 et T201.2.
- **Mac** avec un second écran ; **PC** sous Windows 11, réglable à 125 % et 175 %.
- **Deux serveurs** dont on est admin, et un compte membre.
- **Fichiers** : l'exemple de [THEMES.md](../THEMES.md) ; un thème avec une grande photo ; un avec un PNG transparent ; un fichier avec beaucoup de fautes ; un thème illisible (T201.4).

À faire en premier, s'il faut choisir : **T188.1**, qui attend une décision, puis T190.1, T191.1, T192.1, T201.4, T200.3.

## 1. À faire en premier : le coût du fond animé sous Windows

- **T188.1** (Windows) — Artefact `proto-t188-windows` du [run 51804310147](https://github.com/smbpunt/disvoice/actions/runs/51804310147), gardé jusqu'au **24/01/2027**. Le dézipper, fermer les autres applications, lancer `1-mesurer.cmd`, ne toucher à rien 12 à 15 minutes, renvoyer `resultat.txt` avec le modèle de carte et la fréquence de l'écran. Attendu : moins de 3 points de processeur et 5 de carte en plus. **Ce résultat décide si le fond est fixe par défaut sous Windows.**
- **T188.4** (Windows) — Dans le même `resultat.txt`, lignes « behind, in sight » et « minimised » : `draws=0`.
- **T188.2** (Windows) — `2-regarder.cmd`, en haut à droite entre les panneaux : fluide et discret à 12 images par seconde ; noter si 8 se distingue.

## 2. macOS, seul

### « Clair » et « Sombre » n'ont pas changé

- **T190.1** (macOS et Windows) — Comparer « Clair » et « Sombre » avec la `0.12.0-beta.1` sur l'accueil, un serveur, l'appel et les réglages : aucune différence, fond compris. Deux exceptions voulues : l'anneau d'un prioritaire est pervenche, le menu d'administration est plus large.
- **T190.2** (macOS et Windows) — Avec « Système », changer l'apparence du système, client ouvert : bascule immédiate, sans éclair.
- **T190.3** (deux écrans) — Passer la fenêtre sur un écran d'une autre échelle : grain net, sans couture.
- **T190.4** — Mettre `"theme": "violet"` dans `interface.json` : le client s'ouvre sur « Système ».

### Les trois thèmes

- **T191.1** (macOS et Windows) — Parcourir tous les écrans dans les trois nouveaux thèmes : tout est lisible, aucune couleur de l'ancien thème, même disposition.
- **T191.2** — Parler, puis en prioritaire, dans l'appel : halo discret, ni coupé ni étalé sur le voisin ; anneau double d'une autre couleur en prioritaire ; pas de halo en « Clair » et « Sombre ».
- **T191.3, T195.7** — « Noir et rouge », canal « Soirée à Épinal « Ça joue » » : titres en serif, accents et guillemets entiers. « Néon » et « Lignes de lumière » : titres de section à chasse fixe, entiers en français, coupés par « … » s'ils sont trop longs. Noms longs coupés par « … » dans l'appel, la webcam et le choix de source.
- **T191.4** — « Noir et rouge » : une erreur est orange, « Supprimer » et « Bannir » sont rouges.
- **T191.5** (macOS et Windows) — Fenêtre de partage à part, changer de thème : barre sombre avec un thème sombre, celle du système avec un thème clair.
- **T191.6** (macOS et Windows) — Même fenêtre, passer le système de clair à sombre et inversement : la barre reste sombre avec un thème sombre.
- **T201.3** (macOS et Windows) — Changer de thème dix fois de suite, avec et sans image de fond : effet immédiat, sans éclair. Noter la mémoire avant et après une cinquantaine de changements.

### Le fond animé

- **T192.1, T188.3** (macOS et Windows) — « Néon », « Noir et rouge », « Lignes de lumière » : taches douces qui dérivent sans saccade, discrètes ; lignes, vignette ou grille avec horizon nettes, sans couture. Si le mouvement gêne : dérive plus lente.
- **T192.2** — « Néon » : passer à une autre application puis revenir ; ouvrir puis fermer les réglages : le fond repart d'où il était.
- **T192.3, T195.6** — Cocher « Fond fixe » : le fond ne bouge plus, même après relance ; décocher : il bouge.
- **T193.1** (macOS) — Thème animé, activer « Réduire les animations » dans Accessibilité, revenir dans Disvoice : le fond ne bouge plus ; désactiver, revenir : il bouge.
- **T193.3** (macOS et Windows) — Lancer Disvoice réglage déjà actif : le fond ne bouge à aucun moment.
- **T192.6** (macOS et Windows) — « Néon » avec plusieurs webcams affichées : noter le processeur, puis avec « Fond fixe ».

### Importer un thème

- **T196.1** — Copier l'exemple de [THEMES.md](../THEMES.md) et l'importer : accepté sans avertissement, même rendu que « Néon ».
- **T196.2** — Donner le document à une personne qui ne développe pas (changer l'accent, ajouter une image) : elle y arrive sans aide.
- **T195.4** (macOS et Windows) — Sélecteur de fichier : importer, annuler.
- **T194.1, T192.5** (macOS et Windows) — Importer un thème avec une grande photo, supprimer les fichiers d'origine, relancer : le thème et son image restent ; l'image remplit la fenêtre sans déformation, sous son voile.
- **T194.4** — Importer un thème avec un PNG transparent : bords propres.
- **T195.1** (macOS et Windows) — Aperçu de chaque thème, et d'un thème avec une image de fond.
- **T195.2** — Menu avec un nom très long et un thème grisé, à la souris et au clavier.
- **T195.3** — Importer un fichier avec beaucoup de problèmes : la liste défile à la molette, le reste de la page reste accessible.
- **T195.5** — Remplacer un thème par un autre du même nom, celui en cours compris. Le supprimer : T258.3 de la V1.15.
- **T194.2** — Abîmer le fichier `themes/*.theme` du thème choisi, relancer : « Système » s'applique, le thème est grisé avec sa raison ; le réimporter le répare.

### Le thème d'un serveur

- **T200.1** — Administration, « Thème » : choisir un fichier avec le sélecteur du système, regarder l'aperçu, le donner au serveur.
- **T200.2** — Les longs messages de l'onglet « Thème », en français et en anglais.
- **T199.1** — Passer d'un serveur à thème à un autre, puis à l'accueil : chacun a ses couleurs, l'accueil celles du membre, sans éclair.
- **T199.2** — Ouvrir les réglages sur un serveur à thème : ils prennent le thème du membre, celui du serveur revient à la fermeture.
- **T201.4** — Donner au serveur un thème où tous les textes ont la couleur du fond. Relancer le client : l'accueil est lisible. Ouvrir ce serveur, puis les réglages par l'engrenage : ils sont lisibles, et « Ignorer les thèmes des serveurs » rend le thème du membre.
- **T199.4** — Cocher puis décocher « Ignorer les thèmes des serveurs » : effet immédiat dans les deux sens.
- **T199.5** — Couper le serveur, relancer le client, ouvrir ce serveur : thème et image hors ligne.
- **T199.6** (macOS et Windows) — Fenêtre à part sur un serveur à thème : même thème que la fenêtre principale.
- **T200.4** — Quota atteint : retirer le thème en place, puis « Réessayer ».

## 3. Windows, seul

Puis refaire, de la partie 2, les essais marqués « macOS et Windows ».

- **T193.2** (Windows 11) — « Effets d'animation » coupé dans Accessibilité, revenir dans Disvoice : le fond ne bouge plus ; remis, revenir : il bouge. Que cet interrupteur soit bien celui que Disvoice lit est supposé, jamais vérifié.
- **T192.4** (Windows, 125 % et 175 %) — Traits d'épaisseur égale, dérive régulière.
- **T194.3** (Windows) — Remplacer puis retirer le thème appliqué : aucune erreur.

## 4. À deux

- **T200.3, T199.3** — Avec deux vrais clients : donner, remplacer, retirer un thème pendant que l'autre regarde le serveur : couleurs tout de suite, image en 10 secondes au plus.
- **T200.5** — Couper la connexion de l'admin pendant l'envoi : un message le dit, « Réessayer » marche.

T200.6 (rôle retiré, onglet ouvert) est remplacé par T256.4 de la [V1.15](../v1.15/manual-tests.md).
- **T201.1** — Regarder un partage, dégrader fortement le réseau une dizaine de secondes, puis le rétablir : l'image revient en une quinzaine de secondes (correctif `d2ab4938`, défaut de la `0.12.0-beta.1`).
- **T201.2** — Client `0.12.0-beta.1` et serveur `0.13.0-beta.2`, puis l'inverse : refus clair, qui dit de mettre à jour.

## Choix à valider (V1.13)

Répondre « gardé » ou « à changer ». Les choix pris en route (X1 à X36) sont résumés, les plus lourds d'abord, dans [acceptance.md](acceptance.md#choix-pris-en-route-à-valider) ; le cadrage (C1 à C18, présenté le 24/12/2026) et le détail sont dans [decisions.md](decisions.md#v113--choix-de-cadrage).
