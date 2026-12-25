# Disvoice V1.13 — Essais à la main

Partie V1.13 de [ESSAIS.md](../ESSAIS.md).

- **T190.1** (macOS et Windows) — Comparer « Clair » et « Sombre » avec la `0.12.0-beta.1` sur l'accueil, un serveur, l'appel et les réglages : aucune différence, fond compris.
- **T190.2** (macOS et Windows) — Avec « Système », changer l'apparence du système, client ouvert : bascule immédiate, sans éclair.
- **T190.3** (deux écrans) — Passer la fenêtre sur un écran d'une autre échelle : grain net, sans couture.
- **T190.4** — Mettre `"theme": "violet"` dans `interface.json` : le client s'ouvre sur « Système ».

- **T193.1** (macOS, après T192) — Thème animé, activer « Réduire les animations » dans Accessibilité, revenir dans Disvoice : le fond ne bouge plus ; désactiver, revenir : il bouge.
- **T193.2** (Windows 11, après T192) — Même essai avec « Effets d'animation ».
- **T193.3** (macOS et Windows) — Lancer Disvoice réglage déjà actif : le fond ne bouge à aucun moment.

- **T188.1** (Windows) — Coût : artefact `proto-t188-windows` du [run 51804310147](https://github.com/smbpunt/disvoice/actions/runs/51804310147), gardé jusqu'au 24/01/2027. Le dézipper, fermer les autres applications, lancer `1-mesurer.cmd`, ne toucher à rien 12 à 15 minutes, renvoyer `resultat.txt` avec le modèle de carte et la fréquence de l'écran. Attendu : moins de 3 points de processeur et 5 de carte en plus ; sinon, choisir si le fond est fixe par défaut sous Windows.
- **T188.2** (Windows) — À l'œil : `2-regarder.cmd`, en haut à droite entre les panneaux : fluide et discret à 12 images par seconde ; noter si 8 se distingue.
- **T188.3** (macOS) — À l'œil, dans le vrai client avec « Néon » : fluide et discret. Si le mouvement gêne : dérive plus lente.
- **T188.4** (Windows) — Dans `resultat.txt`, lignes « behind, in sight » et « minimised » : `draws=0`.

Après T195, qui apporte le choix du thème :

- **T191.1** (macOS et Windows) — Parcourir tous les écrans dans les trois nouveaux thèmes : tout est lisible, aucune couleur de l'ancien thème, même disposition.
- **T191.2** — Parler, puis en prioritaire, dans l'appel : halo discret, ni coupé ni étalé sur le voisin ; anneau double d'une autre couleur en prioritaire ; pas de halo en « Clair » et « Sombre ».
- **T191.3** — « Noir et rouge », canal « Soirée à Épinal « Ça joue » » : titres en serif, accents et guillemets entiers ; « Néon » et « Lignes de lumière » : titres de section à chasse fixe, coupés par « … ».
- **T191.4** — « Noir et rouge » : une erreur est orange, « Supprimer » et « Bannir » sont rouges.
- **T191.5** (macOS et Windows) — Fenêtre de partage à part, changer de thème : barre sombre avec un thème sombre, celle du système avec un thème clair.
- **T191.6** (macOS et Windows) — Même fenêtre, passer le système de clair à sombre et inversement : la barre reste sombre avec un thème sombre.

- **T196.1** — Après T195, copier l'exemple de `docs/THEMES.md` et l'importer : accepté sans avertissement, même rendu que « Néon ».
- **T196.2** — Faire suivre le document à une personne qui ne développe pas (changer l'accent, ajouter une image) : elle y arrive sans aide.

- **T192.1** (macOS et Windows) — « Néon », « Noir et rouge », « Lignes de lumière » : taches douces qui dérivent sans saccade ; lignes, vignette ou grille avec horizon nettes, sans couture. Reprend T188.3.
- **T192.2** — « Néon » : passer à une autre application puis revenir ; ouvrir puis fermer les réglages : le fond repart d'où il était.
- **T192.3** — « Fond fixe » : le fond ne bouge jamais, même après relance.
- **T192.4** (Windows, 125 % et 175 %) — Traits d'épaisseur égale, dérive régulière.
- **T192.5** (après T194) — Thème importé avec image : fenêtre remplie sans déformation, sous son voile.
- **T192.6** (macOS et Windows) — « Néon » avec plusieurs webcams affichées : noter le processeur, puis avec « Fond fixe ».

- **T194.1** (macOS et Windows) — Importer un thème avec une grande photo, supprimer les fichiers d'origine, relancer : le thème et son image restent.
- **T194.2** — Abîmer le fichier `themes/*.theme` du thème choisi, relancer : « Système » s'applique, le thème est grisé avec sa raison ; le réimporter le répare.
- **T194.3** (Windows) — Remplacer puis retirer le thème appliqué : aucune erreur.
- **T194.4** — Importer un thème avec un PNG transparent : bords propres.

- **T195.1** (macOS et Windows) — Aperçu de chaque thème, et d'un thème avec une image de fond.
- **T195.2** — Menu avec un nom très long et un thème grisé, à la souris et au clavier.
- **T195.3** — Importer un fichier avec beaucoup de problèmes : la liste défile à la molette, le reste de la page reste accessible.
- **T195.4** (macOS et Windows) — Sélecteur de fichier : importer, annuler.
- **T195.5** — Remplacer puis retirer un thème, celui en cours compris.
- **T195.6** — « Fond fixe » coché puis décoché.
- **T195.7** — En français, titres de section entiers partout ; noms longs coupés par « … » dans l'appel, la webcam et le choix de source.

- **Correctif F487** — Regarder un partage, dégrader fortement le réseau une dizaine de secondes, puis le rétablir : l'image revient en une quinzaine de secondes.

Après T200, qui apporte l'import par l'admin :

- **T199.1** — Passer d'un serveur à thème à un autre, puis à l'accueil : chacun a ses couleurs, l'accueil celles du membre, sans éclair.
- **T199.2** — Ouvrir les réglages sur un serveur à thème : ils prennent le thème du membre, celui du serveur revient à la fermeture.
- **T199.3** — Changer le thème du serveur pendant qu'un membre le regarde : couleurs tout de suite, image en 10 secondes au plus.
- **T199.4** — Cocher puis décocher « Ignorer les thèmes des serveurs » : effet immédiat dans les deux sens.
- **T199.5** — Couper le serveur, relancer le client, ouvrir ce serveur : thème et image hors ligne.
- **T199.6** (macOS et Windows) — Fenêtre à part sur un serveur à thème : même thème que la fenêtre principale.

- **T200.1** — Choisir un fichier avec le sélecteur du système, regarder l'aperçu, le donner au serveur.
- **T200.2** — Les sept onglets et les longs messages, en français et en anglais.
- **T200.3** — Avec deux vrais clients : donner, remplacer, retirer un thème.
- **T200.4** — Quota atteint : retirer le thème en place, puis « Réessayer ».
- **T200.5** — Couper la connexion pendant l'envoi.
- **T200.6** — Retirer le rôle admin pendant que l'onglet est ouvert.
