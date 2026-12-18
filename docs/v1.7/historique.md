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

### Étape 60 — Pseudo côté serveur, inactivité côté client

- [x] **T102** — Serveur : pseudo, fiche, nombre de membres. F277 à F280, F283 (côté serveur), F307 (données), F314 (côté serveur).
  - **Fichiers** : `crates/server/` : `auth/`, `profile/` (nouveau : `set_nickname`, `fetch_profile`), `rights.rs`, `hub/`, `net/` (`handshake.rs`, `dispatch.rs`), `storage/sqlite/`, migration `0013` ; `docs/PROTOCOL.md`.
  - **Contenu** : `auth.nickname` ignoré pour une identité connue, `welcome.nickname` ; `set_nickname` (soi, un autre pour un admin), `nickname_changed`, `profile_moderated` (`nickname_changed`) ; `fetch_profile` (pseudo, rôle, date d'arrivée, nombre de messages ; statut `online` ou `null`, accroche, liens et photo vides en attendant T106 et T108) ; index `messages_by_author` ; `member_count` et `member_count_changed`.
  - **Tests** (vrai serveur) : pseudo changé puis historique relu : nouveau pseudo sur les anciens messages, le message cité, les réacteurs, les plus gros fichiers ; pseudo pris par un autre, avec une autre casse ; sa propre casse changée ; pseudo identique : rien de diffusé ; deux `set_nickname` simultanés du même pseudo ; ancien pseudo repris aussitôt par un tiers ; reconnexion avec l'ancien pseudo dans `auth`, puis avec un pseudo pris par un autre : pseudo gardé, `welcome.nickname` juste, pas d'erreur ; identité nouvelle avec un pseudo pris : `nickname_taken` ; membre sur un autre : `forbidden` ; `user_id` inconnu ; admin sur un autre : `nickname_changed` à tous, `profile_moderated` à la cible seule ; admin sur lui-même : pas de `profile_moderated` ; cible hors ligne renommée : `welcome.nickname` nouveau à son retour ; membre banni renommé par un admin ; `fetch_profile` d'un membre hors ligne, banni, inconnu, de soi ; nombre de messages après un envoi et une suppression ; réponse en moins de 50 ms pour 100 000 messages d'un auteur ; `member_count` à la première connexion d'une identité, inchangé à une reconnexion et à un bannissement.
  - **Refusé si** : l'unicité vérifiée hors transaction ; un parcours de toute la table des messages pour compter ; un pseudo écrit par `record_login` pour une identité connue.
  - **Dépend de** : T101.
  - **Fait le 18/12/2026** : la connexion ne renomme plus une identité connue et rend `welcome.nickname` ; `set_nickname` (soi, un autre pour un admin), `nickname_changed` à tous, `profile_moderated` à la cible seule ; `fetch_profile` ; migration `0013` (index `messages_by_author`) ; `member_count` et `member_count_changed`. Nouveau module `crates/server/src/profile/`, droit `Action::EditProfile` dans `rights`. Les sept autres requêtes de profil répondent encore `invalid_state`.
  - **Relecture** par un sous-agent Fable : rien de bloquant ; six points corrigés (`profile_moderated` gardé quand le renommage d'un admin est dépassé par un autre, aucune annonce du nombre de membres pour une connexion refusée par `server_full`, pseudo de la session rendu par le `Ticket`, test du plan de requête sur la requête réelle, deux tests renforcés ou ajoutés). Écartés ou reportés : voir [decisions.md](decisions.md#t102--pseudo-fiche-nombre-de-membres).
  - **Vérification** par le chef d'orchestre : `cargo fmt --all --check`, les trois `clippy`, `cargo test --workspace --no-fail-fast` : 2 801 réussis, 0 échec, 1 ignoré. Fiche d'un auteur de 100 000 messages : environ 5 ms en debug (seuil 50 ms), mesure de l'agent.
  - **Écart** : `crates/client-core/src/app/runtime/tests/admin.rs` adapté hors de la fiche (une identité importée se connecte sous son pseudo du serveur au lieu d'être refusée).
- [x] **T103** — Client : inactivité. F288 à F290, F292 (logique et source).
  - **Fichiers** : `crates/client-core/` : `presence/` (nouveau : trait `IdleSource`, doublure de test, règle `effective`), `app/interface_prefs.rs` (deux réglages) ; `crates/platform/` : `idle/` (nouveau), `lib.rs`, `Cargo.toml`.
  - **Contenu** : piste retenue par T99 ; la source des trois systèmes ; la règle pure : statut choisi, lecture (secondes, session active, verrouillée, écran en veille, indisponible), en vocal, réglages (activé, durée) → statut du moment ; les deux réglages gardés d'un lancement à l'autre. Rien n'est encore envoyé au serveur ni affiché.
  - **Tests** : règle : 14 min 59 s et 15 min ; chaque durée proposée ; retour d'activité ; écran verrouillé à 0 s d'inactivité ; écran en veille ; en vocal à 2 h d'inactivité et écran verrouillé ; sortie du vocal déjà inactif ; statut choisi « Absent », « Ne pas déranger », « Invisible » : jamais changé ; réglage décoché, écran verrouillé compris ; source indisponible ; réglages relus après écriture, fichier illisible. La source réelle de macOS : une lecture rend une valeur (test sans matériel).
  - **Refusé si** : la règle dépend de l'horloge ou du système ; un appel système dans `client-core` ; une lecture qui peut bloquer.
  - **Dépend de** : T99.
  - **Fait le 18/12/2026** : `client-core/src/presence/` (trait `IdleSource` avec `read` et `supported`, doublure `FakeIdle`, règle pure `effective`, réglages `AutoAway` et `AwayDelay`) ; `crates/platform/src/idle/` (macOS, Windows, indisponible) ; deux réglages dans `interface.json`. Ni minuterie ni vue.
  - **Relecture** par un sous-agent Fable : aucun comportement indéfini ni fuite ; cinq points corrigés (une durée lisible est gardée quand l'état de la session ne l'est pas, `supported()` distingue un système sans implémentation d'une panne passagère, test Windows qui affirme vraiment une lecture, garde sur le compteur de 32 bits, doc du trait).
  - **Vérification** par le chef d'orchestre : mêmes commandes, 2 789 réussis, 0 échec, 1 ignoré ; chaque `unsafe` porte son `// SAFETY:`.
  - **Non vérifié sur le Mac** : `idle/windows.rs` (vérifié en type hors du crate par l'agent ; la CI le compile et lance ses deux tests). États verrouillé et écran en veille : essais T99.1 à T99.8.
