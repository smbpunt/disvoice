# Disvoice V1.10 — Essais à la main

Partie V1.10 de [MANUAL-TESTS.md](../MANUAL-TESTS.md). Les essais ont été ajoutés tâche par tâche (T156 à T161), puis complétés et mis en ordre de séance par la recette T163 ([acceptance.md](acceptance.md)) ; aucun n'est fait.

## 15. V1.10

### Préparation

- **Trois postes en vocal, dont deux admins** : alice (admin) sur le Mac, bob (membre) sur le PC Windows, carol (admin) sur un troisième poste. Client et serveur en `0.10.0-beta.1`.
- **Un partage d'écran avec son** (musique), lancé par un membre puis par un admin.
- **Un micro Bluetooth**, en plus d'un micro ordinaire ; un casque à débrancher ; des haut-parleurs.
- **Un jeu en plein écran** sur le Mac et sur le PC, une souris à boutons latéraux.
- Un second serveur où alice est simple membre (T163.4), et le MCP branché sur un LLM (T163.5).
- Régler la touche de parole prioritaire d'alice et de carol (T159.4 se fait à ce moment-là).

### 1. Micro fermé (à deux)

- **T156.1** — Micro Bluetooth ou pilote lent : dire un mot micro coupé, rouvrir aussitôt ; l'autre n'entend rien d'avant l'ouverture (E4).
- **T156.2** — Première syllabe à l'ouverture (bouton micro, push-to-talk), aux trois niveaux de réduction de bruit : pas d'attaque mangée (fondu de 10 ms, X4).
- **T156.3** — Réduction de bruit « Avancée » sur une machine modeste, en push-to-talk : pas de trou dans les voix reçues à chaque appui (X6).

### 2. Alerte micro coupé (à deux)

- **T158.1** — Le son « On ne vous entend pas » : distinct des autres, pas agaçant ; bouton « Écouter » et interrupteur dans « Micro et casque ».
- **T158.2** — Clignotement et texte dans la barre d'appel, thèmes clair et sombre, fenêtre à sa taille minimale et pendant un partage ; le texte ne gêne pas la zone de saisie qu'il recouvre (X11).
- **T158.3** — Coupé par un admin : le clignotement reste visible sur le bouton grisé.
- **T158.4** — Les deux cases dans les réglages avancés de l'onglet « Audio et micro » : retrait, grisé, gardées au relancement.
- **T158.5** — En push-to-talk, l'appui efface le visuel sans retard perceptible.
- **T163.2** — À la voix réelle, au casque puis sur haut-parleurs, dans les trois cas (coupé par moi, par un admin, push-to-talk relâché) : une phrase déclenche l'alerte ; une toux et un rire, non (M1).

### 3. Touche de parole prioritaire

- **T159.1** — Mac et Windows : touche tenue depuis une autre application ou un jeu en plein écran, au clavier puis avec un bouton de souris, en activation vocale puis en push-to-talk.
- **T159.2** — Touche de parole prioritaire et touche de push-to-talk tenues ensemble, relâchées dans les deux ordres.
- **T159.3** — Débrancher le casque touche tenue, puis relâcher : la parole prioritaire finit.
- **T159.4** — Ligne « Parole prioritaire » de l'onglet « Raccourcis » : aspect, apparition et disparition avec le rôle, touche déjà prise refusée.
- **T163.4** — Sur un serveur où alice est simple membre, touche tenue : rien ne s'ouvre et aucun son n'est joué.

### 4. Baisse chez l'auditeur (à trois)

