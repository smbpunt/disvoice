# Disvoice V1.2 — Tâches terminées

Partie V1.2 de [HISTORY.md](../HISTORY.md).

## V1.2 — tâches terminées

### Étape 13 — Prototypes d'affichage et de relais (2 agents)

- [x] **T19** — Prototype de relais vidéo avec str0m 0.26. Risque principal de F117, F120 et F125.
  - **Fichiers** : `crates/server/examples/screen_relay.rs`, `crates/client-cli/examples/screen_load.rs`, jetables.
  - **Contenu** : deux `Rtc` par client sur le même port UDP ; un seul type de charge H.264 et son RTX dans l'offre ; pistes de réception proposées par le client, source changée par le serveur sans renégocier ; demande d'image clé à l'arrivée d'un spectateur ; charges vidéo synthétiques au débit voulu.
  - **Sortie** : mesures de T19, tailles de SDP, mode retenu (par trames ou RTP), taille du tampon de renvoi, et les points « à confirmer » de `docs/PROTOCOL.md` tranchés.
  - **Refusé si** : la charge audio des 50 clients ne tourne pas en même temps que la vidéo ; la mémoire du serveur n'est pas mesurée.
  - **Dépend de** : rien. Fichiers disjoints de T18.

### Étape 14 — Prototypes macOS et DeepFilterNet (2 agents)

- [x] **T22** — Prototype DeepFilterNet.
  - **Fichiers** : `crates/client-core/examples/deepfilter_bench.rs`, feature `deepfilter`, tâche de compilation Windows dans la CI ; jetables.
  - **Contenu** : libDF en dépendance git épinglée sur un commit, modèle DeepFilterNet 3 embarqué, traitement par blocs de 480 échantillons hors du rappel audio.
  - **Sortie** : mesures de T22 sur macOS et sur la machine Windows de Bastien, et la décision : « Avancée » livrée ou non.
  - **Refusé si** : la compilation MSVC n'est pas prouvée par la CI ; l'essai de 5 min de silence manque.
  - **Dépend de** : rien. Fichiers disjoints de T20.

### Étape 16 — Protocole et audio (2 agents)

