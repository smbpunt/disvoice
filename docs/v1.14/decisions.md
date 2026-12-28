# Disvoice V1.14 — Décisions et mesures

Partie V1.14 de [DECISIONS.md](../DECISIONS.md).

## V1.14 — ce que l'analyse a trouvé (24/12/2026)

Lecture seule, par quatre sous-agents (lecteur ; programme de musique et son ; serveur et protocole ; interface), puis relecture des points critiques par la session principale. Aucun build, aucune vidéo lue, aucun `yt-dlp` lancé. **[V]** : lu dans le code ou une page officielle, ou essayé. **[S]** : supposé, à prouver par un prototype ou à la main.

**Lecteur**

- **[V] Piège Windows** : gpui 0.2.2 se dessine au-dessus des fenêtres enfants (`directx_renderer.rs:793`, `CreateTargetForHwnd(hwnd, true)`). Un lecteur WebView2 posé dans la fenêtre y serait invisible. gpui lit au démarrage `GPUI_DISABLE_DIRECT_COMPOSITION` (`platform.rs:138`), qui change ce mode ; l'auteur du [correctif de Zed](https://github.com/zed-industries/zed/pull/66368) dit que cela suffit. gpui 0.3.0 contient le correctif.
- **[V] `wry` écarté** : sa création de vue fait tourner la boucle de messages pendant que gpui est emprunté, d'où des [plantages intermittents](https://github.com/longbridge/gpui-kit/issues/3984) avec une version proche de gpui ; il charge aussi la page sans adresse de base, donc sans l'identité que YouTube demande.
- **[V] Identité** : sans en-tête `Referer`, le lecteur répond « Erreur 153 » ; avec, il répond correctement (essayé sur la page, pas sur une lecture). Format demandé : `https://` suivi de l'identifiant de l'application. Notre `.zip` Windows n'a pas d'identité de paquet : cas non prévu par YouTube, nous prenons la même que sous macOS.
- **[V] Aucun événement de publicité** dans l'API. **[S]** Ce que valent temps, durée et volume pendant une publicité.
- **[V] Le son du lecteur ne passe pas par Disvoice** : il n'est pas dans la référence de l'annulation d'écho (`audio/worker.rs`), et sort par la sortie du système.
- **[S] Partage d'écran avec le son** : macOS exclut du partage le son du processus Disvoice ; WebKit joue dans un autre processus, donc la vidéo pourrait s'entendre deux fois. Sous Windows, l'arbre de processus est exclu, WebView2 en fait sans doute partie.
- **[V] La vue d'appel laisse sa place au chat.** Écrire une commande cache donc la vidéo, qui se met en pause chez soi.
- **[V] À 860 × 600**, l'image d'un partage ferait environ 316 × 180 points (calculé) : moins que les 200 exigés, d'où une disposition compacte.

**YouTube**