- **T160.1** — À 70 %, la baisse et la remontée à l'oreille : ni clic ni pompage.
- **T160.2** — Même chose avec un partage regardé (musique), y compris celui du prioritaire.
- **T160.3** — Deux admins prioritaires, le second appuyant pendant que le premier parle : son premier mot s'entend (X23).
- **T160.4** — Atténuation changée pendant une parole prioritaire ; 0 % et 100 %.
- **T160.5** — Rejoindre le canal pendant une parole prioritaire, avec un casque Bluetooth : les autres sont-ils entendus à plein un instant ?
- **T160.6** — Changer de micro ou de casque pendant une parole prioritaire.
- **T163.1** — Délais réels, réseau local : filmer la touche d'alice et enregistrer ce que bob entend. Micro ouvert aussi vite qu'en push-to-talk (cible : moins de 20 ms), baisse commencée moins de 200 ms après l'appui.
- **T163.3** — Réseau d'alice coupé pendant sa parole prioritaire (câble ou Wi-Fi) : chez bob, les autres remontent ; noter au bout de combien de temps (15 à 20 s attendues, X10). Réseau revenu, touche encore tenue : il faut réappuyer.

### 5. Affichage et réglage d'admin

- **T161.1** — Anneau doublé et mégaphone dans la liste des participants, deux prioritaires sur des lignes voisines : lisible et distinct de « parle » (P9) ?
- **T161.2** — Même chose en vue d'appel (mégaphone dans la pastille en bas à droite), thèmes clair et sombre.
- **T161.3** — Petits avatars au-dessus d'un partage : anneau non rogné en haut ni à gauche.
- **T161.4** — Prioritaire vu depuis un autre canal et depuis l'accueil : simple « parle ».
- **T161.5** — Ligne de l'onglet « Serveur » : alignement, boutons inactifs à 0 % et 100 %, valeur mise à jour chez un second admin et après modification du fichier de configuration.
- **T163.5** — Avec le MCP et un vrai LLM : lire l'atténuation, la mettre à 50 %, demander 75 % (refusé avec sa raison).

## Choix à valider (V1.10)

34 choix de cadrage, détaillés dans [decisions.md](decisions.md#v110--choix-du-cadrage). À regarder en premier : M1 (ce qui compte comme 1,5 s de voix), P1, P9, P2, E1.

- **Parole prioritaire** : P1 fin 200 ms après le relâchement, puis remontée ; P2 rien sur un serveur où je ne suis pas admin ; P3 ligne visible si admin d'un serveur connu depuis le lancement ; P4 même touche que le push-to-talk refusée ; P5 « parle » en continu pendant l'appui ; P6 70 % laisse 30 % du niveau ; P7 icône et anneau gardés à 0 % ; P8 réglage dans l'onglet « Serveur » et à la racine du fichier ; P9 mégaphone et anneau doublé ; P10 micro ou casque coupé d'après l'état déclaré ; P11 l'arrivant apprend qui est prioritaire ; P12 changement d'atténuation appliqué en cours ; P13 icône de la zone de notification inchangée ; P14 liaison audio perdue = fin ; P15 rien sur l'accueil ; P16 réappuyer après une fin décidée par le serveur.
- **Alerte micro coupé** : M1 maintien de 300 ms compté ; M2 seuil de l'activation vocale en push-to-talk ; M3 un bot compte comme quelqu'un ; M4 entrer ou changer de canal réarme ; M5 « Ne pas déranger » de Disvoice seulement ; M6 texte à côté du bouton ; M7 visuel retiré au casque coupé et au départ ; M8 bouton inactif qui clignote ; M9 rien de compté pendant les 200 ms du push-to-talk ; M10 son joué fenêtre cachée, sans notification ; M11 pas de détection case décochée ; M12 pas d'alerte pendant le test du micro ; M13 compte remis à zéro à chaque fermeture ; M14 la touche de parole prioritaire efface le visuel et réarme.
- **Ce qui ne quitte pas la machine** : E1 quatre cas de micro fermé, hors activation vocale sous le seuil ; E2 des trames d'avant la coupure peuvent encore partir ; E3 la liaison audio reste ouverte, sans son ; E4 rejet à la réouverture fié à l'horodatage du périphérique.
- **Pris en route** : X1 à X25, dans [decisions.md](decisions.md#v110--décisions-prises-en-route). À regarder en premier : X12 (alerte visible dans la barre d'appel seulement, alors que F445 dit aussi le panneau du bas), X3 et X4 (micro à la réouverture), X11 (texte au-dessus du bouton), X20 (mégaphone et sa licence), X23 et X24 (fondus).
