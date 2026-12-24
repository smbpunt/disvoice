# Disvoice V1.10 — Plan d'implémentation

Partie V1.10 de [PLAN.md](../PLAN.md). Toutes les tâches sont faites : [historique.md](historique.md).

## V1.10

« Vocal » : la parole prioritaire d'un admin, qui baisse les autres voix chez les auditeurs de son canal, et l'alerte micro coupé, qui prévient qu'on parle dans le vide. Exigences F429 à F447 de [v1.10/exigences.md](exigences.md) ; F20, F25, F59, F62, F65, F76, F90, F102, F138 à F140, F142, F145, F181, F262 et F357 étendues. Choix fonctionnels arrêtés : `docs/v1.10/spec.md`, qui fait foi. Choix techniques et choix de cadrage à valider : [v1.10/decisions.md](decisions.md). Protocole 11, décrit ci-dessous et écrit dans [PROTOCOL.md](../PROTOCOL.md) par T153. Version visée à la fin : `0.10.0-beta.1`.

F447 (micro fermé, aucune voix ne quitte la machine) est exigée avec ses tests : T156 et T157 ne sont finies que s'ils existent tous et passent (sauf ceux de la touche de parole prioritaire, portés par T159), et aucune tâche suivante ne les affaiblit.

### Architecture V1.10

Pas de nouveau crate, pas de nouveau binaire, pas de nouveau port, pas de dépendance ajoutée, pas de prototype. Le serveur ne décode toujours aucun son : la baisse est faite par chaque auditeur.

- **Ce qui existe déjà** (relevé du 22/12/2026, [v1.10/decisions.md](decisions.md)) : une porte d'émission unique et pure (`MicGate`), un seul point d'encodage, tout le mixage dans le fil de traitement audio (pas dans le callback), un état « parle » déclaré par le client et rediffusé à ceux qui voient le canal, aucune portée « présents dans le canal vocal », un volume par utilisateur sans rampe, une règle unique pour les sons (`cue_allowed`). Micro fermé, rien ne part aujourd'hui, mais la première trame après la réouverture peut porter 10 à 40 ms de son d'avant.
- **Protocole** (`crates/protocol`) : `messages/priority.rs` (nouveau) porte les deux sous-enums de la version ; `types/priority.rs` porte `PriorityAttenuation` et `PriorityState`.
- **Serveur, parole prioritaire** : `voice/priority.rs` (nouveau) tient l'ensemble des prioritaires, hors de `Seat`, avec une seule fonction de début et une seule de fin. `Notice::Present(canal)` (nouveau) vise les sessions présentes dans le canal vocal. Les fins existantes l'appellent : `set_self_voice`, `set_mute`, `depart`, `drop_dead_sessions`, `view::change_role`. À l'arrivée dans un canal, l'arrivant reçoit les prioritaires en cours, après son `voice_joined`. Droit : `Action::SpeakWithPriority` et une fonction dans `rights/voice.rs`.
- **Serveur, atténuation** : migration `0023` (colonne de `settings`, 70 par défaut, `CHECK` sur les onze valeurs) ; `ServerSettings` (base et document), clé `priority_attenuation_percent` à la racine du fichier, `Change::SetPriorityAttenuation`, tout le chemin de la configuration sur le modèle de `share_max_bitrate` ; requête d'admin sur le modèle de `set_storage_limits`, connue de `touches_config` ; valeur dans `ServerSnapshot` et diffusée à tous.
- **Client, émission** (`client-core/audio`) : `MicGate` reçoit les deux touches et le droit de parole prioritaire sur le serveur du vocal ; `Transmit` gagne `Priority`. `audio/reopen.rs` (nouveau, type pur) juge chaque sortie de la chaîne sur l'instant où son contenu a été capté et jette ce qui précède l'ouverture ; `capture.rs` vide la trame en cours et `InputPath` purge ses tampons à la transition fermé → ouvert, vue au changement d'état de la porte. La porte est construite avec son état de fermeture ; démarrage et changement de micro passent par la réouverture ; une coupure ne dépend plus d'aucune attente de la boucle du client, ouverture de périphérique ou autre commande (`app/runtime`). `audio/unheard.rs` (nouveau, type pur) compte la voix sur 3 secondes avec sa propre instance de `VoiceDetector` et rend un événement local, sans lien avec `links.speaking` ni avec la file d'envoi.
- **Client, touche** (`client-core/input`, `crates/platform/src/input`) : `ShortcutLine::PrioritySpeaker`, champ de `WatchList`, second `KeyState` dans `InputSink`, écoute quel que soit le mode. `AudioPrefs.priority_speaker: Option<InputBinding>`. Le fil audio publie « ouvert par la touche » ; le modèle en tire `set_priority_speaker`.
- **Client, réception** (`client-core/audio`) : `audio/duck.rs` (nouveau, type pur) : une rampe (niveau courant, cible, 0,1 s en baisse, 0,5 s en remontée), avancée par bloc de sortie. `PlaybackPipeline` en tient une par `Speaker` et une pour le partage ; les sons d'interface et l'écoute du test micro passent après, sans rampe. `AudioPlan.duck` (niveau cible et exemptés) → `Command::Duck`, sur le circuit de `admin_mute`.
- **Client, état** (`client-core/state`) : `VoicePresence` gagne l'ensemble des prioritaires de mon canal, vidé par les mêmes événements que `speaking` ; `ServerState` garde l'atténuation du serveur.
- **Client, modèle** : `app/model/unheard.rs` (nouveau) : alerte en cours, échéance de 5 secondes sur l'horloge du modèle, son par `cue_allowed`, réglages ; `app/model/priority.rs` (nouveau) : demande au serveur, calcul de `AudioPlan.duck`, réglage d'admin (`model/admin.rs` est à 400 lignes).
- **Client, interface** (`crates/client`) : `ParticipantView.speaking` et `speaking_ring` passent de `bool` à un enum (silencieux, parle, prioritaire) ; icône mégaphone dans `icons.rs` ; ligne de l'onglet « Raccourcis » ; ligne − / + de l'onglet « Serveur » ; deux cases de l'onglet « Audio et micro » ; clignotement et texte du bouton micro (`views/controls.rs`).
- **Sons** : `CueKind::Unheard`, en fin d'enum, catégorie `MicAndHeadset`.
- **Traduction** : textes dans les catalogues existants (`voice`, `input`, `cues`, `settings`, `admin`).

