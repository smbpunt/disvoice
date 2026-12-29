# Disvoice V1.10 — Décisions et mesures

Partie V1.10 de [DECISIONS.md](../DECISIONS.md).

## V1.10 — relevé du code (22/12/2026)

Trois analyses en lecture seule (capture du micro ; réception et interface ; serveur, protocole et outils), menées par des agents Opus. L'orchestrateur n'a rien recoupé dans le code : chaque point est à confirmer par la tâche qui s'en sert. Aucun build ni test n'a été lancé.

Capture du micro (`client-core`) :

- **Chaîne** : callback cpal → tampon circulaire sans verrou (200 ms) → fil `disvoice-audio` (`audio/worker.rs`, un pas toutes les 2 ms, non temps réel) : rééchantillonnage, blocs de 10 ms, puis `CapturePipeline::process` (`audio/capture.rs`) : gain → écho → bruit → test micro → niveau → `MicGate::update` → `VoiceDetector` → trame de 20 ms → Opus. La trame part par un `mpsc` de 64 places, puis un `broadcast`, puis `VoiceSession::send_frame`. Ni DTX ni FEC.
- **Porte unique** : `MicGate` (`audio/gate.rs`, type pur) : `blocked()` = micro ou casque coupé, coupure d'admin, test micro ; `update(key) -> Transmit { Closed, ByVoice, Open }`. Un seul point d'encodage : `complete_frame`, sous la condition `!voiced || transmit == Closed`.
- **Micro fermé aujourd'hui** : capture, écho, bruit et niveau continuent ; l'encodeur n'est pas appelé, aucune trame ne part (ni silence). Le détecteur est forcé au silence. La session str0m reste ouverte (trafic de contrôle seulement, déduit, non mesuré).
- **Fuite à la réouverture** (lue dans le code, non exécutée, aucun test ne la couvre) : la condition porte sur le dernier bloc et envoie toute la trame de 20 ms, alors que les échantillons sont copiés dans la trame porte fermée : 10 ms d'avant l'ouverture peuvent partir. S'y ajoutent le retard de la réduction de bruit (30 ms en « Avancée », 10 ms en « Standard ») et ce qui attendait dans les tampons d'entrée. Le retard propre de l'annulation d'écho n'est pas établi. Dans l'autre sens, une trame déjà en file part encore après la coupure : c'est de la voix d'avant.
- **Délais** : 200 ms après le relâchement du push-to-talk (`RELEASE_BLOCKS`), mais 300 ms de maintien en activation vocale (`HOLD_BLOCKS`, `audio/vad.rs`).
- **Détecteur** : `VoiceDetector`, simple seuil sur le niveau d'un bloc avec maintien ; seuil `VoiceThreshold` (−70 à 0 dBFS, −50 par défaut), présent aussi en push-to-talk. Sa sortie « parle » part au serveur (`SetSpeaking`) : l'alerte ne peut pas passer par elle.
- **Touche** : `InputListener` (`crates/platform/src/input`, macOS et Windows), générique par `ShortcutLine` ; l'appui arrive à l'audio par un `KeyState` atomique lu à chaque bloc ; le modèle n'est pas informé des appuis. La touche de push-to-talk n'est écoutée qu'en mode push-to-talk (`watch_request`). `ShortcutLine::ALL` a 3 lignes ; `taken_by` refuse les doublons.
- **Sons** : `CueKind` (21 sons générés), `CueCategory`, `CueSwitches` (seul ce qui est éteint est gardé : un nouveau son est actif par défaut), règle unique `cue_allowed` (statut « Ne pas déranger » de Disvoice, interrupteurs, casque coupé). Le « Ne pas déranger » du système ne touche que les sons de messages.
- **Bouton micro** : `mute_button` (`client/views/controls.rs`), dans la barre d'appel et le panneau du bas ; aucun état pour le push-to-talk relâché ; aucune animation dans le client. Modèles proches : `CaretBlink` (clignotement à 500 ms) et le tick conditionnel de `run.rs`.
- **Seul dans le canal** : connu du modèle (`voice_participants`), pas du fil audio.
- **Tests existants** : banc `Rig` (`audio/worker/tests/`, faux périphériques, horloge manuelle, `sent()` vide la file d'envoi) ; bout en bout avec un vrai serveur dans `app/runtime/tests/` (`push_to_talk.rs`, `admin_mute.rs`), qui mesurent ce que Bob entend. Aucun ne regarde le contenu de la première trame après réouverture, ni ne compte les envois.

Réception et interface (`client-core`, `client`) :

- **Mixage** : tout se fait dans le fil `disvoice-audio` (`audio/playback.rs`, `mixer.rs`) ; le callback cpal ne fait que vider un anneau. Un `Speaker` par utilisateur (gigue, décodeur), volume `UserVolume` 0 à 200 % sans rampe. Les sons d'interface et l'écoute du test micro passent par le même mixage, après les voix : un gain global les baisserait, un gain par `Speaker` non.
- **Son du partage** : autre session WebRTC (`screen`), voie séparée `ShareStream { sharer, … }`, un seul partage regardé à la fois, volume propre, sans le volume de l'utilisateur.
- **Paramètres** : messages `Command` vers le fil audio ; `AppModel::audio_plan` → `AudioPlan` → `AudioDriver::reconcile` n'envoie que les différences. `admin_mute` est le modèle d'un état hors réglages gardés.
- **« Parle »** : envoyé par le client (`SetSpeaking`), rediffusé par le serveur à tous ceux qui **voient** le canal, pas aux seuls présents. Ni `welcome` ni `VoiceJoined` ne disent qui parle déjà.
- **Affichage** : `ParticipantView { speaking: bool, icons, … }`, construit par une seule fonction pour la liste, la vue d'appel et l'accueil ; anneau commun `speaking_ring(bool)` (`client/views/widgets.rs`, quatre appelants) ; icônes `VoiceIcon`, table `EMBEDDED` de 40 icônes (`client/icons.rs`).
- **Administration** : onglets `Channels, Members, Server, Gifs, Storage, LinkPreviews`. Réglage le plus proche : les boutons − / + du débit d'un canal (`step_chip`, envoi immédiat). Le curseur existant est câblé sur les préférences locales.
- **Rôle** : `ServerState::role()` ; aucune fonction « admin d'au moins un serveur » ; le rôle est inconnu pour un serveur jamais joint depuis le lancement. La vue de l'onglet « Raccourcis » ne reçoit pas les états des serveurs.
- **Fichiers au bord de 400 lignes** : `app/model/admin.rs` 400, `app/runtime/execute.rs` 400, `client/theme/metrics.rs` 400, `app/model/events.rs` 399, `app/view/panel_types.rs` 397, `servers/link/online.rs` 395, `app/model/alerts.rs` 392, `audio/settings.rs` 388, `app/view/types.rs` 388, `app/panels/settings.rs` 388, `input/shortcut.rs` 387, `audio/engine.rs` 387, `state/mod.rs` 381, `app/intent.rs` 375, `app/runtime/audio.rs` 374.

Serveur, protocole, outils :

- **Protocole 10** (`constants.rs`), figé par trois tests. `messages/server.rs` (400 lignes) et `messages/client.rs` (396) sont pleins : chaque version ajoute un sous-enum dans son fichier. Un nouveau `ServerMessage` casse une douzaine de `match` exhaustifs (client, bot, ligne de commande).
- **Portées** : `Notice` (`voice/relay.rs`) connaît `Channel` (ceux qui voient le canal), `To`, `Everyone`, `InVoice`… **Aucune portée « présents dans ce canal vocal »** ; `Presence::members(channel)` donne la liste.
- **Relais** : une tâche voix propriétaire de `Relay`. Les trames d'un membre coupé par un admin sont jetées à l'entrée ; celles d'un membre qui se dit coupé sont relayées : `SelfVoice` est déclaratif (« the server mutes nothing »). Aucune extension RTP de niveau audio relevée.
- **Fins possibles d'un état vocal** : `set_self_voice`, `set_mute`, `depart` (départ, expulsion, déconnexion, déplacement), `drop_dead_sessions` (liaison perdue, la personne reste dans le canal), `view::change_role`. `move_voice` recopie la place (`..seat`) : un champ de `Seat` suivrait le déplacement.
- **Droits** : `rights.rs` (387 lignes) : `Action`, `is_allowed` exhaustif ; `rights/voice.rs` (35 lignes). Le rôle d'une session peut être en retard : `share::start` lit le rôle courant, autorise, puis revérifie ; `change_role` arrête déjà les partages devenus interdits.
- **Réglage borné, de bout en bout** : `share_max_bitrate` (type `VideoBitrate`, `ServerSnapshot`, message `…_changed` à tous, colonne de `settings`, clé à la racine du TOML, `Change::SetShareMaxBitrate`, application à chaud), mais sans requête d'admin. Requête d'admin la plus proche : `set_storage_limits`. `BoundedInt` ne connaît pas de pas. Dernière migration : `0022`. `touches_config` doit connaître toute requête qui change le fichier.
- **Outils** : MCP et bot n'ont aucun code par réglage (le TOML passe tel quel) ; seules les descriptions de `client-core/src/admin_tools/spec.rs` et `docs/MCP.md` sont à compléter. La ligne de commande a `voice` (trames factices) mais ni `set_speaking` ni `set_self_voice`.
- **Tests vocaux du serveur** : `tests/voice_common/` (`Speaker` = vraie session str0m, compte des trames par émetteur, `frames_heard_from` pour affirmer « rien reçu »). `Speaker` contourne le moteur audio : ces tests ne prouvent rien sur la porte du client.
- **Fichiers au bord de 400 lignes** : `config/describe.rs` 395, `view.rs` 391, `provisioning/mod.rs` 390, `rights.rs` 387, `config/parse.rs` 386, `provisioning/apply.rs` 378, `config/parse/fields.rs` 378, `voice/relay.rs` 357 ; `tests/voice_moderation.rs` 397.

## V1.10 — phrases à corriger

Chaque tâche qui en touche une la corrige :

- le commentaire « sent to everyone » de `SpeakingChanged` (`messages/server.rs`) : c'est « ceux qui voient le canal » ;
- le commentaire de `denoise/mod.rs` qui dit que RNNoise ne retarde pas (10 ms relevés) : à vérifier par T156 avant de le corriger.

## V1.10 — choix techniques

- **Pas de prototype** : rien dans cette version ne dépend d'une bibliothèque ou d'un appel système nouveau. Le seul inconnu chiffré est le retard total de la chaîne de capture (écho compris) ; T156 le mesure par test : le rejet à la réouverture s'en sert.
- **État prioritaire hors de `Seat` et hors de `VoiceState`** : un ensemble tenu par `Relay`, pour qu'il ne suive pas un déplacement et ne parte pas dans `welcome` ni `voice_joined`, qui vont à tous ceux qui voient le canal.
- **Nouvelle portée `Notice::Present(canal)`** : les sessions présentes dans le canal vocal. C'est le serveur qui filtre ; un filtre côté client laisserait l'information partir (F440).
- **Une seule fonction de fin** côté serveur, appelée par toutes les fins de F441, qui retire l'état et l'annonce.
- **Rôle** : le motif de `share::start` (rôle courant, ordre, revérification), et `change_role` qui coupe une parole prioritaire en cours.
- **La demande n'est pas rediffusée si rien ne change** (contrairement à `set_speaking`) : un client ne peut pas faire émettre le serveur en boucle.
- **Atténuation chez l'auditeur** : le modèle calcule, pour le vocal actif, le niveau cible et la liste des exemptés (les prioritaires) ; il vaut « rien à baisser » si personne n'est prioritaire ou si je le suis. Le fil audio tient une rampe par `Speaker` et une pour le partage. La rampe avance avec le temps, même sans trame, et un `Speaker` créé pendant une parole prioritaire naît à sa cible.
- **Gain linéaire sur l'amplitude** : niveau = 1 − atténuation / 100.
- **La baisse ne passe ni par `UserVolume` ni par `audible_volumes`** (pas de rampe, arrondi, 100 % non transmis).
- **Touche** : un second `KeyState` atomique, écouté dès que la chaîne audio tourne, quel que soit le mode. La porte reçoit aussi « droit de parole prioritaire sur le serveur du vocal » (champ de `AudioPlan`, comme `admin_mute`). Le fil audio publie l'état « ouvert par la touche » ; le modèle en tire la demande au serveur.
- **Détection de l'alerte dans le fil audio**, au bloc près : seconde instance de `VoiceDetector`, fenêtre de 300 blocs dans un tableau fixe. « Pas seul », « alerte activée » et « aussi en push-to-talk » viennent du modèle par `AudioPlan`. Le fil audio ne rend qu'un événement local ; le modèle décide du son (par `cue_allowed`) et du visuel.
- **Réouverture** : à la transition fermé → ouvert, vue au changement d'état de la porte et pas dans le traitement d'un bloc (une coupure et un rétablissement peuvent arriver dans le même pas), la trame en cours est vidée, les tampons d'entrée sont purgés, et chaque sortie de la chaîne est jugée sur l'instant où son contenu a été capté : l'instant du bloc (horodatage de capture de cpal, ignoré aujourd'hui par le callback ; à défaut une période d'entrée de marge) moins le retard du traitement en cours. Ce qui précède l'ouverture est jeté, rien d'autre : une garde fixe au retard le plus long (premier jet, écarté au second tour de relecture) aurait coupé environ 30 ms de son valable en « Désactivée » ou « Standard », contre la cible de 20 ms à l'ouverture. Démarrage de la chaîne et changement de micro passent par le même chemin.
- **Réducteur de bruit** : « Standard » sert pendant la construction d'« Avancée », qui est amorcée avec les blocs précédents, et RNNoise garde 10 ms en mémoire quand il ne tourne pas : d'où le jugement par instant de capture, qui suit le traitement en cours, et un état neuf quand un réducteur reprend la main.
- **Fermeture sans attente** (relevé de la relecture, à confirmer par T156) : la boucle du client attend aujourd'hui l'ouverture d'un périphérique (`drive_audio` → `reconcile` → `set_input_device`) ; pendant ce temps une coupure n'est pas appliquée et l'ancien micro continue d'envoyer. La boucle attend aussi ses autres commandes (`execute` : écriture des réglages, retrait ou reconnexion d'un serveur). La coupure ne doit dépendre d'aucune de ces attentes : la boucle n'est jamais bloquée par une commande, ou l'état de coupure est écrit hors d'elle et lu directement par la porte, comme `KeyState`. Un état atomique écrit par la boucle bloquée ne suffit pas.
- **Porte construite avec son état** (relevé de la relecture, à confirmer par T156) : `MicGate::new` part aujourd'hui sans coupure d'admin, appliquée par une commande après le démarrage du fil, alors que le flux du micro est déjà ouvert. L'état de fermeture passe à la construction.
- **Protocole décrit dans le plan** : `docs/PROTOCOL.md` n'est pas touché par la préparation ; T153 l'écrit dans le même changement que `crates/protocol`.
- **Aucune dépendance ajoutée.**

## V1.10 — décision de Bastien (22/12/2026)

- **Case « Alerte micro coupé »** (F446) : la spec disait « activée par défaut » sans décrire de quoi la désactiver en entier. Réponse de Bastien : une case dédiée, qui coupe son et visuel, et l'on peut aussi ne couper que le son (interrupteur de la catégorie « Micro et casque »).

## V1.10 — choix du cadrage

Choix faits le 22/12/2026 en écrivant F429 à F447, là où `docs/v1.10/spec.md` ne dit rien. **Tous sont à valider par Bastien** ; ils sont repris dans [manual-tests.md](manual-tests.md#choix-à-valider-v110). Les choix de `docs/v1.10/spec.md` ne sont pas rouverts.

Parole prioritaire :

- **P1 — Fin (F430)** : la parole prioritaire finit quand le micro se ferme, 200 ms après le relâchement, et la remontée de 0,5 s part de là : les autres sont revenus à plein 0,7 s après le relâchement, là où la spec dit « remontée en 0,5 s après le relâchement ». Sinon la fin du dernier mot serait dite pendant que les autres remontent.
- **P2 — Serveur où je ne suis pas admin (F431)** : la touche n'y fait rien, micro compris.
- **P3 — Ligne du raccourci (F432)** : visible si je suis admin d'un serveur connu depuis le lancement ; un serveur jamais joint depuis le lancement ne compte pas, son rôle étant inconnu : c'est plus étroit que « admin d'au moins un serveur » de la spec. Autre choix possible : garder le dernier rôle connu d'un lancement à l'autre. La touche est gardée quand la ligne disparaît.
- **P4 — Même touche que le push-to-talk (F432)** : refusée, comme tout doublon.
- **P5 — « Parle » pendant l'appui (F430)** : annoncé en continu, même si l'admin se tait, comme en push-to-talk.
- **P6 — Sens de l'atténuation (F437)** : un facteur sur l'amplitude ; 70 % laisse 30 % du niveau (environ −10 dB).
- **P7 — À 0 % (F437)** : rien n'est baissé, mais l'icône et l'anneau restent.
- **P8 — Où se règle l'atténuation (F438)** : onglet « Serveur », boutons − et + ; dans le fichier, `priority_attenuation_percent` à la racine, à côté du débit des partages.
- **P9 — Icône et anneau (F439)** : un mégaphone ; un anneau doublé, dans la couleur de « parle ». À juger à l'écran.
- **P10 — Micro ou casque coupé (F441)** : le serveur se fie à l'état déclaré par le client, comme pour tout le reste (F140) ; il ne jette pas les trames d'un membre qui se dit coupé.
- **P11 — Arrivée en cours (F440)** : celui qui rejoint le canal apprend tout de suite qui est prioritaire.
- **P12 — Changement d'atténuation en cours (F438)** : appliqué tout de suite, en fondu.
- **P13 — Icône de la zone de notification (F351)** : inchangée ; un prioritaire y est « je parle ».
- **P14 — Liaison audio perdue (F441)** : met fin à la parole prioritaire, même si l'admin reste dans le canal.
- **P16 — Fin décidée par le serveur, touche encore tenue (F441)** : après un déplacement ou une liaison audio perdue, il faut relâcher et réappuyer ; d'ici là la touche garde le micro ouvert, sans parole prioritaire.
- **P15 — Petits avatars au-dessus d'un partage, accueil** : l'anneau distinct au-dessus d'un partage (c'est la vue d'appel) ; rien sur l'accueil.

Alerte micro coupé :

- **M1 — Maintien compris (F443)** : « même détection qu'en activation vocale » est pris à la lettre : on compte le temps où l'activation vocale aurait ouvert le micro, maintien de 300 ms compris. Une toux de 0,2 s compte donc environ 0,5 s : il en faut quatre en 3 secondes pour déclencher. Conséquence à regarder : environ 1,2 s de son continu suffit, et un rire long peut déclencher. Autre choix possible : ne compter que les blocs au-dessus du seuil, sans maintien.
- **M2 — Seuil en push-to-talk (F443)** : celui de l'activation vocale, tel que réglé (−50 dBFS par défaut). L'écran ne montre le seuil et le niveau qu'en activation vocale : en push-to-talk, il ne se règle qu'en changeant de mode.
- **M3 — « Seul » (F442)** : aucun autre participant dans le canal ; un bot en vocal compte comme quelqu'un.
- **M4 — Nouvelle coupure (F444)** : entrer dans un canal micro déjà coupé ou changer de canal réarme ; l'arrivée d'un premier autre participant ne réarme pas, mais le compte ne court qu'accompagné. Une coupure levée réarme même en push-to-talk touche relâchée ; une cause qui s'ajoute à une autre (un admin me coupe alors que je suis déjà coupé) ne réarme pas.
- **M5 — « Ne pas déranger » (F446)** : le statut de Disvoice, par la règle existante des sons ; pas celui du système.
- **M6 — Texte (F445)** : affiché à côté du bouton, pas dans l'infobulle, aux deux endroits où le bouton existe.
- **M7 — Fin du visuel (F445)** : aussi quand je coupe le casque ou quitte le vocal.
- **M8 — Coupé par un admin (F445)** : le bouton inactif clignote quand même.
- **M9 — Maintien du push-to-talk (F443)** : pendant les 200 ms après le relâchement, le micro est encore ouvert : rien n'est compté.
- **M10 — Fenêtre cachée** : le son est joué ; aucune notification du système.
- **M11 — Case décochée (F446)** : la détection ne tourne pas du tout.
- **M12 — Test du micro (F442)** : pas d'alerte pendant le test.
- **M13 — Compte (F443)** : remis à zéro à chaque fermeture du micro.
- **M14 — Touche de parole prioritaire (F444, F445)** : elle rétablit le micro, donc efface le visuel et réarme, comme la touche de push-to-talk.

Ce qui ne quitte pas la machine :

- **E1 — Portée (F447)** : les quatre cas de micro fermé, casque coupé compris. L'activation vocale sous le seuil n'en fait pas partie : rien ne part non plus, mais l'ouverture par la voix garde son comportement actuel.
- **E2 — Coupure (F447)** : les trames encodées juste avant la coupure peuvent encore partir (les files d'envoi ont 64 places) ; c'est de la voix d'avant la coupure.
- **E4 — Son que le système n'a pas encore livré (F447)** : le rejet à la réouverture se fie à l'horodatage de capture du périphérique ; les faux périphériques des tests ne voient pas un périphérique réel lent (Bluetooth). À écouter à la séance d'essais.
- **E3 — Trafic restant** : micro fermé, la liaison audio reste ouverte et échange son trafic de contrôle, sans aucun son. Le serveur sait que je suis en vocal, pas que je parle.

## V1.10 — décisions prises en route

À valider par Bastien, sauf mention.

- **X1 — Prioritaires gardés à `view_refreshed` (T153)** : l'instantané ne dit pas qui est prioritaire (F440) ; le client garde donc ceux qu'il connaissait si je suis toujours dans le même canal, sauf ceux partis ou coupés par un admin. Le plan disait « vidé par les mêmes événements que `speaking` » : la baisse se serait arrêtée en pleine parole prioritaire. L'ensemble est vidé quand je quitte ou change de canal.
- **X2 — Annonce avant la liste des présents (T153)** : un `priority_speaker_changed` pour mon canal est accepté même si l'admin n'y est pas encore connu (invité déplacé dans un canal réservé, qui n'apprend les présents qu'au `view_refreshed` suivant).
- **X3 — Coupure annoncée (T156)** : le clic, le raccourci, l'icône de la zone de notification et le message d'admin reçu annoncent la coupure par un ticket hors de la boucle du client ; la porte reste fermée tant qu'un ticket vit. Conséquence : une bascule qui rouvre le micro le garde fermé jusqu'à son traitement par la boucle.
- **X4 — Fondu d'entrée de 10 ms (T156)** : le premier son d'après l'ouverture monte en fondu sur 10 ms, le temps que les filtres de l'annulation d'écho finissent de résonner avec le son d'avant. Rien de ce qui est capté après l'ouverture n'est jeté, mais l'attaque est adoucie. À écouter (essai T156.2).
- **X5 — Encodeur remis à zéro à l'ouverture (T156)** : une trame Opus porte aussi la fin de la précédente.
- **X6 — Purge du réducteur « Avancée » (T156)** : faite sur le fil du réducteur ; le bloc suivant attend 5 ms en médiane, 7,7 ms au plus (mesure du dev).
- **X7 — Coupure d'admin gardée pendant une reconnexion (T157)** : tant que le serveur ne m'a pas remis en vocal, la dernière coupure d'admin connue reste appliquée à la porte.
- **X8 — `Notice::Present(canal, utilisateur, message)` (T154)** : une annonce par présent, relevés au moment de l'événement, au lieu de `Notice::Present(canal)` ; le registre refuse en plus celui à qui le canal vient d'être caché.
- **X9 — Réponses de `set_priority_speaker` (T154)** : rendre la parole (`normal`) micro coupé répond `ok` ; hors vocal `invalid_state` ; membre `forbidden`. Un admin en vocal sans liaison audio établie peut commencer (F441 ne le refuse pas). Rejoindre le même canal met fin à la parole prioritaire.
- **X10 — Liaison perdue sans fermeture propre (T154)** : c'est l'expiration ICE qui la révèle, 15 à 20 s d'après le code (non mesuré) ; la parole prioritaire dure jusque-là.
- **X11 — Texte de l'alerte au-dessus du bouton (T158)** : « à côté » (M6) est rendu juste au-dessus du bouton micro, flottant, sans déplacer les boutons. À juger à l'écran.
- **X12 — Où l'alerte se voit (T158)** : dans la barre d'appel seulement. Le panneau du bas n'a ses boutons que hors vocal (F180), et la page des réglages n'a pas de barre d'appel : le son y est joué, pas le visuel. F445 disait « dans la barre d'appel comme dans le panneau du bas ».
- **X13 — Fins du visuel en plus de F445 (T158)** : aussi quand je me retrouve seul, que je lance le test du micro, que je change de canal ou que je décoche la case.
- **X14 — Place des cases (T158)** : dans les réglages avancés de l'onglet « Audio et micro », repliés par défaut (F146) ; « Aussi en push-to-talk » est grisée quand l'alerte est décochée.
- **X15 — Son (T158)** : trois notes mi, aigu, grave, aigu.
- **X16 — Ordre des annonces de l'atténuation (T155)** : un verrou Tokio dans `Context` (`attenuation::Announcements`), tenu de la relecture de la valeur à sa remise au registre ; `view_refreshed`, qui porte aussi la valeur, passe par le même tour. Préféré à un numéro de révision dans le registre. Les autres réglages du serveur (nom, débits, limites) n'ont pas cette protection (lu dans le code par le dev, non corrigé).
- **X17 — Requête d'atténuation (T155)** : droit `Action::ManageServer` ; une valeur inchangée répond `ok` sans diffusion ; clé absente du fichier : 70.
- **X18 — Coupure ou perte du droit pendant l'appui (T159)** : la parole prioritaire est interrompue jusqu'à un nouvel appui ; un appui fait pendant une coupure démarre la parole prioritaire quand elle est levée. Réappuyer pendant les 200 ms de maintien renvoie une demande (appuis numérotés).
- **X19 — Fin envoyée au serveur (T159)** : seulement au serveur qui a reçu le début, et seulement si j'y suis encore admin ; si la chaîne audio tombe en vocal, la fin est envoyée. Micro débranché touche tenue : le maintien expire à l'horloge.
- **X20 — Mégaphone (T161)** : tracé de l'icône Lucide (licence ISC), écrit de mémoire par le dev, sans téléchargement ; placé avant les icônes micro et casque, en couleur d'accent. À valider par Bastien, licence comprise.
- **X21 — Texte de la vue d'appel (T161)** : un prioritaire porte « Parle » sous son nom même silencieux ; « Partage son écran » passe devant.
- **X22 — Clics rapides sur − / + (T161)** : deux clics avant le retour du serveur demandent deux fois la même valeur, comme pour le débit d'un canal ; l'éviter obligerait le client à garder une valeur.
- **X23 — Remontée en 0,1 s de celui qui devient prioritaire (T160)** : un admin déjà baissé qui prend la touche remonte en 0,1 s et non en 0,5 s, pour que son premier mot ne soit pas perdu (F434 : jamais baissée) ; F436 ne donne 0,5 s que pour la fin de la parole prioritaire.
- **X24 — Durée fixe du fondu (T160)** : 0,1 s ou 0,5 s quel que soit l'écart, et non une pente fixe ; baisser l'atténuation en cours remonte en 0,5 s. Quand je prends la touche alors qu'un autre est prioritaire, les autres remontent chez moi en 0,5 s.
- **X25 — Changement de canal (T160)** : les niveaux ne suivent pas d'un canal au suivant, et les tampons des voix sont vidés (quelques dizaines de millisecondes de son de l'ancien canal).
- **Revue intégrée** : `code-review medium` se lance bien depuis un sous-agent (outil Skill), dans son worktree. Son rapport ne liste pas les fichiers lus ; les nouveaux fichiers sont dans le diff grâce à `git add -N .`.

## V1.10 — limites connues à la préparation

- L'ordre de baisser passe par le WebSocket, le son par UDP avec 20 à 60 ms de gigue : la baisse et la remontée peuvent être décalées de quelques dizaines de millisecondes par rapport à la voix.
- Une touche martelée peut retarder le relâchement vu par le serveur (requêtes au-delà de 10 par seconde retardées).
- Sans annulation d'écho et sur haut-parleurs, la voix des autres peut dépasser le seuil et déclencher l'alerte.
- La détection est un seuil de niveau, pas une reconnaissance de la parole : un bruit fort et long déclenche l'alerte.
- L'atténuation est appliquée par les clients : un client modifié peut ne pas baisser chez lui. Il ne peut rien imposer aux autres.