- **[V] L'oEmbed ne donne ni durée, ni direct, ni limite d'âge** (35 essais). Un direct en cours et une vidéo pour adultes y répondent comme une vidéo normale. Intégration interdite : 401 ; privée : 403 ; `/embed/` : 404. Une playlist n'y donne que son titre.
- **[V] Les [règles pour développeurs](https://developers.google.com/youtube/terms/developer-policies) visent l'application entière**, donc Disvoice dès qu'il embarque le lecteur. Elles interdisent notamment de télécharger ou garder du contenu, de séparer le son de l'image, d'accéder au contenu autrement que par l'API, et de proposer une lecture en arrière-plan (III.E et III.I). La musique par `yt-dlp` va contre ces points. Le risque n'est donc plus seulement une adresse bloquée : YouTube pourrait refuser le lecteur à Disvoice.
- **[V] Deux obligations absentes de la spec** : une politique de confidentialité acceptée avant l'usage (III.A.2), couverte par F531 ; et la recherche du statut « Made for Kids » de chaque vidéo (III.E.4.j), qui demande une clé Google.
- **[V] Repli « le serveur diffuse la vidéo »** : il enlève les publicités et contourne l'API ; il coûterait environ 60 Mbit/s par canal de 15 personnes en 1080p, et le 2K demanderait sans doute un réencodage **[S]**.

**`yt-dlp` et le son**

- **[V] Un moteur JavaScript est devenu nécessaire.** QuickJS-NG : 2,8 Mo, statique ; Deno : 43 Mo compressé, pas de version pour Alpine.
- **[V] YouTube casse `yt-dlp` souvent** : les réglages d'office ont changé en août, octobre, novembre et décembre 2026. Des tickets « Sign in to confirm you're not a bot » sont encore ouverts cette semaine.
- **[S] Un serveur loué sera souvent bloqué**, une connexion de particulier rarement. C'est le risque n° 1 de la musique.
- **[V] La mise à jour intégrée** de `yt-dlp` ne vérifie pas la signature, continue sans somme si le fichier manque, et efface l'ancienne version.
- **[V] str0m coupe en plusieurs paquets une trame Opus trop grosse** (`packet/opus.rs`), que le récepteur prend pour des trames distinctes. La limite actuelle du relais (1 275 octets, `voice/peer.rs`) ne protège pas ; la voix n'y arrive jamais.
- **[V] La voix est décodée en mono**, le son des partages en stéréo : la musique suit le second.

**Serveur**

- **[V] Tout le relais est indexé par `UserId`** : présence, pistes sortantes, `voice_track`.
- **[V] Une demande qui attend le réseau bloque toute la session** (`net/session.rs:232`) : l'accusé doit être immédiat, le résultat un événement.
- **[V] Aucun message « système » n'existe** ; le non-lu se calcule au serveur (`storage/sqlite/chat/read_state.rs`, et le stockage en mémoire des tests) et au client (`client-core/state/chat.rs`).
- **[V] `VoiceEvent::Seated` ne dit pas quel canal** (`voice/screen/mod.rs`) : à lui ajouter, la file en a besoin.
- **[V] Un programme connecté comme un membre** prendrait une place, aurait un profil et recevrait les messages : exclu par la spec.

## V1.14 — choix techniques

**État commun (serveur)**

- **Commandes reconnues par le client**, envoyées comme demandes typées. Le serveur n'interprète aucun texte de message.
- **`playback/`, une tâche à part** de la tâche vocale, prévenue des arrivées et départs comme la tâche d'écran. File et horloge sont purs. Rien en base, sauf droits, réglages et messages.
- **Horloge** : l'événement porte la position **au moment de l'envoi** ; le client l'ancre sur sa propre horloge. Ni heure commune ni synchronisation d'horloges ; l'erreur est un trajet réseau.
- **Chaque demande porte l'identifiant de l'élément** ; si ce n'est plus le bon, elle réussit sans effet.
- **Vie d'une vidéo** : `waiting` (personne ne regarde) → `loading` (un lecteur ouvert) → `playing` au premier rapport « ça joue ». Quand le dernier lecteur est retiré, retour à `waiting`, à la même position. Aucun délai ne fait passer un élément. Le client n'annonce `watch_playback` que lorsque son lecteur est réellement affiché, et `unwatch_playback` quand il est retiré ; pour la vidéo suivante, il le refait seul.
- **Rapport « ça joue »** : envoyé quand la position avance depuis une seconde, avec la durée ; `getDuration()` vaut 0 avant. Il est renvoyé si la durée change, et la règle ci-dessous est refaite : une durée de publicité est ainsi corrigée. Ce que vaut la durée pendant une publicité se mesure en T202.
- **Durée** : donnée par le programme de musique ; sinon par les lecteurs, médiane des rapports, la plus longue s'il n'y en a que deux, 12 h au plus. Le serveur décide seul de la fin. C'est une exception assumée à « le client n'est jamais cru sur parole » : au pire, un élément finit trop tôt ou trop tard.
- **Blocage** : codes 100, 101 et 150 seulement. **Direct** : rapport à part, quand la durée grandit avec la position, règle à confirmer par T202. Le code 153 est une faute de Disvoice, journalisée.
- **Message d'un élément** : une ligne de `messages` au nom du demandeur, corps vide, avec une table `playback_notes`. `MessageContent` devient un choix à deux cas : un oubli ne compile pas.
- **Droits** : `rights/playback.rs`, deux fonctions, `may_launch` et `may_control`. Rien de plus pour la V1.15.

**Lecteur (client)**

- **`objc2-web-kit` 0.3.2 et `webview2-com` 0.39.1**, dans `crates/platform`, derrière deux petits traits de `client-core` : commander, et poser la vue. Un faux lecteur pour les tests. Aucune fonction de rappel ne touche à gpui : tout passe par un canal.
- **Windows, voie A** : `GPUI_DISABLE_DIRECT_COMPOSITION=1`, posée à la première ligne de `main` par une fonction de `crates/platform` (`set_var` est `unsafe`). Elle change le rendu de tout le client, donc se mesure aussi avec les vidéos de la V1.12.
- **Page locale** servie sous `https://io.github.smbpunt.disvoice`, dans le binaire, politique de contenu stricte. Domaine `www.youtube.com` : le mode sans cookies est réservé aux sites web.
- **Commandes de YouTube visibles** : les cacher retirerait le choix de la qualité, voulu par la spec. Un geste fait dans le lecteur par qui contrôle est envoyé comme une demande ordinaire (`control_playback`) ; le serveur vérifie le droit comme pour un bouton. Le client n'envoie rien pour un changement qu'il a lui-même demandé, ni pendant une publicité, un chargement ou un rattrapage : façon de les distinguer à mesurer en T202.
- **Rattrapage** : un saut à partir de 0,75 s d'écart sur deux mesures, seulement si la vidéo avance vraiment, puis 5 s sans correction ; après 3 échecs, « Resynchroniser ». Seuils à régler au prototype. Jamais de rattrapage par la vitesse.
- **`video_plan`** (V1.12) reste la seule règle de ce qui joue ; le lecteur y entre avec son propre genre.

**Programme de musique**

- **`crates/music`, binaire `disvoice-music`**, image à part, publiée. Il ouvre une connexion sortante vers le port du serveur, chemin `/music`, avec ses propres types de messages : un membre ne peut pas en envoyer, ni l'inverse. Un seul à la fois ; le nouveau remplace l'ancien, qui reste inactif sans se reconnecter jusqu'à son redémarrage (s'il s'arrêtait, Docker le relancerait et les deux se chasseraient sans fin).
- **Refus** : message `refused` avec sa raison ; le programme attend alors de 30 secondes à 5 minutes avant de réessayer. Ses échecs ont leur propre compteur : mal configuré chez l'admin, il ne doit pas bloquer l'adresse de son client.
- **Clé Ed25519 plutôt que secret partagé.** Le programme crée sa clé et affiche la partie publique, que l'admin met dans `[playback] companion_key`. Rien de secret dans le fichier ; retirer la clé coupe la connexion à chaud. La signature couvre le défi, l'empreinte du certificat vu et la version, sous un préfixe à elle : une connexion interceptée est refusée.
- **Le serveur demande les trames**, par blocs d'une seconde, garde 10 s d'avance et les cadence lui-même. Il tient donc la position ; un saut ou une pause n'annule rien à distance ; le programme peut être loin.
- **`TrackSource = Member | Music`**, pas un faux membre. Le temps RTP suit le temps réel, jamais la position du morceau. Piste ouverte à la première musique du canal, gardée ensuite.
- **Trames de 20 ms et 1 000 octets au plus**, vérifiées des deux côtés. Un son qui n'est pas de l'Opus à 20 ms est refusé, sauf si le prototype montre que c'est fréquent.
- **Mise à jour faite par nous** : version `nightly`, conseillée par le projet, signature GPG et somme obligatoires, vidéo témoin, version précédente gardée. `yt-dlp` n'est pas dans l'image : il y serait périmé, et ses exécutables sont sous GPLv3+.
- **Conteneur sans privilège**, système en lecture seule sauf `/data` et `/tmp`, processus et mémoire bornés.

**Dépendances ajoutées** (versions vérifiées à la prise) : client, `objc2-web-kit`, `webview2-com` ; programme de musique, `symphonia-format-mkv` (MPL-2.0), `zip`, `pgp`. Serveur : aucune.

**Écarté** : WebRTC entre le programme et le serveur ; ffmpeg ; Deno ; API officielle de données (clé Google par serveur) ; oEmbed ou page lue pour deviner la durée ; volume égalisé entre morceaux ; miniatures.

## V1.14 — choix de cadrage

Faits en découpant, là où la spec ne disait rien ou ne pouvait pas être tenue telle quelle.

**Réponses de Bastien (24/12/2026)**

- **Q1** — Règles de YouTube : la musique par `yt-dlp` met en cause Disvoice entier, lecteur compris. **Réponse** : proposition gardée sans objection, les deux restent, vidéos d'abord ; la musique est un programme à part que chaque admin choisit d'installer.
- **Q2** — Mesure de 48 h (T203). **Réponse** : sur le NAS de Bastien, pas sur un serveur loué.
- **Q3** — Si le lecteur échoue complètement (T202) : proposition gardée sans objection, les vidéos sont reportées. Ni diffusion par le serveur, ni simple lien vers le navigateur.
- **Q4** — Ouvrir le chat met la vidéo en pause chez soi. Proposition gardée sans objection : boutons dans l'appel, fenêtre à part et rappel dans le chat. Pas de petit lecteur dans le chat.

Il demande surtout de **ne pas compliquer** : le but est de regarder une vidéo ensemble, comme sur un site prévu pour cela.

**Choix faits**, présentés à Bastien le 24/12/2026 ; C2, C4 et C14 sont changés par ses réponses, les autres sont gardés sans objection.

- **C1** — Sans le programme de musique, un direct ou une vidéo pour adultes n'est reconnu qu'à l'ouverture du lecteur ; les playlists y sont impossibles, vidéos comprises (F520, F546). La spec les refuse ou les permet sans cette réserve.
- **C2 (changé)** — Une vidéo n'avance que si quelqu'un la regarde ; sinon elle attend, sans limite de temps, et rien n'est passé. Un clic sur « Regarder » vaut pour toute la file (F530, F534).
- **C3 (changé le 28/12/2026)** — Pour une vidéo, le message arrive dès son tour ; une playlist a un seul message (F539, F563, D14 et D22).
- **C4 (changé)** — Une pause faite dans le lecteur par qui contrôle vaut pour tous ; par un autre, chez lui seulement (F534).
- **C5 (changé le 28/12/2026)** — Plus de volume commun ; volume personnel à 50 % au départ (F526, D1).
- **C6 (changé le 28/12/2026)** — Bornes : 200 éléments, 100 par membre (D21), 6 h de musique, 12 h de vidéo (F519).
- **C7** — 30 secondes de grâce quand le canal se vide, pour qu'une coupure n'efface pas la file (F525).
- **C8** — « Personne » vaut aussi pour les admins au lancement ; ils gardent le contrôle (F541).
- **C9** — Fermer le droit arrête la lecture en cours, comme pour les partages (F541).
- **C10** — `!clear` d'un membre retire ses éléments (F524).
- **C11** — Un lien `watch` qui porte une playlist lance la vidéo seule : ces liens traînent souvent un « mix » non choisi (F515).
- **C12** — Une commande marche aussi dans la discussion d'un canal vocal (F516).
- **C13** — Le lecteur continue quand une autre application le recouvre, comme les partages ; YouTube n'en dit rien (F533).
- **C14 (changé)** — Un son annonce une vidéo lancée quand rien ne jouait (F554).
- **C15** — Une version à la fin de chaque livraison : `0.14.0-beta.1`, puis `0.14.0-beta.2`.

- **C16** — Une vidéo bloquée n'est passée que si le demandeur, un admin ou tous les spectateurs le constatent (F536).
- **C17** — La file n'est visible que des présents et des admins (F543).
- **C18 (changé le 28/12/2026)** — Programme de musique perdu : reprise seule sous une minute, file gardée jusqu'à 10 minutes, puis musique retirée ; les vidéos restent (F549, D26).
- **C19** — L'instant de départ d'un lien (`t=43`) est ignoré (F515).
- **C20** — 10 lancements et 10 recherches par minute et par membre (F519).
- **C21** — Un admin hors du canal contrôle par la file, ouverte depuis le menu du canal (F528).

## V1.14 — écrans de la vidéo et de la musique (28/12/2026)

**[Maquettes validées par Bastien](https://claude.ai/code/artifact/4140aa79-6b82-4e69-82e5-8952ada24789)** : 1. vidéo en cours, 2. vidéo lancée avant « Regarder », 3. musique en cours, 4. volume du bot, 5. réponse dans le chat. Le lien est privé : il s'ouvre avec le compte de Bastien. Export à lire par les agents : [maquettes.html](maquettes.html). À coder dans la `0.14.0-beta.2`.

**Décidé par Bastien**

- **D1** — Plus de « Volume pour tous » : chacun choisit ce qu'il entend. `!volume` disparaît avec lui (F514, F526).
- **D2** — Pour une vidéo, le volume du lecteur YouTube fait foi ; « Mon volume » disparaît (F526).
- **D3** — La musique est un participant de plus, un bot, et ne change rien d'autre au salon. Son volume se règle sur sa carte, comme pour un membre ; la carte a aussi « Pause », « Suivant » et « File » (F527).
- **D4** — La barre de pilotage passe sous la vidéo. Elle garde sa barre d'avancement : celle de YouTube ne déplace les autres que chez qui contrôle (F534), et n'existe pas avant « Regarder » (F528).
- **D5** — La rangée d'avatars disparaît pendant une vidéo, comme le texte « Casque conseillé » (F528).
- **D6** — « Ne plus regarder » devient un œil barré, tout à droite. Pas de porte : elle se confondrait avec « Quitter » (F528).
- **D7** — Plus de bandeau « C'est votre tour : la lecture commence » : le message du chat suffit. Il gagne un bouton « Aller voir la vidéo » (F539).
- **D8** — Les avatars de l'appel sont centrés en hauteur, avec ou sans lecture.

**Précisé en écrivant, à redire à Bastien**

- **D9** — Le volume choisi dans YouTube est gardé d'un lancement à l'autre, par Disvoice : le lecteur, lui, ne garde rien sur le disque (F537).
- **D10** — S'il y a des webcams pendant une vidéo, la rangée reste, avec elles seules (F481). Même règle pendant un partage d'écran (D16).
- **D11** — Le bouton du chat n'est montré qu'à ceux qui voient le canal vocal, et seulement tant que la vidéo est en cours.

**À prévoir en codant**

- La page du lecteur ne dit pas encore son volume : l'ajouter à ce qu'elle envoie (`page.html`), et distinguer un geste de la personne d'une baisse faite par Disvoice.
- Retirer le volume commun du protocole (`PlaybackVolume`, `set_playback_volume`), du serveur, de `disvoice-cli` et de `PROTOCOL.md`, dans le même changement.
- Le client doit savoir, pour un message du chat, si sa vidéo est encore en cours, sans apprendre le canal vocal à qui ne le voit pas.

## V1.14 — cadrage de la `0.14.0-beta.2` (28/12/2026)

**Décidé par Bastien**, point par point.

- **D12** — Réduction de bruit : « Standard » montrée active, « Avancée » cliquable pour réessayer, et la cause affichée (F126). « Pas supporté sous Windows 10 » n'est pas écrit : rien ne le prouve. Chercher la vraie cause chez le testeur (#19).
- **D13** — Bandeaux : 2 s en vert, 4 s neutre, 5 s en rouge, ou jusqu'à « Fermer » ; un message important revient après un message court (F559).
- **D14** — Le message d'une vidéo arrive dès son tour, avec son bouton, sans attendre un spectateur (F539).
- **D15** — Un bouton, pas de redirection automatique. Hors du vocal : « Rejoindre et voir la vidéo » (F539).
- **D16** — La rangée d'avatars disparaît aussi pendant un partage d'écran ; les webcams restent (F481, #23).
- **D17** — Texte du chat sélectionnable comme sur le web, sur plusieurs messages (F560, #24).
- **D18** — En plein écran, la barre disparaît après 3 s sans mouvement de la souris (F528).
- **D19** — « File » est visible de tous ceux du canal sur la carte du bot (F527).
- **D20** — Boutons dans la file, et ordre changé par un admin (F562).
- **D21** — 200 éléments, dont 100 par personne (F519) : à 25, relancer une longue playlist redonnait toujours son début.
- **D22** — Une playlist laisse un seul message, avec son lien (F563).
- **D23** — Barre d'avancement sur la carte du bot (F527). Elle n'est pas sur la maquette.
- **D24** — Une vidéo que personne ne regarde retient aussi les morceaux placés derrière. Règle gardée : « Suivant » suffit.
- **D25** — YouTube refuse l'adresse : 10 minutes sans aucune demande, puis 30 ; file gardée en pause (F564).
- **D26** — Programme de musique perdu : file gardée 10 minutes au lieu d'une (F549).
- **D27** — Bouton des épinglés masqué sans épinglé (F218) ; fausse erreur de webcam corrigée (F561).
- **D28** — Hors de cette version : contrôle ouvert à tous (#22, avec les droits de la 1.15), filtres de recherche (#25), écran d'administration, fond animé et halo dans tous les thèmes.

**Choix pris sans lui, présentés et acceptés le 28/12/2026** : C7 à C9, C11, C19, C20, X5, X46, X49, X50 et X57. Les limites de C6 restantes (6 h, 12 h) aussi.

**Précisé en écrivant, confirmé par Bastien le 28/12/2026**

- **D29** — Un morceau de playlist refusé est sauté sans message : sinon une playlist abîmée remplirait le chat (F563).
- **D30** — « Vider la file » demande une confirmation, « Tout arrêter » non (F562).

**À prévoir en codant**

- Une file de 200 éléments ne tient sans doute pas dans une trame de 64 Ko : l'envoyer par morceaux. Le serveur demande aujourd'hui 50 vidéos par playlist : passer à 200, et vérifier `yt-dlp` sur le NAS.
- Le nom de la playlist n'est peut-être pas donné par `yt-dlp` ; le lien suffit sinon.
- La souris au-dessus du lecteur est reçue par YouTube : vérifier que le client la voit bouger en plein écran. Repli : la barre revient quand la souris touche le bord de l'écran.
- L'arrêt sur refus ne concerne que « not a bot » et 429, pas un 403 isolé. La vidéo témoin des mises à jour respecte aussi l'attente.
- Bouton des épinglés : le client ne connaît leur nombre qu'en ouvrant la liste ; le donner dans le protocole.
- gpui n'offre pas de sélection de texte entre éléments : à vérifier en premier dans la tâche.

## V1.14 — limites connues d'avance

- **Direct sans le programme de musique** : aucun signe officiel ; un direct peut passer si le lecteur ne le trahit pas.
- **« Made for Kids »** : non vérifié, faute de clé Google. Obligation de YouTube non tenue, à écrire dans la page de confidentialité.
- **Serveur loué** : jamais essayé. La mesure de T203 se fait sur le NAS de Bastien ; `docs/MUSIQUE.md` dit que YouTube bloque souvent ces adresses.
- **Écho** : sur haut-parleurs, le micro renvoie la vidéo aux autres. Le client ne l'écrit plus depuis le 28/12/2026 (D5).
- **Sortie audio** : le lecteur suit celle du système, pas celle choisie dans Disvoice.
- **Niveau** : un morceau peut être plus fort qu'un autre.
- **`yt-dlp`** peut cesser de marcher du jour au lendemain, le temps d'un correctif.
- **Le programme de musique suit la version du serveur** : les deux images se mettent à jour ensemble.

## V1.14 — mesures de T202 (lecteur YouTube, 25/12/2026)

Branche `proto/v1.14`, dossier `proto-t202/`, jamais fusionnée. Mac M3 Pro chargé par d'autres travaux (charge 18 à 25), environ 65 lectures. Sous Windows, la CI n'a affiché qu'une page de couleur, sans YouTube.

| Mesure (macOS) | Attendu | Obtenu |
| --- | --- | --- |
| Identité | aucune erreur 153 sur 10 | 0 ; sans `Referer`, 153 |
| Lecture avec le son, sans clic | 10 sur 10 | 10 sur 10, image en 1,5 à 3 s |
| Affichage, taille changée | en place | en place, 111 à 118 images par seconde ; un seul écran, échelle 2 |
| Écart entre deux clients | moins de 1 s dans 95 % | 100 % plus de 3 s après un ordre (médiane 0,1 à 0,35 s) ; 90 à 98 % transitions comprises |
| Après un chargement | moins de 5 s | 1,3 à 2 s |
| Gestes distingués | 20 sur 20, aucune fausse pause | 84 sur 84, 0 faux ; gestes simulés par l'API, pas à la souris |
| Mémoire | moins de 600 Mo | 485 Mo au plus en 1440p, environ 350 en grande vue ; processus rendus 1 à 2 s après la fermeture |

**Pas mesuré** : publicités (aucune vue), vrais clics et vraies touches, menus au-dessus du lecteur, second écran, son de la vidéo dans un partage, YouTube sous Windows.

**Windows sur la CI** : lecteur invisible dans le mode d'origine de gpui, visible et en place avec `GPUI_DISABLE_DIRECT_COMPOSITION=1` comme avec la fenêtre qui suit ; 60 à 62 images par seconde ; première ouverture en 7 à 9,5 s, puis 1 s ; aucune DLL à livrer. La voie A est donc gardée, sous réserve de T202.1.

**Ce qui corrige les choix techniques ci-dessus**

- **Erreurs** : toujours le code 150, quelle que soit la cause. La raison vient de l'oEmbed : 401 intégration interdite, 403 privée, 400 ou 404 introuvable ; oEmbed 200 puis 150, phrase générale.
- **Durée** : connue dès que le lecteur est prêt, et non après le début de la lecture. Elle peut changer d'une seconde ensuite.
- **Direct** : « la durée grandit avec la position » est faux. Règle retenue : durée 0 au moment « prêt » sans erreur, puis position à plus de 30 s du départ demandé, ou au-delà de la durée.
- **Fenêtre recouverte ou réduite** : YouTube ne met pas la vidéo en pause ; c'est au client de le faire quand F533 le demande.
- **Rattrapage** : seuil à 0,5 s au lieu de 0,75, sinon deux clients peuvent être à 1,5 s l'un de l'autre. Viser environ 0,5 s plus loin à chaque saut, valeur apprise hors longs chargements.

**Règles retenues pour reconnaître un geste** (T206)

1. Un ordre du client reste en attente jusqu'à ce que l'état demandé soit vu ; rien n'est pris pour un geste entre-temps, sauf si notre saut est arrivé, charge, et que la position part ailleurs.
2. Pause : état 2 pendant 0,45 s, vidéo déjà partie, lecteur affiché, plus d'une seconde avant la fin. Un chargement est à l'état 3.
3. Saut : recul de plus de 0,6 s, ou avance de plus de 0,9 s au-delà du temps écoulé.
4. Reprise : la position avance alors que l'horloge est en pause. Vitesse : valeur non demandée par nous ; hors des quatre permises, on la remet.
5. Publicité, **supposé** : pas de geste si la durée change de plus de 1,5 s ou si la position n'avance pas après le saut.
6. Durée rapportée après une seconde de lecture, puis si elle change de 0,5 s ou plus.
7. Une page qui ne répond plus vaut « inconnu », jamais un geste. Un retardataire saute avant de lancer.

**Conséquences pour la suite**

- **T204** : le rapport `playing`, `pause` et `resume` portent la position (un geste est reconnu 0,5 à 1,2 s après) ; l'horloge `paused` garde la vitesse.
- **T208** : `loadHTMLString` avec l'adresse de base suffit ; volume réglé avant de lancer ; le client demande la position toutes les 250 ms ; clavier rendu à la vue gpui à chaque clic hors de la vidéo.
- **T210** : ne jamais changer la taille pendant que gpui tient la fenêtre ; « Chargement… » à la première ouverture.

**Essai T202.1 sur le PC de Bastien, 26/12/2026** (Windows, WebView2 159, deux écrans 2560 x 1440 à 100 %)

| Mesure | Attendu | Obtenu |
| --- | --- | --- |
| Lecteur dans la fenêtre, `GPUI_DISABLE_DIRECT_COMPOSITION=1` | visible et en place | 8 sur 8, sur les deux écrans, 144 images par seconde |
| Même chose, mode d'origine de gpui | — | invisible, 0 sur 8, comme sur la CI |
| Fenêtre qui suit (repli) | visible et en place | 16 sur 16 ; suit et se cache bien |
| Lecture avec le son, sans clic | 10 sur 10 | 10 sur 10, en 0,9 à 1,8 s ; aucune publicité |
| Écart entre deux lecteurs | moins de 1 s dans 95 % | 100 % plus de 3 s après un ordre ; 98,1 % transitions comprises |
| Mémoire du lecteur | moins de 600 Mo | 495 Mo ; tout rendu après la fermeture |
| Son de la vidéo dans un partage | à part de Disvoice | -90 dB pour Disvoice et ses enfants, -30 dB pour le reste |
| Vidéos de la V1.12, avec la variable | pas plus de 10 % de perte | aucune perte ; 3 partages et 15 webcams, mémoire et processeur égaux |

- **Voie A retenue** : lecteur dans la fenêtre, variable posée au début de `main`.
- **Gestes** : pause, reprise, glissé, vitesse et flèches reconnus, aucun faux. L'étape « Barre rouge » n'a pas été jouée : les clics ont mis en pause sans toucher la barre. F8 enfoncée puis relâchée est vue, et Échap aussi, avec le clavier dans la vidéo.
- **Son dans un partage** : le son du lecteur ne semble pas compté avec Disvoice ni ses enfants (sauf si un autre programme sonnait pendant la mesure). Un partage d'écran avec le son, qui n'exclut que Disvoice, enverrait alors la vidéo aux autres : à traiter en T213, puis à vérifier avec le vrai client (T202.4).
- **Pas mesuré** : échelles 125, 150 et 200 % (T202.2), publicités.

## V1.14 — mesures de T203 (`yt-dlp`, 26/12/2026)

Branche `proto/v1.14-ytdlp`, dossier `proto-t203/`, jamais fusionnée. Conteneur Alpine arm64 sur ce Mac, `yt-dlp` nightly 2026.12.22.232701, QuickJS-NG 0.19.0, Deno 2.9.8. YouTube n'a jamais bloqué l'adresse.

| Mesure | Attendu | Obtenu |
| --- | --- | --- |
| Opus présent, 100 vidéos | 98 % | 99 ; la centième est limitée par l'âge |
| Trames | 20 ms, moins de 1 000 octets | 797 320 trames, toutes à 20 ms, en stéréo ; 666 octets au plus, environ 133 kbit/s |
| Recherche de 5 résultats | 4 s | p95 1,44 s, 40 sur 40 |
| Lien au premier son, sans moteur JavaScript | 8 s | p95 1,9 s ; environ 2 s de plus par reprise |
| Idem avec Deno, avec QuickJS-NG | 8 s | **dépassé** : p95 9,5 s ; médiane 9,4 s |
| WebM hostile, `symphonia-format-mkv` 0.6.1 | aucune panique, moins de 32 Mo | 360 000 fichiers, 0 panique, 15,4 Mo ; `webm-iterable` panique, écarté |
| Mise à jour altérée | ancienne version gardée | toutes refusées |
| 5 téléchargements et 3 recherches | moins de 512 Mo | 458 Mo sans moteur ; avec Deno, 498 Mo et 4 processus tués |
| Arrêt forcé | rien ne reste | aucun processus ; un fichier temporaire possible, d'où un dossier par lancement |

**Sur le NAS de Bastien, 48 h** (T203.1, 26 au 28/12/2026, x86_64, `yt-dlp` 2026.12.22.232701, 576 demandes)

| Mesure | Attendu | Obtenu |
| --- | --- | --- |
| Réussites, sans les essais de moteurs | 95 % | 96,5 % (463 sur 480) |
| Recherche | 4 s | **dépassé** : p95 8,1 s ; médiane 3,2 s |
| Lien au premier son, sans moteur JavaScript | 8 s | **dépassé** : p95 12,0 s ; médiane 3,7 s ; 25 sur 92 après plusieurs essais |
| Idem avec Deno | — | 46 sur 48 ; médiane 11,7 s ; p95 15,5 s |
| Idem avec QuickJS-NG | — | 2 sur 48, écarté ; surtout « Broken pipe », cause non cherchée |
| Mémoire d'une demande | — | médiane 57 Mo, maximum 377 Mo |

YouTube a refusé l'adresse trois fois (« not a bot »). 15 des 17 échecs sont des demandes non envoyées pendant la pause qui suit un refus. Cause de la lenteur des recherches non établie. Après chaque refus, l'essai a attendu environ 35 minutes et la première demande suivante a abouti ; une attente plus courte, comme les 10 minutes de F564, n'a pas été essayée. Fichiers de l'essai : [bilan](essai-nas/resultat.txt), [journal](essai-nas/journal.txt).

**Décision de Bastien (28/12/2026)** : ces temps sont acceptés et la musique continue, sans moteur JavaScript. Quand YouTube ne répond pas, un message invite à réessayer plus tard ; l'usage réel dira si cela suffit.

**Piste gardée pour plus tard : Deno en secours.** Après trois refus du lien de son, une dernière tentative avec Deno. Sur le NAS, elle a servi 3 fois sur 92 et réussi les 3 fois, en 25 à 27 s au total. Prix : image de 8 à 56 Mo, environ 320 Mo de mémoire, un seul moteur à la fois. À reprendre si les échecs gênent à l'usage ; code d'essai dans la branche `proto/v1.14-ytdlp`.

**Ce qui corrige les choix techniques ci-dessus**

- **Moteur JavaScript** : pas nécessaire pour le chemin principal. Le client `visionos` de `yt-dlp` s'en passe, mais environ un lien de son sur quatre est refusé (403) ; un lien neuf marche. Trois extractions au plus, puis le moteur en dernier recours, un seul à la fois.
- **Choix du moteur** : rouvert. Alpine a un paquet `deno`. Deno refuse à un script de lancer un programme, QuickJS-NG non ; il prend environ 320 Mo et porte l'image de 8 à 56 Mo. Tranché le 28/12/2026 : pas de moteur pour l'instant, Deno gardé comme piste (ci-dessus).
- **Clé officielle** : `AC0C BBE6 848D 6A87 3464 AF4E 57CF 6593 3B5A 7581`, publiée dans `public.key` du dépôt `yt-dlp/yt-dlp`. Le fichier signé ne contient pas la version : la comparer à celle que donne le programme, sinon une ancienne version renommée passe.

**Raisons d'un échec** (T219)

| Message ou signe | Raison |
| --- | --- |
| `Private video`, `has been removed`, `This video is unavailable`, `This video is not available` | `not_found` |
| `has not made this video available in your country`, ou titre et durée connus sans son | `not_playable` |
| `Sign in to confirm your age` (tester « not a bot » avant, même début) | `adults_only` |
| `live_status: is_live`, `This live stream recording is not available` | `live` |
| 403 après trois essais, délai dépassé, « not a bot », 429, message inconnu | `youtube_unavailable` |

**Conséquences pour la suite**

- **T204** : `PlaylistId` refuse les « mix » (`RD…`).
- **T218** : 20 ms stéréo ; ni redécoupage, ni réencodage.
- **T219** : `--ignore-config --no-plugin-dirs --no-remote-components --no-js-runtimes --no-cookies --no-update --ignore-no-formats-error`, environnement vidé, adresse construite par nous après `--` ; un groupe de processus et un dossier temporaire par lancement ; directs retirés des recherches. Une playlist se lit en une demande.
- **T221** : informations, puis son par `--load-info-json` ; budget de lecture par appel dans `symphonia` ; fin de fichier jugée sur le code de sortie de `yt-dlp` ; le son va dans `/data`, pas en mémoire (une heure : 62 à 68 Mo).
- **T223** : la vidéo témoin teste le son, avec trois essais ; `pgp` sans ses options par défaut.
- **T226** : Alpine, 512 Mo avec un seul moteur à la fois.

## V1.14 — choix pris en route (à valider par Bastien)

- **X1** (T204) — L'horloge a une seule forme : état, position, vitesse. La vitesse survit à une pause, un chargement garde sa position.
- **X2** (T204) — `pause` et `resume` portent la position, pour le geste dans le lecteur comme pour le bouton : tous s'arrêtent sur l'image où la personne s'est arrêtée.
- **X3** (T204) — L'élément en cours compte dans les 50 : 49 au plus attendent.
- **X4** (T204) — Le pseudo du demandeur voyage avec l'élément, pour l'afficher même s'il est parti.
- **X5** (T204) — Les « mix » de YouTube (`RD…`) ne sont pas des playlists : un lien de vidéo qui en porte un lance la vidéo.
- **X6** (T204) — Une playlist saute les vidéos de plus de 12 h, mais les compte dans son total.

- **X7** (T205) — Lancer quand la fonction est coupée répond `invalid_state` ; sans le droit, `forbidden`, admins compris si le canal est à « personne ».
- **X8** (T205) — Une clé de programme de musique mal formée ou faible est refusée dès le fichier, avec son numéro de ligne.

- **X9** (T206) — Vidéo refusée par YouTube : le lecteur se ferme, mais je compte encore parmi ceux qui regardent, pour que « tous ceux qui la regardent » le constatent (F536). Panne locale : je ne compte plus, et un nouveau clic sur « Regarder » réessaie.
- **X10** (T206) — « Ça joue » est renvoyé quand l'horloge du serveur repasse en attente ou en chargement.
- **X11** (T206) — Une pause faite pour soi reste après la libération du lecteur ; chaque vidéo a son propre composant.

- **X12** (T207) — Les droits sont lus quand la note part, pas au lancement : un demandeur déconnecté ou expulsé laisse sa note, un banni non.
- **X13** (T207) — Les notes ne comptent pas dans le nombre de messages du profil. Répondre à une note compte comme une réponse au demandeur.

- **X14** (T209) — La durée d'une vidéo est la médiane de ce que disent les lecteurs ; à deux, la plus longue, pour qu'une publicité ne coupe pas la vidéo. Une personne seule à regarder est crue.
- **X15** (T209) — Le premier lecteur fixe le départ à 10 secondes près ; plus loin, sa position est ignorée, sinon n'importe qui déplacerait la vidéo sans la contrôler.
- **X16** (T209) — Un demandeur parti, banni ou qui ne voit plus le canal garde ses éléments, que ceux du canal contrôlent. Seuls le droit du canal, le rôle et l'interrupteur retirent.
- **X17** (T209) — `welcome` porte 16 lectures au plus, pour tenir dans une trame ; quand il y en a 16 ou plus, elles suivent toutes, une par une, juste après.

- **X18** (T208) — Dans le lecteur, les cadres peuvent ouvrir `youtube.com`, et aussi `doubleclick.net` et `googlesyndication.com` : YouTube y met ses publicités, auxquelles on ne touche pas. Écart assumé avec « n'ouvre que YouTube » (F537), à confirmer à la première publicité (T202.6, T208.7).
- **X19** (T208) — Un lien cliqué dans le lecteur part toujours dans le navigateur, même vers YouTube : sinon il remplacerait le lecteur.

- **X20** (T211) — Une raison d'échec de plus au protocole, `no_longer_allowed` : permis à l'accusé, perdu quand YouTube a répondu (canal quitté, droit retiré, canal supprimé).
- **X21** (T211) — Quelqu'un chez qui la vidéo a joué compte encore pour F536 tant qu'il est dans le canal, même lecteur caché : sinon, ouvrir ses réglages laisserait la décision à la seule personne bloquée.
- **X22** (T211) — Dans un canal, les éléments entrent dans l'ordre des demandes, même si YouTube répond dans un autre. Le résultat ne va qu'à la session qui a demandé.
- **X23** (T211) — Les lancements ratés comptent dans les 10 par minute, pas les demandes de musique.

- **X24** (lot tests) — F414 (V1.9) demandait une réponse en moins de 50 ms pendant un décodage. Le test exige maintenant au moins dix réponses pendant le décodage, la plus lente sous le quart de sa durée : 50 ms mesuraient surtout la charge de la machine. Un décodage qui bloque le serveur est toujours vu.

- **X25** (T212) — Une commande commence au tout premier caractère ; avec une espace devant, c'est un message. Le texte part à l'envoi et ne revient que si la demande n'est pas partie.
- **X26** (T212) — Les vitesses sont quatre petits boutons, pas une liste : une liste ouverte couvrirait le lecteur et le mettrait en pause (F533).
- **X27** (T212, changé le 28/12/2026) — « Tout arrêter » et « vider la file » n'existaient qu'en commande ; ils ont des boutons dans la file (F562, D20).
- **X28** (T212) — Un membre ouvre la file de son canal depuis le menu du canal ; un admin, celle de tous.

- **X29** (T216) — La ligne de commande n'affiche aucune vidéo et ne dit jamais qu'elle regarde : la vidéo lancée attend un spectateur. `seek` y prend des secondes seulement.

- **X30** (T219) — Le programme se relance lui-même pour abaisser ses limites avant de devenir `yt-dlp` : pas d'`unsafe`, et `yt-dlp` ne tourne jamais sans limites. Par processus, 256 Mo, ou 1 Go avec un moteur JavaScript ; 30 s par lancement, 3 à la fois, 64 demandes au plus.
- **X31** (T219) — Le nombre d'enfants de `yt-dlp` est borné par `pids_limit` de l'image, pas par le programme : la limite du système compterait aussi les autres conteneurs du même compte.
- **X32** (T219) — Le certificat du serveur n'est pas épinglé : la preuve de la clé le couvre, un faux serveur n'obtient que les réponses à ses propres demandes.
- **X33** (T219) — Le moteur JavaScript ne sert qu'en second essai, pour les informations d'une vidéo.
- **X34** (T219) — Pour l'admin : « bloqué par YouTube » dès un refus de l'adresse, « cassé » après trois échecs de suite ; effacé dès qu'une demande aboutit.

- **X35** (T214) — Le titre d'une note ouvre l'avertissement habituel des liens cachés (F387), avec l'adresse YouTube ; l'infobulle la montre aussi.
- **X36** (T214) — Hors ligne, « Regarder ensemble » est grisé avec « Pas connecté au serveur ». Un second clic plus d'une demi-seconde après relance la même vidéo, comme `!watch` tapé deux fois.
- **X37** (T214) — « Vidéo lancée » est rangé avec les sons du partage et de la webcam ; la catégorie devient « Partage, webcam et vidéo ».

- **X38** (T220) — Tant que le son n'est pas envoyé (T222), une musique entre dans la file, reste en chargement et est abandonnée au bout de 30 s avec une note.
- **X39** (T220) — Dans une playlist, une vidéo sans durée est laissée de côté, mais comptée dans le total. Le serveur demande toujours 50 vidéos, pour que celles laissées de côté ne laissent pas de places vides.
- **X40** (T220) — Le programme a droit à 10 essais par minute et par adresse, comptés à part des membres : mal réglé, il ne bloque pas l'admin qui partage son adresse.
- **X41** (T220) — Pour une vidéo par lien, le programme ne peut refuser que ce qu'il sait : introuvable, direct, réservée aux adultes, trop longue. Après 15 s sans réponse, elle part sans lui.
- **X42** (T220) — Dans un canal, un lancement prêt attend les précédents 15 s au plus : une playlist bloquée peut être doublée. Précise X22.
- **X43** (T220) — Une demande faite sans programme connecté ne compte pas dans les 10 par minute. Fonction coupée, le programme reste connecté sans rien recevoir.

- **X44** (T221) — Le WebM est lu par notre démultiplexeur, pas par `symphonia-format-mkv` prévu plus haut : celui-ci veut un fichier où revenir en arrière et un fil à lui, alors que le son arrive au fil de l'eau. Aucune dépendance de plus ; il a servi à vérifier le nôtre.
- **X45** (T221) — Le cache garde les trames vérifiées, pas le WebM. Il est vidé à chaque démarrage : un fichier coupé net ne passe jamais pour complet.
- **X46** (T221) — Bornes : 2 Go en tout, 512 Mo et 6 h par morceau, 10 minutes sans lecteur, 5 téléchargements à la fois. Elles ne sont pas encore réglables par l'admin.
- **X47** (T221) — Un téléchargement s'arrête dès que plus personne n'en veut, mais continue une minute si la connexion au serveur est perdue (F549).
- **X48** (T221) — Un lien refusé par YouTube est redemandé, trois essais au plus, puis le moteur JavaScript s'il est réglé. Précise X33.

- **X49** (T225) — Une seule recherche à la fois ; elle se ferme si le chat affiché ou mon canal vocal change. Les flèches et Entrée ne choisissent un résultat que si la saisie est vide.
- **X50** (T225) — « Aucun résultat » et un refus du serveur ne rendent pas le texte : il ne revient que si la demande n'est pas partie, comme pour X25. Si le droit est perdu au moment de choisir, la liste reste et la raison est dite.
- **X51** (T225) — L'avis de musique perdue reste jusqu'à sa fermeture, la sortie du canal ou une nouvelle musique ; une vidéo ne l'efface pas.
- **X52** (T225) — `!watch` ne propose un titre que si le programme de musique est connecté.

- **X53** (T223) — Si aucune version n'a le son de la vidéo témoin, la nouvelle est prise : elle n'est pas pire, et la précédente reste là. Une vidéo témoin supprimée ne bloque donc pas les mises à jour.
- **X54** (T223) — Une version refusée après essai n'est pas retéléchargée pendant un jour, sauf si celle en place ne marche plus.
- **X55** (T223) — Recherche au démarrage, puis chaque jour ; en cas de problème, après une heure, puis de moins en moins souvent. « YouTube refuse » ne déclenche rien : une autre version n'y changerait rien.
- **X56** (T223) — `DISVOICE_MUSIC_YT_DLP` donne une version choisie par l'admin : elle n'est jamais mise à jour, et GitHub n'est jamais contacté.

- **X57** (T226) — Le conteneur de musique a 768 Mo de mémoire au plus, au lieu de 512 : 458 Mo mesurés avec huit `yt-dlp`, et la mise à jour en ajoute un neuvième.
- **X58** (T226) — L'image de musique n'est pas publiée avec la `0.14.0-beta.1`, dont le serveur ne joue pas encore de musique.
- **X59** (T226) — Aucun moteur JavaScript dans l'image. Confirmé par Bastien le 28/12/2026 après les mesures du NAS ; Deno reste une piste.
- **X60** (T226) — Chaque image publiée est contrôlée avant de recevoir son étiquette de version, avec un faux `yt-dlp` et sans réseau.

- **X61** (T210) — Les ordres à la page passent par `Runtime.evaluate` : la voie habituelle de WebView2 compte comme un clic de la personne, et une page hostile aurait pu ouvrir des onglets seule.
- **X62** (T210, écart avec F537) — Sous Windows, si un cadre de la page propose de choisir un fichier, la boîte de Windows peut s'ouvrir : WebView2 n'a pas de refus pour cela. Il faut un clic, et seul le fichier choisi est donné.
- **X63** (T210) — WebView2 115 au moins (juillet 2023) ; plus ancien, « Regarder » est grisé avec la raison.
- **X64** (T210) — SmartScreen et l'envoi des rapports de panne à Microsoft sont coupés dans le lecteur ; l'image dans l'image est interdite.
- **X65** (T210) — Sous Windows, le lecteur écrit un dossier technique dans le dossier temporaire tant qu'il est ouvert ; la session (cookies, stockage) reste en mémoire, en mode privé. Le dossier part à la fermeture, ou au lancement suivant si Disvoice s'est arrêté avant.

- **X66** (T213) — Quand je partage un **écran** avec le son et que je regarde la vidéo, mes spectateurs entendent du silence à la place du son, jusqu'à 2 secondes après ; mon indicateur de partage le dit. Ni Windows ni macOS ne savent retirer le seul son du lecteur, et les autres entendraient la vidéo deux fois. Le partage d'une application n'est pas touché.
- **X67** (T213) — Si le composant web ne démarre pas, « Réessayer » est proposé une fois ; après deux échecs de suite, « Regarder » est grisé jusqu'au prochain lancement.
- **X68** (T213) — Dans une petite fenêtre, la rangée des participants s'efface d'abord, avec leurs webcams ; puis le lecteur, avec « agrandissez la fenêtre ».
- **X69** (T213) — Le client n'ouvre de lui-même que quatre pages dans le navigateur, écrites dans le code.

- **X70** (T228) — Une fenêtre partagée que son application cache sans la fermer (elle part près de l'horloge) arrête le partage après une seconde. Réduite, déplacée, figée ou sur un autre bureau virtuel, elle reste partagée.
- **X71** (T228) — Une application qui remplace sa fenêtre par une autre, comme certains jeux en passant en plein écran, arrête le partage : on ne montre jamais une fenêtre que la personne n'a pas choisie.
- **X72** (T228) — Le son de « Partage arrêté par un admin » sert aussi pour une fenêtre fermée, et s'appelle « Partage interrompu ». Écran débranché ou arrêt depuis le menu de macOS : un message, sans son.

- **X73** (T215) — Fermer la fenêtre à part revient à « Ne plus regarder » : rien ne reste ouvert ni ne joue. « Ramener » sert à revenir à l'appel. Pour un partage, fermer la fenêtre ramène dans l'appel.
- **X74** (T215) — Fermer la fenêtre principale ferme aussi celles de la vidéo, qui attend en pause dans l'appel et reprend au retour. La réduire ne change rien à la fenêtre à part.
- **X75** (T215) — La vidéo à part se met en pause dès qu'une autre fenêtre de Disvoice passe devant une partie de sa fenêtre, même à côté de l'image. Une autre application ne l'arrête pas (F533).
- **X76** (T215) — Pendant une musique de la file, la fenêtre de la vidéo se ferme ; elle se rouvre à la vidéo suivante, jamais directement en plein écran.
