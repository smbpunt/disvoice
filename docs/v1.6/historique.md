# Disvoice V1.6 — Tâches terminées

Partie V1.6 de [HISTORIQUE.md](../HISTORIQUE.md).

## V1.6 — tâches terminées

### Étape 47 — Code en anglais

- [x] **T74** — Traduction du code en anglais (`docs/v1.6/spec.md` § 0). Aucune exigence F.
  - **Fait le 10/12/2026** : un agent Sonnet par crate (neuf, trois à la fois), le dernier chargé aussi des fichiers hors des crates. Commentaires, journaux, erreurs internes, messages et noms de tests traduits dans environ 870 fichiers `.rs` ; commentaires de `Cargo.toml`, des `Dockerfile`, de `docker-compose.yml`, de `scripts/` et des workflows GitHub (noms de jobs et d'étapes compris).
  - **Laissé en français** : tout texte lu par une personne hors des catalogues, les erreurs qui remontent à l'écran ou dans `invalid_config`, les données de test. Liste et raisons dans [decisions.md](decisions.md), « T74, code en anglais », à valider par Bastien.
  - **Vérification** par le chef d'orchestre, sans relecture par un sous-agent : chaque diff comparé jeton par jeton, commentaires retirés : aucun changement de code hors du reformatage de `cargo fmt` ; aucun identifiant changé hors de variables de tests (`pastilles` devenu `badges`) ; chaque chaîne changée relue (environ 1 300 : messages d'assertion, journaux, erreurs internes). Sur `main` : `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, clippy de `disvoice-bot` et `disvoice-mcp`, de `client-core` sans features par défaut et avec `deepfilter`, de `disvoice-client` sans features par défaut, `cargo test --workspace --no-fail-fast` : 2 100 réussis, 0 échec, 1 ignoré.
  - **Non vérifié sur le Mac** : le code Windows de `crates/platform` et de `crates/client` (seuls des commentaires et des chaînes y changent ; la CI le compile).
  - **Écart** : trois fichiers de `client-core` croisaient un commit de documentation (chemin `docs/v1.3/spec.md` dans un commentaire) ; conflit résolu à la main par le chef d'orchestre. Un commentaire de `ci.yml` corrigé à la main (« TEST SKIPPED », le texte que le test affiche désormais).
  - **CI** : premier passage rouge sous Windows, une virgule perdue dans `crates/platform/src/share/windows/tests.rs` (code non compilé sur le Mac ; le contrôle jeton par jeton l'avait signalée et le chef d'orchestre l'avait prise pour un reformatage). Corrigée à la main.

### Étape 48 — Prototypes

- [x] **T75** — Prototype : mémoire des images dans GPUI.
  - **Fait le 10/12/2026** par un agent Opus, sur la branche `proto/v1.6` (non fusionnée). Trois passages par cas, chacun dans un processus neuf.
  - **Résultat** : les critères ne tenaient pas tels qu'écrits (une fenêtre qui dessine dépasse 183 Mo sans image ; `malloc` garde environ 45 Mo après la visionneuse). Tranché par Bastien le 11/12/2026 : pic jugé au-dessus d'un témoin (moins de 66 Mo), retour jugé sur la RSS (moins de 20 Mo), mémoire de `malloc` acceptée car bornée, miniatures de 400 px, GIF figés dans le fil et animés au survol et dans la visionneuse, décodés image par image. Chiffres dans [decisions.md](decisions.md), consignes pour T79, T83 et T84 dans [PLAN.md](../PLAN.md).
  - **Vérification** par le chef d'orchestre : chiffres du rapport recoupés avec deux sorties brutes. Les mesures n'ont pas été refaites.
  - **Non mesuré** : Windows, un écran à l'échelle 1, WebP dans une fenêtre, un GIF animé dans la visionneuse. Essais T75.1 à T75.6.
- [x] **T76** — Prototype : HTTP sur le port du WebSocket.
  - **Fait le 10/12/2026** par un agent Opus, sur la branche `proto/v1.6` (non fusionnée). Deux pistes mesurées sur un vrai serveur, trois passages chacune.
  - **Résultat** : les deux pistes tiennent tous les critères mesurés. Piste retenue : A, `hyper` 1.x côté serveur et côté client. Chiffres dans [decisions.md](decisions.md), consignes pour T78 et T81 dans [PLAN.md](../PLAN.md).
  - **Vérification** par le chef d'orchestre : tests du serveur relancés sur l'aiguillage du prototype, piste A : 572 réussis, 0 échec. Les autres chiffres sont ceux de l'agent, non refaits.
  - **Non mesuré** : l'image Docker (Docker ne tourne pas sur la machine), le binaire musl, un vrai réseau, Windows. Le binaire macOS grossit de 331 Ko : l'image est attendue vers 19 Mo, essai T76.1.
  - **Trouvé en route** : l'annulation d'un envoi par un client HTTP écrit à la main n'est pas fiable (9 lentes sur 16, cause non trouvée) ; `cancel_upload` doit couper le `PUT` côté serveur.
