# Disvoice V1.12 — Exigences numérotées

Écrites le 24/12/2026 à partir de `docs/v1.12/spec.md`, qui fait foi, puis corrigées le même jour après comparaison au code (le § cité entre parenthèses). Une exigence modifiée par une version suivante l'est dans le fichier de cette version (« Exigences modifiées »).

## Spécifications fonctionnelles V1.12

La V1.12 s'ajoute à la V1.10 (la V1.11 n'existe pas) et porte sur l'**image** : lanceur de partage, vue de son propre partage, mosaïque, webcam. Les choix techniques et les tâches sont dans [PLAN.md](../PLAN.md), les choix de cadrage à valider dans [decisions.md](decisions.md). Les textes entre guillemets sont les textes français ; leur traduction anglaise est dans les catalogues (F187).

« Partage » désigne un écran ou une application ; « vidéo », un partage ou une webcam. « Version pleine » désigne la qualité choisie par celui qui envoie ; « version légère », la petite qualité envoyée en plus (F468).

« Affiché », « à l'écran » : en pixels physiques (les points de l'interface multipliés par l'échelle de l'écran).

Les définitions sont des boîtes, l'image y tient en gardant ses proportions : 480p = 854×480, 720p = 1280×720, 1080p = 1920×1080, 1440p (« Source ») = 2560×1440.

F474 et F486 sont **exigées avec leurs tests** : ils font partie de l'exigence. F487 et F488 ont été ajoutées après l'analyse, F489 après les réponses de Bastien.

### Exigences modifiées

- **F117, F129 (étendues)** — La source se choisit dans le lanceur de Disvoice. Sous macOS, l'écran ou la fenêtre se choisit toujours dans le sélecteur du système, ouvert depuis le lanceur. Les caméras passent aussi par un trait.
- **F118 (étendue)** — Les webcams ne comptent pas dans les 3 partages du canal ; elles ont leur limite (F470).
- **F120 (modifiée)** — On peut regarder plusieurs vidéos à la fois (F461).
- **F121 (modifiée)** — La définition d'un partage se choisit entre 720p, 1080p (par défaut) et « Source » (jusqu'à 1440p), sous la limite du serveur (F472). La version légère est sous 1080p (F468).
- **F122 (étendue)** — Celui qui partage peut couper le son du partage avant de partager (F454).
- **F123, F154, F185 (modifiées)** — Volume, plein écran, fenêtre à part et arrêt valent pour chaque vidéo (F462 à F464).
- **F124 (étendue)** — Un changement de source ou de qualité n'arrête pas le partage (F456).
- **F125 (étendue)** — La version légère a son propre plafond, fixe. Le serveur lit la taille annoncée dans le flux (SPS), sans décoder l'image (F474).
- **F136, F357 (étendues)** — Un son de plus, « Webcam allumée » (F483).
- **F65, F76, F90, F262 (étendues)** — Droit des webcams et limites vidéo dans le menu d'administration, le fichier de configuration, le MCP et le bot (F475).
- **F181 (modifiée)** — Une webcam remplace l'avatar rond par un rectangle (F478).

### Lanceur (§ 1)

