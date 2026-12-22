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
