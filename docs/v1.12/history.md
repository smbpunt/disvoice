# Disvoice V1.12 — Tâches terminées

Partie V1.12 de [HISTORY.md](../HISTORY.md).

## V1.12 — tâches terminées

### Étape 93

- [x] **T164** — Prototype : relais du serveur (dev senior).
  - **Fait le 24/12/2026** : points (a) à (d) mesurés, chiffres et choix dans [decisions.md](decisions.md). Voix et pistes tenues avec les replis de (a) ; débit montant (c) et remontée du spectateur lent (d) au-dessus des seuils proposés, acceptés. Branche `proto/v1.12-t164`.
- [x] **T165** — Prototype : système et affichage (dev senior).
  - **Fait le 24/12/2026** : points (a) à (d) mesurés sur Mac ; (e) à (h) sont des programmes prêts, à lancer à la main (T165.1 à T165.12). Branche `proto/v1.12-t165`.

### Étape 94

- [x] **T166** — Protocole 12 (dev senior, sensible).
  - **Fait le 24/12/2026** : version 12, types et messages de la section « Protocole 12 » du plan, `watch_share`, `unwatch_share`, `share_bitrate_changed` et `share_max_bitrate` retirés ; côté serveur, contrôle des rôles de l'offre (`voice/sdp/roles.rs`), règles des vues (`voice/views.rs`, `voice/video_requests.rs`), `video_limits` dans l'instantané ; clients et `PROTOCOL.md` à jour. Une seule vue servie jusqu'à T168, les autres requêtes répondent `invalid_state`.
  - **Exigences** : types et messages de F456, F460, F468, F470 à F473, F477, F487 (la partie de F469 vient avec T172) ; tests dans `types/tests_v12.rs`, `messages/tests_v12.rs`, `messages/tests_v12/limits.rs`, `server/tests/protocol_v12.rs`, partage de bout en bout inchangé (`screen_relay.rs`, `share_signaling.rs`).
  - **Revue** : `code-review medium`, sept remarques, quatre corrigées, dont une offre refusée qui fermait la session ouverte (défaut antérieur). Diff du serveur et du protocole relu par l'orchestrateur.
- [x] **T167** — Client : menu déroulant (dev senior, normale).
  - **Fait le 24/12/2026** : `app/{intent,model,view}/select.rs` et `views/select.rs`, au-dessus de `floating_menu` ; un seul menu ouvert, clavier pris puis rendu, Échap traité en premier. Encore utilisé nulle part : T176 retire les deux `expect(dead_code)`.
  - **Exigences** : F484 ; tests dans `app/model/tests/select.rs` et `views/select.rs`.
  - **Revue** : `code-review medium`, cinq remarques, quatre corrigées, une en partie (après la molette sans bouger la souris, Entrée choisit la valeur surlignée même hors de vue). Un renvoi : deux tests du workspace en échec (F156, F187).

### Étape 95

