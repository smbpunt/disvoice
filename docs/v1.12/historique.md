# Disvoice V1.12 — Tâches terminées

Partie V1.12 de [HISTORIQUE.md](../HISTORIQUE.md).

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
