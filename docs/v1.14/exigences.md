# Disvoice V1.14 — Exigences numérotées

Écrites le 24/12/2026 à partir de `docs/v1.14/spec.md`, qui fait foi, après comparaison au code, à la documentation de YouTube et à celle de `yt-dlp` (le § cité entre parenthèses). Une exigence modifiée par une version suivante l'est dans le fichier de cette version (« Exigences modifiées »).

## Spécifications fonctionnelles V1.14

La V1.14 s'ajoute à la V1.13 et ne porte que sur la **musique et les vidéos YouTube dans un canal vocal**. Les choix techniques et les tâches sont dans [PLAN.md](../PLAN.md), les limites connues et les choix de cadrage à valider dans [decisions.md](decisions.md). Les textes entre guillemets sont les textes français ; leur traduction anglaise est dans les catalogues (F187).

« Lecture » désigne ce qu'un canal vocal joue, musique ou vidéo ; « élément », un morceau ou une vidéo de la file ; « demandeur », la personne qui l'a lancé ; « lecteur », le lecteur officiel de YouTube ; « programme de musique », le programme compagnon, facultatif.

F531 (rien ne contacte YouTube sans l'accord de la personne), F533 (jamais de lecture cachée) et F548 (la voix n'y perd rien) sont **exigées avec leurs tests**.

La version sort en deux livraisons : les vidéos par lien (F514 à F543 et F554, sauf la recherche et les playlists), puis la musique, la recherche et les playlists.

### Exigences modifiées

- **F136 (étendue)** — Un son de plus, « Vidéo lancée » (F554). « Partage arrêté par un admin » devient « Partage interrompu » : le même son dit aussi, au partageur et aux personnes du canal, que la fenêtre partagée s'est fermée (F555).
- **F118 (étendue)** — La vidéo YouTube ne compte pas dans les 3 partages du canal (F535).
- **F381, F400 (étendues)** — Le serveur contacte aussi YouTube, et lui seul, quand une lecture est lancée, même si les aperçus de liens sont désactivés. Les textes de F400 le disent.
- **F385 (étendue)** — La carte d'un aperçu YouTube a un bouton « Regarder ensemble » (F518). La vidéo ne se lit toujours pas dans le chat.
- **F427 (étendue)** — Seule exception : après l'accord de F531, le lecteur contacte YouTube depuis le client.
- **F434, F435 (étendues)** — La lecture est baissée comme les voix et les partages (F526).
- **F465, F467 (étendues)** — Elles ne valent pas pour le lecteur, qui suit F533.
- **F489 (étendue)** — Une vidéo YouTube qui joue chez moi empêche la veille, comme un partage regardé.

### Lancer (§ 1, 4 et 9)

