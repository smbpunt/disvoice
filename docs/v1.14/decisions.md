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
- **`TrackSource = Member | Music`**, pas un faux membre. Le temps RTP suit le temps réel, jamais la position du morceau. Piste ouverte dès le chargement de la première musique, gardée jusqu'à la fin de la lecture.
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
- **C6 (changé le 28/12/2026)** — Bornes de chaque file : 200 éléments, 100 par membre (D21), 6 h de musique, 12 h de vidéo (F519).
- **C7** — 30 secondes de grâce quand le canal se vide, pour qu'une coupure n'efface pas la file (F525).
- **C8** — « Personne » vaut aussi pour les admins au lancement ; ils gardent le contrôle (F541).
- **C9** — Fermer le droit arrête la lecture en cours, comme pour les partages (F541).
- **C10** — `!clear` d'un membre retire ses éléments (F524).
- **C11** — Un lien `watch` qui porte une playlist lance la vidéo seule : ces liens traînent souvent un « mix » non choisi (F515).
- **C12** — Une commande marche aussi dans la discussion d'un canal vocal (F516).
- **C13** — Le lecteur continue quand une autre application le recouvre, comme les partages ; YouTube n'en dit rien (F533).
- **C14 (changé)** — Un son annonce une vidéo lancée quand aucune vidéo n'était en cours (F554 ; précisé par D31).
- **C15** — Une version à la fin de chaque livraison : `0.14.0-beta.1`, puis `0.14.0-beta.2`.

- **C16** — Une vidéo bloquée n'est passée que si le demandeur, un admin ou tous les spectateurs le constatent (F536).
- **C17** — La file n'est visible que des présents et des admins (F543).
- **C18 (changé le 28/12/2026)** — Programme de musique perdu : reprise seule sous une minute, file gardée jusqu'à 10 minutes, puis musique retirée ; les vidéos restent (F549, D26).
- **C19** — L'instant de départ d'un lien (`t=43`) est ignoré (F515).
- **C20** — 10 lancements et 10 recherches par minute et par membre (F519).
- **C21** — Un admin hors du canal contrôle par la file, ouverte depuis le menu du canal (F528).

## V1.14 — écrans de la vidéo et de la musique (28/12/2026)