- **F448** — Un seul bouton dans la barre d'appel ouvre le lanceur, pour l'écran, une application ou la webcam. Il reste actif si l'un des deux, partage ou webcam, est possible sur ce poste ; l'onglet impossible est grisé avec la raison. Le lanceur est un panneau de la fenêtre principale, dessiné par Disvoice : mêmes onglets, même aperçu et mêmes réglages sous macOS et Windows. Sous macOS, « Écrans » et « Applications » ont un bouton « Choisir » à la place des vignettes : il ouvre le sélecteur du système, et la source choisie revient dans l'aperçu. Annuler dans le sélecteur ramène au lanceur sans rien changer ; un choix arrivé après la fermeture du lanceur est ignoré et ne démarre aucune capture. Ouvrir le lanceur ne change rien aux vidéos que je reçois.
- **F449** — Si l'accès à la caméra manque ou a été refusé, l'onglet « Caméras » l'explique et propose un bouton qui ouvre la bonne page des réglages, sous macOS comme sous Windows. Une caméra déjà prise par une autre application ou débranchée a son propre message. L'autorisation n'est demandée qu'au clic sur une caméra, et son absence ne bloque ni l'écran ni les applications. Disvoice ne demande jamais « Enregistrement de l'écran » sous macOS.
- **F450** — Étape 1 : trois onglets, « Écrans », « Applications » et « Caméras ». En haut, un grand aperçu en direct de la source choisie ; en dessous, les vignettes et leur nom. Un clic choisit la source et ne lance jamais le partage.
- **F451** — Sous Windows, « Applications » a une vignette par fenêtre. N'y sont ni les fenêtres réduites, ni celles de Disvoice. Sous macOS, la liste est celle du sélecteur du système, à qui Disvoice demande de ne pas proposer ses propres fenêtres. Sur les deux, hors changement d'un partage en cours (F458), aucun écran ni aucune fenêtre n'est présélectionné, et aucun historique n'est gardé, ni en mémoire après la fermeture du lanceur, ni sur le disque.
- **F452** — Sous Windows, les vignettes des écrans et des fenêtres sont rafraîchies toutes les 3 secondes tant que leur onglet est affiché. Un rafraîchissement ne change pas la source choisie. Une fenêtre qui ne répond pas ne bloque ni la liste ni les autres vignettes. Une source disparue quitte la liste. Sur les deux systèmes, seule la source choisie est capturée en continu ; si elle disparaît, l'aperçu le dit et « Partager » est inactif.
- **F453** — Dans « Caméras », une vignette ne montre que le nom. Aucune n'est présélectionnée, même s'il n'y en a qu'une, et la dernière utilisée n'est pas retenue : une caméra ne s'allume qu'au clic sur sa vignette. Seule exception, une webcam déjà partagée, dont la capture en cours sert à l'aperçu (F458, F486). *Test* : ouvrir le lanceur puis l'onglet « Caméras » n'ouvre aucune caméra et ne demande aucune autorisation.
- **F454** — Étape 2, toujours avec l'aperçu : pour un écran ou une application, définition, rythme (30 ou 60 images par seconde) et « Partager le son » ; pour une caméra, définition. Définition et rythme sont des menus déroulants (F484). Les choix sont gardés d'un lancement à l'autre, à part pour les partages et la webcam. Une valeur au-dessus de la limite du serveur n'est pas proposée ; un choix gardé au-dessus est ramené à la limite pour ce serveur, sans être oublié.
- **F455** — Rien ne part avant le bouton « Partager ». Fermer le lanceur arrête toute capture commencée par lui.
- **F456** — Pendant un partage, on change de source (écran, application) ou de qualité sans l'arrêter ; de même pour la caméra. La nouvelle source se voit d'abord dans l'aperçu ; elle ne remplace l'ancienne qu'au bouton « Partager ». Les spectateurs n'ont rien à refaire : l'image change, leur volume et leur disposition restent. Si la nouvelle source ne s'ouvre pas, l'ancienne continue et un message le dit. Seule exception, un nouveau réglage de la même caméra, qui ne s'ouvre pas toujours deux fois : l'image peut se figer un instant, et l'ancien réglage revient si le nouveau échoue.
- **F457** — Une même personne peut partager sa webcam et un écran (ou une application) en même temps. Arrêter l'un n'arrête pas l'autre.
- **F458** — Quand je partage déjà, le bouton ouvre un menu avec les seules lignes utiles : « Arrêter l'écran » ou « Arrêter l'application », « Arrêter la webcam », « Changer de source ou de qualité », « Ajouter la webcam », « Partager un écran ou une application ». « Changer de source ou de qualité » ouvre le lanceur sur la liste des sources, à l'onglet de la source en cours, déjà choisie (modifié le 26/12/2026, T228 : il s'ouvrait sur les réglages, et la liste ne se voyait pas) ; continuer mène aux réglages en cours. Changer la seule qualité ne repasse pas par le sélecteur de macOS. Si l'écran et la webcam sont tous deux partagés, il s'ouvre sur l'écran, et l'onglet choisi dit lequel on change.

### Mon propre partage (§ 2)