- **F514** — Une commande écrite dans le chat agit sur la lecture du canal vocal où l'on est : `!play <titre ou lien>`, `!watch <titre ou lien>`, `!pause`, `!resume`, `!seek <position>` (`1:30`, `1:02:03`, `83`, `+30`, `-10`), `!skip`, `!remove <numéro>`, `!speed <1, 1.25, 1.5 ou 2>` (virgule admise), `!volume <0 à 100>`, `!queue`, `!stop` et `!clear`. Majuscules ou minuscules. Le client la reconnaît en début de message ; elle n'est ni publiée ni gardée. Une commande mal écrite n'envoie rien, garde le texte et dit quoi corriger. Un mot inconnu après `!` reste un message ordinaire, comme une commande dans une réponse, une modification ou un message avec fichier.
- **F515** — Un lien se lance directement : `youtube.com` (vidéo, `shorts`, `live`, `embed`), `youtu.be`, `music.youtube.com`. Un lien de vidéo qui porte aussi une playlist lance la vidéo seule. L'instant de départ d'un lien est ignoré. Un lien d'un autre site est refusé.
- **F516** — Il faut être en vocal sur ce serveur, avoir le droit de lancer (F541) et pouvoir écrire dans le canal où l'on tape. La discussion d'un canal vocal convient ; un message privé ou un groupe, non. Sinon, un message dit pourquoi, le texte est gardé, et le serveur refuse aussi.
- **F517** — Un titre propose les 5 premiers résultats au-dessus de la saisie, au demandeur seul : titre, chaîne, durée. On choisit aux flèches, à Entrée ou à la souris ; Échap ferme. Ni directs ni miniatures. Rien n'est publié ni gardé. Demande le programme de musique.
- **F518** — L'aperçu d'un lien YouTube a un bouton « Regarder ensemble », qui lance la vidéo dans mon canal vocal. Hors vocal ou sans le droit, il est grisé avec la raison. Il n'existe pas sur l'aperçu d'une playlist ou d'une chaîne, ni dans les messages privés et les groupes, ni quand la fonction est coupée.
- **F519** — Un canal a une seule file, musique et vidéos mêlées, dans l'ordre des demandes : 50 éléments au plus, dont 25 par membre. Une playlist ajoute ce qui tient et dit combien (« 25 ajoutés sur 80 »). Un morceau dure 6 h au plus, une vidéo 12 h. Le demandeur voit la place obtenue. Un membre fait 10 lancements et 10 recherches par minute au plus ; au-delà, un message lui dit d'attendre.
- **F520** — Sont refusés, chacun avec sa phrase : direct, vidéo réservée aux adultes, interdite hors de YouTube, privée ou introuvable, trop longue, file pleine. Avec le programme de musique, le refus arrive au lancement. Sans lui, un direct ou une vidéo pour adultes peut n'être reconnu qu'à l'ouverture du lecteur : il est alors traité comme F536. Un direct que le lecteur ne signale pas peut donc jouer : c'est une limite connue.
- **F521** — Chaque canal vocal a sa propre lecture et sa propre file. Aucun n'attend un autre. Pas de limite au nombre de vidéos en même temps sur un serveur.

### Contrôler (§ 5 et 9)

- **F522** — Contrôlent un élément : son demandeur s'il est dans le canal, un admin toujours, et toutes les personnes du canal si le demandeur n'y est plus. Le demandeur qui revient reprend la main. Une seule règle, vérifiée par le serveur à chaque demande.
- **F523** — Qui contrôle peut mettre en pause, reprendre, aller à une position, passer, retirer de la file, et changer la vitesse d'une vidéo : 1, 1,25, 1,5 ou 2. L'effet vaut pour tous. Une position au-delà de la durée passe à l'élément suivant. La vitesse ne s'applique pas à la musique. Deux personnes qui passent en même temps ne passent qu'un élément.
- **F524** — Un admin peut tout arrêter (`!stop`) et vider la file (`!clear`). Chez un membre, `!clear` retire ses propres éléments en attente.
- **F525** — La lecture s'arrête quand la file est finie ou que le canal est vide depuis 30 secondes ; elle est en pause pendant ce délai, et reprend au retour si elle jouait. Un canal supprimé l'arrête tout de suite. Rien n'est gardé après un redémarrage du serveur.
- **F526** — Un volume commun, de 0 à 100 %, réglé par qui contrôle, 100 % au départ et remis à 100 % quand la file est finie. Chacun a en plus son propre volume de lecture, 50 % au départ, gardé d'un lancement à l'autre. La lecture baisse pour la parole prioritaire (F437), jamais quand un membre parle. Casque coupé : rien ne s'entend, la lecture continue. *Test* : une seule fonction pure pour la musique et pour le lecteur.

### Dans l'appel (§ 1 et 5)