**[Maquettes validées par Bastien](https://claude.ai/code/artifact/4140aa79-6b82-4e69-82e5-8952ada24789)** : 1. vidéo en cours, 2. vidéo lancée avant « Regarder », 3. musique en cours, 4. volume du bot, 5. réponse dans le chat. Le lien est privé : il s'ouvre avec le compte de Bastien. Export à lire par les agents : [mockups.html](mockups.html). À coder dans la `0.14.0-beta.2`.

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

Les points « À prévoir en codant » sont tranchés dans les [choix techniques de la `0.14.0-beta.2`](#v114--choix-techniques-de-la-0140-beta2-28122026).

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
- **D24 (annulé par D31)** — Une vidéo que personne ne regarde retenait les morceaux placés derrière.
- **D25** — YouTube refuse l'adresse : 10 minutes sans aucune demande, puis 30 ; file gardée en pause (F564).
- **D26** — Programme de musique perdu : file gardée 10 minutes au lieu d'une (F549).
- **D27** — Bouton des épinglés masqué sans épinglé (F218) ; fausse erreur de webcam corrigée (F561).
- **D28** — Hors de cette version : contrôle ouvert à tous (#22, avec les droits de la 1.15), filtres de recherche (#25), écran d'administration, fond animé et halo dans tous les thèmes.

**Décidé par Bastien en validant la préparation** (28/12/2026)

- **D31** — Musique et vidéo séparées, sans lien. Le bot est comme une personne qui joue de la musique ; la vidéo ne fait que synchroniser. Chacune a sa file, et les deux peuvent tourner en même temps (F519, F521, F525).
- **D32** — Disvoice ne change jamais le volume d'une vidéo, même pendant une parole prioritaire. Casque coupé : la vidéo se tait aussi (F526).

**Choix pris sans lui, présentés et acceptés le 28/12/2026** : C7 à C9, C11, C19, C20, X5, X46, X49, X50 et X57. Les limites de C6 restantes (6 h, 12 h) aussi.

**Précisé en écrivant, confirmé par Bastien le 28/12/2026**

- **D29** — Un morceau de playlist refusé est sauté sans message : sinon une playlist abîmée remplirait le chat (F563).
- **D30** — « Vider la file » demande une confirmation, « Tout arrêter » non (F562).

## V1.14 — cadrage de la `0.14.0-beta.3` (29/12/2026)

**Constaté sur le NAS de Bastien**, `yt-dlp` 2026.12.22.232701, avec les options du programme pour YouTube :

- Réseau Docker (`172.25.0.0/16`, sans IPv6) : 5 vidéos sur 5 refusées (« Sign in to confirm you're not a bot »), dont 3 qui passaient pendant l'essai T203.1. Seule `dQw4w9WgXcQ` passait, à chaque fois : elle ne prouve donc rien.
- `network_mode: host`, comme pendant l'essai T203.1 : la musique marche, d'après Bastien, et le journal ne montre plus de refus.
- Depuis le Mac de Bastien, deux des vidéos refusées passent, en IPv4 comme en IPv6.
- La première demande après l'attente de 10 minutes a été refusée.
- `yt-dlp` donne ce refus en avertissement ; le programme l'a bien reconnu, mais n'a écrit que `AddressRefused`.
- **Pas établi** : pourquoi le réseau change tout. L'IPv6 est une piste, non vérifiée.
- `xAPERgAsUaA` n'est proposée qu'en AAC, sans Opus : elle ne peut pas être jouée en musique.

**Décidé par Bastien**

- **D33** — La phrase de YouTube est écrite dans le journal, et l'attente relue au démarrage est annoncée clairement (F565, #29).
- **D34** — Le guide d'installation explique le passage au réseau de la machine (F566).
- **D35** — D25 est gardé : 10 puis 30 minutes d'arrêt pour tous. Écarté : ne passer que le morceau refusé, idée née d'un test trompeur.
- **D36** — La conversion de l'AAC en Opus est repoussée ([feuille de route](../ROADMAP.md)).

**Précisé en écrivant, confirmé par Bastien le 29/12/2026**

- **D37** — Le conseil sur le réseau n'est donné dans le journal qu'à partir du deuxième refus de suite : un refus isolé arrive aussi avec un bon réseau (F565).
- **D38** — Le réseau Docker reste celui du guide par défaut, car il isole mieux ; celui de la machine est la solution de repli (F566).

**Constaté pendant les essais de Bastien** (29/12/2026, après-midi, [retours](manual-tests.md#retours-à-corriger-dans-la-0140-beta3))

- Avec le réseau de la machine, YouTube a refusé une fois, à 15 h 58, après environ deux heures d'usage. Ce réseau aide, il n'empêche pas tout refus : le guide doit le dire (F566).
- Après les 10 minutes d'attente, « Reprendre » a relancé la musique.

**Décidé par Bastien après ces essais**

- **D39** — La musique reste en fond : le 5 % de la `0.14.0-beta.2` devient le 100 %, 50 % au départ (F526).
- **D40** — Lignes des files : bouton pour retirer toujours visible, en icône, et plus de note de musique (F567).
- **D41** — Un titre trop long défile au survol (F567).
- **D42** — Icône près de l'horloge : un cercle à quatre états (je parle, je ne parle pas, micro coupé, son coupé), sans notification (F351, F354).
- **D44** — Hors vocal, l'icône près de l'horloge est celle de Disvoice (F351).

**Précisé en écrivant, validé par Bastien le 29/12/2026**

- **D43** — D40 et D41 valent aussi pour la file des vidéos. Avec « moins d'animations », le titre ne défile pas : une bulle le donne en entier (F567).
- **D45** — Hors vocal, l'icône de Disvoice reste affichée même micro ou son coupé. Mêmes règles sous macOS ; la pastille du Dock et de la barre des tâches reste (F351, F354).

## V1.14 — ce que l'analyse de la `0.14.0-beta.2` a trouvé (28/12/2026)

Lecture seule, par quatre sous-agents (serveur et protocole ; musique et bruit ; système ; interface), puis relecture des points critiques par la session principale. Aucun build, aucun test, YouTube non contacté. **[V]** : lu dans le code ou une page officielle. **[C]** : calculé. **[S]** : supposé, à prouver.

Aucun choix D1 à D30 n'est impossible à tenir. Le premier jet passait à côté de ceci :

**Serveur et musique**

- **[V] Un refus de YouTube viderait la file.** Un morceau qui charge plus de 30 s est abandonné (`playback/model.rs`, `MUSIC_LOADING`) et le suivant part : un morceau perdu toutes les 30 s, l'inverse de F549 et F564.
- **[V] Le serveur ne peut pas reconnaître un refus de l'adresse** : le programme le distingue (`ytdlp/reason.rs`), puis `failure()` le fond dans `youtube_unavailable`, avec le lien refusé, la panne réseau et l'erreur inconnue.
- **[V] Rien n'arrête les demandes déjà en file** dans le programme, et les essais de mise à jour ont leur propre suivi (`YtDlp::beside`).
- **[C] Deux trames trop petites, pas une.** 199 éléments : environ 39 Ko d'habitude, 178 Ko au pire, pour 64 Kio. La réponse `listed` du programme aussi : 172 Ko au pire. Trop grosse, elle couperait le programme pour tout le serveur.
- **[C] La file entière repart à chaque changement**, à chaque présent et à chaque admin : à 39 Ko et 50 personnes, 1,9 Mo par morceau passé. Sur la connexion d'un particulier, la voix peut en souffrir **[S]**.
- **[V] Les blocs de musique sont freinés** par la limite des messages d'une session (40, puis 10 par seconde, `throttle.rs`). Cinq canaux qui s'ouvrent avec 10 s d'avance demandent 50 blocs.
- **[V] Le message du chat ne connaît pas sa lecture** : il est écrit à part, et son numéro n'est jamais rendu à la file. La table `playback_notes` exige un identifiant de vidéo : une playlist n'y entre pas. Il faut une migration `0027`.
- **[V] L'anneau resterait figé.** Le client n'efface pas qui parle quand je quitte un vocal (`state/voice.rs`, `silenced`), et le serveur ne sait pas qui parle : un arrivant ne le verrait qu'à la phrase suivante.
- **[V] Un simple nombre d'épinglés deviendrait faux** : `message_deleted` ne dit pas si le message était épinglé.
- **[V] Le NAS n'a pas mesuré 10 minutes** : après chaque refus, l'essai a attendu environ 35 minutes. Un des trois refus est tombé 45 minutes après la reprise du précédent. D25 est gardé : le deuxième refus passe à 30 minutes.

**Client et système**

- **[V] La sélection du texte est faisable** avec gpui 0.2.2 : position d'un caractère, événements de souris de toute la fenêtre et défilement de la liste existent. gpui n'a pas de sélection toute faite. Pièges : lire un texte mesuré mais pas encore placé fait planter (`elements/text.rs`), et la liste mesure des messages hors écran ; `scroll_by` ne prévient pas la liste.
- **[V] La souris au-dessus de la vidéo n'arrive ni à gpui ni à notre page** : la vue du système est devant, et le cadre de YouTube vient d'un autre site.
- **[V] YouTube n'a pas d'événement de volume** : il faut le relever. Aujourd'hui, notre volume est renvoyé dès qu'il change (baisse, casque), ce qui écrase celui choisi dans YouTube, et une seule préférence sert à la musique et à la vidéo.
- **[V] Partage sous Windows 10** : l'erreur de [#18](https://github.com/smbpunt/disvoice/issues/18) vient de T228. La source est créée sur un fil et lue depuis un autre (`watched.rs`, puis `item.Size()` dans `session.rs`). Pourquoi Windows 11 l'accepte : **[S]**, aucune page officielle trouvée.
- **[V] Boutons de la fenêtre** : gpui efface leurs zones à chaque image et ne les recopie pas quand il réutilise un dessin (`Window::reuse_paint`) ; cinq menus arrêtent le premier clic fait dehors.
- **[V] Fausse erreur de webcam** : à la coupure, le client demande encore l'arrêt de la webcam, et l'échec s'affiche. T228 l'a corrigé pour le partage, pas pour la webcam. La même demande sert à l'admin qui éteint celle d'un autre : son erreur à lui est vraie.
- **[V] « Avancée » s'arrête dès un seul bloc en retard de 30 ms**, et recliquer dessus ne fait rien (`denoise/hosted.rs`, `running.rs`). Cause chez le testeur : **[S]** un à-coup de Windows. Preuve : chercher « "Advanced" noise reduction » dans son journal (`no response within the delay` : trop lent ; `reducer thread stopped` ou `unavailable` : panne).
- **[V] Un bandeau d'information réduit la place de la vidéo**, qui peut alors se mettre en pause dans une petite fenêtre.
- **[V] Retirer la rangée d'avatars laisse un vide** : la disposition ajoute toujours l'écart (`stage.rs`, `mosaic.rs`).
- **[V] Les 64 endroits qui écrivent un bandeau** sont bien 64, mais l'un porte 15 textes de types différents : le type va avec le texte, pas avec l'endroit.

## V1.14 — choix techniques de la `0.14.0-beta.2` (28/12/2026)

**Protocole et file**

- **Un seul changement de protocole**, en tête (T237), comme T204 pour le 14 : sinon quatre tâches changent la version 15 l'une après l'autre.
- **La file voyage par différences** : remplacée, ajoutés, retirés, déplacé ; 50 éléments au plus par message. Entière seulement à l'arrivée et à la demande. Un message reçu seul laisse toujours une file juste : rien à recoller.
- **Deux lectures par canal**, l'une de musique, l'autre de vidéo (D31) : même code, rangé par canal et par genre au lieu du canal seul. Le genre est dit par le message, plus par chaque élément. Un élément garde un numéro unique, donc les demandes qui le visent ne changent pas ; celles qui visent une file disent laquelle. Une playlist de musique lente ne retarde pas le lancement d'une vidéo.
- **Déplacer vise un voisin** (« avant tel élément »), pas un rang : un rang devient faux dès qu'un morceau finit.
- **Playlist** : 200 vidéos demandées en un seul lancement de `yt-dlp`, renvoyées par paquets de 50. Une personne n'en ajoute que 100 : la marge remplace les vidéos écartées. Repli si c'est trop lent sur le NAS : 100 demandées. Son nom vient de la même réponse, s'il y est.

**Messages du chat**

- **La lecture en cours porte le numéro de son message** (`note` dans `playback_changed`), et non l'inverse. Seuls ceux qui voient le vocal le reçoivent ; le client montre le bouton sur ce message, où qu'il soit affiché. Rien en base, rien à réécrire à la fin de la vidéo. Pour une playlist, tous ses éléments portent le numéro du même message.
- **Notes écrites dans l'ordre par une seule file d'écriture** : créer, puis corriger si YouTube refuse après.

**Attentes (F549, F564)**

- **L'attente après un refus est tenue par le programme de musique**, seul endroit par où passent toutes les demandes, mises à jour comprises. Il la garde dans `/data`, 30 minutes au plus à la relecture. Il donne le temps restant au serveur, qui répond aux membres sans l'interroger. Écarté : une horloge au serveur, qui ne verrait pas les essais de mise à jour.
- Le contrôle se fait **après** avoir obtenu sa place, sinon les demandes en file partent quand même. Un numéro de période ignore les réponses tardives.
- **Signes d'un refus de l'adresse** : « not a bot », captcha, 429, « rate-limited », « too many requests », « ip is likely being blocked », et « content isn't available, try again later ». Plus « try again later » seul, trop large. Un 403 n'en est pas un. `yt-dlp` donne parfois ce refus en avertissement : à couvrir.
- **Une seule machine d'états au serveur** pour ce qui retient une musique : `refused` (avec le temps restant), `lost` (programme absent), `ready` (« Reprendre »). Elle est à part de la pause voulue par une personne. Le délai de chargement ne court pas pendant ce temps ; il passe de 30 s à 5 minutes 30, simple filet : le programme, lui, répond en 5 minutes au plus (`OPEN_LIMIT`), le temps d'attendre une place derrière cinq téléchargements. « Suivant » reste possible.

| Situation | Ce qui se passe |
| --- | --- |
| Refus de l'adresse au chargement, ou tour d'une musique pendant l'attente | `refused` |
| Fin de l'attente | `ready` ; jamais de reprise seule |
| Programme perdu | l'avance continue ; vide, ou musique en chargement : `lost`. Les délais partent de la perte constatée |
| Programme revenu avant une minute | reprise seule au même endroit, sauf si quelqu'un avait mis en pause avant |
| Programme revenu entre 1 et 10 minutes | `ready` |
| Programme revenu, ou remplacé par un autre | son état fait foi : `refused` s'il attend encore, sinon les lignes ci-dessus ; un `refused` devient `ready` |
| 10 minutes sans programme | toutes les musiques retirées, un seul avis |
| Troisième échec général de suite | le troisième reste, `ready` ; le compte repart à zéro quand un morceau joue |
| « Reprendre » pendant `ready` | nouveau chargement au même endroit |
| « Pause », avancer, « Reprendre » pendant `refused` ou `lost` | sans effet |
| « Suivant » | le morceau suivant : la première ligne qui s'applique |
| Une vidéo en cours, lancée ou finie | aucun effet |
| Canal vide 30 secondes, droit retiré, serveur redémarré | la lecture s'arrête, comme sans attente |
- **Un morceau ne s'ouvre qu'une seconde après être devenu le premier**, si le précédent a été passé ou a échoué : `!skip` répété ou une playlist abîmée n'envoient pas de rafale à YouTube. Le suivant se prépare dans les 30 dernières secondes.

**Son**

- **Piste `Music` à part**, ouverte dès le chargement, gardée jusqu'à la fin de la lecture. Le temps RTP suit l'horloge réelle, par pas de 20 ms calculés depuis le départ, jamais depuis le dernier envoi. Fin du morceau donnée par le programme, pas par la durée affichée.
- **Les blocs demandés ne comptent pas** dans la limite de messages ; un bloc non demandé ferme la session.
- **Client** : la voie stéréo des partages, sans personne attachée ; tampon de 100 à 200 ms au lieu de 20 à 60. Baisse prioritaire par la chaîne audio, une seule fois.
- **T218 devient la première étape de T222** : l'outil de charge existe, un prototype jetable n'apporte plus rien.
- **Nombre de processus** : compte système propre à l'image de musique et limite du système posée par le programme, en plus de `pids_limit`, ignoré par le noyau du NAS. Remplace X31, qui l'écartait parce que les trois images ont le même compte.

**Lecteur**

- **Volume** : la page dit son volume et sa coupure avec chaque relevé (250 ms). Disvoice pose le volume gardé à l'ouverture, puis n'y touche plus (D32) : toute autre valeur est un choix de la personne, à garder. Casque coupé : `mute()`, qui garde le volume.
- **Souris en plein écran** : position lue sur l'écran environ 10 fois par seconde, dans le relevé de fenêtre qui existe déjà, seulement tant que ce plein écran est ouvert (`GetCursorPos`, `NSEvent::mouseLocation`). Comparer deux positions écarte les faux mouvements dus au redimensionnement. Remplace le repli « bord de l'écran ».

**Interface**

- **Sélection** : module pur dans `client-core` (bornes = message et position dans un texte de référence, qui sert au dessin et à la copie) ; rectangles peints sous le texte, sans toucher aux polices ; zones enregistrées quand le texte est placé. Un élément à nous remplace `InteractiveText`, qui ouvre un lien sur lequel on glisse. Le code de Zed (GPL-3.0) sert d'inspiration, sans copie.
- **Boutons de la fenêtre** : un petit élément hors du dessin réutilisé réinscrit leurs zones à chaque image ; une aide commune aux cinq menus laisse passer le clic sur la barre du haut.
- **Partage Windows** : création, taille, session, démarrage et fin de la source sur un seul fil. Écarté : lire seulement la taille sur le bon fil.
- **Bandeaux** : vert pris dans les couleurs existantes, sans nouvelle clé de thème ; une icône par type.
- **Épinglés** : l'historique d'un canal donne les numéros des épinglés lisibles, 50 au plus. Redemandé après `history_reset` et après un changement du mode d'historique (F55).
- **File de 200 lignes** : seules les lignes visibles sont dessinées ; le glisser-déposer des cartes de serveur sert de modèle.

**Classement des textes du bandeau** (F559 ; ce qui n'est pas cité est un échec)

| Type | Textes |
| --- | --- |
| Réussite | copié, ajouté à la file, nettoyage du stockage réussi ; par un admin : micro rétabli, nommé admin |
| Information | partage terminé ou source fermée, « rejoignez un vocal », rien trouvé, déplacé, pseudo changé en ligne |
| Important | expulsé, banni, micro coupé, sorti du vocal, vocal devenu réservé, rôle admin retiré, partage arrêté, accroche, lien, photo ou aperçu retirés par un admin ; identité, réglages non enregistrés, panne audio, raccourcis indisponibles, webcam ou partage perdus |

## V1.14 — choix pris en préparant la `0.14.0-beta.2`

Présentés à Bastien et acceptés le 28/12/2026, sauf X80 et X87, annulés. X89 à X91 viennent de la séparation (D31) ; leurs dernières phrases, ajoutées à la relecture, sont à lui signaler.

- **X77** — Trois morceaux de suite en échec pour une raison générale : la file s'arrête en pause au lieu de se vider (F544).
- **X78** — Dans mon vocal, l'anneau se voit aussi dans la liste des canaux et l'accueil ; pour les autres vocaux, nulle part (F171).
- **X79** — En plein écran et dans la fenêtre à part, pas de bouton « File » : elle s'ouvre dans la fenêtre principale (F528).
- **X80** — Annulé : remplacé par D32.
- **X81** — Un bandeau caché ne se décompte pas : on ne le rate pas en jouant (F559).
- **X82** — Copier plusieurs messages donne les textes, sans les noms ni les heures (F560).
- **X83** — En plein écran, la barre reste si la souris est dessus, si l'on tire l'avancement ou si un problème est affiché (F528).
- **X84** — « Avancée » supporte un à-coup, et se réessaie aussi à chaque entrée en vocal ; son message reste dans les réglages audio (F126).
- **X85** — Pendant un partage regardé, les noms et les états du micro ne sont plus que dans la liste des canaux : suite de D16.
- **X86** — Le son coupé dans YouTube le reste d'une vidéo à l'autre, pas d'un lancement à l'autre (F526).
- **X87** — Annulé : sans objet depuis D31.
- **X88** — Un bandeau tient sur une ligne, texte entier au survol : sinon il réduirait la vidéo (F559).
- **X89** — Une musique et une vidéo en cours : `!pause`, `!skip`, `!queue`… demandent de préciser `musique` ou `vidéo` (F514). Une vidéo que personne ne regarde compte aussi : une seule règle, lancée et pas finie.
- **X90** — Pendant qu'on regarde une vidéo, la carte de la musique s'ouvre depuis la liste des canaux, puisque la rangée d'avatars disparaît (D5, F527). Elle s'ouvre alors dans la colonne de droite : par-dessus l'appel, elle mettrait la vidéo en pause chez soi (F533).
- **X91** — Le droit de lancer d'un canal et la limite de 10 lancements par minute restent communs aux deux (F519, F541).

## V1.14 — ce que l'analyse de la `0.14.0-beta.3` a trouvé (29/12/2026)

Lecture seule, par deux sous-agents (programme de musique ; client), puis contrôle des points critiques par la session principale. Aucun build du dépôt, aucun conteneur démarré, YouTube non contacté. **[V]** : lu dans le code ou une page officielle. **[C]** : calculé. **[S]** : supposé, à prouver.

**Les deux causes à vérifier d'abord**

- **[V] [C] « Retirer » hors du panneau : cause trouvée.** `uniform_list` met chaque ligne en page à part, avec la largeur du panneau comme place disponible, pas imposée. `taffy` n'étire une telle ligne que si elle est en `block` ; la nôtre est en `flex`, donc aussi large que son contenu. Refait avec `taffy` 0.9.0 : panneau de 300, titre de 200, le bouton finit à 316. Un titre court laisse à l'inverse le bouton au milieu. Avec une largeur de 100 %, il est au bord droit dans les 26 796 cas calculés. Pas encore vu dans le client.
- **[C] Grésillement à 100 % : le limiteur est une cause plausible, pas prouvée.** Déformation d'un son pur : 1,9 % au niveau maximal, 4,4 % à 10 % au-dessus, 12,8 % à 3 dB au-dessus. Le son décodé dépasse souvent le maximum quand le morceau est très compressé (jusqu'à 2,8 dB sur un signal fabriqué). Aucun vrai morceau mesuré. Le nouveau niveau écarte cette cause : la musique seule sort à 0,07 au plus, le limiteur agit à partir de 0,8.
- **[V] Autre défaut, que le niveau ne corrige pas** : une sortie qui n'est pas à 48 kHz passe par une conversion simple (`resample.rs`). À 44,1 kHz, elle ajoute des sons parasites dans les aigus, -22 dB pour un son de 10 kHz **[C]**. Ils suivent le volume : ils s'entendraient aussi à 50 %, ce que Bastien n'a pas noté. La fréquence de son casque n'est pas connue.

**Musique**

- **[C] Aucun niveau fixe ne garantit que la musique ne couvre personne** : aucune voix n'est mise à niveau par Disvoice. À 100 %, un morceau fort sort vers -34 dBFS ; une voix de casque va d'environ -25 à -40 **[S]**. Le nouveau 100 % est le niveau où Bastien a trouvé que la musique couvrait déjà les voix.
- **[V] Le réglage gardé change de sens** : 5 % enregistré deviendrait presque muet (-52 dB).
- **[V] `ListenVolume` sert aussi à la vidéo** : le nouveau niveau ne doit pas y entrer.
- **[V] Les tests du volume ont des marges fixes** : à ce niveau, plusieurs passeraient sans rien prouver.

**Programme de musique**

- **[V] La phrase est perdue dès que le refus est classé** (`Reason::AddressRefused`). La fonction qui écrit les autres erreurs ne lit que les lignes `ERROR:`, alors que ce refus arrive aussi en avertissement ; elle garderait en plus le conseil d'utiliser des cookies.
- **[V] « Deuxième refus de suite » pouvait ne jamais arriver.** Toute réponse de YouTube remet à zéro, recherche comprise, et la recherche passe souvent quand les morceaux sont refusés. Avec `!play titre`, chaque refus redevenait un premier refus, sans conseil.
- **[V] #29 est juste** : le démarrage appelle le même message qu'un nouveau refus (`Gate::open`).
- **[V] L'attente est aussi en mémoire** : effacer `/data/youtube-refused` sans redémarrer ne change rien.

**Lignes et icône**

- **[V] gpui 0.2.2 n'ouvre une bulle qu'à la souris** : « nommée au clavier » (F567) n'était pas tenable.
- **[V] Animer une ligne redessine toute la fenêtre** : une vue à part salit aussi ses parents.
- **[V] Hors vocal, l'icône montre aujourd'hui micro ou son coupé** (`TrayVoice::of`) : l'ordre des cas est à inverser (D45).
- **[C] Le vert et l'orange actuels sont trop pâles sur une barre claire** (2,6 et 2,2 pour 1). À contraste égal sur les deux barres, les couleurs ont presque la même clarté : un daltonien confondrait des disques qui ne diffèrent que par la couleur.
- **[V] Les images Windows font 32 points, sans bords lissés**, et le système les réduit.

## V1.14 — choix techniques de la `0.14.0-beta.3` (29/12/2026)

- **Protocole inchangé (15)**, serveur et base aussi. Le programme n'envoie rien de plus au serveur.
- **Phrase du refus : une table de phrases connues**, la même qui sert à reconnaître un refus. Écarté : nettoyer le texte reçu, qui peut laisser passer un lien ou un texte cherché. La barrière l'écrit elle-même, donc une fois par attente. Message : `YouTube refuses the address of this machine ("Sign in to confirm you're not a bot"): nothing asked for 10 min`, dont le début ne change pas.
- **Attente relue** : `YouTube refused this machine before the restart: nothing asked for 4 min more`. Fichier abîmé ou horloge changée : rien à changer.
- **Conseil** : règle pure dans `gate/rule.rs`, qui garde la fin de la dernière attente en mémoire. Écrit au conditionnel : le programme ne sait pas sur quel réseau il est, et ne le cherche pas. Après une réponse de YouTube puis un redémarrage, cette fin est oubliée, sans gravité. Une attente déjà finie au démarrage ne compte pas comme une fin récente : le fichier relu ne dit plus quand elle a fini.
- **Effacer une attente** : commandes du guide (`rm`, puis redémarrage). Écarté : une option du programme, qui annulerait F564 à chaque démarrage si on l'oubliait.
- **Niveau de la musique** : une constante, 0,05, appliquée dans `heard_level`, courbe droite. 100 % : -26 dB, 50 % : -32, 10 % : -46. Si l'essai T247.1 échoue à 50 %, Bastien fixe la nouvelle valeur, et elle seule change. Le limiteur reste, pour les voix et les partages.
- **Réglage gardé sous un autre nom** (`music_volume`) : l'ancien est ignoré, sans code de compatibilité.
- **Fréquence de la sortie écrite dans le journal du client**, sans nom d'appareil. La conversion n'est corrigée que si l'essai T247.3 la met en cause : elle touche aussi les voix.
- **Ligne de file** : largeur de 100 % sur `row`, qui dessine les deux files.
- **Défilement du titre** : règle pure dans `client-core` (temps, dépassement, survol, glisser, moins d'animations → décalage et prochain réveil) ; un élément voisin de `one_line`. Survol lu au dessin, car gpui ne le signale qu'au mouvement de la souris. 30 dessins par seconde au plus, et seulement pendant qu'un titre défile. État gardé par élément, pas par rang. Repli si c'est trop lourd : une couche à part, comme le fond animé.
- **Icône** : un seul dessin en pixels pour Windows et macOS, à la taille demandée par le système, bords lissés ; sous Windows, l'icône de Disvoice vient de `disvoice.ico`, déjà dans l'exe ; sous macOS, et sous Windows si elle manque, les trois barres et le point du logo sont dessinés en pixels, sans fichier à charger. Couleurs : vert `#00976E` (3,4 et 4,4 pour 1 sur barre claire et sombre), orange `#D55E00` (3,5 et 4,2), rouge `#D1344B` (4,4 et 3,3). Les symboles et le point disparaissent du code ; la pastille du Dock et de la barre des tâches garde le sien.

## V1.14 — choix pris en préparant la `0.14.0-beta.3` (à valider par Bastien)

- **X146** — Les quatre cercles : grand disque vert (je parle), anneau vert fin (je ne parle pas), anneau orange épais (micro coupé), petit disque rouge (son coupé). La forme change aussi, pour qui distingue mal les couleurs (F351).
- **X147** — Sous macOS, hors vocal, le logo prend la couleur de la barre des menus, comme les icônes d'Apple : son point reste, mais plus en corail (F351).
- **X148** — « Le refus continue » vaut aussi quand YouTube a répondu entre-temps, si le nouveau refus arrive moins de 30 minutes après l'attente (F565, précise D37).
- **X149** — Le journal donne la phrase connue, pas le texte exact reçu : une variante s'affiche avec la phrase habituelle (F565, précise D33).
- **X150** — Tout le monde repart à 50 % : l'ancien réglage ne veut plus dire la même chose (F526).
- **X151** — Le pictogramme part aussi devant le titre de la vidéo en cours, en haut de sa file. En haut de la file de la musique, la carte du bot garde son disque, qui lui sert de photo. Rien ne change dans l'appel, la liste des canaux, la barre de la vidéo et les messages (F567).
- **X152** — L'icône pour retirer est une croix ; la corbeille reste pour supprimer un message (F567).
- **X153** — Le titre attend 1 seconde, défile à 40 points par seconde, s'arrête 1,5 seconde à la fin, revient au début et recommence (F567).
- **X154** — Tranché par Bastien le 29/12/2026 : D39 est gardé, le 5 % de la `0.14.0-beta.2` est le maximum, pas plus fort. La musique peut couvrir les voix si la personne monte le curseur ; ce qui n'allait pas, c'est qu'elle les couvre dès 5 % (F526).
- **X155** — Une ligne de file n'a de bulle que si son titre est coupé et que le système demande moins d'animations ; aujourd'hui, elles en ont toutes une (F567).

## V1.14 — limites connues d'avance

- **Direct sans le programme de musique** : aucun signe officiel ; un direct peut passer si le lecteur ne le trahit pas.
- **« Made for Kids »** : non vérifié, faute de clé Google. Obligation de YouTube non tenue, à écrire dans la page de confidentialité.
- **Serveur loué** : jamais essayé. La mesure de T203 se fait sur le NAS de Bastien ; `docs/MUSIC.md` dit que YouTube bloque souvent ces adresses.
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

YouTube a refusé l'adresse trois fois (« not a bot »). 15 des 17 échecs sont des demandes non envoyées pendant la pause qui suit un refus. Cause de la lenteur des recherches non établie. Après chaque refus, l'essai a attendu environ 35 minutes et la première demande suivante a abouti ; une attente plus courte, comme les 10 minutes de F564, n'a pas été essayée. Fichiers de l'essai : [bilan](nas-test/result.txt), [journal](nas-test/log.txt).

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
| 403 après trois essais, délai dépassé, message inconnu | `youtube_unavailable` |
| « not a bot », captcha, 429 et autres refus de l'adresse | `address_refused` (T237, T240) ; `youtube_unavailable` avant |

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
- **X3** (T204, changé par D21 : 200, donc 199 au plus) — L'élément en cours compte dans les 50 : 49 au plus attendent.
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
- **X22** (T211, par file depuis D31) — Dans un canal, les éléments entrent dans l'ordre des demandes, même si YouTube répond dans un autre. Le résultat ne va qu'à la session qui a demandé.
- **X23** (T211) — Les lancements ratés comptent dans les 10 par minute, pas les demandes de musique.

- **X24** (lot tests) — F414 (V1.9) demandait une réponse en moins de 50 ms pendant un décodage. Le test exige maintenant au moins dix réponses pendant le décodage, la plus lente sous le quart de sa durée : 50 ms mesuraient surtout la charge de la machine. Un décodage qui bloque le serveur est toujours vu.

- **X25** (T212) — Une commande commence au tout premier caractère ; avec une espace devant, c'est un message. Le texte part à l'envoi et ne revient que si la demande n'est pas partie.
- **X26** (T212) — Les vitesses sont quatre petits boutons, pas une liste : une liste ouverte couvrirait le lecteur et le mettrait en pause (F533).
- **X27** (T212, changé le 28/12/2026) — « Tout arrêter » et « vider la file » n'existaient qu'en commande ; ils ont des boutons dans la file (F562, D20).
- **X28** (T212) — Un membre ouvre la file de son canal depuis le menu du canal ; un admin, celle de tous.

- **X29** (T216) — La ligne de commande n'affiche aucune vidéo et ne dit jamais qu'elle regarde : la vidéo lancée attend un spectateur. `seek` y prend des secondes seulement.

- **X30** (T219) — Le programme se relance lui-même pour abaisser ses limites avant de devenir `yt-dlp` : pas d'`unsafe`, et `yt-dlp` ne tourne jamais sans limites. Par processus, 256 Mo, ou 1 Go avec un moteur JavaScript ; 30 s par lancement, 3 à la fois, 64 demandes au plus.
- **X31** (T219, remplacé le 28/12/2026 par une limite du système en plus, T240) — Le nombre d'enfants de `yt-dlp` est borné par `pids_limit` de l'image, pas par le programme : la limite du système compterait aussi les autres conteneurs du même compte.
- **X32** (T219) — Le certificat du serveur n'est pas épinglé : la preuve de la clé le couvre, un faux serveur n'obtient que les réponses à ses propres demandes.
- **X33** (T219) — Le moteur JavaScript ne sert qu'en second essai, pour les informations d'une vidéo.
- **X34** (T219) — Pour l'admin : « bloqué par YouTube » dès un refus de l'adresse, « cassé » après trois échecs de suite ; effacé dès qu'une demande aboutit.

- **X35** (T214) — Le titre d'une note ouvre l'avertissement habituel des liens cachés (F387), avec l'adresse YouTube ; l'infobulle la montre aussi.
- **X36** (T214) — Hors ligne, « Regarder ensemble » est grisé avec « Pas connecté au serveur ». Un second clic plus d'une demi-seconde après relance la même vidéo, comme `!watch` tapé deux fois.
- **X37** (T214) — « Vidéo lancée » est rangé avec les sons du partage et de la webcam ; la catégorie devient « Partage, webcam et vidéo ».

- **X38** (T220, remplacé par T222 et T235) — Tant que le son n'est pas envoyé (T222), une musique entre dans la file, reste en chargement et est abandonnée au bout de 30 s avec une note.
- **X39** (T220, changé par D21 : 200 demandées) — Dans une playlist, une vidéo sans durée est laissée de côté, mais comptée dans le total. Le serveur demande toujours 50 vidéos, pour que celles laissées de côté ne laissent pas de places vides.
- **X40** (T220) — Le programme a droit à 10 essais par minute et par adresse, comptés à part des membres : mal réglé, il ne bloque pas l'admin qui partage son adresse.
- **X41** (T220) — Pour une vidéo par lien, le programme ne peut refuser que ce qu'il sait : introuvable, direct, réservée aux adultes, trop longue. Après 15 s sans réponse, elle part sans lui.
- **X42** (T220, par file depuis D31) — Dans un canal, un lancement prêt attend les précédents 15 s au plus : une playlist bloquée peut être doublée. Précise X22.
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
- **X76** (T215, sans objet depuis D31) — Pendant une musique de la file, la fenêtre de la vidéo se ferme ; elle se rouvre à la vidéo suivante, jamais directement en plein écran.

**Choix de la `0.14.0-beta.2`, pris en codant**

- **X92** (T237) — Dans le protocole, les raisons d'un échec deviennent des objets (`{"kind": …}`) : deux d'entre elles portent un temps restant.
- **X93** (T237) — Une playlist sans nom connu montre son lien à la place du titre.
- **X94** (T230) — Serveur perdu pendant que la webcam s'allume : rien n'est dit non plus, comme pour une webcam déjà allumée (F561).
- **X95** (T244) — `!speed` ne demande jamais laquelle : seule une vidéo a une vitesse. `!queue` sans rien en cours répond « Rien n'est lancé ».
- **X96** (T234) — `disvoice-cli` suit la règle de F514 : si les deux jouent, il faut `--media`.
- **X97** (T232) — Couper son micro ou son casque éteint tout de suite son anneau chez les autres.
- **X98** (T232) — Le bouton des épinglés n'apparaît qu'une fois la première page de l'historique reçue.
- **X103** (T240) — Après une attente, toute réponse de YouTube la remet à 10 minutes, même « vidéo privée ». Un lien refusé (403) ou un délai dépassé ne dit rien : la demande suivante part seule à son tour.
- **X104** (T240) — Une version de `yt-dlp` à l'essai pendant un refus est réessayée au bout d'une heure, pas dès la fin de l'attente : sinon elle pourrait bloquer tout le monde en boucle.
- **X105** (T240, remplace X34) — L'état « YouTube refuse » s'efface à la fin de l'attente, et non à la première réussite.
- **X106** (T240) — Une playlist coupée par un refus échoue en entier, au lieu d'être ajoutée à moitié.
- **X107** (T238, précise F539) — Une vidéo vraiment lue par quelqu'un, puis passée sur un refus chez son demandeur, garde son message « lancée » : « Non lue » serait faux.
- **X108** (T238) — Une vidéo passée dès son arrivée laisse son message ; retirée de la file avant son tour, elle n'en laisse pas.
- **X99** (T231) — Pendant une vidéo dans l'appel, le bandeau prend la place du titre de l'appel et de ses boutons, le temps de s'afficher : la vidéo ne perd aucune place.
- **X100** (T231) — Un message important devenu faux ne revient pas : « micro coupé » après « micro rétabli », « rôle admin retiré » après « nommé admin ».
- **X101** (T231) — Un message important arrivé pendant un court attend sa fin. Le même, déjà en attente, n'est pas ajouté deux fois.
- **X102** (T231) — Classés importants aussi : droit de partager ou de filmer perdu, caméra débranchée, import ou export d'identité raté.
- **X109** (T241) — « Mon volume » disparaît du bandeau pour une vidéo, dont le volume est celui du lecteur YouTube ; il reste pour la musique.
- **X110** (T241) — En plein écran, la barre reste tant que le lecteur attend quelque chose de la personne (clic à faire, « Rejoindre ») ou affiche un problème. Seule la souris au-dessus de cette fenêtre la ramène, pas un mouvement sur un autre écran.
- **X111** (T241) — Un volume ou un muet annoncé par YouTube juste après l'ouverture, ou pendant une publicité, n'est pas pris pour un choix.
- **X112** (T229) — Pendant un partage ou une vidéo, une personne dont je vois la webcam ailleurs (bulle, en grand, fenêtre à part) reste dans la rangée, avec sa photo.
- **X113** (T229) — Une webcam mise en grand sans partage ni vidéo garde tout le monde au-dessus. Mon propre partage affiché suit la règle d'un partage regardé.
- **X114** (T229) — Un menu ouvert, un clic sur le champ de recherche ou les onglets de la barre du haut ferme seulement le menu ; les boutons de la fenêtre et le déplacement marchent du premier coup.
- **X115** (T236) — Dans la barre de la vidéo, la phrase d'état passe avant le nom du demandeur. En forme étroite (sous 840 points), elle prend aussi la place du titre, lisible au survol.
- **X116** (T236) — « Casque conseillé » ne se lit qu'au survol de « Regarder » (D5).
- **X117** (T236) — Pendant qu'on regarde une vidéo dans l'appel, l'avis de musique perdue prend la place du titre du canal, et les textes au survol de l'en-tête s'ouvrent vers le haut : la vidéo garde sa place et ne les cache pas.
- **X118** (T222) — Un morceau finit où le programme le dit, pas à la durée affichée. L'horloge suit le son vraiment parti : ce qui manque ne la fait pas avancer.
- **X119** (T222) — Un son que le serveur n'a pas demandé ferme la connexion du programme ; un son en retard, d'un morceau déjà fermé, est ignoré.
- **X120** (T222) — La piste de la musique reste ouverte après le dernier morceau : chaque piste ouverte allonge l'offre de la session pour toujours.
- **X121** (T222) — L'attente d'une seconde avant de demander un morceau vaut aussi pour un saut jusqu'à la fin, et quand la file change pendant la préparation du suivant.
- **X122** (T233) — Le texte sélectionné prend une seule couleur, celle du thème : les liens et citations surlignés se lisaient mal (contraste de 3,08).
- **X123** (T233) — Les puces et numéros de liste ne se sélectionnent pas. Un triple clic prend la ligne telle qu'elle a été écrite.
- **X124** (T233) — La sélection reste après la copie et sous le menu du clic droit ; « … » l'enlève. Moins de 4 points de mouvement reste un clic. Un double clic sur un lien l'ouvre une seule fois.
- **X125** (T233) — `Ctrl+C` ou `Cmd+C` dans un champ sans sélection copie celle du chat. Ni `Maj`+clic, ni « Tout sélectionner » dans le chat.
- **X126** (T235) — Une musique déjà retenue par YouTube quand le programme part ne reprend jamais seule, même s'il revient en moins d'une minute.
- **X127** (T235) — Une musique prête à reprendre est de nouveau retenue si YouTube refuse encore l'adresse, même à cause d'un autre canal.
- **X128** (T235) — Vidéo introuvable, interdite, en direct, pour adultes ou trop longue : passée, sans compter dans les trois échecs ni remettre le compte à zéro. Une vidéo sans aucun son compte : trois de suite veulent plutôt dire que `yt-dlp` ne marche plus.
- **X129** (T235) — Pendant l'attente, un morceau déjà récupéré ou déjà préparé joue quand même. `!play`, une playlist et une recherche refusés pendant l'attente ne comptent pas dans la limite par minute.
- **X130** (T235) — Une musique mise en pause par quelqu'un est retirée elle aussi après 10 minutes sans programme.
- **X131** (T224) — La musique garde 100 ms d'avance, et jusqu'à 200 ms si le réseau est irrégulier. Elle y reste jusqu'au changement de canal, ou jusqu'à 10 secondes de silence.
- **X132** (T224) — Un trou de 60 ms au plus est comblé ; au-delà, la musique s'éteint en fondu, puis reprend. Rien n'est joué plus vite pour rattraper : 20 ms sont ajoutés ou retirés de temps en temps.
- **X133** (T224) — Couper le casque coupe la musique net, comme les voix et les partages. Quitter le canal l'éteint en fondu.
- **X134** (T224) — Le début de parole un peu plus lent avec l'annulation d'écho et de la musique sur haut-parleurs est laissé tel quel : il existe déjà avec une voix ou un partage. À juger à l'essai T224.3.
- **X135** (T242) — La carte de la musique passe dans la colonne de droite dès qu'on regarde une vidéo dans l'appel, et y reste ensuite. « File » ouverte depuis la carte prend sa place ; la carte est reprise en haut de la file.
- **X136** (T242) — La carte s'ouvre pour tout canal visible ; le volume n'y est que pour le canal où l'on est.
- **X137** (T242) — Pendant l'attente de YouTube, le bouton grisé dit « Reprendre dans m:ss » ; sans le contrôle, c'est la phrase de la carte qui le dit. Musique retenue : la barre ne se tire plus, « Suivant » marche.
- **X138** (T242) — La carte reste ouverte pendant une coupure du serveur, et se ferme si la connexion est abandonnée (exclusion, serveur fermé).
- **X139** (T239) — « Avancée » s'arrête après 10 retards en 5 secondes, un à-coup comptant une fois par 50 ms. En dessous, elle reste montrée active, même quand « Standard » remplace un bloc.
- **X140** (T239) — « Avancée » est aussi réessayée au changement de canal vocal, en plus de F126.
- **X141** (T239) — Une panne en plein appel affiche « ne fonctionne pas sur cet ordinateur pour le moment ».
- **X142** (T243) — La question de « Vider la file » prend la place des boutons, dans la colonne : une fenêtre par-dessus l'appel mettrait la vidéo en pause (F533).
- **X143** (T243) — Une ligne déposée prend la place de celle qu'elle vise ; au-delà d'un bout de la file, elle va à ce bout.
- **X144** (T243) — « Suivant » n'est dans les boutons de la file que si rien au-dessus ne le propose déjà.
- **X145** (T243) — Vidéo regardée à part ou en plein écran : le bouton du chat ramène sa fenêtre devant, et la fenêtre principale garde le chat. Si la vidéo est finie au moment du clic, on ne rejoint pas le vocal.
- **X156** (T246) — Plusieurs phrases de refus dans une même sortie de `yt-dlp` : le journal donne celle de la dernière erreur, sinon celle du dernier avertissement.
- **X157** (T246) — Attente finie avant un redémarrage, puis refus sans aucune réponse entre-temps : le conseil est donné. À 30 minutes pile après une attente, il ne l'est pas.
- **X158** (T247) — La fréquence de la sortie est écrite à chaque ouverture du haut-parleur, donc aussi pour un son d'interface joué hors vocal.
- **X159** (T248) — Le titre de la vidéo en cours, en haut de sa file, garde sa bulle et ne défile pas : F567 vise les lignes qui attendent.
- **X160** (T248) — Le titre défile aussi quand la souris est sur la croix ou le numéro de la ligne. « … » revient pendant la seconde d'attente, à chaque tour. Un titre arabe part de la droite.
- **X161** (T248) — La bulle d'une ligne ne donne que le titre, sans « · Musique ».
- **X162** (T249) — Sous Windows, fenêtre cachée près de l'horloge : le bouton de la barre des tâches n'existe plus, donc plus rien de permanent ne signale les non-lus (suite de D42).
- **X163** (T249) — Sous Windows, si l'icône de l'exe manque, le logo dessiné est gris (`#767676`), lisible sur les deux barres.