### Protocole 11

- **Types** : `PriorityAttenuation` (entier de 0 à 100, multiple de 10, 70 par défaut, validé à la construction et à la désérialisation) ; `PriorityState` = `priority` | `normal`.
- **Instantané** : `ServerSnapshot.priority_attenuation_percent`. L'état prioritaire n'est ni dans `ServerSnapshot`, ni dans `VoiceState`, ni dans `voice_joined`.
- **Client → serveur**, sous `ClientMessage::Priority(PriorityRequest)` : `set_priority_speaker { state }` (admin, dans un canal vocal) ; `set_priority_attenuation { percent }` (admin).
- **Serveur → client**, sous `ServerMessage::Priority(PriorityEvent)` : `priority_speaker_changed { user_id, channel_id, state }`, aux sessions présentes dans ce canal vocal seulement, et à l'arrivant pour chaque prioritaire en cours ; `priority_attenuation_changed { percent }`, à tous.
- **Refus** : `forbidden` pour un membre ; `invalid_state` hors vocal, micro ou casque déclaré coupé, coupé par un admin. Une demande qui ne change rien répond `ok` et ne diffuse rien.
- **Rien pour l'alerte micro coupé** : aucun message, aucun champ (F447).
- `speaking_changed` ne change pas : pendant l'appui, le client annonce « parle » comme en push-to-talk.

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 87 | T153 — protocole 11 | T156 — client : micro fermé étanche, puis T157 — client : détection de l'alerte |
| 88 | T154 — serveur : parole prioritaire | T158 — client : alerte micro coupé (réglages, son, visuel) |
| 89 | T155 — serveur : atténuation | T159 — client : touche de parole prioritaire |
| 90 | T160 — client : baisse chez l'auditeur | T161 — client : affichage, réglage d'admin |
| 91 | T162 — outils et documentation | — |
| 92 | T163 — recette V1.10 et version `0.10.0-beta.1` | — |

