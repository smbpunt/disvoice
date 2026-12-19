# Disvoice V1.8 — Tâches terminées

Partie V1.8 de [HISTORIQUE.md](../HISTORIQUE.md).

## V1.8 — tâches terminées

La préparation du 19/12/2026 (exigences F315 à F378, protocole 9 décrit, plan T116 à T134) n'est pas une tâche numérotée.

- [x] **T116** — Prototype : icône, fenêtre cachée, pastille, démarrage.
  - **Fait le 19/12/2026** : `crates/client/examples/tray_probe/` sur la branche `proto/v1.8` (non fusionnée) ; mesures dans [decisions.md](decisions.md).
  - **Mesuré** (macOS, machine libre) : changement d'image de l'icône 0,33 ms au p99 ; fenêtre rouverte en 97 ms au p99, même cadre 20 fois sur 20 ; 0,006 % d'un cœur fenêtre cachée ; pastille du Dock relue ; `SMAppService` inscrit, lu, retiré. Les cinq critères sont atteints, aucun repli sous macOS.
  - **Non vérifié** : rien sous Windows (essai T116.6), aucun clic (T116.1 à T116.5), un seul écran branché.
- [x] **T117** — Prototype : coût des messages privés.
  - **Fait le 19/12/2026** : `crates/server/examples/direct_probe/` sur la branche `proto/v1.8` ; schéma et index de `0017`, requêtes et plans dans [decisions.md](decisions.md).
  - **Mesuré** (base de 365 Mo, 1 000 000 de messages privés et autant de canaux) : liste 3,1 ms au p95 ; non-lus 18,5 ms ; lecture pendant la rétention 26,5 ms après repli (lots de 100, pause) ; 1,168 fois le poids d'un message de canal ; disposition 0,01 ms avec l'index partiel. Les cinq critères sont atteints, le plan n'est pas repris.
  - **Écart** : la requête actuelle des non-lus des canaux et la passe de rétention en un seul travail ne tiennent pas avec les conversations : corrections confiées à T120 et T126.
