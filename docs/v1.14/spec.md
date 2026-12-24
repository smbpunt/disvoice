# V1.14 — Musique et vidéos YouTube

Choix fonctionnels arrêtés avec Bastien le 24/12/2026.

## 1. Principe

**Le but : regarder une vidéo ensemble, au même moment, dans Disvoice.** Comme sur un site où l'on regarde YouTube à plusieurs : quelqu'un met un lien, ceux qui veulent cliquent sur « Regarder », tout le monde voit la même chose, d'autres ajoutent des vidéos à la suite. À la fin d'une vidéo, on passe à la suivante ; sans suivante, le lecteur se ferme. Entre deux façons de faire, prendre la plus simple.

- C'est une **fonction du serveur**, pilotée par des commandes. Ce n'est pas un bot IA, et elle n'a aucun lien avec `disvoice-bot`, le bot d'administration.
- On écrit une commande, et la musique ou la vidéo se lance **pour tout le canal**.
- **Tous les canaux peuvent s'en servir en même temps**, chacun avec sa propre lecture et sa propre file. Un canal n'attend jamais qu'un autre ait fini.
- Dans un canal, la lecture se présente comme un participant. Ce n'est pas un membre : ni profil, ni messages privés, ni rôle.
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
- Musique et vidéos partagent **une seule file par canal**, jouée dans l'ordre des demandes.
- Une **playlist** ajoute ses morceaux à la file. Les directs sont refusés.

## 5. Contrôler

- **Celui qui a lancé** un morceau ou une vidéo le contrôle : pause, reprise, avancer ou reculer où il veut, passer, retirer de la file.
- Il règle aussi la **vitesse d'une vidéo** : 1, 1,25, 1,5 ou 2.
- Ces actions valent **pour tout le monde**, faites avec nos boutons ou **directement dans l'image YouTube** : si celui qui a la main met en pause, c'est en pause pour tous.
- **Un admin a toujours la main** : il fait tout cela sur n'importe quelle lecture, l'arrête ou vide la file.
- S'il quitte le canal, la lecture continue et **toutes les personnes du canal** peuvent la contrôler.
- Tout se fait par des commandes et par des **boutons dans l'appel** : lecture en cours, barre d'avancement, file, pause, suivant, vitesse.
- La lecture s'arrête quand la file est finie ou que le canal vocal est vide.

## 6. Regarder et écouter

- La **musique** s'entend dès qu'on est dans le canal.
- Une **vidéo ne s'ouvre jamais seule** : chacun clique sur « Regarder ».
- Un seul clic suffit pour toute la file, jusqu'à « Ne plus regarder ».
- **Tant que personne ne regarde, rien n'avance** : la vidéo attend, sans limite de temps, et reste dans la file. Rien n'est passé tout seul. Si tout le monde arrête en cours de route, elle attend là où elle en était.
- Un retardataire la prend **là où elle en est**.
- Lancer une vidéo quand rien ne joue fait **un son dans le canal**, comme un partage. Les suivantes de la file n'en font pas.
- **Chacun a sa propre qualité** : c'est le lecteur YouTube qui la gère.
- La vidéo **s'ajoute** aux trois partages du canal, elle ne prend pas une de leurs places.
- **Volume commun**, et chacun règle le sien en plus. La lecture baisse pour la parole prioritaire d'un admin, pas quand un membre parle.

## 7. Messages dans le chat

- **Un message par morceau ou par vidéo**, avec le titre, le lien et la personne qui l'a demandé. On retrouve ainsi ce qui a été écouté.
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

## Hors de la V1.14

Regarder sans être en vocal, directs YouTube, mélanger et répéter la file, vote, sous-titres, autres sources que YouTube.