- [x] **T169** — Système : sources et vignettes (dev senior, normale).
  - **Fait le 24/12/2026** : sources Windows à clés stables, vignettes (`PrintWindow` sur un fil à part, 1 s au plus par fenêtre), fenêtres réduites, « Ghost » et de Disvoice retirées ; sélecteur de macOS ouvert sur un seul genre, rouvert pendant un partage, réponse tardive ignorée avant toute capture, fenêtre fermée signalée (`on_inactive`, macOS 15.2). Deux faux sélecteurs pour T176. PR brouillon #6, CI verte jobs Windows compris (run 51670702414).
  - **Exigences** : F448 (sélecteur), F449 (aucun appel qui demande « Enregistrement de l'écran » : `no_screen_recording.rs`, une liste de noms, pas une preuve), F451, F452 (système), F456 (deux sources ouvertes, avec les faux seulement).
  - **Revue** : `code-review medium`, huit remarques, toutes traitées.
- [x] **T168** — Serveur : vues, versions, contrôle des images (dev senior, sensible).
  - **(a), fait le 24/12/2026** : tâches vidéo dans leur propre runtime (un routeur, 2 à 4 tâches), datagrammes refusés gardés 250 ms au plus, cache de renvoi d'une seconde, trois partages par spectateur, versions pleine, légère et en pause, marque de vue, `update_share`, `video_versions_wanted`, une image clé au plus toutes les 2 s pour les pertes d'un spectateur.
  - **(b), fait le 25/12/2026** : lecteur de SPS unique (`protocol/src/h264.rs`), `voice/screen/inspect.rs` et `limits.rs`, vrais SPS dans les tests et le test de charge.
  - **Exigences** : F456, F461, F465, F466, F468 côté serveur (`screen_views.rs`, `screen_changes.rs`, `voice/screen/relay/tests/`) ; F474 pour les partages et la version légère (`screen_limits.rs`, `screen_hostile.rs`), chaque règle cassée exprès pour voir un test échouer.
  - **Revue** : `code-review medium` deux fois, quatorze remarques, onze corrigées, une en partie. Diff relu par l'orchestrateur contre F474.

### Étape 96

- [x] **T171** — Client : session et envoi du partage (dev senior, sensible).
  - **(a), fait le 25/12/2026** : pistes par rôle ouvertes par groupe, signaux par version, ordres hors de la file des images, `set_bitrate` et sonde relancée toutes les 500 ms, liste des vues renvoyée (une en vol, la dernière gagne). Rien n'est encodé ni envoyé sans spectateur.
  - **(b), fait le 25/12/2026** : distributeur `media/sender/hub.rs` (horloge commune, dernière image, numéro de source, tout sous un seul verrou), un fil par version, réduction par le processeur, partage du débit, `replace_source`, aperçu, trait `CameraSource` et fausse caméra, reprise du partage après une coupure de la liaison vidéo, `RealTime` à faux sous macOS. Pas encore branché à l'interface (T176, T178) ni à la webcam (T186).
  - **Exigences** : F456, F459 (image), F468 (client), F476 (reprise du partage), F486 pour le partage (`media/sender/tests/`, `media/tests/replace.rs`, `media/tests/wanted.rs`, `app/runtime/tests/share_live.rs`). Les phrases de F486 sur la caméra sont pour T176 et T186.
  - **Revue** : `code-review medium` deux fois, dix-sept remarques, quatorze corrigées. Diff relu par l'orchestrateur contre F486.
  - **Un renvoi** : la file de son d'un partage arrêté avant que son fil l'ait prise n'était pas fermée ; corrigé avec son test.
  - **Au passage** : `changed_certificate_raises_the_alert_then_trust_reconnects` n'est plus instable (le test n'attendait pas la reconnexion ; 56 passages sur 56 sous charge).
- [x] **T170** — Serveur : webcams et spectateurs (dev senior, sensible).
  - **Fait le 25/12/2026** : `voice/webcams.rs`, `voice/watchers.rs`, `rights/video.rs`, une seule fonction d'arrêt à chaque départ (`stop_videos_of`), `share_requests.rs` fondu dans `video_requests.rs`. Droit de webcam « tout le monde » partout jusqu'à T172 (`ServerOptions::webcam_right`, à retirer).
  - **Exigences** : F457, F470, F477 (`webcam_signaling.rs`, `webcam_relay.rs`), F460 (`share_watchers.rs`), F474 pour les webcams (`webcam_limits.rs`), F476 côté serveur (`webcam_departures.rs`). Dix-huit pannes volontaires, chacune vue par un test.
  - **Revue** : `code-review medium`, cinq remarques, toutes corrigées. Une vidéo permise pouvait être arrêtée quand un droit s'élargissait au même moment : corrigé, sans test dédié (course non reproductible). Diff relu par l'orchestrateur contre F474, F476 et F460.

### Étape 97