- **F459** — Mon partage s'affiche tout seul dans l'appel, sans son, avec l'image prise chez moi, à la taille envoyée, et non celle qui revient du serveur. Je peux le masquer et le remettre. Si je regarde d'autres partages, le mien est en petit à côté et ne compte pas parmi eux : un seul partage regardé reste en grand et en version pleine. Si je n'en regarde aucun, le mien prend la place. Partager l'écran où se trouve Disvoice répète l'image : rien n'est fait contre cela.
- **F460** — Le partageur et les admins voient, sur l'en-tête du partage et sur sa ligne dans la liste des canaux, combien de personnes regardent un partage, et lesquelles. Le serveur n'envoie cette liste à personne d'autre ; un admin rétrogradé ne la voit plus. Un spectateur dont l'image est coupée par le plein écran (F465) compte toujours. Les webcams, affichées d'office, n'ont pas de liste. *Modifiée en V1.16.*

### Mosaïque (§ 3)

- **F461** — On ajoute un partage avec « Regarder », ou tous avec « Tout regarder ». Chacun se retire à part. « Tout regarder » ne prend que les partages en cours à ce moment.
- **F462** — Les partages regardés ont la même taille. Un clic en met un en grand, les autres en petit ; un autre clic revient à la grille. Seul, un partage prend toute la place.
- **F463** — Un seul partage s'entend par défaut : le premier regardé ; avec « Tout regarder », le plus ancien des partages en cours. Un partage ajouté ne s'entend d'office que si je n'en regardais aucun. J'active ou coupe le son de chacun, et plusieurs peuvent s'entendre en même temps, chacun à son volume. Un partage démarre au volume gardé aujourd'hui (F123) ; le dernier volume réglé devient celui de départ des suivants. Mettre un partage en grand ne change pas ces choix. Quand celui qui s'entendait s'arrête, aucun autre ne s'active seul. « Casque coupé » les coupe tous.
- **F464** — Chaque vidéo peut avoir sa fenêtre à part, et chaque fenêtre son plein écran, y compris deux plein écrans sur deux écrans différents. Le plein écran s'ouvre sur l'écran où se trouve la vidéo, pas sur l'écran principal.
- **F465** — Une vidéo cachée par un plein écran n'est plus reçue : image figée, son coupé. Est cachée une vidéo dont la fenêtre est recouverte par un plein écran de Disvoice autre que le sien, quelle que soit la fenêtre mise en plein écran et la façon de le faire (bouton de Disvoice ou du système). Être sur le même écran ne suffit pas : si je reviens à Disvoice sans quitter le plein écran (autre espace sous macOS, Alt+Tab sous Windows), ses vidéos reprennent. Une fenêtre recouverte par une autre application n'est pas coupée. Tout ce qui reste visible continue, avec le son choisi. Les voix ne sont jamais coupées par cette règle. Une webcam en plein écran suit la même règle.
- **F466** — À la sortie du plein écran, ou dès que la fenêtre redevient visible, tout reprend seul, avec le son d'avant.
- **F467** — Hors plein écran, quand la vue d'appel n'est pas affichée (chat ouvert, réglages) ou que sa fenêtre est réduite ou cachée dans la zone de notification, les partages qui y sont restent reçus en version légère avec leur son, et les webcams qui y sont ne sont plus reçues. Elles reviennent avec la vue d'appel. Une vidéo dont la fenêtre à part est réduite passe en version légère si c'est un partage, et n'est plus reçue si c'est une webcam. Un panneau ou une petite fenêtre posés par-dessus l'appel (lanceur, carte de membre, confirmation) ne changent rien à ce qui est reçu ; l'image est seulement retirée de l'écran tant qu'il la recouvre, comme aujourd'hui.
- **F468** — Chaque partage et chaque webcam peut partir en deux versions, pleine et légère. Celui qui envoie n'encode que les versions que quelqu'un reçoit : si personne ne regarde, aucune image n'est encodée ni envoyée. Un partage est reçu en version légère quand il est en petit ou en grille à plusieurs, en version pleine quand il est seul, en grand, dans une fenêtre à part ou en plein écran ; une webcam, en version légère quand son rectangle est petit : autour de 640 pixels de large, avec une marge (pleine au-dessus de 704, légère en dessous de 576, rien ne change entre les deux) pour qu'un redimensionnement ne fasse pas alterner les versions. Changer de version garde l'image précédente et le son jusqu'à l'arrivée de la nouvelle. Sur un écran ou une fenêtre immobile, un nouveau spectateur ou un changement de version reçoit son image aussi vite que sur une image qui bouge, même si la première se perd en route. Quand personne ne regarde un partage, son son ne part pas non plus. Le serveur ne convertit rien.

### Webcam : droits et limites (§ 4)

