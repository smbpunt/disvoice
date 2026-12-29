# Disvoice V1.14 — Tâches terminées

Partie V1.14 de [HISTORY.md](../HISTORY.md).

## V1.14 — tâches terminées

### Étape 115

- [x] **T202** — Prototype : lecteur YouTube.
  - **Fait le 26/12/2026** : mesuré sous macOS, puis sur le PC Windows de Bastien (T202.1). Voie A retenue sous Windows, repli non nécessaire. Mesures dans [decisions.md](decisions.md) ; code dans la branche `proto/v1.14`, jamais fusionnée.

### Étape 116

- [x] **T204** — Protocole 14 (dev senior, sensible).
  - **Fait le 26/12/2026** : types et messages des vidéos et de la musique, connexion du programme de musique (`crates/protocol/src/companion/`), `MessageContent` et `QuotedContent` à deux cas, `PROTOCOL_VERSION` à 14, `docs/PROTOCOL.md`. Les demandes de lecture répondent `invalid_state` jusqu'à leur tâche.
  - **Exigences** (types et messages) : F514 à F523, F539, F540, F545, F546 : `types/tests_v14*`, `messages/tests_v14*`, `companion/tests*`, `crates/server/tests/protocol_v14.rs`.
  - **À reprendre** : titre d'une note lu comme du Markdown, note qui compte comme non lue et sonne côté client (T207, T214) ; `welcome` pourrait dépasser 64 Kio vers 70 lectures en même temps (estimé, T209).
  - **Revue** : types, messages et code du serveur lus par l'orchestrateur ; `code-review medium`, six remarques, trois corrigées, trois reportées.

### Étape 117

- [x] **T205** — Serveur : droits et configuration (dev senior, sensible).
  - **Fait le 26/12/2026** : migration `0026`, `rights/playback.rs`, droit de lancer par canal, interrupteur du serveur, `companion_key`, `playback_status` aux admins, section `[playback]` du fichier, plan, miroir, premier démarrage, textes de `read_config`.
  - **Exigences** : F541, F542 (`rights/playback.rs`, `tests/playback_settings.rs`, `playback_settings_file.rs`, `config/engine_tests/playback.rs`, `storage/migrations/tests_0026.rs`) ; F545, F546 en partie (clé, état).
  - **Au passage** : `server_features_changed` est relu à son tour d'annonce ; deux interrupteurs changés en même temps pouvaient laisser les clients sur un état périmé.
  - **À brancher** : arrêt de ce qui n'est plus permis dans `view::clear_unseen`, `view::change_role` et `playback::admin::publish` (T209) ; état et clé du programme dans `playback/admin.rs` (T220).
  - **Limite antérieure relevée** : `link_preview_settings` part hors du tour d'annonce ; deux changements rapprochés peuvent laisser les admins sur l'ancien état.
  - **Revue** : droits, migration, stockage et annonces lus par l'orchestrateur ; `code-review medium`, aucun défaut bloquant.
- [x] **T206** — Client : état et règles (dev senior, normale).
  - **Fait le 26/12/2026**, dans `client-core` seulement : `state/playback.rs`, `app/playback/` (position, contrôle, volume, disposition, rattrapage, gestes, publicités), `player/` (traits, messages de la page bornés, un seul lecteur à la fois, faux lecteur), `app/video_plan/player.rs` et `app/overlay.rs` (F533), accord et volume personnel gardés.
  - **Exigences** : F522, F526, F534 (règles) ; F530, F531, F532, F536 côté modèle ; F489, F543 côté client. **F533** : `the_player_never_plays_unseen`, `it_plays_only_with_everything_right`, `each_overlay_that_reaches_the_player_hides_it`, `each_window_over_the_call_hides_it`, `off_the_screen_it_is_paused_and_told`, `on_another_server_it_is_paused`, `the_next_video_never_opens_unseen` ; un menu oublié ne compile pas, ou fait échouer `client-core/tests/f533_overlays.rs`.
  - **Limites** : tout passe par un faux lecteur ; une publicité est reconnue à sa durée (supposé, jamais mesuré), une publicité de même durée passerait inaperçue. F533 ne couvre que la fenêtre principale jusqu'à T215.
  - **À suivre** : `f533_overlays` ne voit ni un élément en `.absolute()` sans `.occlude()`, ni les infobulles (T212, T213). Volume de la musique : T224.
  - **Revue** : règle de F533 et son test lus par l'orchestrateur ; `code-review medium`, huit remarques, sept corrigées.

### Étape 118

- [x] **T207** — Serveur : messages de lecture (dev senior, sensible).
  - **Fait le 26/12/2026** : `playback/notes.rs` écrit la note d'un élément au nom du demandeur, droits relus à ce moment-là, une note au plus par élément ; lue dans l'historique, les réponses, les épinglés et la recherche ; jamais non lue ; jamais modifiable ; suit la rétention et la suppression du canal.
  - **Exigences** : F539, F540 (serveur) : `chat/store/tests/notes.rs` et `playback/notes/tests.rs` (SQLite et mémoire), `tests/playback_notes.rs`, `tests/playback_notes_rights.rs`, `bot/tests/playback.rs`.
  - **À retirer par T211** : `RunningServer::leave_playback_note`, porte pour les tests tant que rien ne se lance.
  - **Reste au client** (T214) : une note reçue en direct compte encore comme non lue et sonne.
  - **Relevé sur T206, à voir en T208 et T213** : un volume envoyé avant que le lecteur soit prêt serait perdu ; un saut à la main pourrait faire passer une vidéo pour un direct si sa durée valait 0 au départ.
  - **Revue** : diff du serveur lu par l'orchestrateur ; `code-review medium`, aucun défaut.
- [x] **T208** — Lecteur macOS et page (dev senior).
  - **Fait le 26/12/2026** : `platform/src/player/` : page à nous (`page.html`), appels construits depuis des valeurs typées (`script`), adresses permises (`address`), messages bornés (`link`), et `WKWebView` (`macos/`), session en mémoire, sans fenêtre, caméra, micro, fichier ni téléchargement ; clavier rendu à l'application. Les autres systèmes répondent « composant absent ».
  - **Exigences** : F530, F537, F538 : tests de `player/{mod,script,address,link,unavailable}.rs`. La libération du composant a été vérifiée en vrai sur ce Mac (0,1 s), sans test automatique.
  - **Corrigé sur T206** : un volume changé pendant l'ouverture n'est plus perdu ; un saut à la main n'est plus pris pour un direct.
  - **À reprendre par T210** : `page.html`, `script`, `address` et `link` tels quels. Branchement dans le client : T213.
  - **Limites connues** : WebKit garde un processus graphique (environ 25 Mo) après la fermeture ; un saut à la main avant le début, sans durée connue, peut encore passer pour un direct.
  - **Revue** : `unsafe` et isolement lus par l'orchestrateur ; `code-review medium`, 4 défauts corrigés.

### Étape 119

- [x] **T209** — Serveur : file et horloge (dev senior, sensible).
  - **Fait le 26/12/2026** : une seule tâche tient la file, l'horloge et les spectateurs de chaque canal vocal ; règles pures à temps injecté (`model`, `entry`, `clock`, `reports`, `channels`), sans verrou. Contrôle, départs et retours, grâce de 30 secondes, volume commun, retrait de ce qui n'est plus permis, note laissée quand l'élément joue vraiment.
  - **Exigences** : F519 (bornes), F521 à F526, F534, F541 à F543 côté serveur : `playback/model/tests.rs`, `playback/channels/tests.rs`, `tests/playback_life.rs`, `playback_control.rs`, `playback_rights.rs`, `playback_seen.rs`, `playback_snapshot.rs`. F536 reste à T211.
  - **Entrée pour T211** : `playback::launch(context, Launch { … })`, qui vérifie le droit, la présence et les bornes. À retirer par T211 : `RunningServer::launch_playback` et `leave_playback_note` (`server/doors.rs`).
  - **Limites connues** : au-delà d'environ 256 lectures visibles d'une même personne, la rafale qui suit `welcome` peut la déconnecter ; un nouveau pseudo n'apparaît sur un élément qu'au changement de lecture suivant ; pas de test de charge dédié au client lent.
  - **Revue** : diff lu par l'orchestrateur ; `code-review medium`, 4 défauts corrigés.