- [x] **T173** — Client : réception de plusieurs vidéos (dev senior, sensible).
  - **Fait le 25/12/2026** : jusqu'à 19 vues (`ViewList::show(&[WantedVideo])`, à appeler par T175), numéro de vue contrôlé sur chaque image et chaque son, un fil de décodage par vidéo ouvert hors de la boucle, quatre tampons d'affichage réutilisés sous macOS (`media/display.rs`, `share/macos/surface.rs`), trois voies de son fixes (`audio/shares.rs`), `AppHandle::videos()`. L'interface ne montre encore qu'un partage.
  - **Exigences** : F461, F463 (son), F465, F466, F468 (réception) : `media/tests/{several,watching,webcams}.rs`, `voice/screen_transport/reception/tests.rs`, `audio/shares/tests.rs`, `audio/worker/tests/load.rs`. Trois partages et quatre webcams ensemble sur un vrai serveur, dix passages sur dix.
  - **Revue** : `code-review medium`, huit remarques, six corrigées. Diff relu par l'orchestrateur.
  - **Un renvoi** : allocateur compteur en `unsafe` retiré (hors des endroits permis par `CLAUDE.md`), remplacé par un contrôle des tampons des callbacks.
- [x] **T172** — Serveur : limites et configuration (dev senior, sensible).
  - **Fait le 25/12/2026** : migration `0024`, `webcam` par canal et `set_channel_webcam`, `set_video_limits` et `video_limits_changed`, six clés à la racine du fichier, relais et annonce dans le même tour (`announcements.rs`, `video_limits.rs`, `welcome` compris). Premier démarrage : `empty_like` supprimé, le plan part de l'état réel de la base neuve.
  - **Exigences** : F469, F470, F472 à F475 : `video_settings.rs`, `video_settings_file.rs`, `first_start.rs`, `config/engine_tests/video.rs`, `provisioning/tests/seeding.rs`, `webcam_limits.rs`, `screen_limits.rs`, et côté bot et MCP `admin_tools_videos.rs`. Huit pannes volontaires, chacune vue par un test.
  - **Revue** : `code-review medium`, quatre remarques, trois corrigées. Diff relu par l'orchestrateur.
  - **Au passage** : `shutdown` rendait la main avant la fermeture de la base ; corrigé avec son test, c'était la cause d'un test instable de la V1.10. Les requêtes sur les canaux lisent le rôle au registre : une rétrogradation toute récente compte déjà.

### Étape 98

- [x] **T186** — Client : envoi de la webcam et limites (dev senior, sensible).
  - **Fait le 25/12/2026** : une ouverture à la fois par caméra (`media/sender/camera.rs`), images triées par leur instant de capture (`media/camera.rs`, `CameraSink::push(image, instant)`), `WebcamSender` sur le même distributeur que le partage, une seule règle de réduction (`sender/reduce.rs`), réglages suivis sur `video_limits_changed` sans rouvrir la caméra, webcam et partage repris ensemble après une coupure de la liaison vidéo. État des webcams, des spectateurs et des limites dans `ServerState`.
  - **Pour T174** : `CameraSystem` et `CameraSource`, puis `ShareBackend.cameras`. **Pour T176** : `Intent::Webcam(Choose, Dismiss, Share, Stop)` ; le lanceur envoie `Dismiss` à sa fermeture, au changement d'onglet et au choix d'une autre source.
  - **Exigences** : F486 (caméra) phrase par phrase dans `app/runtime/tests/webcam/`, `media/sender/tests/webcam.rs` et `app/model/tests/webcam*.rs` ; F456, F457, F471, F472, F473, F476.
  - **Revue** : `code-review medium`, quatre remarques, deux corrigées. Diff relu par l'orchestrateur contre F486.
