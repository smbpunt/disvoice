# Disvoice V1.9 — Tâches terminées

Partie V1.9 de [HISTORIQUE.md](../HISTORIQUE.md).

## V1.9 — tâches terminées

La préparation du 21/12/2026 (exigences F381 à F428, protocole 10 décrit dans le plan, plan T140 à T152) n'est pas une tâche numérotée.

- [x] **T140** — Prototype : chargement sortant (dev senior, sans revue).
  - **Fait le 21/12/2026** : exemple `fetch_probe` sur la branche `proto/v1.9` (`c43fe5d`, non fusionnée) ; les sept mesures sont dans [decisions.md](decisions.md#v19--mesures-du-prototype-t140).
  - **Replis et choix** : plafond de décodage ramené à 8 millions de pixels (F412) ; 15 pages sur 20 au lieu de 16, F390 gardée (P1) ; P3 à P6.
  - **Trafic réel** : les 23 adresses et 14 miniatures, une fois chacune.
- [x] **T141** — Protocole 10 (dev senior, sensible).
  - **Fait le 21/12/2026** : version 10 ; types `LinkPreview`, `PreviewContent`, `PreviewPicture`, textes, hôte, adresse et domaines bornés, refusés à la désérialisation ; `ServerMessage::LinkPreview(LinkPreviewEvent)` et `ClientMessage::LinkPreview(LinkPreviewRequest)` ; `ChatMessage.link_preview` ; `ServerFeatures.link_previews`, `StorageReport.link_previews_bytes` ; `disvoice_text::first_link` ; `PROTOCOL.md`. Le serveur répond `invalid_state` aux trois requêtes et n'envoie aucun aperçu.
  - **Exigences** : F382, F415 à F418 (types), F424 (aucun message d'état, test sur la liste des variantes).
  - **Revues** : `code-review` et `security-review` par le dev ; la seconde a trouvé une adresse `https://bank.example:x@evil.test/` acceptée avec l'hôte `bank.example`, corrigée (tout `@` avant le chemin est refusé). Diff relu par l'orchestrateur.
  - **Vérification** : `cargo fmt`, les trois `clippy`, `cargo test --workspace` : 3 786 réussis, 0 échec, 1 ignoré.
