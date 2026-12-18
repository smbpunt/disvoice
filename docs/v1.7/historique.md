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

### Étape 59 — Protocole

- [x] **T101** — Protocole 8. F277 à F314 (types et messages).
  - **Fichiers** : `crates/protocol/` ; corrections mécaniques des `match` dans `crates/server`, `client-core`, `client-cli`, `bot`, `mcp` ; `docs/PROTOCOL.md` (« Ordre de livraison »).
  - **Contenu** : tout « V1.7 — prévu (protocole 8) » : types validés à la construction, champs ajoutés (`OnlineUser`, `ChatMessage`, `Reply`, `ServerSnapshot`, `auth`, `welcome`, `UploadTarget`, `storage`), messages, erreurs, constantes, `PROTOCOL_VERSION = 8`. Le serveur rend les valeurs par défaut et répond `invalid_state` aux requêtes nouvelles ; le client envoie `status: "online"`.
  - **Tests** : aller-retour JSON de chaque type et message ; bornes de chaque type (juste dedans, juste dehors) : `Tagline` à 100 et 101 caractères, deux lignes, blancs seuls ; `LinkHandle` à 64 et 65, point au début, `/`, espace ; 5 et 6 liens, doublon ; `MentionSpan` hors du texte, plages qui se recouvrent, non triées, de longueur 1, 100 et 101 plages, plages sur un message sans texte ; `begin_upload` cible `avatar` : GIF, rectangle, 257 px, avec `thumbnail_size` ; client en version 7 refusé.
  - **Refusé si** : un `_ =>` ajouté ; un état invalide représentable (lien sans site, plage vide, photo de profil avec miniature) ; un champ facultatif « par prudence ».
  - **Dépend de** : rien (les prototypes ne changent pas le protocole).
  - **Fait le 18/12/2026** : `PROTOCOL_VERSION = 8` ; types, messages (`ProfileRequest`, `ProfileEvent`, `Welcome`), erreurs et constantes de « V1.7 — prévu » dans `crates/protocol` ; le serveur rend les valeurs par défaut et répond `invalid_state` aux neuf requêtes nouvelles et à `begin_upload` de cible `avatar` ; les clients envoient `status: "online"`. Endroits provisoires commentés « Provisional (T101) ».
  - **Relecture** par un sous-agent Fable : aucun écart de forme avec le protocole prévu ; sept points corrigés (essai d'une autre version compté et soumis au blocage d'adresse, plus de copie de chaque trame, refus local distinct d'un refus du serveur, accroche sans séparateur de ligne Unicode ni contrôle bidi, test du plus gros message au pire cas, trois tests ajoutés, un message de test traduit). Deux écartés : voir [decisions.md](decisions.md#v17--en-cours-de-route).
  - **Vérification** par le chef d'orchestre : `cargo fmt --all --check`, les trois `clippy`, `cargo test --workspace --no-fail-fast` : 2 769 réussis, 0 échec, 1 ignoré. Aucun fichier au-dessus de 400 lignes.
  - **Non vérifié sur le Mac** : aucun code `cfg(windows)` n'est touché.