- [x] **T184** — Serveur : spectateur trop lent (dev senior, sensible).
  - **Fait le 25/12/2026** : `voice/screen/fit.rs` décide seul de ce qui baisse, pour le spectateur lent uniquement ; mesures à côté (`estimate.rs`, `weight.rs`, `downlink.rs`), application par `relay/adapt.rs`. Envoi des images étalé, sons aussitôt. `video_views_served` porte la liste des vues baissées ; un partageur n'envoie que les versions servies.
  - **Pour T175** : `ServerState::lowered_view(slot, mark)` donne la version servie, pour la marque « Connexion lente ».
  - **Exigences** : F487 : `fit/tests.rs`, `relay/tests/adapt.rs`, `tests/screen_slow.rs` (vrai serveur : les autres ne perdent ni image ni son, les voix ne bougent pas), `state/tests/lowered_views.rs`. Quinze pannes volontaires, chacune vue par un test.
  - **Revue** : `code-review medium`, sept remarques, toutes corrigées. Diff relu par l'orchestrateur.

### Étape 99

- [x] **T175** — Client : mosaïque (dev senior, sensible).
  - **Fait le 25/12/2026**, en deux livraisons. `app/video_plan.rs` : seule règle du client pour la version et le son de chaque vidéo, plein écran et fenêtres réduites déjà compris. `app/model/watched.rs` : liste des vidéos regardées. `app/model/mosaic.rs` : disposition en fonction pure ; `views/mosaic.rs` la dessine, `views/viewer.rs` est la seule couche qui peint les vidéos. « Tout regarder », un en grand, son et volume par partage, « Connexion lente ».
  - **Pour T176** : `VideoPlaces::marker(video)` pour l'aperçu du lanceur ; la feature `measure` du client ne compile plus depuis T186 (`cameras` manque dans `runtime/measure.rs`), à réparer. **Pour T177** : remplir `VideoFollow.main_window` et `Candidate.window` avec `WindowSeen`. **Pour T178** : `MosaicShape.mine`. **Pour T179** : une webcam en grand sans aucun partage doit garder un clic de retour ; dire quoi afficher quand une webcam ne se décode pas.
  - **Exigences** : F461 à F463, F467, F468, F487 (affichage), règle de F465 et F466 : `video_plan/tests.rs`, `model/mosaic/tests.rs`, `model/tests/{mosaic,videos,videos_shown}.rs`, `runtime/tests/share_plan.rs` (vrai serveur). Vingt-deux pannes volontaires, toutes vues par un test à la fin.
  - **À l'écran** : 1, 2 et 3 partages vus avec des images de synthèse ; aucun vrai partage essayé.
  - **Revue** : `code-review medium` deux fois, treize remarques, neuf corrigées. Diff relu par l'orchestrateur.
