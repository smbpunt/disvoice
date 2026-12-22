# Disvoice V1.10 — Essais à la main

Partie V1.10 de [ESSAIS.md](../ESSAIS.md). Les essais s'ajoutent ici tâche par tâche.

## 15. V1.10

À prévoir pour la séance, dès la préparation :

- Trois personnes en vocal, dont deux admins, et un partage d'écran avec son : baisse et remontée à l'oreille, deux prioritaires en même temps, valeur d'atténuation changée en cours.
- La touche de parole prioritaire dans un jeu en plein écran, sous Windows et sous macOS, en activation vocale puis en push-to-talk.
- L'alerte micro coupé à la voix réelle : une phrase, une toux, un rire ; casque puis haut-parleurs ; les trois cas (coupé par moi, par un admin, push-to-talk relâché).
- La réouverture du micro avec un micro Bluetooth : dire un mot micro coupé, rouvrir aussitôt, et écouter chez l'autre que rien d'avant ne passe (E4).
- L'anneau et l'icône du prioritaire à l'écran, le clignotement du bouton micro et son texte.

### T156 — micro fermé étanche

- **T156.1** — Micro Bluetooth ou pilote lent : dire un mot micro coupé, rouvrir aussitôt ; l'autre n'entend rien d'avant l'ouverture (E4).
- **T156.2** — Première syllabe à l'ouverture (bouton micro, push-to-talk), aux trois niveaux de réduction de bruit : pas d'attaque mangée (fondu de 10 ms, X4).
- **T156.3** — Réduction de bruit « Avancée » sur une machine modeste, en push-to-talk : pas de trou dans les voix reçues à chaque appui (X6).

### T158 — alerte micro coupé

- **T158.1** — Le son « On ne vous entend pas » : distinct des autres, pas agaçant ; bouton « Écouter » et interrupteur dans « Micro et casque ».
- **T158.2** — Clignotement et texte dans la barre d'appel, thèmes clair et sombre, fenêtre à sa taille minimale et pendant un partage ; le texte ne gêne pas la zone de saisie qu'il recouvre (X11).
- **T158.3** — Coupé par un admin : le clignotement reste visible sur le bouton grisé.
- **T158.4** — Les deux cases dans les réglages avancés de l'onglet « Audio et micro » : retrait, grisé, gardées au relancement.
- **T158.5** — En push-to-talk, l'appui efface le visuel sans retard perceptible.

### T159 — touche de parole prioritaire

- **T159.1** — Mac et Windows : touche tenue depuis une autre application ou un jeu en plein écran, au clavier puis avec un bouton de souris, en activation vocale puis en push-to-talk.
- **T159.2** — Touche de parole prioritaire et touche de push-to-talk tenues ensemble, relâchées dans les deux ordres.
- **T159.3** — Débrancher le casque touche tenue, puis relâcher : la parole prioritaire finit.
- **T159.4** — Ligne « Parole prioritaire » de l'onglet « Raccourcis » : aspect, apparition et disparition avec le rôle, touche déjà prise refusée.

### T160 — baisse chez l'auditeur

- **T160.1** — À 70 %, la baisse et la remontée à l'oreille : ni clic ni pompage.
- **T160.2** — Même chose avec un partage regardé (musique), y compris celui du prioritaire.
- **T160.3** — Deux admins prioritaires, le second appuyant pendant que le premier parle : son premier mot s'entend (X23).
- **T160.4** — Atténuation changée pendant une parole prioritaire ; 0 % et 100 %.
- **T160.5** — Rejoindre le canal pendant une parole prioritaire, avec un casque Bluetooth : les autres sont-ils entendus à plein un instant ?
- **T160.6** — Changer de micro ou de casque pendant une parole prioritaire.

### T161 — affichage, réglage d'admin

- **T161.1** — Anneau doublé et mégaphone dans la liste des participants, deux prioritaires sur des lignes voisines : lisible et distinct de « parle » (P9) ?
- **T161.2** — Même chose en vue d'appel (mégaphone dans la pastille en bas à droite), thèmes clair et sombre.
- **T161.3** — Petits avatars au-dessus d'un partage : anneau non rogné en haut ni à gauche.
- **T161.4** — Prioritaire vu depuis un autre canal et depuis l'accueil : simple « parle ».
- **T161.5** — Ligne de l'onglet « Serveur » : alignement, boutons inactifs à 0 % et 100 %, valeur mise à jour chez un second admin et après modification du fichier de configuration.

## Choix à valider (V1.10)

34 choix de cadrage, détaillés dans [decisions.md](decisions.md#v110--choix-du-cadrage). À regarder en premier : M1 (ce qui compte comme 1,5 s de voix), P1, P9, P2, E1.

- **Parole prioritaire** : P1 fin 200 ms après le relâchement, puis remontée ; P2 rien sur un serveur où je ne suis pas admin ; P3 ligne visible si admin d'un serveur connu depuis le lancement ; P4 même touche que le push-to-talk refusée ; P5 « parle » en continu pendant l'appui ; P6 70 % laisse 30 % du niveau ; P7 icône et anneau gardés à 0 % ; P8 réglage dans l'onglet « Serveur » et à la racine du fichier ; P9 mégaphone et anneau doublé ; P10 micro ou casque coupé d'après l'état déclaré ; P11 l'arrivant apprend qui est prioritaire ; P12 changement d'atténuation appliqué en cours ; P13 icône de la zone de notification inchangée ; P14 liaison audio perdue = fin ; P15 rien sur l'accueil ; P16 réappuyer après une fin décidée par le serveur.
- **Alerte micro coupé** : M1 maintien de 300 ms compté ; M2 seuil de l'activation vocale en push-to-talk ; M3 un bot compte comme quelqu'un ; M4 entrer ou changer de canal réarme ; M5 « Ne pas déranger » de Disvoice seulement ; M6 texte à côté du bouton ; M7 visuel retiré au casque coupé et au départ ; M8 bouton inactif qui clignote ; M9 rien de compté pendant les 200 ms du push-to-talk ; M10 son joué fenêtre cachée, sans notification ; M11 pas de détection case décochée ; M12 pas d'alerte pendant le test du micro ; M13 compte remis à zéro à chaque fermeture ; M14 la touche de parole prioritaire efface le visuel et réarme.
- **Ce qui ne quitte pas la machine** : E1 quatre cas de micro fermé, hors activation vocale sous le seuil ; E2 des trames d'avant la coupure peuvent encore partir ; E3 la liaison audio reste ouverte, sans son ; E4 rejet à la réouverture fié à l'horodatage du périphérique.