- [x] **T210** — Système : lecteur Windows (normale).
  - **Fait le 26/12/2026** : WebView2 dans la fenêtre de gpui (`platform/src/player/windows/`), règles pures dans `windows_rules.rs`, `player::prepare()` à la première ligne de `main` (réglage du rendu, restes d'un lecteur précédent). Même API que sous macOS, page et règles d'adresses inchangées. Dépendance `webview2-com` 0.39.1, prévue ; aucune DLL à livrer, contrôlé en CI.
  - **Exigences** : F530, F537, F538 pour Windows (`player/windows/tests/{window,isolation,folder}.rs`, `windows_rules.rs`), avec le vrai WebView2 de la CI, réseau coupé.
  - **Revue** : `unsafe` et isolement relus en entier, rien à renvoyer ; `code-review medium`, neuf remarques, huit corrigées, la dernière est X62.
  - **Sans test** : Échap transmis au client, panne d'un processus, changement d'échelle en route, ouverture du navigateur, dépôt d'un fichier. Rien vu dans le vrai client ni avec YouTube.
  - **Pour T213** : `SystemPlayerHost` dans un `PlayerSeat`, sans `#[cfg]` ; `support()` pour griser « Regarder » ; une panne après `open` arrive par `PlayerEvent::Failed(Broken)` ; « Chargement… » de `open` à `Ready` ; un ordre donné avant `Ready` peut être perdu ; le lecteur s'ouvre caché.

### Étape 120

- [x] **T211** — Serveur : lancement par un lien (dev senior, sensible).
  - **Fait le 26/12/2026** : `start_playback` accuse réception, demande le titre à l'oEmbed de YouTube dans une tâche à part (`playback/launches.rs`, `playback/youtube.rs`), puis ajoute l'élément. Adresse écrite par le serveur, identifiant vérifié, 10 s et 64 Kio au plus, aucune redirection, 4 appels à la fois, 10 lancements par minute et par membre. Droits, présence et bornes relus après la réponse.
  - **Exigences** : F515, F516, F518 à F520, F536, F539, F541 à F543, F546 (sans programme), F381 : `tests/playback_start.rs`, `playback_youtube.rs`, `playback_crossings.rs`, `playback_refused.rs`, `playback/model/tests/refused.rs`, `playback/youtube/tests.rs`.
  - **Portes de test retirées** : les tests passent par de vraies demandes et un faux YouTube (`tests/youtube_common`).
  - **Pour T214** : envoyer `watch_playback` avant `report_playback` ; pas de `unwatch_playback` après `blocked` ou `live`. **Pour T215 et T214** : « Regarder ensemble » envoie l'identifiant du message et son canal. **Pour T220** : la musique se branche dans `playback/start.rs` (`without_music`), et `MemberRate` sert aussi aux recherches.
  - **Limites connues** : une personne qui regarde seule est crue sur un refus ; direct, vidéo pour adultes et vidéo trop longue ne se voient que dans le lecteur ; si YouTube est lent, la rafale d'un membre peut faire échouer le lancement d'un autre.
  - **Revue** : diff lu par l'orchestrateur ; `code-review medium`, 2 défauts corrigés.
- [x] **T212** — Client : commandes et bandeau (dev senior).
  - **Fait le 26/12/2026** : commandes `!` lues par une fonction pure (`composer/command.rs`), règles de ce qui est permis (`app/playback/rules.rs`), liste d'aide, tuile dans l'appel, ligne des canaux, bandeau et file dans la colonne de droite, un dessin par seconde au plus.
  - **Exigences** : F514, F516, F519, F520, F522 à F524, F526 à F529, F546 (client) : `composer/command/tests.rs`, `app/model/tests/playback/{commands,answers,banner,offers,queue}.rs`, `client/src/views/tests/playback.rs`.
  - **Jamais vu à l'écran** : une fenêtre de mesure a seulement vérifié que rien ne plante et que le bandeau tient dans sa colonne.
  - **Accroches** : T213, `views/call.rs::render` et `CallView.banner` ; T214, `launch_answered` ; T215, `views/playback.rs::banner(view, place, ctx)` ; T225, `target()` refuse encore les titres, avis `PlaybackStopped` à faire.
  - **Limites connues** : gpui 0.2.2 n'expose rien aux lecteurs d'écran ; en fenêtre minimale, le bandeau prend environ 120 px de haut.
  - **Revue** : règles lues par l'orchestrateur ; `code-review medium`, 8 défauts corrigés.

### Étape 121

- [x] **T214** — Client : messages, aperçu, réglages (normale).
  - **Fait le 26/12/2026** : note « Vidéo demandée par bob : titre » avec la raison d'un refus, « Regarder ensemble » sur la carte d'une vidéo, droit par canal vocal et coupure du serveur dans les réglages, son « Vidéo lancée ». Feature `measure` du client réparée.
  - **Exigences** : F518, F539 à F542, F554 et les sons de F136 (`client-core/src/app/model/tests/{notes,playback_admin}.rs`, `tests/playback/{together,launched}.rs`, `client/src/views/tests/playback.rs`).
  - **Revue** : `code-review medium`, deux remarques corrigées sur trois ; règles clés relues, rien à renvoyer.
  - **Limites** : rien vu ni entendu ; pas de retour visuel entre le clic sur « Regarder ensemble » et la réponse du serveur ; l'absence du bouton en message privé n'a pas de test à elle.
- [x] **T213** — Client : lecteur dans l'appel (sensible).
  - **Fait le 26/12/2026** : « Regarder », accord et son retrait dans les réglages, place du lecteur dans l'appel (`views/player.rs`, règle pure `app/playback/stage.rs`), un seul endroit qui tient le composant web (`views/player_layer.rs`), volume, veille, casque conseillé, composant absent, son du partage coupé pendant qu'on regarde.
  - **Exigences** : F526, F530 à F533, F535 (mosaïque), F536, F538 : `client-core/src/app/model/tests/playback/{watch,leaving,share_sound}.rs`, `app/playback/stage.rs`, `client/src/views/tests/player.rs`, `tests/f533_overlays.rs`. F531 et F533, exigées, rapprochées phrase par phrase.
  - **Menus au-dessus du lecteur** : `f533_overlays` lit tout `crates/client/src` ; un menu ajouté plus tard et oublié fait échouer un test.
  - **Corrigé au passage** (relevé sur T206) : un saut à la main avant le début n'est plus pris pour un direct quand le serveur connaît la durée.
  - **Revue** : logique, interface et composant relus par l'orchestrateur, rien à renvoyer ; `code-review medium`, trois remarques sur six suivies. Vingt et un points du code cassés un à un, tous vus.
  - **Limites** : rien vu dans le vrai client ; à 860 × 600 avec le bandeau complet, le lecteur n'a sans doute pas la place (environ 150 points sur 200, calculé) et le client dit d'agrandir la fenêtre ; une vidéo dont personne ne connaît la durée peut encore passer pour un direct si on saute avant son début.
  - **Pour T215** : `PlayerLayer` ne connaît que la fenêtre principale, `player_hidden` aussi ; `PlaybackIntent::Room` doit dire la place dans la fenêtre à part ; « Pas assez de place » doit aussi proposer d'ouvrir la vidéo à part ; rappel de F535 quand le chat est ouvert.

### Étape 122

- [x] **T216** — Confidentialité, outils, documentation (dev junior, relu par un dev senior).
  - **Fait le 26/12/2026** : `docs/PRIVACY.md`, textes de F400 (catalogues, `disvoice.toml`, `read_config`), `docs/SPEC.md`, `docs/MCP.md`, README, et `disvoice-cli playback` (`play`, `queue`, `pause`, `resume`, `seek`, `skip`, `remove`, `speed`, `volume`, `stop`, `clear`).
  - **Exigences** : F381, F400, F531 (textes) ; `client-cli/tests/playback.rs` avec un vrai serveur et un faux YouTube.
  - **À relire en T217** : l'accord, « Regarder » et le retrait dans les réglages, décrits avant d'exister (T213) ; les cookies en mémoire sous Windows (T210). **À la seconde livraison** : F400 dit « une vidéo », pas encore la musique.
  - **Revue** : `code-review medium` par un dev senior ; deux textes inexacts et un canal ambigu corrigés, tests renforcés.
- [x] **T215** — Client : fenêtre à part, plein écran.
  - **Fait le 26/12/2026** : la vidéo s'ouvre dans une fenêtre à part ou en plein écran, bandeau et boutons au-dessus de l'image ; rappel « Vidéo en pause chez vous. » au-dessus de la barre d'appel, avec « Revenir à l'appel » et « Ouvrir à part » ; « Pas assez de place » propose aussi « Ouvrir à part » ; fenêtre à part de 560 × 440 points au moins, qui garde sa place.
  - **Passage d'une fenêtre à l'autre** : le lecteur est fermé, puis un autre s'ouvre là où en sont les autres. Jamais deux lecteurs, rien n'est envoyé pour tous.
  - **Exigences** : F533 (à part et en plein écran, cas par cas) : `client-core/src/app/model/tests/playback/window_rule.rs`, `app/video_plan/player.rs`, `desktop/window.rs` ; F530, F532, F534, F535 : `tests/playback/{windows,window_offers}.rs`, `client/src/views/tests/player.rs` ; F489 : `runtime/tests/awake.rs`.
  - **Système** : ordre et place de nos propres fenêtres, sans autorisation de macOS ; Échap rendu au client après un clic dans la vidéo, une seule fois même maintenu.
  - **Revue** : logique du client, partie système et règle F533 relues par l'orchestrateur, rien à renvoyer ; `code-review medium`, six remarques traitées. Cinq points du code cassés un à un, tous vus.
  - **Limites** : rien vu à l'écran ; la fenêtre à part s'ouvre la première fois au centre, souvent sur la principale : un clic dans la principale la recouvre et met la vidéo en pause, jusqu'à ce qu'on la déplace ; chaque passage recharge le lecteur, avec peut-être une publicité ; la vidéo dans l'appel ne se met pas en pause sous la fenêtre à part d'un partage (règle de T213) ; à 860 points de large, une icône peut être un peu coupée.

### Étape 123

- [x] **T217** — Recette des vidéos et version `0.14.0-beta.1` (dev senior).
  - **Fait le 26/12/2026** : [acceptance.md](acceptance.md), exigences des vidéos rapprochées de leurs tests ou de leur essai, F531 et F533 phrase par phrase ; aucun défaut trouvé ; essais rangés dans [MANUAL-TESTS.md](../MANUAL-TESTS.md) ; version, README, image Docker du serveur construite et démarrée (25,8 Mo arm64, migration 26).
  - **Test ajouté** : `no_window_goes_round_the_agreement` (F531), ni la fenêtre à part ni le plein écran ne contournent l'accord.
  - **Passage complet** : 6 078 réussis, 0 échec, 4 bancs ignorés.
  - **Revue** : `code-review medium` sur le test ajouté, trois remarques corrigées. Vingt-deux points du code cassés un à un, tous vus.
  - **Pour T227** : la musique (F517, F544 à F553, F548) ; trois phrases sans test à elles : pas de « Regarder ensemble » en message privé (F518), rien gardé après un redémarrage (F525), la vidéo hors des trois partages (F118, F535).

### Étape 124

- [x] **T219** — Programme de musique : connexion, recherche (sensible).
  - **Fait le 26/12/2026** : crate `crates/music`, programme `disvoice-music`, sans `unsafe`. Clé créée au premier lancement, connexion à `/music`, reconnexion, inactivité après un remplacement ; trait `Extractor` ; informations, recherche, playlists et état pour l'admin par `yt-dlp`, lancé seul, borné et arrêté avec ses enfants. Le son est à T221 : `open` répond `internal`.
  - **Protocole** : aucun message changé ; `listed` laisse aussi de côté les directs. Aucune dépendance nouvelle.
  - **Exigences** : F545, F547 et la part du programme de F517, F519, F520, F546 (`music/tests/{link,ytdlp,program}.rs`).
  - **Revue** : `code-review medium`, sept remarques corrigées sur neuf ; diff relu ligne à ligne, rien à renvoyer. Seize points du code cassés un à un : seul l'arrêt de secours de `Drop for Process` n'est vu par aucun test.
  - **Limites** : mémoire bornée sous Linux seulement ; le crate ne compile pas sous Windows ; un processus sorti de son groupe n'est borné que par le conteneur. Aucun essai avec le vrai `yt-dlp`.
  - **Pour T220** : le programme ferme sans `auth` devant une autre version, ce n'est pas une attaque ; laisser un peu plus de 60 s à une réponse ; répondre aux `ping` (30 s de silence valent une coupure) ; pour une vidéo, `not_playable`, `youtube_unavailable` et `internal` n'empêchent pas un lancement par lien.
  - **Pour T221** : `Process` sert aussi au son ; `Reason::LinkRefused` est le 403 à réessayer ; places à part pour les téléchargements.
  - **Pour T223** : `YtDlp::install(chemin)` après la vidéo témoin ; `ExtractorBroken` signale les trois échecs ; `UpdateFailed` et `DiskFull` restent à émettre.
  - **Pour T226** : `pids_limit` obligatoire ; variables `DISVOICE_MUSIC_*` jamais vides ; `disvoice-music` à ajouter aux contrôles de dépendances de la CI.

### Étape 125

- [x] **T220** — Serveur : session du programme, recherche (sensible).
  - **Fait le 26/12/2026** : `server/src/music/` (`/music`, preuve de la clé avec le certificat du serveur, un seul programme, état, demandes en cours) ; `playback/find.rs` et `launches.rs` (musique, playlists, recherche, durée connue, refus au lancement).
  - **Protocole** : aucun message changé. `disvoice-music` devient une dépendance de développement du serveur, sous Unix, pour faire parler le vrai programme au vrai serveur.
  - **Exigences** : F515 à F517, F519, F520, F545 à F547 (`server/tests/music_{entry,presence,search,log,playlist,launch,program}.rs`).
  - **Revue** : `code-review medium`, six remarques corrigées ; diff relu ligne à ligne, rien à renvoyer. Quinze pannes introduites une à une, toutes vues par un test.
  - **Limites** : aucun essai avec le vrai `yt-dlp` ; une playlist faite seulement de directs ou de vidéos de plus de 12 h répond « introuvable ».
  - **Pour T222** : `music/session.rs` ignore les trames, `opened`, `end` et `stream_failed` ; le rythme des messages reçus (`ThrottlePolicy::SIGNALING`) est trop lent pour le son ; `Current::ready()` fait passer à `playing`, `MUSIC_LOADING` abandonne ; la place du programme est un `watch` à observer pour F549, et `playback_stopped` reste à envoyer.
  - **Pour T225** : `features.music` dit si un programme est connecté, même en mauvais état ; le détail est dans `playback_status`, pour les admins ; `added` peut être inférieur à `requested` ; une recherche sans résultat rend une liste vide.
- [x] **T221** — Programme de musique : son et cache (sensible).
  - **Fait le 26/12/2026** : son téléchargé au fil de l'eau, WebM lu par un démultiplexeur à nous (`music/src/webm/`), trames vérifiées et écrites dans le cache (`music/src/sounds/`), lecture par blocs, morceau suivant préparé, lien refusé redemandé (`ytdlp/sound.rs`).
  - **Protocole** : aucun message changé. Aucune dépendance ajoutée.
  - **Exigences** : F551 et la part du programme de F544, F546, F547 et F549 (`music/tests/{streams,sound,cache,program}.rs`, `music/src/{webm,sounds}/tests.rs`).
  - **Revue** : `code-review medium`, cinq remarques corrigées sur six ; diff relu ligne à ligne, rien à renvoyer. Trente-neuf pannes introduites une à une : une seule reste invisible, car l'effacement du fichier est assuré deux fois. Hors dépôt, 800 000 fichiers au hasard ou abîmés, sans panique.
  - **Limites** : aucun essai avec un vrai WebM de YouTube ni le vrai `yt-dlp` ; si le disque se remplit pendant une recherche, l'admin ne voit pas « disque plein ».
  - **Pour T222** : ouvrir le morceau suivant suffit à le préparer ; toujours envoyer `close` ; `opened` peut prendre jusqu'à 300 s si les cinq places sont prises ; les blocs peuvent arriver dans un autre ordre que les lectures, seul l'index de départ compte ; après une reconnexion, rouvrir dans la minute retrouve le son ; rester sous 128 lectures en attente par morceau.
  - **Pour T223** : essayer une version candidate par `Extractor::sound` sur un `YtDlp` à part.
  - **Pour T226** : `/data` demande 2 Go pour les sons, plus les fichiers de travail ; huit `yt-dlp` au plus à la fois (cinq sons, trois demandes).

### Étape 126

- [x] **T223** — Programme de musique : mises à jour (sensible).
  - **Fait le 26/12/2026** : `music/src/update/` télécharge la version `nightly` de `yt-dlp` sur GitHub, vérifie la signature du projet puis la somme, essaie la version sur une vidéo témoin, la met en service et garde la précédente. Rien n'est lancé avant ces contrôles.
  - **Dépendances** : `pgp` 0.23.1 et `zip` 9.9.0, prévues ; `reqwest` et `webpki-roots`, déjà dans le dépôt. `Cargo.lock` : `curve25519-dalek` passe à 5.1.0 et `ecdsa` à 0.17.1 pour tous les programmes.
  - **Exigences** : F550 et l'état de F546 (`music/tests/{update,update_refused}.rs`, tests de `music/src/update/`).
  - **Essai réel sous macOS, hors dépôt** : la vraie version du 22/12/2026 vérifiée, essayée et mise en service en 9 s ; puis une description, un morceau de 19 s et un de plus de 10 minutes, avec des sauts, sans format refusé. Rien n'a été écouté.
  - **Revue** : `code-review medium`, dix remarques corrigées ; diff relu ligne à ligne, clé et signature vérifiées à part avec `gpg`, rien à renvoyer. Vingt-sept points du code cassés un à un, tous vus.
  - **Limites** : sous Linux, passé seulement par les tests de la CI ; à la toute première installation, seul HTTPS empêche de recevoir une ancienne version signée.
  - **Pour T226** : ne pas définir `DISVOICE_MUSIC_YT_DLP` dans l'image ; compiler pour musl sous Alpine ; `/data` sans `noexec`, 500 Mo en plus des 2 Go de sons ; neuf `yt-dlp` au plus ; `github.com`, `release-assets.githubusercontent.com` et `objects.githubusercontent.com` en 443, plus YouTube.

### Étape 127

- [x] **T225** — Client : `!play`, résultats, états (normale).
  - **Fait le 26/12/2026** : `!play` et `!watch` suivis d'un titre cherchent et montrent cinq résultats au-dessus de la saisie, au clavier ou à la souris ; « Recherche… », « Lancement en cours… », musique interrompue, avis de musique perdue dans l'appel, état du programme de musique pour l'admin.
  - **Exigences** : F514, F517, F519, F546, F549 (`client-core/src/app/model/tests/playback/{search,lost,commands}.rs`, `tests/playback_admin.rs`, `client/src/views/tests/playback.rs`).
  - **Textes** : la phrase de F400 dit maintenant « une musique ou une vidéo est cherchée ou lancée », et cite le programme de musique, partout où elle paraît ; `PRIVACY.md` couvre la musique et la recherche.
  - **Revue** : `code-review medium`, cinq remarques corrigées ; règles clés relues, rien à renvoyer.
  - **Limites** : rien vu à l'écran ; l'avis de musique perdue ne se voit que dans la vue d'appel, pas depuis un chat.
  - **Pour T222** : envoyer `playback_stopped` aux présents, sans `playback_changed` de musique après, qui effacerait l'avis ; `waiting` s'affiche « Interrompue, reprise en attente… », `loading` pendant la récupération.
  - **Pour T226** : confirmer dans `PRIVACY.md` l'effacement des sons (10 minutes, et à chaque démarrage).

### Étape 128

- [x] **T226** — Image, publication, documentation (normale).
  - **Fait le 26/12/2026** : `Dockerfile.music` (Alpine, 24 Mo, sans `yt-dlp` ni moteur JavaScript), profil `music` de `docker-compose.yml`, [MUSIC.md](../MUSIC.md), image de musique dans la CI et dans `release.yml` (amd64 et arm64), `scripts/check-image.sh`.
  - **Exigences** : F552 (avertissement en tête de `MUSIC.md`, sans test : c'est un texte) ; F553 (`scripts/check-image.sh` et l'étape « Server and music program apart » de la CI).
  - **Essai réel, une fois, en conteneur Linux arm64** : clé refusée puis acceptée sans redémarrer le serveur, `yt-dlp` téléchargé, vérifié et en service en 5 s, aucun processus restant, arrêt propre. En amd64, essayé par émulation avec un faux `yt-dlp` seulement.
  - **Revue** : `code-review medium`, sept remarques, cinq corrigées ; diff relu, rien à renvoyer.
  - **Limites** : `release.yml` modifié n'a jamais tourné sur GitHub (T226.4) ; les deux images peuvent être publiées l'une sans l'autre si Docker Hub échoue, relancer le travail suffit.
  - **Relevé à la lecture, ni reproduit ni corrigé** (T223, `music/src/update/rhythm.rs`) : si `yt-dlp` se répare puis recasse pendant une longue attente, la recherche d'une nouvelle version peut tarder jusqu'à un jour.
  - **Pour T227** : le README et `SPEC.md` disent encore « pas de musique pour l'instant » ; vérifier que le jeton Docker Hub peut créer `disvoice-music` et que ce dépôt est public. Une version posée entre `0.14.0-beta.1` et T222 doit être ajoutée à la condition de `release.yml`, sinon l'image de musique est publiée.

### Étape 129

- [x] **T237** — Protocole 15 (sensible).
  - **Fait le 28/12/2026** : tout « Protocole 15 », programme de musique compris, [PROTOCOL.md](../PROTOCOL.md), migration `0027`. Volume commun retiré partout, volume personnel gardé. Le serveur garde une file mêlée mais l'annonce par genre ; client et `disvoice-cli` rangent par canal et par genre.
  - **Exigences** : F514, F519, F526 (`protocol/src/messages/tests_v15`, dont `largest.rs` pour les plus grandes trames ; `a_null_of_one_kind_does_not_erase_the_other` ; `both_sides_have_the_same_queue_after_any_changes`, 2 000 changements ; `the_notes_already_left_are_kept`).
  - **Revue** : `code-review medium`, cinq remarques corrigées sur six ; protocole, migration et file du serveur relus, rien à renvoyer.
  - **Provisoire** : 25 éléments par personne, 50 vidéos par playlist et file entière renvoyée (T245) ; attente fixée à 10 minutes (T240) ; `pins` toujours vide (T232).
- [x] **T230** — Partage sous Windows 10 et fausse erreur de webcam (normale).
  - **Fait le 28/12/2026** : la source partagée est créée, lue, démarrée et libérée par le seul fil de capture, qui a sa propre file de messages ; le compilateur refuse qu'elle en sorte. À la coupure, plus d'erreur de webcam ; celle de l'admin qui éteint la webcam d'un autre reste dite.
  - **Seconde cause trouvée** : « liaison vidéo perdue » pouvait s'afficher juste avant une expulsion. Corrigée, pour le partage aussi.
  - **Exigences** : F558, F555 (`platform/src/share/windows/capture/tests/one_thread.rs`, vraie fenêtre en CI Windows), F561 (`client-core/src/app/runtime/tests/webcam/lost.rs`, `model/tests/webcam_admin.rs`).
  - **Revue** : `code-review medium`, cinq remarques corrigées sur six ; `unsafe` relu, rien à renvoyer. PR [#26](https://github.com/smbpunt/disvoice/pull/26), CI verte du premier coup.
  - **Limites** : **rien ne prouve encore que le partage marche sous Windows 10**, seul le testeur le dira (T230.1) ; en CI, pas de vraie carte graphique, la conversion d'image n'est pas exercée.

### Étape 130

- [x] **T234** — Serveur : musique et vidéo séparées (sensible).
  - **Fait le 28/12/2026** : files, horloges, fins et tour des lancements rangés par canal et par genre (`Deck`, `server/src/playback/handle.rs`). Une playlist de musique lente ne retarde plus une vidéo. `disvoice-cli` : `--media music|video`, les deux montrées à part.
  - **Exigences** : F521, F524, F525 (`server/src/playback/channels/tests/apart.rs` et `apart/seats.rs`, dont `every_action_on_one_leaves_the_other_unchanged`, `a_refreshed_view_holds_what_is_left`, `a_welcome_too_short_for_both_is_completed` avec 17 lectures).
  - **Revue** : `code-review medium` ; serveur relu, rien à renvoyer. Ses trois remarques sur le client étaient déjà corrigées par T244.
  - **Limite** : l'arrêt entre un `view_refreshed` et sa suite n'est testé qu'en logique pure.
- [x] **T244** — Client : musique et vidéo séparées (normale).
  - **Fait le 28/12/2026** : lecteur, sons, commandes, files et bandeaux par genre. Une musique ne ferme plus le lecteur, ni la fenêtre à part. `!skip musique`, `!skip vidéo`… quand les deux sont en cours. Affichage provisoire jusqu'à T236, T242 et T243.
  - **Exigences** : F514, F521, F529, F530, F554 (`client-core/src/app/model/tests/playback/{which_one,both,windows}.rs`).
  - **Revue** : `code-review medium`, quatre remarques corrigées sur cinq, dont un défaut plus ancien : la barre d'avancement de la fenêtre à part ne marchait pas si l'appel n'était pas affiché.

### Étape 131

- [x] **T232** — Anneau de parole et bouton des épinglés (sensible).
  - **Fait le 29/12/2026** : le serveur retient qui parle et ne le dit qu'aux sessions assises dans le vocal, admins compris ; qui arrive l'apprend aussitôt. Le client oublie tout en partant. L'historique nomme les épinglés lisibles ; le bouton suit le premier et le dernier.
  - **Exigences** : F171, F181, F440 (`server/tests/voice_speaking.rs`, `client-core/src/state/tests/speaking.rs`), F218 et F55 (`server/tests/history_pins.rs`, `client-core/src/app/model/tests/pins_button.rs`, `state/tests/known_pins.rs`).
  - **Revue** : `code-review medium`, trois remarques corrigées sur quatre, dont une requête qui parcourait tout le canal à chaque page ; diff relu, rien à renvoyer.
  - **Limite** (plus ancienne, lue dans le code, pas reproduite) : une page demandée juste avant une remise à zéro de l'historique peut passer pour la nouvelle ; les messages plus anciens manquent jusqu'au rechargement suivant.
- [x] **T245** — Serveur : files longues et playlists (sensible).
  - **Fait le 29/12/2026** : 200 éléments par file dont 100 par personne ; seules les différences partent, 50 éléments au plus par message, la file entière à l'arrivée et sur demande, d'un bloc. Ordre changé par un admin (`may_reorder`, `rights/playback.rs`). Playlist de 200 vidéos reçue du programme en paquets de 50, vérifiée d'un paquet à l'autre.
  - **Exigences** : F519, F562 côté serveur, F547 (`server/src/playback`, `everyone_has_the_same_queues_after_any_changes` avec 1 000 changements, `an_arrival_in_the_middle_of_an_addition_misses_nothing`, `a_member_does_not_change_the_order` ; `server/src/music/listing.rs`).
  - **Au passage** : un pseudo changé suit dans les files sans les renvoyer.
  - **Revue** : `code-review medium` ; diff relu, rien à renvoyer. Un défaut antérieur relevé (16 lectures dans l'état, sans garder celles de mon canal), confié à T238.
  - **Limites** : durée de `yt-dlp` pour 200 vidéos jamais mesurée (T245.1) ; aucun test ne garde l'ordre d'envoi entre les différences et la file entière, sans effet visible à la lecture du code.

### Étape 132

- [x] **T240** — Programme de musique : refus de YouTube et processus (sensible).
  - **Fait le 29/12/2026** : dès un refus de l'adresse, plus rien ne part vers YouTube pendant 10 minutes, puis 30, essais de mise à jour compris (`music/src/ytdlp/gate.rs`, règle pure dans `gate/rule.rs`) ; l'attente survit à un redémarrage (`/data/youtube-refused`). Compte 10002 propre à l'image, limite de 256 processus posée par le programme. [MUSIC.md](../MUSIC.md) : NAS sans Internet pour les conteneurs, refus de YouTube, volume d'un autre compte.
  - **Exigences** : F564 côté programme (`music/tests/refusal.rs`), F550 (`music/tests/update_put_off.rs`), F547 (`music/tests/ytdlp.rs`, `program.rs`).
  - **Revue** : `code-review medium`, quatre remarques corrigées sur cinq ; attente, limites et Docker relus, rien à renvoyer.
  - **Limites** : si YouTube refuse les sons mais répond aux descriptions, l'attente reste à 10 minutes (lettre de F564) ; image construite et contrôlée par la CI seulement.
- [x] **T238** — Serveur : messages de lecture (sensible).
  - **Fait le 29/12/2026** : le message d'une vidéo part dès son tour ; refusée ensuite, le même message change, sans « modifié ». Une playlist a un seul message, avec le bon nombre d'ajouts. La lecture en cours porte le numéro de son message. Une seule tâche écrit tous les messages, dans l'ordre (`server/src/playback/notes/writing.rs`).
  - **Exigences** : F539, F540, F543, F563 (`server/tests/playback_messages.rs`, `playback_life.rs`, `playback_notes.rs`, `server/src/playback/model/tests/notes.rs`).
  - **Au passage** : l'état envoyé garde d'abord les lectures de mon canal, avant la limite de 16 ; sinon le lecteur pouvait se fermer (défaut de T234).
  - **Revue** : `code-review medium`, trois remarques corrigées sur six ; diff relu, rien à renvoyer.

### Étape 133

- [x] **T231** — Client : bandeaux d'information (normale).
  - **Fait le 29/12/2026** : un type par texte (`client-core/src/i18n/notice.rs`), 2, 4 et 5 secondes ou jusqu'à « Fermer », décompte arrêté bandeau caché ou souris dessus, retour du message important. Une ligne, une icône par type. « C'est votre tour » est retiré (D7).
  - **Exigences** : F134, F559 (`i18n/notice/tests.rs`, `an_important_text_comes_back_after_a_short_one`, `a_hidden_banner_does_not_run_out`, `a_banner_never_takes_the_room_of_the_player` à 860 × 600).
  - **Revue** : `code-review medium`, cinq remarques corrigées sur sept.
  - **Limite** : un micro rétabli pendant que je suis hors ligne ne retire pas l'ancien « micro coupé », à fermer à la main.

### Étape 134

- [x] **T241** — Lecteur : volume et souris (normale).
  - **Fait le 29/12/2026** : le volume de la vidéo est celui du lecteur YouTube, donné une fois à l'ouverture puis laissé à la personne, retenu 1 s après le dernier geste ; casque coupé par `mute()` ; plus de baisse prioritaire (D32) ; préférence `player_volume` à part de celle de la musique. Règle des 3 secondes de la barre du plein écran et position de la souris ; le dessin de la barre cachée est à T236.
  - **Mesuré sous macOS**, par un programme jetable, pas dans le vrai plein écran : 30 changements de taille, aucune image noire ni pause, 47 ms au plus sans nouvelle image, 0,01 s d'écart. Volume changé vu en 262 ms au plus. **Windows, publicités, deux écrans et 150 % non mesurés.**
  - **Exigences** : F526 (`app/playback/sound.rs`, `app/model/tests/playback/sound.rs`), F528 (`app/playback/bar.rs`, `app/model/tests/playback/bar.rs`, `player/pointer.rs`).
  - **Revue** : `code-review medium`, trois remarques corrigées ; l'orchestrateur a relu l'`unsafe`. PR #27, CI verte.
  - **Limite** : une touche tapée quand le clavier est dans le lecteur YouTube ne ramène pas la barre ; la souris, toujours.

### Étape 135

- [x] **T229** — Client : corrections d'affichage (normale).
  - **Fait le 29/12/2026** : zones des boutons de la fenêtre réinscrites à chaque image sans redessiner le chat (`views/title_zones.rs`), clic laissé passer sur la barre du haut par les cinq menus, curseurs qui gardent leur longueur, avatars centrés, ni rangée ni écart sans webcam.
  - **Causes** : les trois annoncées dans [manual-tests.md](manual-tests.md#retours-à-corriger-dans-la-0140-beta2) sont justes, celles des curseurs et des avatars reproduites hors du client. **Rien n'a été essayé à l'écran ni sous Windows.**
  - **Exigences** : F181, F185, F306, F481, F556, F557 (`views/tests/title_zones.rs`, `app/model/tests/webcam_row.rs`, `app/playback/stage.rs`). Le dessin n'est tenu que par des gardes sur le code des vues.
  - **Test instable corrigé** : `the_key_of_a_member_sends_neither_a_frame_nor_a_request`, rouge une fois dans la CI de T241. Quand un admin perd son rôle touche enfoncée, le micro se ferme avant que le client l'apprenne, et une fin de priorité de trop peut partir. Prouvé en forçant l'ordre ; aucune voix ne part.
  - **Revue** : `code-review medium`, cinq remarques, toutes suivies. PR #28, CI verte.
  - **Limite** : pendant une coupure du vocal, la rangée des webcams devrait disparaître jusqu'au retour (lu dans le code, pas essayé).

### Étape 136

- [x] **T236** — Client : écrans de la vidéo (normale).
  - **Fait le 29/12/2026** : une seule barre, sous la vidéo, à la même place avant et après « Regarder », en forme large ou étroite, dans l'appel, la fenêtre à part et le plein écran, où elle part après 3 s. États dits : en attente, chargement, en pause, « Rejoindre », « Regarder » grisé avec sa raison, pas assez de place, vidéo ouverte ailleurs. Message de `!speed musique` sans musique corrigé.
  - **Place du lecteur, calculée** : 316 × 200 dans l'appel à 860 × 600 ; 560 × 334 dans la plus petite fenêtre à part ; 1920 × 968 en plein écran avec la barre, 1920 × 1080 sans. **Aucun écran vu sur le vrai client.**
  - **Exigences** : F528, F530, F532, F533, F535, F538, F549 (`app/model/tests/playback/video_bar.rs`, `client/src/views/tests/video_bar.rs`, `app/playback/stage.rs`, `tests/f533_overlays.rs`).
  - **Repli de D18** : une seule valeur à changer, `STAYS` dans `app/playback/bar.rs`.
  - **Revue** : `code-review medium`, quatre remarques corrigées sur cinq ; l'orchestrateur a relu la place du lecteur.
  - **Limite** : à 860 × 600, il ne reste que 9 points de marge en hauteur. Un bandeau tout en haut (reconnexion, pseudo changé) ou plusieurs indicateurs de partage peuvent arrêter le lecteur ; le client le dit et propose « Ouvrir à part ».

### Étape 133, suite

- [x] **T222** — Serveur : musique dans le vocal, avec les mesures de T218 (sensible).
  - **Fait le 29/12/2026** : la tâche de lecture décide, la tâche vocale demande les trames au programme et les envoie toutes les 20 ms, sur une piste à part (`server/src/voice/music/`, `voice/relay/music.rs`). L'horloge d'un morceau suit le son vraiment parti, sa fin est celle que dit le programme, le suivant est préparé 30 s avant. Un son non demandé ferme la connexion du programme.
  - **T218, tous les seuils tenus** : 50 clients, 5 canaux, 10 minutes, machine au calme, musique et voix ensemble : 0 trame de voix perdue sur 6 750 000, délai p95 3,07 ms (2,77 ms sans musique), cadence p99 1,75 ms et 26,25 ms au pire, premier son en 93 ms au pire, aucun silence entre deux morceaux, aucune dérive sur une heure. Le repli prévu n'a pas servi. **Mesuré sur ce Mac seulement**, pas sur le NAS.
  - **Un échec au calme, corrigé** : p99 5,08 ms et 53 ms au pire, car la musique attendait la fin d'un lot de paquets de voix.
  - **Retard inexpliqué** : pendant une compilation lourde sur la même machine, la voix a pris jusqu'à 321 ms de retard sans musique et 817 ms avec, un essai chacun, sans trame de voix perdue. Il existe donc sans la musique ; trois essais plus courts ne permettent pas de dire si elle l'aggrave.
  - **Exigences** : F544, F547, F548 (`server/tests/music_voice.rs`, `music_sound.rs`, `voice/music/player/tests`, `music/streams/tests.rs`). De bout en bout avec le vrai programme, sans YouTube.
  - **Revue** : `code-review medium`, neuf remarques corrigées ; l'orchestrateur a lu tout le code du serveur.
  - **Défaut trouvé, plus ancien que la V1.14, non corrigé** : après environ 90 arrivées dans un canal, ceux qui y sont restés n'entendent plus les nouveaux venus. L'offre de la session vocale gagne une ligne à chaque arrivée et finit par dépasser sa taille permise. Piste : réutiliser les pistes libérées, ce que le protocole permet déjà.

### Étape 136, suite

- [x] **T233** — Client : sélection du texte du chat (normale, arrêt prévu D17).
  - **Fait le 29/12/2026** : glisser, double clic, triple clic, sur plusieurs messages, copie par le clavier ou le clic droit. Règles dans `client-core/src/app/selection/`, dessin dans `client/src/views/thread_text/`.
  - **D17 ne s'applique pas** : la sélection sur plusieurs messages tient, sans aucun repli.
  - **Mesuré sous macOS** : hauteur identique avec et sans sélection (21 messages) ; image pendant le geste, p95 3,27 ms pour 16 permis (600 dessins, sans carte graphique ni écran) ; lien après un geste, 20 sur 20 ; copie exacte des émojis composés, accents et chinois ; la liste défile au-delà du bord et la sélection suit. **Ni vraie souris, ni Windows.** Les essais de défilement et de clics en mémoire ne sont pas rejouables : les garder ajoutait 91 paquets.
  - **Exigence** : F560 (`app/model/tests/selection.rs`, `selection_places.rs`, `app/selection/tests.rs`, `client/src/views/thread_text/inks/tests.rs`). Contraste vérifié dans chaque thème, ceux du serveur compris : 4,55 au pire pour 4,5 demandé.
  - **Revue** : `code-review medium`, cinq remarques corrigées sur six, sans seconde relecture.
  - **Limite** : dans un texte écrit de droite à gauche, la surbrillance peut être mal placée.

### Étape 134, suite

- [x] **T235** — Serveur : musique retenue (sensible).
  - **Fait le 29/12/2026** : une seule machine d'états, `refused`, `lost`, `ready` (`server/src/playback/model/held.rs`) ; ce que donne le programme est commun à tous les canaux (`playback/channels/supply.rs`). Réponse immédiate à `!play` pendant l'attente, arrêt au troisième échec général de suite, chargement abandonné après 5 min 30 au lieu de 30 s. `hold` et `playback_stopped` sont envoyés.
  - **Coupures, dix morceaux en file** : 5 s, aucun trou à 11 moments différents (l'avance de 30 s ne sert pas) ; 30 s, un seul silence puis reprise seule ; 90 s, « Reprendre » ; 11 minutes, dix gardés jusqu'à 10 minutes, puis un seul avis. **Programme toujours simulé**, jamais le vrai ni YouTube.
  - **Exigences** : F525, F544, F549, F564 côté serveur. Chaque ligne du tableau des passages a son test (`playback/model/tests/held.rs`, `playback/channels/tests/supply.rs` et `chain.rs`, `server/tests/music_held.rs`).
  - **Revue** : `code-review medium`, quatre remarques corrigées ; l'orchestrateur a lu tout le code du serveur.
  - **Limite** : un programme qui se tait sans fermer sa connexion n'est vu comme perdu qu'après 30 s.

### Étape 135, suite

- [x] **T224** — Client : écouter la musique (sensible).
  - **Fait le 29/12/2026** : la musique a sa propre voie stéréo (`client-core/src/audio/music.rs`), à côté de celles des partages, avec 100 à 200 ms d'avance. Un seul gain : volume choisi, parole prioritaire, casque. Il est réglé par le volume déjà gardé dans les préférences.
  - **La session vocale distingue la voix d'un membre et la musique** (`VoiceFrame`). La ligne de commande et le test de charge n'ont plus besoin d'un faux membre.
  - **Défaut corrigé au passage** : en changeant vite de canal, une offre de la session quittée pouvait faire perdre celle de la nouvelle. Elle est maintenant ignorée.
  - **Voix aussi** : après une perte, le client ne retient plus les trames suivantes pendant 300 ms ; les tampons les remettent en ordre eux-mêmes.
  - **Exigences** : F526, F544 (`audio/music/tests.rs`, `audio/music/buffer/tests.rs`, `audio/worker/tests/music.rs`, `audio/worker/tests/duck/music.rs`, `app/runtime/tests/music.rs`, `voice/transport/tests.rs`).
  - **Revue** : `code-review medium`, puis relecture du code par l'orchestrateur. 6 512 tests réussis, aucun échec.
  - **Rien n'a été écouté à l'oreille.**
  - **Limites** : avec l'annulation d'écho, le début de la parole prend 90 à 97 ms (une fois 111) quand une musique sort du haut-parleur, contre 67 sans ; une voix ou un partage le retarde déjà de 20 à 40 ms. Le serveur retient encore 300 ms de la voix reçue après une perte (`server/src/voice/peer.rs`).

### Étape 137

- [x] **T242** — Client : le bot et sa carte (normale).
  - **Fait le 29/12/2026** : la musique est un participant de plus, étiqueté « Bot », non compté, dans l'appel, les webcams et la liste des canaux. Un clic ouvre sa carte : titre, demandeur, volume, avancement, « File », et pour qui contrôle « Pause » et « Suivant ». Pendant une vidéo regardée dans l'appel, la carte s'ouvre à droite. Le bandeau provisoire de la musique est supprimé.
  - **Exigences** : F526, F527, F533, F549, F564 (`client-core/src/app/model/tests/playback/card.rs`, `card_place.rs`, `banner.rs`, `both.rs`, `client/src/views/tests/playback.rs`).
  - **Revue** : `code-review medium`, quatre remarques corrigées. 6 527 tests réussis, aucun échec.
  - **Aucune fenêtre n'a été ouverte** : le rendu n'est vérifié ni sous macOS ni sous Windows.
  - **Limites** : la tuile et la ligne de la musique s'ouvrent à la souris seulement ; carte ouverte, Tab parcourt aussi la page dessous.

### Étape 137, suite

- [x] **T239** — Réduction de bruit « Avancée » (sensible).
  - **Fait le 29/12/2026** : un bloc en retard de plus de 8 ms est remplacé par « Standard », calé sur le même instant ; la voix n'a pas de trou. 10 retards en 5 secondes arrêtent « Avancée » : « Standard » est montrée active, avec le message de la cause. « Avancée » est réessayée au clic, au démarrage du micro et au changement de canal vocal. La vraie cause est écrite dans le journal.
  - **Seuils mesurés sur ce Mac** (M3 Pro, `client-core/src/audio/denoise/lateness.rs`) : 3 retards au pire en 5 secondes jusqu'à une charge de 100 ; 25 à 61 à partir de 135. Dans un premier passage, avec d'autres compilations en cours, un arrêt était possible dès 27 à 31 de charge. L'attente a été réécrite ensuite, sans nouvelle mesure sous charge.
  - **Exigence** : F126 (`audio/denoise/tests/late.rs`, `audio/denoise/tests/advanced.rs`, `audio/denoise/lateness.rs`, `audio/worker/tests/noise.rs`, `app/runtime/audio/tests.rs`, `app/model/tests/settings_page.rs`) ; F447 toujours tenue.
  - **Revue** : `code-review medium`, sept remarques corrigées, puis relecture du code par l'orchestrateur. 6 556 tests réussis, aucun échec. Délai de la voix jouée seule : 67,2 ms en médiane.
  - **Limites** : rien écouté, rien essayé sous Windows ; la cause chez le testeur de l'issue 19 reste inconnue. Un réducteur bloqué pour de bon garde son fil jusqu'à la fermeture. La ligne qui relie le clic au pilote audio n'a pas de test.

### Étape 138

- [x] **T243** — Client : files et messages (normale).
  - **Fait le 29/12/2026** : les deux files s'ouvrent depuis le menu du canal. Un admin y change l'ordre en faisant glisser, et a « Suivant », « Vider la file » (avec confirmation) et « Tout arrêter » ; un membre retire les siens. Une file de 200 éléments ne dessine que ses lignes visibles. Dans le chat, « Aller voir la vidéo » ou « Rejoindre et voir la vidéo » sous le message de la vidéo en cours. Une playlist a son message, avec le nombre d'éléments ajoutés. Pendant l'attente de YouTube, `!play` dit combien de temps attendre.
  - **Exigences** : F528, F539, F562, F563, F564 (`client-core/src/app/model/tests/playback/queue_orders.rs`, `see_video.rs`, `answers.rs`, `search.rs`, `app/playback/reorder.rs`, `client/src/views/tests/playback.rs`).
  - **Revue** : `code-review medium`, quatre remarques corrigées sur cinq, sans seconde relecture. 6 581 tests réussis, aucun échec.
  - **Aucune fenêtre n'a été ouverte** : le glisser et les mises en page ne sont pas vérifiés à l'écran.
  - **Limites** : l'ordre ne se change pas au clavier et s'affiche après la réponse du serveur ; Tab n'atteint « Retirer » que sur les lignes visibles. Si la carte de la musique se ferme pendant qu'on règle son volume, le nouveau volume peut ne pas être gardé (défaut plus ancien, relevé par la revue, non vérifié).

### Étape 139

- [x] **T227** — Recette V1.14 et version `0.14.0-beta.2` (dev senior).
  - **Fait le 29/12/2026** : F514 à F564 et les exigences modifiées sont reliées à leur test ou à leur essai dans [acceptance.md](acceptance.md). Choix X92 à X145 résumés, limites et essais à jour, README et documentation à jour.
  - **Trois tests ajoutés** : `nothing_is_kept_after_a_restart` (F525), `a_video_is_none_of_the_three_shares` (F118, F535), `a_conversation_does_not_have_it` (F518).
  - **Dernier passage complet** : 6 584 tests réussis, aucun échec, 5 ignorés. Délai de la voix jouée seule : 68,2 ms en médiane.
  - **T226.4 faite** : `release.yml` lancé à la main (run 52504309436), quatre archives d'images (serveur et musique, amd64 et arm64), rien de publié.
  - **Sans preuve suffisante**, sans test exigé : F544 (jouer fenêtre cachée), F528 (une touche ne ramène pas la barre si le clavier est dans le lecteur), F551 (rien gardé), F560 (textes non sélectionnables), F558 (vrai Windows 10). Détail dans la recette.

### Étape 140

- [x] **T246** — Programme de musique : journal des refus (normale, [#29](https://github.com/smbpunt/disvoice/issues/29)).
  - **Fait le 29/12/2026** : à chaque refus, le journal donne la phrase connue de YouTube, une fois par attente. Une attente commencée avant un redémarrage est annoncée comme telle, avec le temps restant. Si le refus continue, une ligne conseille le réseau de la machine et nomme la section du guide. Les durées de F564 ne changent pas. `ytdlp/mod.rs` est découpé (`request.rs`).
  - **Exigence** : F565 (`crates/music/tests/refusal_logs.rs`, `tests/program.rs`, `ytdlp/gate/rule.rs`, `ytdlp/gate/tests.rs`, `ytdlp/reason/tests.rs`).
  - **Revue** : `code-review medium`, deux remarques corrigées.
  - **Limite** : après une réponse de YouTube puis un redémarrage, la fin de la dernière attente est oubliée. Aucun vrai refus observé.
- [x] **T247** — Client : niveau de la musique (sensible).
  - **Fait le 29/12/2026** : le 5 % d'avant est le 100 %, départ à 50 %. L'ancien réglage n'est pas repris. La fréquence de la sortie est écrite dans le journal du client. Les tests comparent au niveau attendu, pour qu'un silence les fasse échouer.
  - **Exigence** : F526 (`audio/music/volume.rs`, `audio/playback/tests.rs`, `audio/music/tests.rs`, `audio/worker/tests/music.rs`, `audio/worker/tests/duck/music.rs`, `app/audio_prefs/tests.rs`, `app/runtime/tests/music.rs`).
  - **Revue** : `code-review medium`, deux remarques mineures écartées, puis relecture du code par l'orchestrateur.
  - **Limites** : rien écouté à l'oreille ; le test du limiteur utilise un son pur ; la ligne du journal n'a pas de test. Elle s'écrit aussi pour chaque son d'interface joué hors vocal.
- **Vérification de l'étape** : 6 599 tests réussis, 0 échec, 5 ignorés, `clippy` verts. `software_delay_of_the_voice_chain_stays_under_80_ms`, joué seul, a échoué une fois (112 ms). Comparé 35 fois de chaque côté sur le Mac de Bastien en cours d'utilisation : 6 échecs sans T247, 7 avec, médianes habituelles de 66 à 68 ms. Le test était déjà instable ; les écarts sont des sauts de 20 ms, cause non prouvée.

### Étape 141

- [x] **T248** — Client : lignes des files (normale).
  - **Fait le 29/12/2026** : la ligne prend toute la largeur ; la croix est toujours visible au bord droit, « Retirer » au survol, atteinte par Tab. Plus de pictogramme devant les titres. Un titre trop long défile sous la souris ; avec « moins d'animations », une bulle le donne. La règle est pure (`client-core/src/app/title_scroll.rs`), le dessin dans `views/widgets/sliding_line.rs`.
  - **Exigence** : F567 (`client-core/src/app/title_scroll.rs`, `client/src/views/queue/tests.rs`, `client/src/views/tests/playback.rs`). Les tests de `queue/tests.rs` dessinent les vraies lignes avec gpui.
  - **Dépendance de test** : `test-support` de gpui dans `crates/client`, 91 paquets de plus dans `Cargo.lock`, aucun dans le programme livré.
  - **Revue** : `code-review medium`, cinq remarques corrigées.
  - **Limites** : aucune fenêtre ouverte, coût du dessin non mesuré (T248.4). Chaque pas du défilement redessine la fenêtre, 30 fois par seconde au plus. Sous macOS, rien ne défile si la fenêtre n'est pas active. Le cadre de la croix au clavier n'est vérifié que sur le code.
- [x] **T249** — Client : icône près de l'horloge (normale, [PR 32](https://github.com/smbpunt/disvoice/pull/32) pour la CI Windows).
  - **Fait le 29/12/2026** : hors vocal, l'icône de Disvoice ; en vocal, quatre cercles, sans notification dessus. L'image est dessinée à la taille demandée par le système, et refaite quand l'échelle de Windows change. La pastille du Dock et de la barre des tâches est la même, à l'octet près. Dessin séparé en `canvas.rs`, `picture.rs` et `badge.rs` ; chaque icône Windows se libère seule (`OwnedIcon`).
  - **Exigences** : F351 et F354 (`client-core/src/app/model/tests/desktop_icon.rs`, `app/runtime/tests/desktop_icon.rs`, `platform/src/tray/picture.rs`, `tray/badge.rs`, `tray/windows/state.rs`, `tray/macos.rs`).
  - **Revue** : `code-review medium`, une remarque corrigée, deux écartées ; `unsafe` relu par l'orchestrateur. CI Windows, Linux et macOS vertes sur la PR.
  - **Limites** : rien regardé à l'écran. Si l'Explorateur refuse une mise à jour, l'image reste fausse jusqu'au prochain changement d'état (déjà le cas avant). Les tests Windows n'ont pas l'icône de l'exe : son affichage se vérifie avec T249.1.
- **Vérification de l'étape** : 6 627 tests réussis, 0 échec, 5 ignorés, `clippy` verts, délai de la voix joué seul : 66,8 ms en médiane.

### Étape 142

- [x] **T250** — Guide d'installation de la musique (simple, documentation).
  - **Fait le 29/12/2026** : [MUSIC.md](../MUSIC.md), « Quand YouTube refuse », dit comment donner au programme le réseau de la machine (à côté du serveur, avec le dépôt, sur une autre machine, dans Portainer), vérifier, revenir en arrière et effacer une attente. Phrases devenues fausses corrigées, tableau du journal complété.
  - **Exigence** : F566 (essais T250.1 à T250.4).
  - **Contrôle** : `docker compose config` accepte chaque exemple, avant et après le changement ; les messages cités sont ceux de `gate.rs`.
  - **Revue** : `code-review medium` par un agent Opus, cinq remarques corrigées.
  - **Limites** : aucun conteneur démarré ; les libellés de Portainer ne sont pas vérifiés.

### Étape 143

- [x] **T251** — Recette et version `0.14.0-beta.3` (normale).
  - **Fait le 29/12/2026** : F351, F354, F526 et F565 à F567 sont reliées à leur test ou à leur essai dans [acceptance.md](acceptance.md#recette-des-retours-dessais-0140-beta3). F564, F527, F562, F531, F533, F548 et la pastille n'ont pas changé. Version, README, feuille de route et essais à jour. Aucun défaut du produit trouvé.
  - **Test renforcé** : `a_refusal_is_written_with_its_known_words_only` (F565), où le faux `yt-dlp` répète aussi le texte cherché.
  - **Dernier passage complet** : 6 627 tests réussis, 0 échec, 5 ignorés. Délai de la voix joué seul : 66,7 ms en médiane.
  - **Sans preuve automatique**, sans test exigé : F566 (guide), F351 (moins d'une seconde, icône de l'exe sous Windows), F526 (écoute), F567 (cadre au clavier, texte au survol), F565 (vrai refus). Essais T246.1 à T250.4.
  - **Limite relevée** : le client `0.14.0-beta.2` ouvre une page de confidentialité renommée depuis ; ce lien y est mort, il est bon dans la `0.14.0-beta.3`.
  - **Publiée le 29/12/2026** : tag `v0.14.0-beta.3` sur `d0317a4e`, avec l'accord de Bastien (run 52607589106). Images du serveur et de la musique sur Docker Hub (amd64 et arm64), client Windows sur GitHub. Le client macOS a demandé de relancer les jobs, faute de machine chez GitHub. L'issue #29 reste ouverte jusqu'aux essais.

### Hors plan

- [x] **Tests fiables sous charge** (dev senior).
  - **Fait le 26/12/2026** : causes prouvées, aucun défaut du produit, aucun changement de comportement. Sons d'interface : le faux haut-parleur lisait des trous quand le fil audio avait du retard. Import d'un thème refusé : course du test. Décodage d'images : images de test trop grandes pour une compilation sans optimisation. Test du micro et réduction « Avancée » : les 30 ms d'attente du produit restent, les tests attendent 10 s. Voix baissée par un admin : silences des trames en retard pris pour une baisse.
  - **Vérifié** : chaque correctif échoue si on casse ce que le test protège ; 100 à 360 passages en charge sans échec, sauf `duck` (1 sur 60 sur cœurs lents).
  - **Laissé** : `software_delay_of_the_voice_chain_stays_under_80_ms` mesure un vrai délai, la CI le saute ; quelques tests vocaux restent fragiles sur une machine saturée (`moves_and_removal_are_heard_and_shown`, `admin_mute`, `closed_mic`, `share_live`).
- [x] **T228** — Partage : trois corrections de la séance Windows du 26/12/2026 (sensible).
  - **Fait le 26/12/2026** : fermer la fenêtre partagée arrête le partage, avec un message et un son (F555) ; « Changer de source ou de qualité » ouvre la liste (F458) ; plus d'« Introuvable » en changeant de canal pendant un partage (F124).
  - **Cause du premier défaut** : Windows n'annonce la fermeture que par une file de messages que notre fil n'avait pas. Prouvé en CI Windows avec une vraie fenêtre : rien en 6 s sans la file, 26 ms avec. Une fenêtre seulement cachée n'est jamais annoncée : le client la regarde lui-même.
  - **Protocole** : `stop_share` porte `reason`, et `share_stopped` peut dire `source_closed`. Le serveur ne croit que le partageur, et seulement pour une fenêtre.
  - **Tests** : `platform/src/share/windows/capture/tests.rs` (vraies fenêtres), `share/windows/presence.rs`, `share/macos/ending.rs`, `client-core/src/app/model/tests/{share_change_list,share_departures}.rs`.
  - **Revue** : partie système, serveur et logique du client relues par l'orchestrateur, rien à renvoyer ; `code-review medium`, trois remarques sur sept suivies.
  - **Limites** : aucune vraie application essayée ; avant macOS 15.2, le système ne signale pas la fermeture et le partage peut continuer ; écran débranché sous Windows non essayé ; capture d'images et surveillance de la fenêtre jamais testées ensemble (pas de carte graphique en CI).
  - **À décider** : à la déconnexion, la webcam peut afficher le même genre de fausse erreur (lu dans le code, plus ancien, non corrigé).