Les règles des étapes à deux agents s'appliquent (un worktree par agent, branche `v1.10/tNNN` ; les corrections mécaniques des `match` exhaustifs et des `ServerSnapshot { … }` écrits à la main vont à T153). Aucune tâche ne dépend d'une tâche de sa propre étape, sauf T157, qui suit T156 chez le même agent. T163 va à un dev senior, l'orchestrateur vérifiant la recette. Croisements connus :

- Étape 87 : aucun connu. T153 touche `state/` et les `match` exhaustifs de `app/model/` (`events`, `alerts`, `nickname`, `pins`, `search`), `voice/signal.rs` et `servers/link/route.rs` ; T156 et T157 touchent `audio/`, `app/model/voice.rs` (`AudioPlan`), `app/runtime/` (`audio.rs`, `mod.rs`, `run.rs`, `tests/`) et `voice/mod.rs` (compteur d'envoi).
- Étape 88 : aucun, un agent est sur le serveur et l'autre sur le client.
- Étape 89 : aucun. T159 se teste de bout en bout contre le serveur de T154.
- Étape 90 : `client-core/src/app/model/priority.rs` (T160 y écrit le calcul de la baisse, T161 le réglage d'admin : T161 met le sien dans `app/model/priority_settings.rs`), `app/model/mod.rs` et `i18n/`.
- Étapes 91 et 92 : aucun.

**Niveaux** : T153, T154, T155, T156, T157, T159 et T160 sont **sensibles** (protocole, serveur, droits, base, chaîne audio). T158 et T161 sont **normales**. T162 est **simple**.

### Tâches

Toutes faites : voir [v1.10/historique.md](historique.md).


### Refus à la relecture

Ceux des versions précédentes s'appliquent ([v1.2/plan.md](../v1.2/plan.md) à [v1.9/plan.md](../v1.9/plan.md)), avec `docs/v1.10/spec.md` comme périmètre. S'ajoutent :

- Un échantillon capté micro fermé qui atteint l'encodeur, la file d'envoi ou le réseau ; un second endroit qui décide de l'ouverture du micro, hors de `MicGate` ; un second point d'encodage.
- Le résultat de la détection de l'alerte dans un message du protocole, dans `links.speaking`, dans `SetSpeaking`, dans un journal envoyé ou dans tout ce qui quitte la machine ; un message du protocole ajouté pour l'alerte.
- Un test de F447 remplacé par un test plus faible, marqué `ignore`, sans son témoin positif, ou qui ne décode pas les trames envoyées ; une coupure du micro qui attend une commande de la boucle du client.
- L'état prioritaire dans `ServerSnapshot`, `VoiceState`, `voice_joined`, ou envoyé par `Notice::Channel` ou `Notice::Everyone` ; un filtre « dans le canal seulement » fait par le client.
- Le droit de parole prioritaire décidé hors de `rights` ; un état prioritaire qui survit à une des fins de F441, ou qui suit un déplacement ; un champ prioritaire dans `Seat`.
- Un auditeur qui baisse sur autre chose que l'état annoncé par le serveur ; un réglage du client qui permet de refuser la baisse.
- Une baisse appliquée au mixage entier, aux sons d'interface ou à l'écoute du test micro ; une baisse qui passe par `UserVolume` ou `audible_volumes` ; un changement de gain sans rampe ; une rampe qui n'avance pas sans trame.
- Une allocation ou un verrou bloquant dans le callback audio ; une allocation par bloc dans le fondu ou la détection.
- Le serveur qui décode un son, qui baisse lui-même, ou qui jette les trames d'un membre sur son état déclaré.
- Une atténuation hors des onze valeurs acceptée quelque part ; une valeur gardée par le client au lieu d'être lue du serveur ; une limite tenue par le client seul.
- Un second endroit qui décide si un son est joué (hors `cue_allowed`) ; une alerte qui passe par une notification du système.
- Un champ, une migration ou un chemin de code gardé pour un ancien client ou une ancienne base ; une dépendance ajoutée.
- Hors périmètre : chuchotement, canal AFK, parole prioritaire pour un membre ou par rôle, atténuation par canal ou par auditeur, touche à combinaison, alerte casque coupé, détection de la parole par un modèle.