- **F469** — Chaque canal vocal a un droit de webcam, à part de celui du partage : « tout le monde » (par défaut), « admins seulement », « personne ». Un changement à chaud éteint les webcams qui ne sont plus permises. Sans le droit, l'onglet concerné du lanceur est grisé avec la raison ; de même pour « Écrans » et « Applications » avec le droit de partager. *Modifiée en V1.16.*
- **F470** — 8 webcams au plus par canal par défaut, de 1 à 16 au choix de l'admin. La suivante est refusée avec un message clair. Baisser le nombre n'éteint aucune webcam : seules les suivantes sont refusées.
- **F471** — Une webcam part en 480p, 720p (par défaut) ou 1080p, à 30 images par seconde au plus. Une caméra qui ne sait pas faire la définition choisie est lue dans son format juste au-dessus, puis réduite ; si elle n'a rien au-dessus, elle donne son plus grand format. L'image n'est jamais agrandie ni déformée.
- **F472** — L'admin fixe la définition (720p, 1080p ou 1440p) et le rythme (30 ou 60) les plus hauts des partages. Par défaut, 1440p et 60 : rien n'est limité de plus qu'avant.
- **F473** — L'admin fixe la définition la plus haute (480p, 720p, 1080p, par défaut 1080p) et le débit maximal (500 à 6 000 kbit/s, 3 000 par défaut) d'une webcam.
- **F474** — Le serveur ne croit pas le client.
  - Il refuse une webcam ou un partage sans le droit ou au-delà du nombre.
  - **Taille** : lue dans chaque SPS du flux (taille affichée, recadrage compris ; taille codée bornée à l'alignement de 16 pixels). Rien n'est relayé d'un flux dont la taille dépasse la définition permise, dont le SPS est illisible, ou dont l'image clé n'a pas de SPS connu ; il reprend à la première image clé conforme.
  - **Rythme et débit** : tenus en moyenne, avec une seconde d'avance au plus, comme le débit d'aujourd'hui (F125) : sur n secondes, il ne passe jamais plus de (n + 1) secondes du plafond. Une image refusée remet les spectateurs en attente d'une image clé, sans quoi la suite serait illisible. Deux images cachées dans une même trame comptent pour deux. Le rythme a 10 % de marge (33 images par seconde pour une limite de 30), car les images clés demandées s'ajoutent au rythme normal d'un client honnête.
  - Le plafond de débit vaut pour chaque version. Celui de la version légère est le plus petit de sa valeur fixe et du plafond de l'admin. Le son du partage se compte une fois, avec la version pleine si elle est servie, sinon avec la légère.
  - **Limite baissée** : annoncée tout de suite, le client se règle dessus sans arrêter l'envoi. Le serveur laisse 2 secondes au plus pour la taille et le rythme, puis ne relaie plus ce qui dépasse.
  - *Tests* (vrai serveur) : un client modifié qui envoie du 1080p sous une limite de 720p, du 60 images par seconde sous 30, un débit double du plafond, ou une grande image sur la piste légère. Aucune image trop grande n'atteint le spectateur ; rythme et débit reçus restent sous la borne ci-dessus. Limite baissée en cours de route : plus rien de trop après 2 secondes. Témoin : le même client dans les limites, une minute avec une image clé demandée toutes les 500 ms, est relayé sans une image perdue. Un SPS tronqué, absurde, placé hors d'une image clé ou en plusieurs exemplaires est traité sans panique.
- **F475** — Ces réglages se font dans le client et dans le fichier de configuration, qui se tiennent à jour l'un l'autre et s'appliquent à chaud (F80, F81) ; le MCP et le bot y ont accès par le fichier. Clés nouvelles : `webcam` par canal ; `share_max_definition`, `share_max_frame_rate`, `webcams_per_channel`, `webcam_max_definition`, `webcam_max_bitrate_kbps` à la racine. `webcam` prend les mêmes valeurs que `share` ; une définition s'écrit `"480p"`, `"720p"`, `"1080p"` ou `"1440p"` ; le rythme, `30` ou `60`. Le débit d'un partage (`share_max_bitrate_kbps`, qui ne change pas de nom), jusqu'ici dans le fichier seulement, se règle aussi dans le client. Au premier démarrage sur une base neuve, **tous** les réglages d'un fichier déjà rempli s'appliquent et y restent, ceux des versions précédentes compris. *Modifiée en V1.16.*

### Webcam : vie et affichage (§ 4)

- **F476** — Quitter le canal, en changer, être déplacé, exclu, banni ou déconnecté, perdre le droit, rejoindre le vocal depuis un autre poste, débrancher la caméra ou fermer Disvoice éteint la webcam. Elle ne se rallume jamais seule, y compris après une reconnexion au serveur. Une coupure de la seule liaison vidéo, sans quitter le vocal, ne l'éteint pas : l'envoi reprend avec la liaison, comme pour un partage.
- **F477** — Un admin peut éteindre la webcam d'un autre, au même endroit que « Arrêter le partage », qui en est averti et peut la rallumer. *Modifiée en V1.16.*
- **F478** — En entrant dans l'appel, je vois tout de suite les webcams des autres. Je peux en masquer une, ou toutes ; masquée, elle n'est plus reçue. Ce choix dure jusqu'à ce que je quitte le canal. La webcam remplace l'avatar rond par un rectangle à coins droits, qui garde le nom, l'état et l'anneau de celui qui parle.
- **F479** — Une webcam se met en grand, dans une fenêtre à part ou en plein écran, comme un partage. Elle n'a pas de son propre.
- **F480** — Je me vois en miroir, partout, aperçu du lanceur compris. Les autres me voient à l'endroit.
- **F481** — Quand je regarde un partage, les webcams de ceux qui n'en partagent pas sont dans la petite rangée du haut, à la place de leur photo.
- **F482** — Quand une personne partage aussi un écran, sa webcam est en bulle en bas à droite de son partage : grille, fenêtre à part et plein écran. Je peux la déplacer dans l'image et la masquer, pour moi seul. Sa place est gardée tant que dure le partage. Si je ne regarde pas son partage, sa webcam reste à la place de son avatar.
- **F483** — Une webcam allumée dans mon canal joue le son « Webcam allumée », différent de celui du partage. La mienne ne le joue pas chez moi. Il a son interrupteur et son bouton « Écouter » dans la catégorie « Partage d'écran », renommée « Partage et webcam ». Éteindre une webcam ne joue rien.

### Menus déroulants (§ 5)

- **F484** — Le client a un menu déroulant : la valeur en cours et une flèche ; un clic ouvre la liste, la valeur en cours cochée ; un clic sur une valeur la choisit ; Échap ou un clic ailleurs referme sans rien changer ; une fois la liste ouverte, flèches et Entrée au clavier. Une valeur en cours absente de la liste (débit de 40 kbit/s posé par le fichier) reste affichée et n'est pas modifiée. Échap ferme le menu avant tout autre panneau. La liste reste dans la fenêtre et défile si elle est longue.
- **F485** — Tout bouton qui faisait défiler des valeurs devient un menu déroulant : pour chaque canal, historique, accès, mise en forme, fichiers, droit de partager, débit (− / +) et « catégorie suivante » ; pour le serveur, atténuation de la parole prioritaire (− / +) ; définition et rythme du partage. Chaque menu a un titre et des valeurs courtes, en français et en anglais. Cases à cocher, curseurs et rangées où tous les choix sont visibles ne changent pas.

### Ce qui ne part pas de chez moi

- **F486** — Aucune image de caméra ni d'écran ne quitte ma machine sans mon accord.
  - Avant « Partager », aucune image n'est encodée ni envoyée, et aucun message ne dit au serveur que le lanceur est ouvert ni ce qui y est choisi.
  - Au clic sur « Partager », les images en attente sont jetées. Pour un écran ou une fenêtre, la dernière image de l'aperçu, celle que j'ai sous les yeux, peut partir : une fenêtre immobile n'en donne pas d'autre. Pour une caméra, la première image envoyée est captée après le clic.
  - La caméra est relâchée dès que son usage cesse : autre source choisie, autre onglet, lanceur fermé, webcam arrêtée, éteinte par un admin, droit retiré, demande refusée par le serveur, départ du canal, liaison avec le serveur perdue, application fermée. Si elle filme déjà pour le canal, le lanceur se sert de la même capture, et la fermer dans le lanceur n'arrête pas l'envoi.
  - Changer de source ne laisse passer aucune image de l'ancienne source après la première de la nouvelle, dans les deux versions, et rien de la nouvelle avant « Partager ».
  - *Tests* (fausses sources, dont une qui rend une image en retard) : relevé de toutes les images encodées et de tous les messages émis pendant que le lanceur est ouvert, avec un témoin après « Partager » ; la fausse caméra constate sa fermeture dans chacun des cas ci-dessus.

### Connexion trop lente et confort

- **F487** — Quand la connexion d'une personne ne suffit pas pour toutes les vidéos qu'elle regarde, le serveur baisse pour elle seule : d'abord les webcams en version légère, puis les partages, puis il coupe des webcams, la dernière allumée d'abord. Le son des partages part en dernier, les voix ne sont jamais touchées. Une petite marque sur la vidéo dit « Connexion lente ». Tout remonte seul quand la connexion le permet, sans aller-retour incessant. Les autres spectateurs ne perdent rien : ni image, ni qualité. *Tests* (vrai serveur) : un spectateur bridé parmi d'autres, les autres ne perdent aucune image.
- **F488** — Sous macOS, les effets déclenchés par un geste devant la caméra (ballons, confettis) sont coupés par défaut dans Disvoice (macOS 14.4 et suivants). *Test* : la clé est dans l'`Info.plist` du paquet ; essai à la main du geste.
- **F489** — L'écran ne se met pas en veille tant qu'un partage que je regarde est visible, dans l'appel, dans une fenêtre à part ou en plein écran. La veille redevient normale dès que plus aucun ne l'est : partage arrêté ou retiré, chat ouvert à la place de l'appel, fenêtre réduite ou cachée, départ du canal, application fermée. Les webcams et mon propre partage ne l'empêchent pas. Rien ne change dans les réglages du système. *Test* : la règle en fonction pure, et un faux système qui constate une seule demande, puis sa fin dans chacun de ces cas ; essai à la main sous macOS et Windows.

### Rôles (ajouts V1.12)

| Action | Membre | Admin |
| --- | --- | --- |
| Allumer sa webcam | Selon le droit du canal | Selon le droit du canal |
| Éteindre la webcam d'un autre | Non | Oui |
| Voir qui regarde un partage | Le sien | Oui |
| Régler le droit des webcams et les limites vidéo | Non | Oui |

### Choix techniques V1.12

| Brique | Choix V1.12 |
| --- | --- |
| Transport | Toujours une seule session `screen` par participant et le même port UDP ; une piste par usage, dont le rôle est annoncé avec l'offre |
| Deux versions | Une seule capture, deux pistes et deux encodages chez celui qui envoie ; pas de simulcast RTP, pas de conversion au serveur |
| Choix de ce qu'on reçoit | Le client envoie la liste complète de ses vues ; le serveur en déduit les versions utiles et le dit à celui qui envoie |
| Contrôle de la taille | Lecture du SPS H.264 par le serveur, avec le lecteur qui existe déjà côté Windows, déplacé dans `crates/protocol` |
| Connexion lente | Estimation du débit par spectateur (`enable_bwe` de str0m côté serveur), règle pure pour choisir ce qui baisse |
| Écrans et fenêtres | Comme aujourd'hui : sélecteur du système et ScreenCaptureKit sous macOS, liste et Windows.Graphics.Capture sous Windows ; vignettes en plus sous Windows (`PrintWindow` pour les fenêtres, copie réduite pour les écrans) |
| Caméras | AVFoundation sous macOS ; Media Foundation sous Windows |

### Exigences non fonctionnelles V1.12

Celles de la V1.10 ne changent pas. Les mesures de consommation **ne bloquent rien** : elles sont notées et signalées.

| Exigence | Cible V1.12 |
| --- | --- |
| Voix pendant 16 webcams et 3 partages | inchangée : 0 perte en réseau local, délai ajouté par le serveur sous 5 ms au p95 |
| Passage de la version légère à la pleine, réseau local | moins de 1 s |
| Reprise après un plein écran | moins de 1 s |
| Première image d'une source immobile, réseau local | moins de 1 s |
| Un spectateur à 5 Mbit/s parmi quinze | les autres ne reçoivent pas plus d'une image clé de plus toutes les 2 s |
| Mémoire du client | stable sur 10 minutes de mosaïque, rien gardé d'une vidéo fermée |
| Ports ouverts | inchangé : 1 TCP + 1 UDP |
| Le serveur | ne décode toujours aucune image ni aucun son |
