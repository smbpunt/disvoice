# Disvoice V1.7 — Tâches terminées

Partie V1.7 de [HISTORIQUE.md](../HISTORIQUE.md).

## V1.7 — tâches terminées

La préparation du 18/12/2026 (exigences F277 à F314, protocole 8 décrit, plan T99 à T115) n'est pas une tâche numérotée.

### Étape 58 — Prototypes

- [x] **T99** — Prototype : inactivité et verrouillage. Prépare F288, F289, F292.
  - **Fait le 18/12/2026** : `crates/platform/examples/idle_probe/` sur la branche `proto/v1.7` (`fa142ff`), lancé sous macOS ; mesures dans [decisions.md](decisions.md#v17--mesures-des-prototypes).
  - **Résultat** : coût atteint (209 ns au p99 pour l'inactivité, 155 µs pour l'état de la session). 7 lectures sur 120 en retard de 0,5 s, jamais une valeur trop haute : lecture périodique retenue, à valider (X1). Sous Windows, l'écran en veille seul n'est pas détectable sans fenêtre : repli, à valider (X2).
  - **CI** : l'exemple Windows est compilé par le job `platform` Windows de la pull request en brouillon `smbpunt/disvoice#4` (réussi).
  - **Non vérifié** : la lecture sans la permission « Surveillance de l'entrée », l'état verrouillé, l'écran en veille, tout Windows à l'exécution (T99.1 à T99.8).
- [ ] **T100** — Prototype : photos dans le fil et la liste. Prépare F300. **Laissée non cochée : le dessin n'est pas mesuré.**
  - **Fait le 18/12/2026** : `crates/client/examples/proto_avatars/` sur `proto/v1.7` (`8b20387`) ; mémoire mesurée hors fenêtre, dans [decisions.md](decisions.md#v17--mesures-des-prototypes).
  - **Résultat** : en 256 px, le retour de mémoire ne tient pas (+17,6 Mo gardés) ; en 72 px avec une image par membre, +1,5 Mo. Replis 1 et 2 retenus, à valider (X3).
  - **Non mesuré** : p95 entre deux dessins, photo absente, netteté du rond. La fenêtre n'a jamais été visible pendant que Bastien utilisait la machine (21,5 s d'ouverture en tout, sans clic ni frappe). À refaire machine libre (T100.3) ; T114 refait la mesure dans le vrai client.
