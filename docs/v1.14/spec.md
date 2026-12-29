# V1.14 — Musique et vidéos YouTube

Choix fonctionnels arrêtés avec Bastien le 24/12/2026, revus avec lui le 28/12/2026 : musique revalidée sujet par sujet, corrections et interface de la `0.14.0-beta.2` ajoutées (§ 10), musique et vidéo séparées (§ 1). `0.14.0-beta.3` cadrée le 29/12/2026, complétée le même jour après les essais de Bastien (§ 11).

## 1. Principe

**Le but : regarder une vidéo ensemble, au même moment, dans Disvoice.** Comme sur un site où l'on regarde YouTube à plusieurs : quelqu'un met un lien, ceux qui veulent cliquent sur « Regarder », tout le monde voit la même chose, d'autres ajoutent des vidéos à la suite. À la fin d'une vidéo, on passe à la suivante ; sans suivante, le lecteur se ferme. Entre deux façons de faire, prendre la plus simple.

- **La musique et la vidéo sont deux choses séparées**, sans lien entre elles (décidé par Bastien le 28/12/2026 ; elles partageaient une file) :
  - **le bot de musique** est comme une personne du canal qui joue de la musique : on lui demande des morceaux, il les joue à la suite ;
  - **la vidéo** sert seulement à regarder la même chose au même moment ;
  - chacune a sa propre file, ses propres boutons et son propre son. Les deux peuvent tourner en même temps dans un canal, et ce qui arrive à l'une ne change rien à l'autre.
- C'est une **fonction du serveur**, pilotée par des commandes. Ce n'est pas un bot IA, et elle n'a aucun lien avec `disvoice-bot`, le bot d'administration.
- On écrit une commande, et la musique ou la vidéo se lance **pour tout le canal**.
- **Tous les canaux peuvent s'en servir en même temps**, chacun avec sa propre musique, sa propre vidéo et leurs files. Un canal n'attend jamais qu'un autre ait fini.
- Dans un canal, la musique se présente comme un participant. Ce n'est pas un membre : ni profil, ni messages privés, ni rôle.
- Une seule source : YouTube.
- **Vidéo** : chaque client affiche le **lecteur officiel de YouTube**. Le serveur ne transporte pas la vidéo, il synchronise seulement ce qui est lu, la position, la pause et la vitesse.
- **Musique** : récupérée par `yt-dlp` et envoyée dans le canal comme une voix. Elle continue quand Disvoice est réduit, donc pendant un jeu.

## 2. Le lecteur YouTube

