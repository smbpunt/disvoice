# Disvoice V1.15 — Essais à la main

Partie V1.15 de [MANUAL-TESTS.md](../MANUAL-TESTS.md). Écrite le 30/12/2026, triée le 31/12/2026 par la recette T264 ([acceptance.md](acceptance.md)) : 55 essais. Bastien en a fait cinq le 31/12/2026, et un en partie, sans défaut, sous Windows seulement. Elle remplace 15 essais plus anciens, [listés ici](../MANUAL-TESTS.md#annexe--essais-retirés).

## Préparation

- Client et serveur en `0.15.0-beta.1`. Protocole 16 : une version plus ancienne est refusée.
- Trois comptes : deux admins et un membre. Une copie d'une vraie base, pour voir d'anciens membres hors ligne.
- Sous Windows et sous macOS, avec une fenêtre qu'on peut réduire à 860 pixels.

## À faire en premier

S'il faut choisir, s'arrêter là : T252.1, T253.1, T253.2, T254.1, T256.1, T260.1, T262.1, T262.3. Il reste T252.1, T262.3 et la fin de T262.1.

## Voix

- **T252.1** — À trois en vocal, l'un reste, un autre sort et revient une dizaine de fois : on l'entend à chaque retour, sous son nom, à son volume.
- **T252.2** — Deux personnes sortent et entrent en même temps, en parlant : aucune voix sous un autre nom.
- **T252.3** — Sur le NAS, une soirée normale : à la fin, ceux du début entendent encore les derniers arrivés ; aucun `SDP offer not sent` au journal.

## Crayon et corbeille

- **T253.1** — Renommer un groupe et un dossier : texte sélectionné, Entrée, clic dans le vide, clic sur une autre commande, Échap. La ligne ne bouge pas. **Fait le 31/12/2026 sous Windows : bon.**
- **T253.2** — Corbeille d'un lien de mon profil : double-clic rapide, rien n'est supprimé ; attendre 4 secondes ; Échap ; clic ailleurs ; puis deux clics posés. **Fait le 31/12/2026 sous Windows : bon.**
- **T253.3** — Menu d'un dossier : « Supprimer ? », menu toujours ouvert, second clic.
- **T253.4** — Au clavier : Tab, cadre visible, Entrée. Entrée tenue ne supprime rien.
- **T253.5** — Les cinq thèmes : coche rouge lisible, cadre visible.
- **T253.6** — Renommer un groupe, puis cliquer dans la recherche et taper : le texte va dans la recherche, le nom est enregistré.
- **T253.7** — Onglet « Profil » : Tab puis Maj+Tab sur toute la page, champs et corbeilles dans l'ordre de l'écran, rien derrière.

## En-tête

- **T254.1** — Windows et macOS : la maison est à gauche de la loupe, la recherche reste centrée, la photo respire, les deux lignes s'alignent. **Fait le 31/12/2026 sous Windows : bon.**
- **T254.2** — Fenêtre à 860 pixels, puis serveur hors ligne : maison à la même place. La cliquer ne déplace pas la fenêtre.
- **T254.3** — Vue d'appel, message privé, vidéo regardée : bandeau à la bonne hauteur, rien de coupé.
- **T254.4** — Au clavier : dans un canal texte simple, Tab reste dans la saisie. Serveur hors ligne, Tab atteint la maison, avec un cadre visible, et Entrée ramène à l'accueil.
- **T254.5** — Menu du serveur et menu « Notifications » : ils s'ouvrent juste sous le bandeau.

## Page d'administration

- **T256.1** — L'ouvrir en grand, puis réduire sous 1 140 et jusqu'à 860 pixels : rien de coupé, les réglages passent sur la liste et se ferment. **Fait le 31/12/2026 sous Windows : bon.**
- **T256.2** — En vocal : nom du canal, micro et casque sous les onglets ; la voix, le partage et les raccourcis continuent.
- **T256.3** — Échap, plusieurs fois, avec un champ, une suppression en attente et les réglages ouverts.
- **T256.4** — Arrêter le serveur, puis le relancer, page ouverte. Retirer le rôle d'admin à quelqu'un qui a la page ouverte.
- **T256.5** — Ouvrir une fiche depuis la page, y changer un pseudo, cliquer à côté : le pseudo est enregistré, la fiche fermée, la page toujours là.
- **T256.6** — Vidéo YouTube regardée, puis page ouverte : la vidéo se met en pause et rien ne passe par-dessus la page.

## Gestes hors de l'administration

- **T258.1** — Supprimer un message, retirer un aperçu (carte, puis image d'un lien direct), retirer quelqu'un d'un groupe : second clic dans le menu, qui reste ouvert.
- **T258.2** — Ma photo, puis celle du serveur : corbeille, sans fenêtre de confirmation.
- **T258.3** — Supprimer un thème importé, puis celui en cours : « Système » prend sa place.
- **T258.4** — File de musique, puis file des vidéos pendant qu'on en regarde une : « Vider ? », « Tout arrêter ? », sans fenêtre, la vidéo continue tant qu'on n'arrête pas ; « Retirer mes demandes », toujours en texte et en un clic.
- **T258.5** — Fiche d'un membre, en admin : crayon, taper, cliquer dehors ; la fiche se ferme et le pseudo change. Avec un pseudo pris, le bandeau le dit.
- **T258.6** — Fiche : deux clics sans bouger la souris sur les corbeilles de la photo, de l'accroche et d'un lien, puis sur « Expulser » : le second agit.
- **T258.7** — Modifier un message avec un fichier, aller à la croix avec Maj+Tab, Entrée, puis taper : le texte va dans la saisie.
- **T258.8** — Raccourcis et fichiers à envoyer : la croix agit en un clic, son nom s'affiche au survol.

## Canaux

- **T259.1** — Créer un canal et une catégorie, régler un canal vocal, puis un canal texte (ni débit, ni partage, ni webcams) ; sans canal choisi, une phrase dit où cliquer : tout est à sa place, comme sur la [maquette](spec.md#4-onglet--canaux-).
- **T259.2** — Allonger puis raccourcir une durée de garde : la première s'applique tout de suite, la seconde montre ce qui partirait ; un message épinglé reste.
- **T259.3** — Fenêtre à 1 140 pixels, noms longs, en anglais : la ligne de création tient.
- **T259.4** — Fenêtre à 860 pixels, réglages ouverts : ouvrir chaque liste déroulante, elle est entière et au-dessus du panneau. Tab passe par le crayon, l'engrenage et la corbeille de chaque ligne.
- **T259.5** — Signe et trait des catégories, dans un thème clair et un thème sombre.
- **T260.1** — Glisser un canal vers le haut, vers le bas, dans une autre catégorie, dans une vide, hors catégorie ; glisser une catégorie. Il tombe où la ligne le montre. **Fait le 31/12/2026 sous Windows : bon.**
- **T260.2** — Longue liste : elle défile quand on glisse au bord.
- **T260.3** — Au clavier, flèches sur la poignée, d'une catégorie à l'autre.
- **T260.4** — Deux admins rangent en même temps : personne ne voit un ordre différent à la fin.
- **T260.5** — Échap pendant un glisser, puis relâcher : rien ne bouge, la page et les réglages restent ouverts.
- **T260.6** — Longue file de musique : glisser une ligne jusqu'au bord, elle défile comme avant.

## GIF

- **T261.1** — Chercher, vider, « Voir plus » pendant une recherche ; renommer et supprimer au milieu de la grille : la place est gardée.
- **T261.2** — Grille de 50 GIF animés, sous Windows : fluide.
- **T261.3** — Fenêtre à 860 pixels, puis en grand : 2 puis 3 colonnes, rien de coupé ; sur la dernière ligne visible, un nom vide montre sa raison en entier.
- **T261.4** — Importer plusieurs fichiers dont un faux GIF : la croix retire les résultats en un clic.

## Membres

- **T262.1** — Vraie base : « Hors ligne » dans l'ordre, aucune date pour qui n'est pas revenu depuis la mise à jour, « Voir plus », recherche par pseudo. **En partie le 31/12/2026 sous Windows : liste, dates et recherche bonnes ; reste « Voir plus », pas assez de membres pour l'essayer.**
- **T262.2** — Bannir un membre hors ligne pour `2h`, le retrouver dans « Bannis », lever le bannissement : il peut revenir.
- **T262.3** — Un membre passe en Invisible, entre en vocal, en sort, se déconnecte, revient en Invisible : chez l'admin, rien d'autre que ce que dit la spec.
- **T262.4** — Deux admins, liste ouverte chez les deux : rôle, pseudo, bannissement et expulsion de l'un se voient chez l'autre en deux secondes au plus.
- **T262.5** — Changer le rôle d'un membre hors ligne ; il se connecte avec le nouveau.
- **T262.6** — Ma ligne et ma fiche : rien à changer. Un membre resté connecté longtemps s'en va : « à l'instant ».
- **T262.7** — À 860 pixels, puis en grand : lignes lisibles, rôle et icônes alignés à droite. Avec Tab, cadre visible sur chaque commande ; Échap ferme d'abord le menu du rôle.

## Serveur, Aperçus de liens, Thème

- **T263.1** — Renommer le serveur, retirer un domaine et le thème du serveur, « Rendre public ? ».
- **T263.2** — Les onglets « Stockage » et « Aperçus de liens » en plein écran : rien d'étiré ni de coupé.

## Mise à jour et arrêt net

- **T264.1** — Un membre connecté depuis un moment, tuer le serveur net (`docker kill`), le relancer sans que ce membre revienne : sa dernière connexion est celle de son arrivée, pas de l'arrêt.
- **T264.2** — Un client `0.14.0-beta.3` devant un serveur `0.15.0-beta.1`, puis l'inverse : le refus dit de mettre à jour.