- [x] **T174** — Système : caméras (dev senior, sensible).
  - **Fait le 25/12/2026**, en deux livraisons (PR brouillon n° 7 pour la CI Windows). `platform/src/camera/` : règles pures communes (`format.rs`, `instant.rs`, `matrix.rs`), AVFoundation sous macOS, Media Foundation chargé à l'exécution sous Windows, un fil par caméra. Liste et changements suivis sans rien ouvrir ; autorisation demandée à la première ouverture seulement ; `Info.plist` : texte de la caméra et gestes coupés, contrôlés par `bundle-macos.sh`.
  - **Pour T176** : `CameraList::{cameras, follow}`, `CameraPermission::{access, open_settings}`, `CameraError::{Denied, Busy, Gone}`. Sous Windows, `access()` dit toujours « accordé » : le bouton des réglages dépend de l'erreur d'ouverture. `WebcamEvent::PreviewOpened` porte encore un texte : y faire passer `CameraError`.
  - **Exigences** : F449, F453, F471, F486 (relâche et date de capture), F488 : tests de `platform/src/camera/` (dont une fausse caméra lue par le vrai Media Foundation en CI), `platform/tests/camera_rules.rs`, `client-core/src/media/fake/camera/tests.rs`.
  - **Trouvé par la CI Windows** : plantage intermittent, attribué d'abord à la fermeture d'une caméra ; vraie cause ci-dessous ; couleurs des formats RGB mesurées.
  - **Aucune vraie caméra ouverte**, ni sous macOS ni sous Windows : tout est dans les essais.
  - **Revue** : `code-review medium` deux fois, remarques corrigées sauf une (demande d'accès en français seulement, comme celle du micro). Diff relu par l'orchestrateur contre F486.

### Étape 100

- [x] **T176** — Client : lanceur de partage (dev senior, sensible).
  - **Fait le 25/12/2026** : `app/model/launcher{,_actions,_events}.rs`, `app/runtime/launcher.rs`, `app/view/launcher.rs`, `views/launcher.rs`. Trois onglets, aperçu peint par la couche vidéo (caméra en miroir, par une copie pour l'écran seulement : `media/mirror.rs`), réglages gardés (`app/video_prefs.rs`), menu « Gérer ». `share_picker.rs` supprimé, feature `measure` réparée.
  - **Pour T178** : lever `TabBlock::AlreadySharing` pour « Changer », ajouter la ligne dans `view/share.rs::menu` ; `ScreenShare::replace_source` n'est pas encore appelé par l'interface ; changer de caméra ou de définition marche déjà. **Pour T179** : `media::mirrored`.
  - **Exigences** : F448 à F455, F458 (sauf « Changer »), F467, F469, F480 (aperçu) : `app/model/tests/launcher*.rs`. F486, phrase par phrase : `app/runtime/tests/webcam/{mod,ends,launcher}.rs`, vrai serveur, relevé de toutes les images encodées et de tous les messages, avec témoin.
  - **À l'écran** : onglets, aperçu, réglages, menu et taille minimale vus avec de fausses données ; ni vraie caméra, ni vrai sélecteur, ni Windows.
  - **Revue** : `code-review medium`, huit remarques, toutes corrigées. Diff relu par l'orchestrateur contre F486.
- [x] **T177** — Client : fenêtres et plein écran (dev senior, normale).
  - **Fait le 25/12/2026** : la règle « cachée par un plein écran » est une fonction pure (`client-core/src/desktop/window.rs`) ; l'état de chaque fenêtre est lu par `platform/src/window/`, suivi par `app/window_follow.rs`, ouvert et relu par `client/src/views/open_windows.rs`. `video_plan.rs` ne change pas de règle : `WindowSeen` a seulement déménagé.
  - **Exigences** : F464 à F467, tableau du § 3 en entier : `app/model/tests/windows.rs`, `desktop/window.rs`, `app/viewer_window/tests.rs`. Aucune lecture ne demande « Enregistrement de l'écran » (`nothing_here_asks_for_the_screen_recording_permission`). Quinze mutations, toutes attrapées ; la garde « écran verrouillé » n'a pas de test.
  - **À l'écran** : macOS à un seul écran, fausses vidéos : couvert, retour, réduit, masqué, sortie par le bouton du système. Rien vu sous Windows, ni avec deux écrans.
  - **Limites sous Windows** : une fenêtre à cheval sur deux écrans est jugée sur son écran principal ; une autre application posée sur le plein écran laisse Disvoice coupé.
  - **Revue** : `code-review medium`, six remarques, toutes traitées. PR brouillon n° 8, CI verte, le job Windows après relance (plantage intermittent, corrigé à part).
  - **Plantage `0xc0000005` des tests Windows, corrigé le 25/12/2026** : la bibliothèque `windows` garde l'adresse des classes WinRT déjà utilisées, et COM déchargeait `GraphicsCapture.dll` à la fin d'un codec. `platform/src/com.rs` garde COM ouvert jusqu'à la fin du processus. Preuve en CI : 43 à 98 plantages sur 100 sans le correctif (disque froid ou processeur chargé, run 51754991729), 0 sur 400 avec (run 51765113045). Test : `platform/tests/com_kept.rs`. Le vrai client n'était sans doute pas touché, son interface gardant COM ouvert. PR brouillon n° 9.
  - **Test sensible à la charge** : `arrival_and_departure_cues_are_played_locally_in_full`, un échec pendant le passage complet de T187, deux compilations en parallèle ; vingt-cinq réussites sur vingt-cinq seul.
  - **Test fragile sous Windows** : `a_frozen_window_does_not_prevent_the_others_from_being_drawn`, un échec sur 600 passages, processeur saturé, cause non établie.

### Étape 101

- [x] **T178** — Client : pendant le partage (dev senior, normale).
  - **Fait le 25/12/2026** : `app/model/share_change.rs`, `app/runtime/own_images.rs`, `app/view/own_share.rs`. « Changer » rouvre le lanceur aux réglages en cours ; la nouvelle source ne remplace l'ancienne qu'à « Partager », par `ScreenShare::replace_source`. Mon partage dans l'appel, spectateurs sur l'en-tête et dans la liste des canaux. Webcam arrêtée par son plafond : dit dans la barre d'appel.
  - **Exigences** : F456, F458 à F460 : `app/model/tests/{share_change,launcher_menu,own_share}.rs`. F486 pour un changement : `nothing_of_a_new_source_leaves_before_share` (vrai serveur, `app/runtime/tests/webcam/change.rs`).
  - **Test remplacé** : `only_the_webcam_is_added_next_to_a_share`, devenu `a_share_is_only_changed_once_it_is_announced` (F458 change la règle).
  - **Limites** : rien vu à l'écran ; si un admin baisse les limites pendant le partage, mon aperçu reste à la taille capturée. Sans test : la fin de l'ancienne source après un changement refusé, un changement pendant une coupure de session.
  - **Pour T179** : spectateurs dans les fenêtres à part et en plein écran (`ViewerView.watchers` est prêt) ; lire l'état des fenêtres aussi quand seule ma vidéo est affichée.
  - **Revue** : `code-review medium`, sept remarques, toutes corrigées.
- [x] **T179** — Client : webcams dans l'appel (dev senior, normale, deux livraisons).
  - **Fait le 25/12/2026** : (a) webcams reçues dès l'entrée, masquage, rectangles à la place des photos, rangée du haut, miroir, échecs dits à leur place (`model/{webcams_seen,gallery}.rs`, `view/webcam_seats.rs`, `views/webcam.rs`) ; (b) mise en grand, fenêtre et plein écran, bulle (`model/bubble.rs`), son, extinction par un admin, spectateurs de F460 dans les fenêtres.
  - **Exigences** : F477 à F483 : `app/model/tests/{webcams,webcam_failures,webcam_large,bubbles,webcam_admin}.rs`, `model/bubble/tests.rs`, `runtime/own_images/tests.rs` ; vrai serveur : `runtime/tests/webcam/{call,admin}.rs`. Vingt-sept mutations, toutes attrapées après renforcement d'un test.
  - **À l'écran** : rien vu. Les vues ne sont vérifiées que sur le texte du code, glisser la bulle compris.
  - **Tests adaptés** : une webcam en grand le reste quand le dernier partage s'arrête (F479).
  - **Limites** : une webcam sortie de la vue par le défilement reste reçue ; un flux jamais décodable et sans erreur reste sur « En attente de l'image… » ; bulle toujours en 16:9 ; ses boutons ne s'atteignent pas au clavier dans une fenêtre à part ou en plein écran.
  - **Test sensible à la charge** : `screen_slow::a_slow_viewer_goes_light_alone_then_comes_back`, un échec pendant un passage complet, huit réussites sur huit seul.
  - **Revue** : `code-review medium`, six puis cinq remarques, toutes corrigées.

### Étape 102

- [x] **T180** — Client : réglages d'admin (dev senior, normale).
  - **Fait le 25/12/2026** : menu « Webcams » par canal vocal (onglet « Canaux ») ; six menus « Partages d'écran » et « Webcams » (onglet « Serveur »). `app/model/video_admin.rs`, `app/view/video_admin.rs`, `views/admin_video.rs`. Un choix ne change qu'une limite ; une valeur du fichier absente du menu est affichée et gardée.
  - **Exigences** : F469, F470, F472, F473, F475 : `app/model/tests/video_admin.rs` ; menu et fichier dans les deux sens, vrai serveur : `app/runtime/tests/video_admin.rs`. Sept mutations de l'envoi, toutes attrapées ; ni le droit par canal ni l'affichage n'ont été mutés.
  - **Au passage** : un refus d'administration ne s'affiche plus dans le menu d'un autre serveur.
  - **Revue** : `code-review medium`, six remarques, cinq corrigées ; la sixième vise T179 (plein écran d'une petite webcam, noir jusqu'à la première image), donnée à T187.
- [x] **T187** — Client : pas de veille pendant un partage regardé (dev senior, normale).
  - **Fait le 25/12/2026** : la règle (`share_in_sight`, `app/video_plan.rs`) lit seulement la réponse de `plan`. Trait `ScreenAwake` (`client-core/src/desktop/awake.rs`), versions dans `crates/platform/src/awake/` : `IOPMAssertionCreateWithName` sous macOS, `PowerCreateRequest` sous Windows (`SetThreadExecutionState` est lié à un fil). Moteur : `app/runtime/awake.rs`. Aucune dépendance nouvelle.
  - **Exigences** : F489 : `only_a_share_on_screen_keeps_it_on` (règle), `app/runtime/tests/` avec un faux système (une seule demande, puis sa fin dans chaque cas), et le vrai système : `the_system_lists_the_request_until_it_is_given_back` (macOS), `the_request_is_accepted_once_then_cleared` (Windows).
  - **Correctif de T179** : une petite webcam mise en plein écran montre le texte d'attente jusqu'à sa première image.
  - **Limites** : la mise en veille elle-même n'a été essayée sur aucun système ; une demande refusée par le système n'est pas refaite tant que le partage reste visible.
  - **Revue** : `code-review medium`, quatre remarques : une corrigée, deux écartées, une sur T180 (reprendre l'ancienne valeur d'une limite avant la réponse du serveur est sans effet : limite connue). PR brouillon n° 10, CI verte partout.

### Étape 103

- [x] **T181** — Client : menus déroulants ailleurs (dev junior, simple).
  - **Fait le 25/12/2026** : sept menus par canal (`app/view/admin_channel.rs`) et celui de l'atténuation ; intentions `SetChannelBitrate`, `SetAttenuation`, `MoveToCategory`. Définition et rythme du partage : déjà des menus depuis T176. `step_chip` ne sert plus qu'aux flèches.
  - **Exigences** : F485 : `app/model/tests/{channel_menus,priority_settings}.rs`, la demande exacte de chaque réglage.
  - **Tests retirés** : ceux des fonctions de défilement supprimées ; leurs vérifications utiles sont reprises dans `channel_menus.rs`.
  - **Revue** : agent Opus, `code-review medium`, quatre retouches mineures faites par le dev ; un renvoi.
- [x] **T182** — Outils, charge et documentation (dev senior, normale).
  - **Fait le 25/12/2026** : `disvoice-cli loadtest` joue des webcams et plusieurs vues à la fois (`--webcams`, `--shares`, `--watchers`, `--light`, `--change-every`, `--slow-watchers`…) et mesure le processeur du serveur ; banc de décodage `platform/tests/decode_load.rs`, lancé à la main ; `docs/MCP.md` et README (consommation, accès à la caméra, test de charge). `admin_tools/spec.rs` était déjà complet (T172).
  - **Mesures** : X53 et X54. Consommation de la spec corrigée.
  - **Exigences** : F475 (outils) : `configuration_tools_describe_the_videos`, `the_tools_read_plan_and_apply_the_keys_of_the_videos` ; outil : `webcams_and_shares_are_all_watched_by_everyone`, `a_slow_connection_disturbs_nobody`, `more_webcams_than_the_server_takes_are_refused_at_once`.
  - **Non mesuré, donné à T183** : première image d'une source immobile sous 1 s, mémoire du client sur 10 minutes de mosaïque.
  - **Limite trouvée** : avec 71 personnes (partage) ou 99 (voix seule) dans un même canal, la mise en place du test échoue, toutes n'entendent pas tous les locuteurs après 30 s ; 50 par canal, la cible, passe. Cause non cherchée.
  - **Revue** : `code-review medium`, dix remarques, huit corrigées, deux écartées ; mesures faites après.

### Étape 104

- [x] **T183** — Recette V1.12 et version `0.12.0-beta.1` (dev senior).
  - **Fait le 25/12/2026** : [acceptance.md](acceptance.md), chaque exigence F448 à F489 rapprochée de tests lus, F474 et F486 phrase par phrase ; choix X1 à X54 et limites résumés pour Bastien ; 144 essais à la main rangés par séance ([manual-tests.md](manual-tests.md), [MANUAL-TESTS.md](../MANUAL-TESTS.md) section 11 septies) ; README et SPEC relus.
  - **Mesures** : première image d'une fenêtre immobile et reprise après une pause, mémoire sur 10 minutes de mosaïque (`media/tests/mosaic.rs`, bancs lancés à la main), image Docker de 24,5 Mo, base neuve à la migration 24.
  - **Mémoire** : le premier banc a échoué (hausse de 80 Mo au début). La mémoire réellement utilisée ne monte pas, avec ou sans fermeture de vidéos ; le banc compare maintenant la fin à la moitié du parcours. Détail dans la recette.
  - **Exigences** : aucune non tenue, sauf une phrase de F474 tenue en partie (X7).
  - **Tests** : 4 981 réussis, 0 échec, 4 bancs ignorés. Revue de code : cinq remarques, toutes traitées.

## État gardé dans le plan jusqu'au 29/12/2026

Textes d'origine, sortis de [PLAN.md](../PLAN.md). Ils datent du moment où ils ont été écrits.

**La V1.12 « Partage et webcam » est codée et recettée sur papier** : T164 à T184, T186 et T187 faites les 24 et 25/12/2026 (étapes 93 à 104), exigences F448 à F489, protocole 12, migration 0024. Version `0.12.0-beta.1`. Recette, choix X1 à X54 et limites : [v1.12/acceptance.md](../v1.12/acceptance.md) ; tâches : [v1.12/history.md](../v1.12/history.md). **Dernier passage complet** : 4 981 réussis, 0 échec, 4 bancs ignorés. CI verte sur `c41a53bf` (run 51788096089), avant le commit de version. Aucune vraie caméra ni aucun partage réel essayé : 144 essais dans [v1.12/manual-tests.md](../v1.12/manual-tests.md). À regarder d'abord : la phrase de F474 tenue en partie (X7), la mémoire du client dans les premières minutes (T183.1), et la limite au-delà de 50 personnes par canal (T182).

**Corrigé par T228, relevé par Bastien sous Windows le 26/12/2026** (V1.12, `0.13.0-beta.2` ; corrections dans la `0.14.0-beta.1`, essais T228.1 à T228.9) : partage qui continue quand la fenêtre partagée est fermée, liste des applications absente de « Changer de source ou de qualité », message d'erreur au changement de canal pendant un partage. Détail : [v1.12/manual-tests.md](../v1.12/manual-tests.md). **À recadrer avec lui** (V1.13) : des thèmes plus gaming, plus proches des maquettes, un fond animé qui se voit (aucun mouvement vu sous Windows), et le halo de parole dans tous les thèmes. Détail : [v1.13/manual-tests.md](../v1.13/manual-tests.md).