- **F527** — La lecture apparaît avec les participants, dans l'appel et dans la liste des canaux : pictogramme, titre, « Musique » ou « Vidéo ». Ce n'est pas un membre : ni profil, ni message privé, ni rôle, et elle ne compte pas dans le nombre de personnes.
- **F528** — L'appel a un bandeau : titre, demandeur, pause, suivant, vitesse, volumes, file, temps écoulé et barre d'avancement. Sans le contrôle, les boutons ne s'affichent pas et la barre ne se tire pas. La barre n'envoie sa position qu'au relâchement. La file s'ouvre dans la colonne de droite, avec « Retirer ». Un admin l'ouvre aussi pour un canal où il n'est pas, depuis le menu du canal : elle montre alors le même bandeau en haut. Le client calcule l'avancement seul ; il ne redessine qu'une fois par seconde, et seulement si le bandeau est affiché et que la lecture avance.
- **F529** — Écrire `!` en début de message propose les commandes permises, avec une courte explication.

### Regarder une vidéo (§ 2 et 6)

- **F530** — Une vidéo passe par le lecteur officiel de YouTube, dans le composant web du système. Elle ne s'ouvre jamais seule : chacun clique sur « Regarder ». Ce choix vaut pour les vidéos suivantes de la file, jusqu'à « Ne plus regarder », le départ du canal ou la fin de la file. Le composant n'est chargé que pendant une vidéo regardée, et libéré ensuite, ou après une minute caché. *Test* : aucun composant créé sans ce clic.
- **F531** — Au premier « Regarder » sur un poste, une fenêtre dit que YouTube verra l'adresse IP et peut déposer des cookies, avec les liens vers notre page de confidentialité, les conditions de YouTube et la politique de Google. Sans accord, rien n'est chargé. L'accord est gardé et se retire dans les réglages. Avant ce clic, le client ne contacte jamais YouTube, miniatures comprises. *Test* : les deux chemins, avec un faux lecteur.
- **F532** — Rien ne s'affiche par-dessus le lecteur, qui fait au moins 200 × 200 points ; nos boutons sont à côté. Ses commandes restent visibles, pour que chacun choisisse sa qualité. S'il n'a pas la place, il ne joue pas et le client dit d'agrandir la fenêtre ou d'ouvrir la vidéo à part.
- **F533** — Le lecteur ne joue jamais caché : il est en pause **chez moi**, et retiré, quand l'appel n'est plus affiché (chat, réglages, autre serveur), quand sa fenêtre est réduite ou cachée, quand un panneau, une carte ou un menu le recouvrirait, et derrière un plein écran de Disvoice. Au retour, il reprend seul là où en sont les autres. Recouvert par une autre application, il continue. *Test* : une fonction pure, cas par cas ; chaque menu qui peut toucher le centre est connu de la règle.
- **F534** — Chacun voit la même chose au même moment, à une seconde près, hors publicité et chargement. Un retardataire arrive là où en est la vidéo. Après une publicité, une coupure ou un chargement, le client rattrape seul. On ne touche pas aux publicités. Pause, reprise, position et vitesse changées dans le lecteur par qui contrôle (F522) valent pour tous, comme avec nos boutons ; une pause due à une publicité, à un chargement ou à F533 ne compte pas. Chez les autres, une pause ne vaut que chez soi, avec « Rejoindre » ; une position ou une vitesse reviennent à celles de tous. Une vidéo n'avance que si quelqu'un la regarde : elle démarre quand elle joue vraiment chez une première personne, publicité de départ passée, et attend à sa position quand plus personne ne la regarde. Elle attend sans limite de temps et n'est jamais passée faute de spectateur. À la fin, la suivante s'ouvre seule chez qui regardait ; sans suivante, le lecteur se ferme.
- **F535** — La vidéo prend place dans l'appel à côté des partages, sans compter parmi les trois. Elle peut s'ouvrir dans une fenêtre à part et en plein écran, le bandeau hors de l'image. Chat ouvert, un rappel propose de revenir à l'appel ou d'ouvrir la vidéo à part.
- **F536** — Une vidéo que YouTube refuse de lire donne un message, et la file passe à la suivante. Un direct reconnu dans le lecteur est traité de même. Le serveur ne passe que si le demandeur ou un admin le constate dans son lecteur, ou tous ceux qui la regardent : un blocage dans un seul pays ne coupe pas les autres. Une panne locale ne se voit que chez la personne.
- **F537** — Le lecteur est isolé : une page à nous, contenue dans l'application, qui n'ouvre que YouTube ; ni accès aux fichiers, ni micro, ni caméra, ni téléchargement ; un lien cliqué s'ouvre dans le navigateur. Rien de la session n'est gardé sur le disque après la fermeture. Ce que la page renvoie est vérifié et borné.
- **F538** — Si le composant web manque ou ne démarre pas, « Regarder » est grisé avec la raison et un lien d'aide ; le reste de Disvoice marche.