- [x] **T23** — Protocole version 3 et serveur : mentions, modération vocale, droit de partager, annonce des partages. F108–F112, F114–F116, F118, F119, et la partie sans média de F117, F120 et F124.
  - **Protocole** (`crates/protocol`, `docs/PROTOCOL.md`) : `PROTOCOL_VERSION = 3` ; types `MediaSession`, `SharePolicy`, `ShareSource`, `ShareAudio`, `ServerMute`, `ShareStopReason`, `VideoBitrate`, `MentionSet`, `ShareInfo` ; champs ajoutés à `ChannelKind`, `VoiceState`, `ChatMessage`, `UnreadCount`, `ServerSnapshot` ; requêtes `server_mute`, `move_voice`, `remove_from_voice`, `set_channel_share`, `start_share`, `stop_share`, `watch_share`, `unwatch_share` ; messages `server_mute_changed`, `voice_moved`, `share_started`, `share_stopped`, `share_bitrate_changed` ; champ `session` de la signalisation ; erreur `share_limit_reached`.
  - **Migration** `0004_voice_and_mentions.sql` : `channels.share` (défaut `everyone`), `voice_mutes(public_key, muted_at)`, `message_mentions(message_id, user_id)` avec son index, `messages.mentions_everyone`, `settings.share_max_bitrate_kbps`.
  - **Droits** (`rights.rs`) : `Action::ModerateVoice`, `Action::Share` (avec le droit du canal), `Action::StopShare`, `Action::MentionEveryone` ; `Viewer` gagne l'invitation dans un canal réservé (voit le canal et son vocal, pas son chat).
  - **Mentions** : nouveau `chat/mentions.rs` (fonction pure : texte, pseudos connus, rôle de l'auteur, lecteurs possibles → `MentionSet`), `chat/rules.rs`, `chat/store.rs`, `chat/mod.rs`, `storage/sqlite/chat.rs` et `storage/memory/chat.rs` (mentions stockées, compteur de mentions non lues).
  - **Vocal** : `voice/presence.rs` (coupure, déplacement, sortie), `voice/peer.rs` (trames d'un coupé jetées avant le relais), `voice/requests.rs`, nouveau `voice/shares.rs` (pur : 3 au plus par canal, un par utilisateur, qui regarde quoi, arrêts de F124), `moderation/` (coupure conservée par clé).
  - **Autres** : `hub/` (portée des nouvelles diffusions, invité), `net/dispatch.rs`, `net/session.rs` (signal au miroir pour `set_channel_share`), `server_info.rs`, `config/` (`share` d'un canal vocal, `share_max_bitrate_kbps`, leurs `Change` et leur texte de plan), `provisioning/`, `crates/server/config/disvoice.toml`.
  - **Client (mécanique)** : `client-core/src/state/`, `requests/` (nouveaux `requests/share.rs`, ajouts à `requests/voice.rs` et `requests/admin.rs`), `servers/`, `app/describe.rs`, `app/modal.rs` ; `client-cli` (commandes de modération vocale et de partage annoncé, sans média).
  - **Tests purs** : résolution des mentions (pseudo avec espaces, casse, plus long pseudo, `@tous` d'un membre, lecteur exclu, auteur exclu) ; table des droits ; règles des partages ; invité d'un canal réservé.
  - **Tests d'intégration** : `mentions.rs` (mention reçue, compteur à la connexion d'un absent, recalcul à la modification, canal réservé), `voice_moderation.rs` (un coupé n'est plus entendu, y compris après reconnexion et redémarrage du serveur ; déplacement vers un canal réservé puis départ ; sortie ; membre refusé), `share_signaling.rs` (4ᵉ partage refusé, droit du canal, arrêt par un admin, arrêt au départ du vocal et au changement de droit), migration 0004 sur une base V1.1 peuplée, `roles.rs` étendu, `config_requests.rs` et `mirror.rs` (champ `share`).
  - **Refusé si** : la coupure du micro repose sur le client ; un membre invité reçoit un message du chat du canal réservé ; une mention atteint quelqu'un qui ne peut pas lire le message ; le fichier miroir perd le champ `share` à la réécriture.
  - **Dépend de** : T19 (forme de la signalisation confirmée).
- [x] **T24** — Push-to-talk et réduction de bruit au choix, dans la chaîne audio. F99, F100 et F102 (modèle), F126–F128.
  - **client-core** : nouveau `audio/input.rs` (trait `InputListener`, types `InputBinding` et `InputEvent`, faux de test) ; `audio/settings.rs` (`Activation` : `Voice` ou `PushToTalk`, `NoiseReduction` : `Off`, `Standard`, `Advanced`) ; nouveau `audio/gate.rs` (pur : porte du micro selon le mode, l'appui et le maintien de 200 ms) ; `audio/denoise.rs` devient `audio/denoise/mod.rs` (trait `Denoiser`), `rnnoise.rs`, `deepfilter.rs` (feature `deepfilter`) ; nouveau `audio/mic_test.rs` (enregistrement borné à 20 s, relecture) ; `audio/worker.rs`, `audio/engine.rs` ; `app/audio_prefs.rs` (reprise de l'ancien réglage), `app/model/settings.rs`, `app/intent.rs`, `app/panels/settings.rs`.
  - **client** : `views/settings.rs` (mode d'activation, saisie de la touche, trois niveaux, zone « Tester mon micro »).
  - **Conception** : l'état de la touche arrive au thread de traitement par un atomique, sans verrou. DeepFilterNet tourne dans ce thread, jamais dans le rappel cpal, à la place de RNNoise : après l'annulation d'écho, avant la détection de voix.
  - **Tests** : table de la porte (mode, appui, relâchement, maintien, micro coupé) ; aucune trame sortante sans appui en push-to-talk ; reprise des anciens réglages ; chaque réducteur baisse un bruit généré de plus de 10 dB ; `Advanced` retombe sur `Standard` sans la feature, et le crate compile sans elle ; test du micro borné à 20 s, arrêté plus tôt, rejoué avec le traitement choisi, sans trame envoyée ; moteur complet contre un vrai serveur avec le faux `InputListener`.
  - **Refusé si** : le maintien ou la priorité du micro coupé vivent dans la vue ; une allocation de DeepFilterNet atteint le rappel audio ; `deepfilter` est requise par le MCP ou le bot.
  - **Dépend de** : T22 (livrer ou non « Avancée »). Ne touche ni au protocole ni au serveur ; fichiers disjoints de T23.

### Étape 17 — Relais d'écran, touche et lien (2 agents)

- [x] **T25** — Relais d'écran dans le serveur. F117, F120, F124 et F125 côté serveur.
  - **Serveur** : nouveau `voice/screen/` : `mod.rs` (tâche dédiée), `peer.rs` (session `screen` d'un participant), `relay.rs` (partageur vers spectateurs), `keyframe.rs` (pur : au plus une demande par 500 ms et par partage), `budget.rs` (pur : débit plafonné) ; `voice/demux.rs` (clé utilisateur et session) ; `voice/mod.rs` (routage UDP) ; `voice/sdp.rs` (contenu accepté par session) ; `voice/requests.rs` ; `throttle.rs`.
  - **client-cli** : `synthetic.rs` et nouveau `screen.rs` (partageur et spectateur synthétiques), `loadtest/` (option `--screen`).
  - **Tests** : limiteur d'images clés ; budget de débit ; intégration `screen_relay.rs` : rien n'est reçu sans `watch_share`, image clé demandée à l'arrivée d'un spectateur, changement de partage sans renégociation, débit au-dessus du plafond ignoré, offre vidéo dans la session vocale refusée, session fermée au départ du vocal ; test de charge de T19 refait sur le vrai serveur.
  - **Refusé si** : la vidéo passe par la tâche du relais vocal ; un second port UDP est ouvert ; le p95 du relais audio dépasse 5 ms sous la charge de T19 ; l'image Docker du serveur gagne une dépendance.
  - **Dépend de** : T19, T23.
- [x] **T26** — Touche globale et lien d'invitation. F101, F103, F104–F107, et F129 pour ces deux fonctions.
  - **Nouveau crate** `crates/platform` : `lib.rs`, `input/{macos,windows,unavailable}.rs` (`InputListener` réel, état de l'autorisation), `url/{macos,windows,unavailable}.rs` (inscription du schéma, instance unique, URL reçue).
  - **client-core** : nouveau `invite.rs` (pur : fabrication et analyse du lien, bornée à 512 caractères), `app/form.rs` (lien collé dans l'ajout de serveur), `app/model/servers.rs` (fenêtre de confirmation, serveur déjà connu, empreinte épinglée), `known_servers.rs`.
  - **client** : `main.rs` (assemblage, `on_open_urls`, argument de lancement), `macos/Info.plist` (`CFBundleURLTypes`), `views/channels.rs` (« Copier le lien d'invitation »), `views/modals.rs`, `scripts/bundle-macos.sh`.
  - **Tests** : lien valide, tronqué, trop long, empreinte fausse, schéma étranger ; lien d'un serveur connu avec la même empreinte puis une autre ; rien n'est ajouté sans validation ; contre un vrai serveur : ajout par lien sans alerte de première connexion, et alerte si le certificat ne correspond pas ; `unavailable` rend « indisponible » sans paniquer.
  - **Refusé si** : un lien provoque une connexion avant validation ; une empreinte connue est remplacée ; la touche est avalée ; l'analyse du lien vit dans `crates/platform` ou dans `crates/client`.
  - **Dépend de** : T20, T21, T24 (trait `InputListener`). Fichiers disjoints de T25.

### Étape 18 — Chaîne de partage et interface du chat (2 agents)

- [x] **T27** — Chaîne de partage dans `client-core`. F117, F120–F123 hors interface.
  - **Fichiers** : nouveaux `media/frame.rs` (`VideoFrame`, formats), `media/traits.rs` (`ScreenSource`, `ShareAudioSource`, `VideoEncoder`, `VideoDecoder`), `media/fake.rs` (mire, bip stéréo, codec de test), `media/share.rs` (pur : état d'un partage émis et d'un partage regardé), `media/pacing.rs` (pur : débit et images par seconde selon l'estimation de bande passante et le plafond du serveur, sans descendre sous 1080p) ; nouveau `voice/screen_transport.rs` (second `Rtc`) ; `audio/codec.rs` (Opus stéréo), `audio/mixer.rs` et `audio/playback.rs` (lecture stéréo, volume du partage) ; feature `share`.
  - **Dépendance de test seulement** : `openh264` compilé depuis les sources, en `dev-dependencies` : il n'est jamais dans un binaire distribué.
  - **Tests** : règles de débit ; bout en bout contre un vrai serveur avec les faux : un second client regarde, reçoit l'image (comparée à l'image envoyée, PSNR > 30 dB) et le son stéréo ; reprise après 5 % de pertes ; bascule d'un partage à l'autre ; volume du partage et casque coupé.
  - **Refusé si** : un type propre à un système apparaît dans `client-core` ; `openh264` sort des `dev-dependencies` ; le son du partage traverse l'annulation d'écho ou la réduction de bruit.
  - **Dépend de** : T25.
- [x] **T28** — Interface des mentions et de la modération vocale. F113, F115, F108–F111 et F119 côté interface.
  - **client-core** : `app/composer.rs` (autocomplétion pure : candidats, filtre, sélection), `app/model/chat.rs` (surlignage, pastilles), `app/model/voice.rs` et `app/model/admin.rs` (menu d'un participant, coupure subie), `app/panels/admin.rs` (droit de partager d'un canal), `audio/cue.rs` (son de mention), `app/intent.rs`, `app/view/`.
  - **client** : `views/composer.rs`, `views/message.rs`, `views/channels.rs`, `views/sidebar.rs`, `views/admin_lists.rs`.
  - **Tests** (modèle, sans GPUI) : autocomplétion (filtre, flèches, Entrée, Tab, Échap, pseudo avec espaces) ; pastille de mention distincte du compteur ; son de mention soumis à « Sons d'interface » ; menu de modération pour un admin seulement ; contre un vrai serveur : mention vue par un second client, coupure et déplacement faits depuis l'application.
  - **Refusé si** : le client décide qui est mentionné ; un membre voit le menu de modération.
  - **Dépend de** : T23, T26 (pour `app/model/servers.rs` et `views/channels.rs`). Fichiers disjoints de T27.

### Étape 19 — Capture et vidéo par système (2 agents)

- [x] **T29** — Capture, son et vidéo macOS. F117, F121, F122.
  - **Fichiers** : `crates/platform/src/macos/{picker,capture,share_audio,encoder,decoder}.rs`.
  - **Tests** : encodage puis décodage d'images générées (sans écran) ; conversions de format ; le reste est manuel.
  - **Refusé si** : une version de crate n'est pas épinglée exactement ; le partage est proposé sous macOS 14 au lieu d'être signalé indisponible.
  - **Dépend de** : T20, T27.
- [x] **T30** — Capture, son et vidéo Windows. F117, F121, F122.
  - **Fichiers** : `crates/platform/src/windows/{picker,capture,share_audio,encoder,decoder}.rs`. Si T21 a retenu le repli, `openh264_runtime.rs` (binaire Cisco téléchargé avec l'accord de l'utilisateur, empreinte vérifiée) et la permission additionnelle dans `LICENSE`.
  - **Tests** : compilation et tests sans matériel par la CI Windows ; le reste est manuel, par Bastien.
  - **Refusé si** : sous Windows 10, le partage échoue au lieu de partir sans son ; un binaire tiers est téléchargé sans accord explicite.
  - **Dépend de** : T21, T27. Fichiers disjoints de T29.

### Étape 20 — Interface du partage (1 agent)

- [x] **T31** — Interface du partage d'écran. F117–F124 côté interface.
  - **client-core** : nouveau `app/model/share.rs` (partager, regarder, basculer, arrêter, partage sans son, indisponibilité par système), `app/intent.rs`, `app/view/`.
  - **client** : nouveaux `views/share_picker.rs`, `views/video.rs` (affichage retenu en T18), `views/viewer_window.rs` (plein écran) ; `views/channels.rs` (partages en cours, « Regarder »), `views/controls.rs` (« Partager », indicateur permanent), `main.rs` (assemblage des implémentations de `crates/platform`).
  - **Tests** (modèle) : états du partage et du spectateur ; refus affichés (limite, droit) ; un seul partage regardé ; contre un vrai serveur avec les faux : partager, regarder, arrêt par un admin.
  - **Refusé si** : le chat est redessiné à chaque image vidéo ; la mémoire du client dépasse 300 Mo en regardant un partage.
  - **Dépend de** : T18, T28, T29, T30.

### Étape 20 bis — Réduction de bruit « Avancée » (1 agent)

- [x] **T33** — Troisième niveau de réduction de bruit, DeepFilterNet. F23, F126, F128. Ajoutée le 04/12/2026 (limite de taille de T22 relevée à 30 Mo).
  - **client-core** : feature Cargo `deepfilter` (active par défaut dans le client, désactivée par le MCP et le bot) ; libDF en dépendance git épinglée sur le commit `7b14b895`, `tract` en `=0.21.4`, modèle DeepFilterNet 3 embarqué ; nouveau `audio/denoise/deepfilter.rs` (implémentation du trait `Denoiser`) ; `audio/settings.rs` (`NoiseReduction::Advanced`, et sans la feature un réglage « Avancée » lu donne « Standard ») ; `audio/worker.rs` ; `app/audio_prefs.rs`, `app/model/settings.rs`, `app/panels/settings.rs`.
  - **client** : `views/settings.rs` (troisième niveau, avec la mention qu'il peut ajouter de la latence ; absent d'un client construit sans la feature).
  - **Conception** : DeepFilterNet tourne dans le thread de traitement, jamais dans le rappel cpal, à la place de RNNoise : après l'annulation d'écho, avant la détection de voix. libDF alloue à chaque bloc : c'est permis dans ce thread, pas dans le rappel. « Tester mon micro » rejoue avec le niveau choisi.
  - **Tests** : « Avancée » baisse un bruit généré de plus de 10 dB ; aucun échantillon invalide sur du silence ; changement de niveau en cours d'appel ; sans la feature, le crate compile, l'option n'apparaît pas et le réglage retombe sur « Standard » ; le MCP et le bot ne tirent ni libDF ni `tract` (`cargo tree`) ; moteur complet contre un vrai serveur avec « Avancée ».
  - **Mesures** : temps par bloc et taille du binaire du client refaits sur le produit (macOS) ; compilation Windows par la CI ; temps par bloc sous Windows : à relever par Bastien, sinon « non mesuré ».
  - **Refusé si** : une allocation de DeepFilterNet atteint le rappel audio ; `deepfilter` est requise par le MCP ou le bot ; le client alourdi dépasse 30 Mo ; une version de crate n'est pas épinglée exactement.
  - **Dépend de** : T22, T24, T31 (pour `app/panels/settings.rs` et `views/settings.rs`, à ne pas croiser avec une autre tâche d'interface).

### Étape 21 — Recette V1.2 (1 agent)

- [x] **T32** — Sur le modèle de T17 (après T33) : passe de bout en bout sur F99 à F129 et F01, F20, F23 ; table de traçabilité exigence → test dans une section « Recette V1.2 » de [v1.2/acceptance.md](acceptance.md) ; chaque message du protocole a un test d'intégration ; non-régression des mesures V1.1 ; mesures nouvelles (critères de T18 à T22 refaits sur le produit, mémoire du client en partage, charge du serveur avec vidéo) ; essais à la main de [v1.2/manual-tests.md](manual-tests.md) et de [v1.2/acceptance.md](acceptance.md), avec Bastien pour Windows ; mise à jour de `README.md` (versions de système, débit sortant du serveur, autorisations macOS) et de `docs/PROTOCOL.md` (état d'implémentation).