Vérifié le 24/12/2026 dans les [règles de YouTube](https://developers.google.com/youtube/terms/required-minimum-functionality), ses [conditions pour développeurs](https://developers.google.com/youtube/terms/developer-policies) et la [documentation du lecteur](https://developers.google.com/youtube/iframe_api_reference). Rien n'y parle de lecture synchronisée, ni pour l'autoriser ni pour l'interdire.

- Le lecteur est permis dans une application de bureau, par le composant web du système (WebView2 sous Windows, WKWebView sous macOS). L'application doit s'identifier auprès de YouTube.
- Ce composant n'est chargé **que pendant une vidéo**, puis libéré. C'est une exception au principe « pas de navigateur embarqué » de [SPEC.md](../SPEC.md), à y écrire avec les exigences.
- **Rien ne s'affiche par-dessus le lecteur**, qui fait au moins 200 × 200 pixels. Nos boutons sont à côté.
- **Il ne joue pas caché ou réduit**, et le son ne peut pas être séparé de l'image.
- **Publicités** : chacun a les siennes, on n'y touche pas. Après une publicité, le client rattrape la position commune.
- Certaines vidéos interdisent ce lecteur, souvent des clips officiels : elles sont refusées avec un message.
- **Confidentialité** : YouTube voit l'adresse de ceux qui cliquent sur « Regarder », et d'eux seuls. Accepté par Bastien ; le client et la documentation le disent.

**Prototype d'abord**, sous Windows et macOS : affichage dans la fenêtre du client, synchronisation, mémoire. S'il échoue, les vidéos sont reportées : sans synchronisation, la fonction n'a pas d'intérêt.

## 3. La musique par `yt-dlp`

- Un **programme compagnon**, installé une fois à côté du serveur, sert tous les canaux. `yt-dlp` n'entre pas dans l'image du serveur, qui reste légère.
- Les membres ne le voient pas. Il ne lit aucune conversation : le serveur lui transmet seulement les demandes.
- Il met `yt-dlp` à jour seul, au démarrage et chaque jour.
- Il fait aussi la **recherche par titre**, pour la musique et pour les vidéos.
- **Sans ce programme**, les vidéos marchent encore avec un lien. Le reste (`!play`, recherche par titre, playlist) répond « Fonctionnalité non disponible sur ce serveur ».
- Il s'installe avec Docker, dans la même stack que le serveur, ou sur une autre machine.
- **Quand YouTube refuse l'adresse**, plus personne ne peut le solliciter pendant 10 minutes, puis 30 minutes si le refus continue. `!play` dit combien de temps attendre. La file est gardée, en pause ; quelqu'un qui contrôle la musique clique sur « Reprendre ».
- **Quand le programme s'arrête** : revenu en moins d'une minute, la musique reprend seule au même endroit ; entre 1 et 10 minutes, la file est gardée et on clique sur « Reprendre » ; au-delà, ses morceaux sont retirés, avec un seul avis.
- La documentation dit clairement que cet usage est contraire aux conditions de YouTube, et que YouTube peut bloquer l'adresse du serveur.

## Consigne pour les agents

- **Livraison en deux étapes** : les vidéos avec le lecteur YouTube, prototype d'abord, puis la musique et la recherche par titre.
- **Cas fonctionnel non prévu** : prendre la décision la plus logique, la noter dans `docs/v1.14/decisions.md`, et la signaler à Bastien à la fin du développement.
- **Problème technique critique** : s'arrêter et demander.

## 4. Lancer

- **En vocal seulement.** La commande s'écrit dans n'importe quel canal texte, et la lecture se lance dans le canal vocal où l'on est.
- `!play <titre ou lien>` pour la musique, `!watch <titre ou lien>` pour une vidéo.
- Un lien se lance directement. Un titre propose les **5 premiers résultats**, à choisir.
- L'aperçu d'un lien YouTube dans le chat a un bouton **« Regarder ensemble »**.
- Chaque canal a **deux files séparées**, une pour la musique et une pour les vidéos, chacune jouée dans l'ordre des demandes.
- Une **playlist** ajoute ses éléments à la file de la musique ou à celle des vidéos, selon la commande. Les directs sont refusés.
- Chaque file contient **200 éléments au plus, dont 100 par personne**.

## 5. Contrôler

- **Celui qui a lancé** un morceau ou une vidéo le contrôle : pause, reprise, avancer ou reculer où il veut, passer, retirer de la file.
- Il règle aussi la **vitesse d'une vidéo** : 1, 1,25, 1,5 ou 2.
- Ces actions valent **pour tout le monde**, faites avec nos boutons ou **directement dans l'image YouTube** : si celui qui a la main met en pause, c'est en pause pour tous.
- **Un admin a toujours la main** : il fait tout cela sur n'importe quelle lecture, l'arrête ou vide sa file.
- S'il quitte le canal, la lecture continue et **toutes les personnes du canal** peuvent la contrôler.
- Tout se fait par des commandes et par des **boutons dans l'appel** : sous la vidéo, une barre avec l'avancement, la file, pause, suivant et vitesse ; pour la musique, la carte du bot. [Maquettes](maquettes.html) du 28/12/2026.
- La carte du bot a aussi une petite barre d'avancement. Tous ceux du canal y voient le bouton « File ».
- **Dans chaque file**, des boutons, qui n'agissent que sur elle : « Suivant » pour ce qui joue ; pour un admin, « Vider la file », « Tout arrêter » et l'ordre, changé en faisant glisser une ligne ; pour un membre, « Retirer mes demandes ». Les commandes restent. `!pause`, `!skip` et les autres agissent sur ce qui joue ; si une musique et une vidéo sont lancées en même temps, on précise : `!skip musique` ou `!skip vidéo`. Une vidéo que personne ne regarde encore compte aussi.
- **En plein écran**, la barre de la vidéo disparaît après 3 secondes sans bouger la souris et revient dès qu'elle bouge. Ailleurs, elle reste visible.
- La musique s'arrête quand sa file est finie, la vidéo aussi ; les deux s'arrêtent quand le canal vocal est vide.

## 6. Regarder et écouter

- La **musique** s'entend dès qu'on est dans le canal. Elle y est comme un participant de plus, un bot, et le salon ne change pas.
- Une **vidéo ne s'ouvre jamais seule** : chacun clique sur « Regarder ».
- Un seul clic suffit pour toute la file, jusqu'à « Ne plus regarder ».
- **Tant que personne ne regarde, rien n'avance** : la vidéo attend, sans limite de temps, et reste dans sa file. Rien n'est passé tout seul. La musique, elle, continue. Si tout le monde arrête en cours de route, elle attend là où elle en était.
- Un retardataire la prend **là où elle en est**.
- Lancer une vidéo quand aucune vidéo n'est en cours fait **un son dans le canal**, comme un partage. Les suivantes de la file n'en font pas.
- **Chacun a sa propre qualité** : c'est le lecteur YouTube qui la gère.
- La vidéo **s'ajoute** aux trois partages du canal, elle ne prend pas une de leurs places.
- **Chacun règle son volume**, personne celui des autres : dans le lecteur YouTube pour une vidéo, sur la carte du bot pour la musique (changé par Bastien le 28/12/2026 ; il y avait aussi un volume commun). La musique reste en fond, même au maximum (§ 11). La musique baisse pour la parole prioritaire d'un admin, comme la voix d'une personne, pas quand un membre parle. **Disvoice ne touche jamais au volume d'une vidéo** : c'est la personne qui décide. Seule exception, le casque coupé dans Disvoice : on n'entend plus rien.

## 7. Messages dans le chat

- **Un message par morceau ou par vidéo**, avec le titre, le lien et la personne qui l'a demandé. On retrouve ainsi ce qui a été écouté.
- **Pour une vidéo**, il arrive dès que c'est son tour, tout de suite si rien ne joue, sans attendre que quelqu'un la regarde. Il porte un bouton « Aller voir la vidéo », ou « Rejoindre et voir la vidéo » pour qui n'est pas dans le vocal. On n'est jamais emmené d'office dans l'appel.
- **Une playlist a un seul message**, avec son lien et le nombre d'éléments ajoutés ; ses morceaux n'en ont pas.
- Il s'affiche dans la langue de chacun.
- Une vidéo bloquée donne un message, et la file passe à la suivante. Une vidéo réservée aux adultes est refusée : aucun compte YouTube n'est utilisé.

## 8. Droits et réglages

- Un **droit de lancer par canal vocal** : « tout le monde » (par défaut), « admins seulement », « personne ».
- L'admin peut couper la fonction pour tout le serveur. Une commande répond alors « Fonctionnalité non disponible sur ce serveur ». Il n'y a pas de limite au nombre de vidéos en même temps : elles ne coûtent presque rien au serveur.
- Ces réglages sont dans le client et dans le fichier de configuration, comme les autres.
- **À anticiper pour la 1.15** : ce droit se donnera **par rôle et par canal**. À terme, un nouveau venu ne peut rien lancer tant qu'on ne lui a pas donné un rôle. Le droit est donc vérifié à un seul endroit du serveur, à part de celui du partage d'écran.

## 9. Précisions

- La vitesse ne change que les vidéos, pas la musique.
- Un membre ne contrôle pas ce qu'un autre a lancé, sauf si celui-ci a quitté le canal. Il n'y a pas de vote.
- Le message d'un morceau arrive dans le canal où la commande a été écrite. Il ne compte pas comme non lu et ne donne pas de notification.
- Avec le bouton « Regarder ensemble », il arrive dans le canal où se trouve le lien.

## 10. Corrections et interface de la `0.14.0-beta.2`

- **Boutons de la fenêtre (Windows)** : un seul clic suffit toujours, même avec un menu ouvert.
- **Volume des voix** : le curseur de la barre d'appel marche dans toutes les tailles de fenêtre.
- **Avatars de l'appel** : centrés en hauteur.
- **Partage d'écran** : il marche sous Windows 10.
- **Réduction de bruit** : quand « Avancée » s'arrête, « Standard » est montrée comme active et un message dit la cause, ordinateur trop lent ou démarrage impossible. « Avancée » reste cliquable pour réessayer, et Disvoice réessaie au lancement suivant.
- **Anneau de parole** : visible seulement si l'on est dans le même vocal. On voit toujours qui est présent dans les autres.
- **Bandeaux d'information** : réussite en vert, 2 secondes ; information neutre, 4 secondes ; échec en rouge, 5 secondes ; message important en rouge, jusqu'à « Fermer ». Un message court passe devant un message important, qui revient ensuite.
- **Rangée d'avatars** : absente quand on regarde un partage, comme pour une vidéo ; seules les webcams restent.
- **Texte du chat** : il se sélectionne et se copie comme sur une page web, y compris sur plusieurs messages.
- **Messages épinglés** : le bouton n'apparaît que si le canal en a au moins un.
- **Webcam** : plus de fausse erreur à la déconnexion.

## 11. `0.14.0-beta.3`

### Comprendre un refus de YouTube

**Ce qui s'est passé.** Le 29/12/2026, sur le NAS de Bastien, YouTube refusait presque tous les morceaux (« not a bot »). Avec le réseau du NAS au lieu du réseau Docker, la musique marche. Rien ne menait à cette solution : ni le journal, ni la documentation.

**La règle ne change pas** : quand YouTube refuse, plus aucune demande pendant 10 minutes, puis 30 si le refus continue (§ 3). La file est gardée, en pause.

**Ce qui change, pour l'admin qui installe la musique :**

- **Le journal du programme de musique donne la phrase de YouTube** à chaque refus, au lieu d'un simple « refusé ».
- **Au démarrage**, une attente commencée avant est annoncée comme telle, avec le temps restant. Elle ne ressemble plus à un nouveau refus ([#29](https://github.com/smbpunt/disvoice/issues/29)).
- **Si le refus continue** après une première attente, le journal conseille d'essayer le réseau de la machine et renvoie au guide.
- **Le guide d'installation** explique quoi faire quand YouTube refuse presque tout : donner au programme le réseau de la machine, avec les lignes exactes à changer, y compris dans Portainer, et comment vérifier que ça marche. Il dit aussi que le programme est alors moins isolé, et comment effacer une attente en cours une fois le réseau changé.

Pour les membres, rien ne change.

### La musique reste en fond

**Ce qui s'est passé.** Essai de Bastien le 29/12/2026 : avec Windows à 100 et le bot à 5 %, la musique couvre déjà les voix. À 100 %, elle grésille presque.

- La musique accompagne la conversation : au volume de départ, on comprend quelqu'un qui parle normalement. Plus haut, elle peut couvrir les voix : c'est le choix de chacun.
- **Le 5 % d'aujourd'hui devient le 100 %.** Le volume de départ est 50 %.
- Le son reste propre jusqu'à 100 %. À 0 %, silence.
- Le curseur reste sur la carte du bot, de 0 à 100 %, et chacun règle le sien. Le volume d'une vidéo ne change pas.

### Les lignes des files

Pour la file de la musique et celle des vidéos :

- **Le bouton pour retirer un élément est toujours visible**, quelle que soit la longueur du titre. C'est une petite icône, avec « Retirer » au survol.
- **Plus de note de musique** devant les titres, ni de pictogramme pour les vidéos : on sait déjà dans quelle file on est.
- **Un titre trop long défile** quand la souris est sur la ligne. Sinon, il finit par « … ». Si le système demande moins d'animations, il ne défile pas et se lit en entier dans une bulle.

### L'icône près de l'horloge

**Hors vocal, c'est l'icône de Disvoice**, même micro ou son coupé. En vocal, un simple cercle, sans rien dessiné dessus, à quatre états, sous Windows et macOS :

- je parle ;
- je ne parle pas ;
- micro coupé ;
- son coupé, donc micro aussi.

**Aucune notification dessus**, ce n'est pas son rôle. Le nombre de mentions et de messages privés reste sur l'icône de la barre des tâches ou du Dock.

## Hors de la V1.14

Contrôle de la lecture ouvert à tous (vu avec les droits de la 1.15), filtres de recherche, refonte de l'écran d'administration, fond animé et halo dans tous les thèmes. Regarder sans être en vocal, directs YouTube, mélanger et répéter la file, vote, sous-titres, autres sources que YouTube.