### Messages dans le chat (§ 7 et 9)

- **F539** — Quand un élément joue vraiment, ou quand il est refusé, un message dit son titre, son lien, s'il s'agit de musique ou de vidéo, et qui l'a demandé, dans le canal où il a été lancé, ou dans celui du lien pour « Regarder ensemble ». Un seul message par élément, dans la langue de chacun. Pour une vidéo refusée, il dit pourquoi. Il ne nomme jamais le canal vocal. Si le demandeur ne peut plus écrire dans ce canal, il n'y a pas de message.
- **F540** — Il ne compte pas comme non lu et ne donne ni son, ni notification, ni mention, y compris après une reconnexion. Il se retrouve par la recherche du titre, suit la rétention, se supprime comme un message du demandeur, et ne se modifie pas. Le bot d'administration l'ignore.

### Droits et réglages (§ 8)

- **F541** — Chaque canal vocal a un droit de lancer : « tout le monde » (par défaut), « admins seulement » ou « personne ». « Personne » vaut aussi pour les admins, comme pour les partages. Il est distinct du partage et de la webcam, et vérifié à un seul endroit du serveur. Un changement retire aussitôt ce qui n'est plus permis, lecture en cours comprise ; un admin rétrogradé perd aussi ce qu'il a lancé dans un canal « admins seulement ».
- **F542** — Un admin peut couper la fonction pour tout le serveur ; tout s'arrête alors, `!` ne propose plus rien, et une commande répond « Fonctionnalité non disponible sur ce serveur », sans être publiée. Ce réglage et le droit de F541 se font dans le client et dans le fichier de configuration, à chaud, avec les effets décrits dans le plan.
- **F543** — Le titre de la lecture est vu de ceux qui voient le canal vocal ; la file et le volume, de ceux qui y sont et des admins. Le canal texte d'origine ne leur est pas donné.
- **F554** — Lancer une vidéo dans un canal où rien ne joue y donne un son, « Vidéo lancée », aux autres participants, avec les réglages des autres sons. Les vidéos suivantes de la file n'en donnent pas, la musique non plus.
- **F555** — Quand l'application ou la fenêtre partagée se ferme, le partage s'arrête en deux secondes au plus, pour le partageur comme pour les spectateurs. Le partageur en lit la raison ; lui et les personnes du canal entendent un son. Une fenêtre réduite, ou d'une autre taille, n'arrête rien. *Test* : règle pure sur l'état de la fenêtre, et fenêtre fermée sous Windows en CI. (Ajoutée le 26/12/2026, T228.)

### Musique (§ 1, 3 et 6)

