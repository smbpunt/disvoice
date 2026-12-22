# Disvoice V1.10 — Tâches terminées

Partie V1.10 de [HISTORIQUE.md](../HISTORIQUE.md).

## V1.10 — tâches terminées

La préparation du 22/12/2026 (exigences F429 à F447, protocole 11 décrit dans le plan, plan T153 à T163) n'est pas une tâche numérotée. Les tâches suivent.

### Étape 87

- [x] **T153** — Protocole 11 (dev senior, sensible).
  - **Fait le 22/12/2026** : `types/priority.rs` (`PriorityAttenuation`, `PriorityState`), `messages/priority.rs` (`PriorityRequest`, `PriorityEvent`), `ServerSnapshot.priority_attenuation_percent`, `ValidationError::NotAMultiple`, version 11, `PROTOCOL.md` ; côté client `state/priority.rs` et les prioritaires de mon canal dans `state/voice.rs`, sans effet visible ; le serveur répond `invalid_state` aux deux requêtes et met 70 dans l'instantané ; `match` exhaustifs complétés (client, bot, ligne de commande, serveur).
  - **Exigences** : F437 (type), F440 (messages) ; tests dans `types/priority.rs`, `messages/tests_v11.rs`, `state/tests/priority.rs`, `server/tests/protocol_v11.rs`.
  - **Revue** : `code-review medium` (commande intégrée) lancée par le dev depuis son worktree après `git add -N .` ; deux remarques, corrigées (prioritaires effacés par `view_refreshed`, annonce reçue avant la liste des présents). Le rapport de la revue ne liste pas les fichiers lus : rien ne prouve qu'elle a couvert les six nouveaux. Diff relu par l'orchestrateur contre F437, F440 et les refus.