- **F544** — La musique s'entend dès qu'on est dans le canal, en stéréo, sans clic. Elle continue quand Disvoice est réduit ou caché, donc pendant un jeu. Pause, position et morceau suivant prennent effet chez tous en même temps.
- **F545** — La musique, la recherche et les playlists passent par un programme à part, facultatif, installé une fois, qui sert tous les canaux. Il se connecte au serveur sur le port existant, avec une clé que l'admin déclare dans le fichier de configuration. Il peut tourner sur une autre machine. Ce n'est pas un membre : il n'apparaît nulle part et ne prend pas de place. Il ne reçoit ni message, ni pseudo, ni nom de canal : seulement un identifiant de vidéo ou le texte d'une recherche.
- **F546** — Sans ce programme, `!play`, un titre et une playlist répondent « Fonctionnalité non disponible sur ce serveur », et les vidéos marchent avec un lien. Un admin voit s'il est connecté, sa version, celle de `yt-dlp`, et ce qui ne va pas.
- **F547** — Le serveur vérifie tout ce que ce programme lui envoie : ce qu'il a demandé et rien d'autre, tailles, durées, titres. Un programme malveillant ne peut que jouer un autre son là où une musique est lancée. Côté programme, seuls des identifiants vérifiés et un texte borné entrent dans `yt-dlp`, dont la durée, la mémoire et le nombre de processus sont limités.
- **F548** — La musique ne dégrade pas la voix. *Test* : 5 canaux de 10 personnes avec musique, 50 clients en vocal, 0 trame de voix perdue.
- **F549** — Programme de musique perdu en plein morceau : la musique se met en attente et reprend au même endroit s'il revient en moins d'une minute ; sinon ce morceau et tous ceux de la file sont retirés d'un coup, avec un seul avis dans l'appel. Les vidéos ne sont pas touchées.
- **F550** — Le programme met `yt-dlp` à jour seul, au démarrage et chaque jour. Il vérifie la signature et la somme, essaie la nouvelle version et garde l'ancienne si la nouvelle marche moins bien. Une mise à jour ne coupe pas une musique.
- **F551** — Les sons récupérés sont temporaires : 2 Go au plus, effacés 10 minutes après la fin du morceau et à chaque démarrage. Rien n'est gardé côté serveur ni côté client.
- **F552** — La documentation dit clairement que `yt-dlp` est contraire aux conditions de YouTube, que YouTube peut bloquer l'adresse de la machine, et que la décision revient à l'admin qui l'installe.
- **F553** — L'image du serveur n'embarque ni `yt-dlp` ni le programme de musique, qui a sa propre image publiée. Aucun compte YouTube n'est utilisé.

### Rôles (ajouts V1.14)

| Action | Membre | Admin |
| --- | --- | --- |
| Lancer, canal « tout le monde » | Oui | Oui |
| Lancer, canal « admins seulement » | Non | Oui |
| Lancer, canal « personne » | Non | Non |
| Contrôler ce qu'il a lancé, ou ce dont le demandeur est parti | Oui, s'il est dans le canal | Oui |
| Contrôler ce qu'un autre présent a lancé | Non | Oui |
| Tout arrêter, vider toute la file | Non | Oui |
| Régler le droit d'un canal, couper la fonction | Non | Oui |

### Choix techniques V1.14

| Brique | Choix V1.14 |
| --- | --- |
| Lecteur | Lecteur IFrame officiel, dans `WKWebView` (macOS) et WebView2 (Windows), sans `wry` |
| Horloge | Tenue par le serveur ; chaque événement porte la position au moment de l'envoi |
| Musique | `yt-dlp`, dans un programme à part ; son Opus d'origine relayé sans réencodage, sans ffmpeg |
| Lien serveur – programme | WebSocket existant, chemin à part, clé Ed25519 déclarée dans le fichier |
| Moteur JavaScript de `yt-dlp` | QuickJS-NG |

### Exigences non fonctionnelles V1.14

Celles de la V1.13 ne changent pas. Les mesures sont notées et signalées, avec les replis du plan.

| Exigence | Cible V1.14 |
| --- | --- |
| Écart entre deux personnes qui regardent, hors publicité | moins de 1 s dans 95 % des mesures |
| Première image et son après « Regarder » | moins de 4 s |
| Mémoire ajoutée par une vidéo 1080p | moins de 600 Mo, rendus après la fermeture |
| `!play` avec un lien, premier son | moins de 8 s dans 95 % des cas |
| Recherche | moins de 4 s dans 95 % des cas |
| Débit montant du serveur par auditeur de musique | environ 160 kbit/s |
| Voix pendant la musique, 50 clients | inchangée : 0 perte |
| Ports ouverts par le serveur | inchangé : 1 TCP + 1 UDP |