- [x] **T156** — Client : micro fermé étanche (dev senior, sensible).
  - **Fait le 22/12/2026** : `audio/reopen.rs` (rejet sur l'instant de capture, fondu d'entrée de 10 ms), `audio/input_ring.rs` (horodatage de capture de cpal, à défaut une période d'entrée), `MicGate` construite avec son état et qui note chaque ouverture au changement d'état, trame vidée, réducteur de bruit purgé et encodeur remis à zéro à l'ouverture, démarrage et changement de micro traités comme une ouverture ; `cut.rs` et `app/runtime/inbound.rs` : une coupure est annoncée hors de la boucle du client par un ticket, lu par le fil audio à chaque pas ; `VoiceSession::frames_sent()` ; commentaire de `denoise/mod.rs` corrigé (RNNoise retarde de 10 ms).
  - **Mesure** (écho activé, 48 kHz) : retard compté par le rejet de 430 échantillons (9 ms) en « Désactivée », 910 (19 ms) en « Standard », 1 870 (39 ms) en « Avancée ».
  - **Exigences** : F447 hors alerte et hors touche de parole prioritaire ; tests dans `audio/worker/tests/{closed,reopening}.rs` (trames décodées, témoins sans rejet), `app/runtime/tests/{closed_mic,closed_mic_busy}.rs`, `audio/{gate,reopen}.rs`, `cut.rs`.
  - **Non vérifié** : rien n'a été écouté sur un vrai périphérique (essais T156.1 à T156.3). Le test de la boucle bloquée par une écriture de réglages ne tourne que sous Unix.
  - **Revue** : `code-review medium` lancée par le dev depuis son worktree après `git add -N .` ; quatre remarques, corrigées, dont deux sur des fichiers nouveaux (coupure d'admin perdue après un import d'identité, purge « Avancée » qui bloquait le fil audio). Diff relu par l'orchestrateur contre F447 et les refus.
- [x] **T157** — Client : détection de l'alerte (dev senior, sensible).
  - **Fait le 22/12/2026** : `audio/unheard.rs` (type pur : fenêtre fixe de 300 blocs, seuil de 150, son propre `VoiceDetector`) ; `MicGate` dit pourquoi le micro est fermé (`silenced()`) et quand une coupure finit (`take_new_cut()`) ; l'alerte sort par un canal local (`WorkerLinks::unheard`), sans lien avec « parle », les trames ni un journal ; `AudioPlan.unheard` (`UnheardSettings`) et `AudioPlan.channel`, `Command::Unheard`, `Command::ChannelChanged`, `AudioEvent::Unheard` ; `app/model/unheard.rs` avec les valeurs par défaut que T158 remplacera.
  - **Corrigé au passage** : après une reconnexion, un membre coupé par un admin était un instant tenu pour rétabli par le client (défaut antérieur, relevé par la revue) ; `AudioPlan.admin_mute` devient `Option<AdminMute>` et la dernière valeur connue reste appliquée.
  - **Exigences** : F443, F444 (compte et réarmement), F447 (partie alerte) ; tests dans `audio/worker/tests/{unheard,closed}.rs`, `audio/unheard/tests.rs`, `app/runtime/tests/{unheard,closed_mic}.rs`.
  - **Reste ouvert** : à la toute première entrée en vocal, la chaîne démarre « non coupée par un admin » jusqu'à la réponse du serveur (déjà le cas avant) ; rien ne part d'ici là faute de session vocale d'après le dev, non vérifié par l'orchestrateur. La purge du réducteur « Avancée » fait attendre le premier bloc d'après une ouverture sur le fil qui alimente aussi le haut-parleur : effet audible non mesuré (essai T156.3).
  - **Revue** : `code-review medium` lancée par le dev, deux passages ; une remarque corrigée (reconnexion), une laissée (attente en « Avancée », rangée en essai). Diff relu par l'orchestrateur contre F443, F444, F447 et les refus.

### Étape 88

- [x] **T154** — Serveur : parole prioritaire (dev senior, sensible).
  - **Fait le 22/12/2026** : `voice/priority.rs` (`PrioritySpeakers`, hors de `Seat`), `voice/relay/priority.rs` (un seul début, une seule fin, annonce aux présents, état en cours dit à l'arrivant après son `voice_joined`), `Notice::Present` et `Scope::Present` (le registre vérifie en plus que le présent voit encore le canal), `Action::SpeakWithPriority` et `rights::authorize_priority`, `voice/priority_requests.rs` (rôle courant, ordre, revérification), fins appelées par `set_self_voice`, `set_mute`, `depart`, `drop_dead_sessions` et `view::change_role` ; `PROTOCOL.md` à jour.
  - **Défaut antérieur corrigé** : une session WebRTC fermée par son client n'avait plus d'échéance ; sans autre session audio, la tâche vocale ne se réveillait plus et la perte n'était jamais vue. La boucle regarde les sessions au moins une fois par seconde.
  - **Exigences** : F429, F440, F441 ; tests dans `tests/voice_priority.rs` (vrai serveur, huit fins comprises), `voice/tests/priority.rs`, `voice/priority.rs`, `hub/scope.rs`, `rights/tests.rs`.
  - **Sans test** : la rétrogradation qui tombe entre l'autorisation et le début ; la liaison perdue pendant que d'autres envoient du son (correction issue de la revue).
  - **Revue** : `code-review medium` lancée par le dev ; une remarque, corrigée (réveil repoussé à chaque paquet reçu). Diff relu par l'orchestrateur contre F429, F440, F441 et les refus.
- [x] **T158** — Client : alerte micro coupé (dev senior, normale).
  - **Fait le 22/12/2026** : `CueKind::Unheard` (« On ne vous entend pas », catégorie « Micro et casque », distinct des 21 autres) ; `app/model/unheard.rs` (état revérifié à l'arrivée de l'alerte, 5 secondes sur l'horloge du modèle, son par `cue_allowed`, cause retenue) ; « pas seul » donné au fil audio ; `AudioPrefs.unheard` et les deux cases de l'onglet « Audio et micro » ; clignotement (0,5 s) et texte du bouton micro par `mute_buttons`. Rien de nouveau dans le fil audio.
  - **Exigences** : F442, F444 à F446 ; tests dans `app/model/tests/unheard.rs`, `audio/cue/tests.rs`, `app/runtime/tests/closed_mic.rs`.
  - **Limites** : si le dernier autre participant part juste avant le traitement de l'alerte, elle est perdue pour cette coupure (remarque de revue écartée : la réarmer demande de toucher au fil audio) ; le panneau du bas n'a de bouton micro que hors vocal (F180) : l'alerte n'y apparaît donc jamais, et elle est invisible sur la page des réglages, où seul le son est joué.
  - **Non vérifié** : rien n'a été vu à l'écran ni entendu (essais T158.1 à T158.5).
  - **Revue** : `code-review medium` lancée par le dev ; trois remarques, deux corrigées, une écartée. Liste des fichiers et rapport lus par l'orchestrateur.

### Étape 89

- [x] **T155** — Serveur : atténuation (dev senior, sensible).
  - **Fait le 22/12/2026** : migration `0023` (colonne de `settings`, 70 par défaut, `CHECK` sur les onze valeurs) ; les deux `ServerSettings` ; clé `priority_attenuation_percent` à la racine du fichier sur tout le chemin de la configuration (`Change::SetPriorityAttenuation`, refus de 75 avec sa ligne, application à chaud, miroir, `config/disvoice.toml`) ; `attenuation.rs` : requête d'admin (`Action::ManageServer`, rôle lu au registre), `priority_attenuation_changed` à tous, valeur dans l'instantané ; `PROTOCOL.md` à jour.
  - **Exigences** : F437, F438 (serveur) ; tests dans `tests/priority_attenuation.rs` (vrai serveur), `tests/protocol_v11.rs`, `config/engine_tests/attenuation.rs`, `storage/migrations/tests_0023.rs`, `attenuation.rs`.
  - **Défaut antérieur confirmé, non corrigé** : au premier démarrage sur une base neuve avec un fichier miroir, les réglages du fichier sont perdus et le fichier est réécrit avec les valeurs par défaut (essai du dev : `max_users = 20`, `share_max_bitrate_kbps = 5000`, `server_photo = false` ressortis à 50, 8000 et `true`). Cause : `mirror/startup.rs::empty_like` copie les réglages du fichier. Évité pour l'atténuation (avec test) comme il l'était pour `link_previews` ; les autres réglages restent touchés. C'est le doute noté par T148 : à décider par Bastien, hors V1.10.
  - **Sans test** : l'admin rétrogradé entre l'autorisation et l'écriture.
  - **Revue** : `code-review medium` lancée quatre fois par le dev, la dernière sans remarque ; cinq remarques corrigées, dont trois sur le nouveau fichier `attenuation.rs`. Diff relu par l'orchestrateur contre F437, F438 et les refus.
- [x] **T159** — Client : touche de parole prioritaire (dev senior, sensible).
  - **Fait le 22/12/2026** : `ShortcutLine::PrioritySpeaker`, seconde touche écoutée dans les deux modes (`input/keys.rs`, `input/line.rs`), préférence `AudioPrefs.priority_speaker`, ligne « Parole prioritaire » de l'onglet « Raccourcis » pour un admin, doublons refusés ; `audio/gate/priority.rs` (état de la touche, maintien de 200 ms, droit, appuis numérotés), `Transmit::Priority`, `MicGate` toujours seul juge ; droit passé par `AudioPlan` ; `app/model/priority.rs` : `set_priority_speaker` au serveur du vocal à l'ouverture et à la fermeture, refus ignorés ; la perte du rôle est annoncée hors de la boucle du client et ne ferme que la touche.
  - **Exigences** : F430 à F432, F441 (réappuyer), F444, F445, F447 (réouverture par la touche dans `Way::ALL`, touche tenue sans droit) ; tests dans `audio/worker/tests/priority.rs`, `audio/gate/tests.rs`, `app/runtime/tests/priority.rs` (vrai serveur), `app/model/tests/priority.rs`, `input/line/tests.rs`, `audio_prefs/tests.rs`. Aucun test de F447 n'est affaibli (renommages et déplacement dans `gate/tests.rs`).
  - **Limites** : touche relâchée pendant que la boucle du client est occupée (ouverture lente d'un périphérique), le micro ferme à l'heure mais la fin n'atteint le serveur qu'une fois la boucle libre, comme `set_speaking` : les autres restent baissés d'ici là. Un appui pendant une reconnexion n'est pas redemandé : il faut réappuyer. Une touche dont la ligne est cachée compte toujours comme prise (F145, F432) : un ancien admin peut être refusé par une ligne qu'il ne voit plus.
  - **Non vérifié** : la touche réelle du système, sous macOS comme sous Windows (essais T159.1 à T159.4) ; `crates/platform/src/input/windows/tests.rs` n'est compilé que par la CI.
  - **Revue** : `code-review medium` lancée par le dev ; six remarques, trois corrigées, trois laissées (les limites ci-dessus). Diff relu par l'orchestrateur contre F430, F431, F447 et les refus ; un `_ =>` sur `ServerMessage` dans `servers/link/online.rs` remplacé par un `if let` par l'orchestrateur.

### Étape 90

- [x] **T161** — Client : affichage, réglage d'admin (dev senior, normale).
  - **Fait le 22/12/2026** : `SpeakingView { Silent, Speaking, Priority }` dans `ParticipantView` et `speaking_ring` ; `VoiceIcon::Megaphone` (`assets/icons/megaphone.svg`) ; anneau doublé dans la liste, la vue d'appel et les petits avatars au-dessus d'un partage ; rien sur l'accueil ; ligne « Atténuation de la parole prioritaire » de l'onglet « Serveur » (− et +, valeur lue du serveur, `app/model/priority_settings.rs`), refus par le bandeau existant ; `model/admin/moves.rs` et `view/admin_types.rs` sortis de fichiers pleins.
  - **Exigences** : F438 (client), F439, F440 (partie visible) ; tests dans `app/model/tests/{priority_view,priority_settings}.rs`, `app/view/call.rs`.
  - **Non vérifié** : rien n'a été vu à l'écran (essais T161.1 à T161.5) ; pas de test de bout en bout du réglage avec un vrai serveur côté client.
  - **Revue** : `code-review medium` lancée deux fois par le dev (la seconde après `git add -N .`), aucune remarque. Liste des fichiers et rapport lus par l'orchestrateur.
- [x] **T160** — Client : baisse chez l'auditeur (dev senior, sensible).
  - **Fait le 22/12/2026** : `audio/duck.rs` (type pur : `Duck`, rampe linéaire comptée en échantillons joués, gain par échantillon, sans allocation) ; une rampe par `Speaker` et une pour le partage dans `playback.rs`, avant le volume existant, qui avance sans trame et casque coupé ; une source nouvelle naît à sa cible ; sons d'interface et écoute du test micro hors rampe ; `AudioPlan.duck` → `Command::Duck` ; calcul dans `app/model/priority.rs` sur le seul état annoncé par le serveur du vocal actif (rien si personne n'est prioritaire ou si je le suis) ; changer de canal oublie les niveaux.
  - **Exigences** : F433 à F436, F438 (changement en cours) ; tests dans `audio/worker/tests/duck.rs` et `duck/share.rs` (banc `Rig`, gain mesuré échantillon par échantillon), `audio/duck.rs`, `app/model/tests/duck.rs`, `app/runtime/tests/duck.rs` (vrai serveur, trois clients, niveau mesuré : 30 %, puis 40 % après changement, puis plein).
  - **Limites** (remarques de revue écartées, elles touchent la boucle du client) : à l'arrivée dans un canal pendant une parole prioritaire, si l'annonce attend derrière l'ouverture du périphérique, les autres peuvent être entendus à plein un court instant (F440 dit « aussitôt ») ; pendant un changement de périphérique en vocal, une baisse ou une remontée annoncée est retardée d'autant.
  - **Relevé, non vérifié** : `client-core` avec la seule feature `audio` (sans `share`) ne compilerait pas, sur des lignes antérieures à T160 d'après le dev ; aucune commande de la boucle ni la CI ne couvre cette configuration.
  - **Non vérifié** : rien n'a été écouté (essais T160.1 à T160.6).
  - **Revue** : `code-review medium` lancée par le dev ; quatre remarques, deux corrigées, deux écartées (les limites ci-dessus). Diff relu par l'orchestrateur contre F433 à F436 et les refus.

### Étape 91

- [x] **T162** — Outils et documentation (dev junior, simple).
  - **Fait le 22/12/2026** : `priority_attenuation_percent` décrite aux outils du MCP (`admin_tools/spec.rs`, sur le modèle de `server_photo`) ; `docs/MCP.md` et `README.md` (parole prioritaire, alerte micro coupé, clé de configuration) ; la ligne de commande n'imprime plus `priority_speaker_changed` (elle l'imprimait depuis T153) et garde `priority_attenuation_changed`, comme les autres réglages du serveur ; le bot ignorait déjà les deux. `docs/BOT.md` inchangé : il ne liste aucune clé.
  - **Exigences** : F438 (MCP et bot) ; tests `configuration_tools_describe_the_priority_attenuation`, `only_the_attenuation_of_the_priority_events_is_printed`, `priority_events_are_ignored`.
  - **Revue** : `code-review medium` lancée par un agent Opus (effort `medium`) sur le worktree du dev ; une remarque fondée (la ligne de commande masquait aussi le changement d'atténuation), corrigée par le dev junior.

### Étape 92

- [x] **T163** — Recette V1.10 et version `0.10.0-beta.1` (dev senior, recette vérifiée par l'orchestrateur).
  - **Fait le 22/12/2026** : [recette.md](recette.md) (F429 à F447 rapprochées de leurs tests, F447 phrase par phrase, exigences étendues et non fonctionnelles) ; version `0.10.0-beta.1` (`Cargo.toml`, `Cargo.lock`, `README.md`), sans tag ; image Docker de 24,2 Mo (arm64), serveur démarré, base neuve à la migration 23 avec l'atténuation à 70 ; essais mis en ordre de séance (28, dont T163.1 à T163.5) ; cinq tests ajoutés : `a_mute_while_the_chain_is_starting_holds_from_the_first_sound` (F447, Unix seulement), `a_noise_level_change_just_after_the_opening_loses_nothing_of_what_follows` (F447), `the_processed_sound_is_judged` (F443), `the_volume_of_the_share_still_applies` (F435), `no_sound_tells_the_priority` (F439).
  - **Défaut corrigé** : `client-core` avec la seule feature `audio` ne compilait plus depuis T159 (import de `MicTestPhase` dans `audio/engine/readings.rs`).
  - **CI** : `closed_mic_busy::` et `the_server_answers_during_a_decode` ajoutés au groupe `load-sensitive` de `.config/nextest.toml` par l'orchestrateur.
  - **Revue** : `code-review medium` lancée par le dev ; une remarque fondée (le premier jet du test de démarrage passait sans la protection), test réécrit et vérifié sans l'annonce de la coupure (il échoue alors 3 fois sur 3).
  - **Vérification de l'orchestrateur** : `cargo fmt`, les trois `clippy`, `cargo test --workspace` : 4 284 réussis, 0 échec, 1 ignoré ; les 19 exigences sont dans la recette et les 174 tests cités existent dans le code.
