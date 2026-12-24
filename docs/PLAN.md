# Disvoice — Plan d'implémentation

La spec est dans [SPEC.md](SPEC.md). Ce fichier ne contient que le travail en cours : l'architecture, l'état de reprise et les tâches qui restent. La V1.10, T153 à T163, est faite le 22/12/2026 (comme la V1.9, T140 à T152, la V1.8, T116 à T134, et sa passe de fixes, T135 à T139). La V1.12, T164 à T187, la V1.13, T188 à T201, et la V1.14, T202 à T227, sont découpées, comparées au code et ne sont pas commencées. Une tâche vérifiée et commitée est cochée, puis déplacée dans l'historique.

Les documents de suivi sont rangés par version, dans `docs/v1.x/` : `spec.md` (choix fonctionnels arrêtés avec Bastien), `exigences.md` (exigences F numérotées), `plan.md` (versions passées), `historique.md`, `decisions.md`, `recette.md`, `essais.md`. Les fichiers du même nom à la racine de `docs/` n'en sont que l'index. Les exigences numérotées (F) sont dans `exigences.md` du dossier de leur version ; [SPEC.md](SPEC.md) ne garde que l'objectif, les principes, les choix techniques, les exigences non fonctionnelles et le périmètre. Une tâche de la version en cours ne lit que ce fichier, [SPEC.md](SPEC.md) et le dossier de sa version ; une exigence F d'une version passée se retrouve par une recherche dans `docs/`.

| Fichier | Contenu |
| --- | --- |
| [HISTORIQUE.md](HISTORIQUE.md) | Tâches terminées, par version |
| [DECISIONS.md](DECISIONS.md) | Décisions prises en cours de route et mesures des prototypes, par version |
| [ESSAIS.md](ESSAIS.md) | Liste unique de ce que Bastien doit encore essayer à la main, par thème ; détail dans les pages par version |
| [RECETTE.md](RECETTE.md) | Ce qui ne se vérifie pas automatiquement, et les recettes par version |

Quand une nouvelle version commence, la section de la version terminée part dans `docs/v1.x/plan.md`.

## Versions cadrées

Choix fonctionnels arrêtés avec Bastien le 24/12/2026, dans cet ordre : [V1.12](v1.12/spec.md) (partage d'écran, mosaïque, webcam ; découpée ci-dessous, T164 à T187), [V1.13](v1.13/spec.md) (thèmes ; découpée ci-dessous, T188 à T201), [V1.14](v1.14/spec.md) (musique et vidéos YouTube ; découpée ci-dessous, T202 à T227). La V1.11 n'existe pas : « Rôles et salons » est repoussée en V1.15.

## Architecture

Workspace Cargo, un crate par responsabilité :

| Crate | Rôle |
| --- | --- |
| `crates/protocol` | Messages WebSocket (serde, JSON), types partagés, constantes. Aucune E/S. |
| `crates/server` | Binaire `disvoice-server` : config TOML, SQLite, WebSocket TLS, auth, canaux, chat, modération, relais vocal str0m. |
| `crates/client-core` | Bibliothèque sans interface : identité, connexion multi-serveurs, reconnexion, chat, transport vocal (str0m côté client), chaîne audio. |
| `crates/theme` | À partir de la V1.13 : format des thèmes et leur vérification, communs au client et au serveur. Aucune E/S. |
| `crates/music` | À partir de la V1.14 : binaire `disvoice-music`, programme de musique facultatif. Dépend de `protocol`, pas de `server`. |
| `crates/client-cli` | Binaire `disvoice-cli` : client sans interface pour les tests d'intégration, les bots et le test de charge. |
| `crates/client` | Binaire `disvoice` : interface GPUI, ne contient que de l'UI au-dessus de `client-core`. |

Décisions :

- **Signalisation** : WebSocket sur TLS (rustls), messages JSON typés par un champ `type`. JSON pour rester lisible et compatible avec le futur client web.
- **TLS** : certificat auto-signé généré au premier démarrage et gardé dans le dossier de données. Le client épingle l'empreinte (comme SSH).
- **Identité** : paire de clés Ed25519. Le serveur envoie un défi aléatoire, le client le signe. Pas de mot de passe utilisateur.
- **Stockage** : SQLite via `rusqlite` (feature `bundled`), migrations numérotées embarquées dans le binaire.
- **Vocal** : SFU str0m, un seul port UDP, offre/réponse SDP échangées sur le WebSocket. Le serveur ne décode jamais l'Opus, il relaie les paquets RTP aux autres membres du canal.
- **Audio client** : cpal → gain → annulation d'écho → réduction de bruit → détection de voix → Opus → RTP. En réception : tampon de gigue adaptatif (20–60 ms) par locuteur → Opus → volume par utilisateur → mixage → cpal.
- **Bannissement** : par identité seule. **Licence** : AGPL-3.0-or-later (choisie le 28/11/2026, fichier `LICENSE`).
- **Docker** : build multi-étapes, binaire statique (musl), image finale minimale, données dans un volume `/data`.

## Reprise — état au 24/12/2026

**V1.12 en cours** (session `/goal` du 24/12/2026, T164 à T227). Étape 93 faite : mesures dans [v1.12/decisions.md](v1.12/decisions.md). Suite : étape 94 (T166, T167).

### Avant la V1.12

**La V1.10 « Vocal » est codée et recettée sur papier** : T153 à T163 faites le 22/12/2026 (étapes 87 à 92), exigences F429 à F447, protocole 11. Version `0.10.0-beta.1` dans `Cargo.toml`, tag `v0.10.0-beta.1` posé. Recette : [v1.10/recette.md](v1.10/recette.md) ; tâches : [v1.10/historique.md](v1.10/historique.md) ; choix : [v1.10/decisions.md](v1.10/decisions.md).

**Dernier état vérifié (V1.10)** : `main` après la fusion de T163 : `cargo fmt`, les trois `clippy`, `cargo test --workspace` : 4 284 réussis, 0 échec, 1 ignoré (passage fait sur le worktree de T163, avant l'ajout de deux lignes à `.config/nextest.toml`). **CI verte sur `3e89bc6`** (run 51149745055, les neuf jobs, images Docker comprises), et avant sur le commit de T160 (run 51140127874, relancé). Pendant la version, le job macOS a été annulé cinq fois faute de runner disponible (relancé vert à chaque fois), et le job Linux a échoué deux fois sur un test instable (`a_mute_while_the_settings_are_being_written_stops_the_voice`, run 51133599781 ; `a_restart_erases_what_nothing_references`, premier passage du run 51140127874) : aucun correctif de code n'a été nécessaire. Image Docker de 24,2 Mo (arm64), serveur démarré, base neuve à la migration 23 avec l'atténuation à 70. Aucun renvoi à un dev senior sur toute la version ; un renvoi au dev junior (T162, remarque de la revue).

**F447 (micro fermé, aucune voix ne quitte la machine)** : tous ses tests existent et passent, rapprochés phrase par phrase dans la recette. Ce que la recette dit plus faible que la phrase : aucun test ne coupe le micro pendant la reconnexion d'un serveur ; client occupé, les tests de bout en bout ne jugent pas les 400 ms qui suivent la coupure (« tout de suite » n'est prouvé que dans le fil audio) ; la coupure pendant une commande lente non audio et pendant le démarrage de la chaîne n'est testée que sous Unix ; les sept façons d'ouvrir sont jouées en push-to-talk, l'ouverture par la voix n'étant vérifiée que sur la porte ; « Bob ne reçoit aucune trame » est mesuré sur ce qu'il entend, le compteur d'envoi d'Alice restant immobile.

**Revue `code-review medium` (commande intégrée à Claude Code)** : elle se lance bien depuis un sous-agent, par l'outil Skill, dans son worktree ; l'orchestrateur n'a jamais eu à la lancer lui-même. À T153 comme à T156, le dev l'a lancée après `git add -N .`, donc nouveaux fichiers dans le diff. Son rapport ne liste pas les fichiers lus : à T153 rien ne prouve qu'elle a couvert les six nouveaux fichiers (ses deux remarques visent un fichier modifié) ; à T156, deux de ses quatre remarques visent des fichiers nouveaux. Sur la version, elle a rendu des remarques fondées à chaque tâche sauf T161. Pour une tâche simple (T162), un agent Opus en effort `medium` la lance sur le worktree du dev junior : cela marche aussi.

**Écarts à la boucle** : `main` a été poussé après chaque tâche et non une fois par étape, pour lancer la tâche suivante sans attendre (T154 pendant T157, T155 et T161 pendant T159, T162 pendant T160). Deux retouches faites par l'orchestrateur lui-même : un `_ =>` sur `ServerMessage` remplacé par un `if let` (T159, `servers/link/online.rs`), et deux lignes de `.config/nextest.toml`.

**Rien de la V1.10 n'a été entendu ni vu à l'écran** : 28 essais dans [v1.10/essais.md](v1.10/essais.md), rangés dans [ESSAIS.md](ESSAIS.md) (section 11 sexies). Choix à valider : les 34 de cadrage (P, M, E) et X1 à X25 ; à regarder d'abord : M1, P1, P9, X12 (l'alerte ne se voit que dans la barre d'appel, pas dans le panneau du bas, contre la lettre de F445), X4 (fondu d'entrée de 10 ms à l'ouverture du micro), X20 (tracé du mégaphone repris de Lucide, licence ISC), X23.

**Limites connues de la V1.10** (détail dans [v1.10/historique.md](v1.10/historique.md) et [v1.10/recette.md](v1.10/recette.md)) : touche de parole prioritaire relâchée pendant que la boucle du client est occupée, la fin n'atteint le serveur qu'une fois la boucle libre et les autres restent baissés d'ici là ; à l'arrivée dans un canal pendant une parole prioritaire, les autres peuvent être entendus à plein un court instant ; liaison audio perdue sans fermeture propre, la parole prioritaire dure jusqu'à l'expiration ICE (15 à 20 s, non mesuré) ; en réduction de bruit « Avancée », le premier bloc d'après une ouverture attend la purge du réducteur sur le fil qui alimente aussi le haut-parleur (effet audible non mesuré) ; une alerte micro coupé est perdue si le dernier autre participant part juste avant son traitement ; à la toute première entrée en vocal, la chaîne démarre « non coupée par un admin » jusqu'à la réponse du serveur.

**Défaut antérieur confirmé par T155, à corriger par T172 pour tous les réglages (décision de Bastien, 24/12/2026)** : au premier démarrage sur une base neuve avec un fichier miroir, les réglages du fichier sont perdus et le fichier est réécrit avec les valeurs par défaut (`mirror/startup.rs::empty_like`) ; évité pour `link_previews` et pour l'atténuation seulement. **Corrigé au passage** : `client-core` avec la seule feature `audio` ne compilait plus depuis T159 (import corrigé par T163 ; ni la CI ni la boucle ne couvrent cette configuration).

**La V1.9 « Aperçus de liens » est codée et recettée sur papier** : T140 à T152 faites (étapes 80 à 86, le 21 et le 22/12/2026), exigences F381 à F428, protocole 10. Version `0.9.0-beta.1` dans `Cargo.toml`, tag `v0.9.0-beta.1` posé. Recette : [v1.9/recette.md](v1.9/recette.md) ; tâches : [v1.9/historique.md](v1.9/historique.md) ; choix : [v1.9/decisions.md](v1.9/decisions.md).

**Dernier état vérifié (V1.9)** : `main` à `7f57417` (recette T152) : `cargo fmt`, les trois `clippy`, `cargo test --workspace` : 4 094 réussis, 0 échec, 1 ignoré ; **CI verte sur `7f57417`** (run 50954279414, les six jobs), et avant sur `202b2e4`, `a652c85`, `3862019`, `6629b24`, `df441e2`, `b353b6d`. Le run de `202b2e4` (50881189585) avait d'abord échoué faute de runner macOS, relancé vert. Image Docker de 24,1 Mo (arm64). Un seul renvoi au dev sur toute la version (T146 : plafonds par domaine et domaines fermés non appliqués aux redirections ni aux miniatures, test de migration en échec).

**Rien de la V1.9 n'a été vu à l'écran ni essayé contre un vrai site** : trente-sept essais dans [v1.9/essais.md](v1.9/essais.md), rangés dans [ESSAIS.md](ESSAIS.md) (section 11 quinquies). Seul le prototype T140 a contacté de vrais sites. Choix à valider : les 34 de cadrage, P1, P2, P4, P6 et X1 à X20 ; le plus lourd est X20 (mémoire résidente de +145,2 Mio pour un JPEG progressif CMYK au plafond de décodage, tas à +97,9 Mio pour une cible de 128).

**Limites connues de la V1.9** : le test de F427 ne prouve pas grand-chose pour le lien qui reçoit l'aperçu ; une échéance atteinte pendant la résolution du nom d'une redirection est comptée contre le domaine précédent ; F416 et le code divergent sur un titre vide (pas d'aperçu, comme F384) ; `mirror/startup.rs::empty_like` copierait les autres réglages du fichier au premier démarrage sur une base neuve (relevé par T148, non vérifié). Détail dans [v1.9/recette.md](v1.9/recette.md).

**Disque** : le 22/12/2026, `target/debug/build` du dépôt principal pesait 260 Go et `target/*/incremental` 63 Go ; les deux ont été supprimés (régénérables), ainsi que 19 anciens worktrees d'agents déjà fusionnés. `scripts/clean-worktrees.sh` ne regarde pas le `target/` principal : à surveiller au début d'une session (`df -h`). Restent les worktrees `proto/v1.4` et `proto/v1.6`.

**Branche `proto/v1.9`** (prototype T140, `c43fe5d`) : poussée, jamais fusionnée.

**La V1.8 « Rester joignable » est codée et recettée sur papier** : T116 à T134 faites (étapes 68 à 77), exigences F315 à F378, protocole 9. Version `0.8.0-beta.2` dans `Cargo.toml` depuis la passe de fixes du 20/12/2026 (T135 à T139 : exigences F319, F322, F339, F344, F349, F351, F358 modifiées, F379 et F380 ajoutées ; protocole toujours 9, avec l'état `refused` en plus), tag `v0.8.0-beta.2` posé. Recette : [v1.8/recette.md](v1.8/recette.md) ; tâches : [v1.8/historique.md](v1.8/historique.md) ; choix : [v1.8/decisions.md](v1.8/decisions.md) ; plan : [v1.8/plan.md](v1.8/plan.md). Les plans des versions passées sont dans `docs/v1.x/plan.md`.

**Aucun essai à la main n'est fait** : une seule séance à prévoir, liste dans [ESSAIS.md](ESSAIS.md) (section 11 quater) et ordre dans [v1.8/essais.md](v1.8/essais.md) (67 essais). Les 59 « Choix à valider (V1.8) » et ceux pris en route (« à valider par Bastien » dans [v1.8/decisions.md](v1.8/decisions.md)) attendent Bastien.

**Dernier état vérifié** : `main` après la passe de fixes (`0.8.0-beta.2`) : `cargo fmt`, les trois `clippy`, `cargo test --workspace` : 3 753 réussis, 0 échec, 1 ignoré ; CI verte sur `3549e1f` (T135, T137, T138 ; run 50648211716) et sur `2f6eb81` (T136 et version ; run 50651710270). Avant la passe : `main` à `6e76e74` (recette T134) : `cargo fmt`, les trois `clippy`, `cargo test --workspace` : 3 726 réussis, 0 échec, 1 ignoré. CI : verte sur `5a61736` ; en échec sur `800cb9a` (T133) par le seul test `the_autostart_box_reads_and_sets_the_system`, corrigé depuis (`721ea99`) ; en échec sur `6e76e74` par manque de place sur le disque du runner Linux, tests passés ; **verte sur `af7b245`** (run 50580038139), qui libère de la place avant les compilations du job Linux. Recette T134 : voir les résultats de [v1.8/recette.md](v1.8/recette.md#résultats) ; image Docker de 21,3 Mo (arm64).

**Code jamais exécuté** : les notifications et l'icône sous Windows (compilées par la CI seulement) ; aucune notification réelle émise sous macOS ; icône, pastille, fenêtre cachée et lancement au démarrage vus seulement dans les prototypes T116 et T118, pas dans le client livré.

**Tests instables sous charge**, réussis relancés seuls (pendant la V1.9 : le délai vocal, `a_cap_changed_by_the_configuration_applies_live` et `a_place_set_to_all_notifies_and_its_level_survives_a_relaunch`, nouveau ; `hostile_pages_of_one_mib_are_read_in_bounded_linear_time` a été durci par T146) : `software_delay_of_the_voice_chain_stays_under_80_ms`, `a_viewer_switches_from_one_share_to_another`, `the_mic_test_records_the_processed_voice_and_sends_nothing`, `a_cap_changed_by_the_configuration_applies_live`, `advanced_noise_reduction_is_applied_mid_call_by_the_full_engine`, `changed_certificate_raises_the_alert_then_trust_reconnects` ; pendant la V1.10 : `the_server_answers_during_a_decode` (50,7 ms pour une limite de 50) et, sur la CI Linux, `a_mute_while_the_settings_are_being_written_stops_the_voice` (run 51133599781, témoin « la voix part, micro ouvert » dépassé ; cause non prouvée), tous deux rangés dans le groupe `load-sensitive` de nextest avec les tests de `closed_mic_busy`. Sur la CI Linux, `a_restart_erases_what_nothing_references` a échoué une fois (run 50543552480 : 2 fichiers au lieu de 3 ; cause non prouvée, course supposée à l'arrêt du serveur). `a_profile_with_100_000_messages_answers_in_less_than_50_ms` était une vraie régression, corrigée (`5a61736`, index couvrant). `the_autostart_box_reads_and_sets_the_system` était un défaut du test (le faux système n'était relu qu'à un nouvel écran), corrigé le 20/12/2026.

**Branche `proto/v1.8`** (exemples des prototypes T116 à T118) : non fusionnée, PR brouillon [smbpunt/disvoice#5](https://github.com/smbpunt/disvoice/pull/5) ; sa dernière CI est verte (run 50504991007, relue le 20/12/2026).

**Limites connues de la V1.8** : listées dans [v1.8/decisions.md](v1.8/decisions.md) et dans « Limites connues (V1.8) » de [PROTOCOL.md](PROTOCOL.md).

**La V1.7** : tag `v0.7.0-beta.1` posé sur son commit de recette ; recette [v1.7/recette.md](v1.7/recette.md). **Tags plus anciens** : `v0.6.0-beta.3` sur `2e4f814` (release complète). `0.6.0-beta.4` n'a jamais eu de tag. **T93** (mémoire des GIF animés, R8 de la V1.6) reste à lancer à part, machine libre. T100 reste ouverte jusqu'à l'essai T114.1.

**Reste à Bastien** :

- la séance d'essais de la V1.10 (section 11 sexies de [ESSAIS.md](ESSAIS.md) ; trois postes dont deux admins, un partage avec son, un micro Bluetooth) et ses choix à valider ;
- décider du défaut du premier démarrage avec un fichier miroir (voir plus haut) ;
- la séance d'essais de la V1.9 (section 11 quinquies de [ESSAIS.md](ESSAIS.md)) et ses choix à valider, X20 d'abord ;
- committer ses notes d'essais du 21/12/2026 (`docs/ESSAIS.md` et `docs/v1.8/essais.md`, laissées non commitées) ;
- les 17 essais de la passe de fixes (T135.1 à T138.4), Windows 11 en « Ne pas déranger » d'abord (T138.1) ;
- la séance d'essais à la main de la V1.8, puis celle de la V1.7 ([v1.7/essais.md](v1.7/essais.md), 60 essais) et la suite des versions précédentes : tout est dans [ESSAIS.md](ESSAIS.md) ;
- les choix à valider de la V1.8, de la V1.7 (X4 à X14 et les 46 choix de cadrage) et des versions précédentes ([ESSAIS.md](ESSAIS.md), « Choix à valider ») ;
- `[profile] photos = false` du fichier : le code l'applique à chaud (`provisioning/apply.rs`, relevé du 19/12/2026), contrairement à la note T108 de [v1.7/decisions.md](v1.7/decisions.md) ; l'essai T108.3 le confirmera pour le fichier ;
- les icônes de site sont dessinées à la main (X8 de la V1.7) : les remplacer par celles de Simple Icons demande son accord pour le téléchargement.

**Script de vérification** de l'orchestrateur : `.claude/verify.sh <worktree> <journal>` (hors dépôt), à lancer par `zsh`.

**À savoir pour la suite** :

- après chaque fusion : `cargo clippy -p disvoice-bot -p disvoice-mcp --all-targets -- -D warnings`, `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings`, puis `gh run list --branch main`. `cargo test --workspace` ne voit pas ces configurations ;
- le worktree d'un dev part de `origin/main`, pas du `main` local : pousser `main` avant de lancer un dev ;
- la CI ne se lance pas pour un push qui ne touche que `docs/` ou des `.md` (`paths-ignore` de `ci.yml`) : la CI à lire est alors celle du dernier commit de code ;
- macOS a son propre workflow (`ci-macos.yml`, « CI macOS ») et ne bloque plus rien : la release sort avec le serveur et le `.zip` Windows, le `.dmg` s'y ajoute quand il est prêt. Faute de runner macOS, relancer les jobs en échec ;
- le code Windows de `crates/platform` et de `crates/client` ne se compile pas sur le Mac : seule la CI le vérifie ;
- aucune mesure du client ne peut tourner pendant que Bastien utilise la machine (fenêtre recouverte non dessinée) ;
- le serveur n'attend pas la fin des sessions à l'arrêt : un test ne doit rien affirmer sur le disque juste après `shutdown()`.

La V1.10 est dans [v1.10/plan.md](v1.10/plan.md). La V1.9 est dans [v1.9/plan.md](v1.9/plan.md). La V1.8 est dans [v1.8/plan.md](v1.8/plan.md). La V1.7 est dans [v1.7/plan.md](v1.7/plan.md).

## Passe de fixes V1.8 (étapes 78 et 79)

Faite le 20/12/2026 : T135 à T139, les six points « À corriger » de la séance Windows. Détail dans [v1.8/historique.md](v1.8/historique.md), choix dans [v1.8/decisions.md](v1.8/decisions.md) (« passe de fixes »), essais T135.1 à T138.4 dans [v1.8/essais.md](v1.8/essais.md).

## V1.12

« Partage d'écran et vidéo » : lanceur de partage, vue de son propre partage, mosaïque, webcam, menus déroulants. Exigences F448 à F489 de [v1.12/exigences.md](v1.12/exigences.md) ; F65, F76, F90, F117, F118, F120 à F125, F129, F136, F154, F181, F185, F262 et F357 étendues ou modifiées. Choix fonctionnels arrêtés : `docs/v1.12/spec.md`, qui fait foi. Choix techniques et choix de cadrage, revus par Bastien le 24/12/2026 : [v1.12/decisions.md](v1.12/decisions.md). Protocole 12, décrit ci-dessous et écrit dans [PROTOCOL.md](PROTOCOL.md) par T166. Version visée à la fin : `0.12.0-beta.1` (la V1.11 n'existe pas).

Le premier jet a été comparé au code et à la documentation le 24/12/2026 : ce qui a changé et pourquoi est dans [v1.12/decisions.md](v1.12/decisions.md). F487, F488, T184 et T186 viennent de là, F489 et T187 des réponses de Bastien ; les numéros de départ n'ont pas bougé, donc l'ordre des tâches est celui du tableau, pas celui des numéros.

F474 (le serveur ne croit pas le client) et F486 (rien ne part sans accord) sont exigées avec leurs tests : les tâches qui les portent ne sont finies que s'ils existent tous et passent.

**Consigne de Bastien (24/12/2026)** : un cas fonctionnel non prévu se tranche au plus logique, se note dans `docs/v1.12/decisions.md` et se signale à la fin ; un problème technique critique arrête la tâche et se demande. Aucune maquette à valider. Une mesure de consommation dépassée se note, sans rien bloquer.

### Architecture V1.12

Pas de nouveau crate, pas de nouveau binaire, pas de nouveau port. Une dépendance pour les caméras de macOS (`objc2-av-foundation`), et `socket2` seulement si T164 le demande. Le serveur ne décode toujours rien.

- **Ce qui existe déjà, et ce qui piège** : relevé et analyse du 24/12/2026 dans [v1.12/decisions.md](v1.12/decisions.md).
- **Protocole** (`crates/protocol`) : `types/video.rs` (définitions, limites, vues, rôles de piste) et `messages/video.rs` (les deux sous-enums de la version) ; `types/share.rs` garde droits et sources ; `h264.rs` reçoit le lecteur de SPS, pur, aujourd'hui dans `platform/share/windows/h264/sps.rs`.
- **Serveur, règles** : `voice/shares.rs` garde les partages ; `voice/webcams.rs` (nouveau, pur) les webcams et leur nombre ; `voice/views.rs` (nouveau, pur) la liste des vues de chacun, les versions voulues et les spectateurs d'un partage. `Shares::watching` disparaît.
- **Serveur, relais** (`voice/screen/`) : `Fanout` raisonne par flux (personne, genre, version) au lieu de par partageur ; image clé, trou et plafond sont propres à chaque flux. `limits.rs` (nouveau, pur) juge taille, rythme et débit ; `fit.rs` (nouveau, pur) choisit ce qui baisse pour un spectateur trop lent. `peer.rs` tient les pistes par rôle.
- **Serveur, droits et réglages** : `rights/video.rs` (nouveau) ; migration `0024` (colonnes de `settings`, colonne `webcam` des canaux) ; chemin de la configuration sur le modèle de l'atténuation ; `voice/video_requests.rs` (nouveau). `hub/scope.rs` gagne « une personne et les admins ». Une seule fonction arrête toutes les vidéos de quelqu'un, partage et webcam.
- **Système** (`crates/platform`) : `share/` garde le sélecteur du système sous macOS, qui doit pouvoir se rouvrir pendant un partage, et rend les vignettes sous Windows, avec des clés de source stables ; `window/` dit si une fenêtre est visible (macOS) ; `camera/` (nouveau, `macos/`, `windows/`, `unavailable`) liste et ouvre les caméras.
- **Client, session** (`client-core/voice/screen_transport`) : pistes par rôle, emplacements de réception, une file par vidéo reçue.
- **Client, envoi** (`client-core/media`) : `sender/hub.rs` (nouveau), le distributeur : une source remplaçable, une horloge commune, la dernière image gardée, vers l'aperçu et une ou deux versions encodées ; `sender/light.rs` réduit l'image, `pacing/split.rs` (nouveau, pur) partage le débit montant ; `preview.rs` (nouveau) publie l'image captée, pour le lanceur et pour mon propre partage.
- **Client, réception** : un décodeur et un fil par vidéo, ouverts hors de la boucle du client ; la socket vidéo se lit par lots ; `audio/shares.rs` (nouveau) tient les 3 voies de son.
- **Client, modèle** (`client-core/app`) : `model/launcher.rs`, `model/webcam.rs`, `model/mosaic.rs`, `model/video_admin.rs` (nouveaux) ; `app/video_plan.rs` (nouveau, pur) : la seule règle qui dit, pour chaque vidéo, pleine, légère ou coupée, et si elle s'entend. Le modèle en tire `set_video_views` et le plan audio. Chaque action de l'interface nomme sa vidéo (personne, genre). La taille affichée remonte par une intention de dessin (`reports_drawing`), seulement quand un seuil est franchi.
- **Client, interface** (`crates/client`) : `views/viewer.rs` reste la seule couche qui peint des vidéos, à plusieurs rectangles, chacun avec sa zone visible ; `views/select.rs` (menu déroulant), `views/launcher.rs` et `views/launcher/`, `views/mosaic.rs`, `views/webcam.rs`, `views/bubble.rs`, `views/admin_video.rs` ; `share_picker.rs` disparaît.
- **Traduction** : `i18n/video.rs` (nouveau), et les catalogues existants (`share`, `cues`, `admin`).

### Protocole 12

- **Types** : `VideoDefinition` = `p480` | `p720` | `p1080` | `p1440` ; `FrameRate` = 30 | 60 ; `WebcamBitrate` (500 à 6 000 kbit/s) ; `WebcamsPerChannel` (1 à 16) ; `VideoKind` = `share` | `webcam` ; `VideoVersion` = `full` | `light` ; `VideoSlot` (0 à 18 : 0 à 2 avec son, pour les partages ; 3 à 18 sans son, pour les webcams).
- **`VideoLimits`** : `{ share_definition, share_frame_rate, share_bitrate, webcam_definition, webcam_bitrate, webcams_per_channel }`. Il remplace `share_max_bitrate` dans `ServerSnapshot`.
- **`TrackRole`** : `share_full`, `share_light`, `share_audio`, `webcam_full`, `webcam_light`, `view { slot }`, `view_audio { slot }`. `sdp_offer` de la session `screen` porte `tracks: [{ mid, role }]`, une entrée par ligne active.
- **`VideoView`** : `{ slot, mark, user_id, kind, version: "full" | "light" | "paused", audio: "on" | "off" }`. `audio: "on"` n'est accepté que pour un partage non coupé. `mark` (0 à 255) change chaque fois que l'emplacement change de vidéo ; le serveur l'écrit sur les images et les sons relayés (extension d'en-tête RTP), et le client jette ce qui n'a pas le bon.
- **Instantané** : `video_limits`, `webcams: [{ user_id, channel_id }]` ; `ChannelKind` vocal gagne `webcam: SharePolicy` (avec T172, qui l'écrit en base : avant, la valeur serait acceptée puis perdue).
- **Client → serveur**, sous `ClientMessage::Video(VideoRequest)` :
  - `update_share { source, audio }` : mon partage change de source ; ne touche ni aux vues ni à la place parmi les 3 ;
  - `start_webcam` ; `stop_webcam { user_id }` (la mienne, ou celle d'un autre pour un admin) ;
  - `set_video_views { views }` : la liste complète, 19 au plus ; vide, on ne regarde plus rien. Elle remplace `watch_share` et `unwatch_share`, retirés ;
  - `set_channel_webcam { channel_id, policy }` (avec T172), `set_video_limits { limits }` (admin).
- **Serveur → client**, sous `ServerMessage::Video(VideoEvent)` :
  - `share_updated { share }`, `webcam_started { user_id, channel_id }`, `webcam_stopped { user_id, channel_id, reason: ShareStopReason }`, à ceux qui voient le canal ;
  - `video_versions_wanted { kind, versions }`, à celui qui envoie seulement ; une liste vide arrête aussi le son ;
  - `video_views_served { views }`, à un spectateur dont le serveur baisse ou remonte les vidéos (F487) : version réellement servie par emplacement ;
  - `share_watchers { user_id, watchers }`, au partageur et aux admins qui voient le canal ; envoyé aussi à un admin qui se connecte ou vient d'être nommé ;
  - `video_limits_changed { limits }`, à tous ; remplace `share_bitrate_changed`.
- **Refus** : `forbidden` (droit), `webcam_limit_reached` (nouveau code), `invalid_state` (hors vocal, vidéo déjà allumée, vue sur moi-même, emplacement ou vidéo en double, son sur une webcam, partage sur un emplacement de webcam ou l'inverse), `not_found` (`update_share` ou `stop_webcam` sans vidéo). Une liste de vues refusée ne change rien. Une vue sur une vidéo absente du canal est ignorée sans refus. Une vue sur un emplacement pas encore négocié est acceptée et servie dès que sa piste s'ouvre.
- **Règles d'usage** : une seule `set_video_views` en vol ; renvoyée quand la session `screen` se rouvre et à chaque vidéo qui démarre ou s'arrête ; un numéro de vue neuf à chaque changement de vidéo sur un emplacement.

### Prototypes et replis

Code jetable, branche `proto/v1.12`, jamais fusionnée ; seules les mesures entrent dans [v1.12/decisions.md](v1.12/decisions.md). Le générateur de charge à plusieurs pistes de T164 est repris par T182. Les parties à faire à la main ne bloquent aucune tâche (règle du 29/11/2026) : le code part sur le choix principal, et l'essai est rangé dans `essais.md`.

Les seuils sans renvoi à une exigence sont des propositions : un dépassement se note et se discute, sauf pour la voix.

**T164 — relais du serveur.** Niveau : dev senior. Automatique, faux flux, sans fenêtre. Sur ce Mac et dans un conteneur Linux (le serveur livré tourne sous Linux ; une vraie carte réseau reste à essayer).

| | Ce qu'on mesure | Attendu | Repli |
| --- | --- | --- | --- |
| (a) Charge | 16 webcams à 1,5 Mbit/s, chacun reçoit les 15 autres, plus un spectateur qui en voit 16 ; puis 3 partages à 6 Mbit/s en plus ; 50 clients audio en même temps ; images clés demandées toutes ensemble. Processeur, mémoire, délai de la voix, pertes, envois refusés par la socket. | Voix : 0 perte, moins de 5 ms au p95, aucun envoi refusé. Tâche `screen` sous 70 % d'un cœur. Débit : noté. | Dans l'ordre : tampons agrandis, envois lissés, tâche `screen` répartie par spectateur (par canal n'aide pas : tout le monde est dans le même). Si la voix souffre encore : s'arrêter et demander. |
| (b) Pistes | Offre à 27 lignes `m=`, pistes ajoutées par groupe, 100 changements de version, 100 changements de source sur un même emplacement, avec 100 ms de gigue, puis chez un spectateur bridé avec `enable_bwe` et des renvois ; images et sons marqués. | SDP sous 48 Kio et message sous 64 Kio ; aucune renégociation ; première image en moins de 500 ms au p95 ; aucune image de l'ancienne source montrée après l'échange. | Limite du SDP relevée ; sans marque possible, un emplacement n'est repris qu'après 5 secondes. |
| (c) Débit montant | Lien limité à 3, 6 puis 12 Mbit/s ; version légère seule 30 s, puis pleine, avec `set_bitrate`. | Plein débit en moins de 3 s, sans perte durable. | Montée par paliers. |
| (d) Spectateur lent | Un spectateur bridé à 5 Mbit/s parmi 15 ; `enable_bwe` et `set_bitrate(minimum, désiré)` côté serveur, lien baissé puis remonté ; estimation de départ à choisir. | Les autres : pas plus d'une image clé de plus toutes les 2 s. Estimation stable en 5 s, à la baisse comme à la remontée. | Règle fixe d'après les pertes, sans estimation. |

**T165 — système et affichage.** Niveau : dev senior. Deux parties, rendues séparément.

*Automatique, sur ce Mac, machine libre pour l'affichage :*

| | Ce qu'on mesure | Attendu | Repli |
| --- | --- | --- | --- |
| (a) Affichage | 3 partages en 1080p et 15 webcams en 720p décodés et affichés 10 minutes par la vraie couche vidéo, puis en version légère. Processeur, mémoire, images perdues, temps du fil de l'interface. | Mémoire stable ; fil de l'interface sous 8 ms au p95. | Copie faite hors de ce fil ; webcams en version légère au-delà d'un nombre mesuré ; affichage à 15 images par seconde. |
| (b) Encodeurs | 4 encodages en même temps (partage 1440p60 et 540p15, webcam 1080p30 et 360p15), 5 minutes ; réduction de l'image par le processeur. | Les 4 tiennent leur rythme ; réduction sous 5 ms. | Version légère encodée par le processeur. |
| (c) Source immobile et bascule | Une source qui ne donne qu'une image, puis un spectateur ; deux captures ouvertes pendant un changement de source. | Première image en moins de 500 ms ; trou de moins de 500 ms à la bascule. | Encodeurs gardés au repos. |
| (d) Fil audio | 3 sons de partage et 16 voix mélangés. | Un pas sous 5 ms au p99. | Sons de partage décodés dans un autre fil. |

*À la main, par Bastien, un petit programme par essai, sans bloquer les tâches :*

| | Ce qu'on regarde | Attendu | Si ce n'est pas le cas |
| --- | --- | --- | --- |
| (e) Sélecteur de macOS | Depuis le `.app` signé : aperçu après le choix, sélecteur rouvert pendant un partage, puis annulé. | Aucune demande d'« Enregistrement de l'écran » ; l'ancien partage continue. | S'arrêter et demander : la décision de Bastien repose dessus. |
| (f) Décodage et affichage sous Windows | Les flux de (a) et les 4 encodages de (b). | Processeur sous 50 %, aucune image perdue en version légère. | Décodage par la carte graphique, puis webcams toujours légères. |
| (g) Plein écran | Mac et PC à deux écrans : ouverture, retour à Disvoice sans quitter, puis Disvoice recouvert par une autre application, bouton du système, changement d'écran ; essais T87.6 à T87.8 refaits. | Fenêtre cachée ou visible reconnue en moins de 500 ms. | macOS : ordre d'activation des fenêtres. Windows : s'arrêter et demander. |
| (h) Caméras | macOS : première image, voyant éteint à la fermeture. Windows : de même. | Image en moins de 2 s. | S'arrêter et demander. |

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 93 | T164 — prototype : relais | T165 — prototype : système et affichage |
| 94 | T166 — protocole 12 | T167 — client : menu déroulant |
| 95 | T168 — serveur : vues, versions, contrôle des images | T169 — système : sources et vignettes |
| 96 | T170 — serveur : webcams et spectateurs | T171 — client : session et envoi du partage |
| 97 | T172 — serveur : limites et configuration | T173 — client : réception de plusieurs vidéos |
| 98 | T184 — serveur : spectateur trop lent | T186 — client : envoi de la webcam |
| 99 | T174 — système : caméras | T175 — client : mosaïque |
| 100 | T176 — client : lanceur | T177 — client : fenêtres et plein écran |
| 101 | T178 — client : pendant le partage | T179 — client : webcams dans l'appel |
| 102 | T180 — client : réglages d'admin | T187 — client : pas de veille |
| 103 | T181 — client : menus déroulants ailleurs | T182 — outils, charge et documentation |
| 104 | T183 — recette V1.12 et version `0.12.0-beta.1` | — |

Les règles des étapes à deux agents s'appliquent (un worktree par agent, branche `v1.12/tNNN`). Aucune tâche ne dépend d'une tâche de sa propre étape. Une tâche en deux livraisons (a, b) donne deux fusions, chacune avec sa CI verte. T183 va à un dev senior, l'orchestrateur vérifiant la recette. Croisements connus :

- Étape 94 : catalogues `i18n/` seulement. T167 ne touche ni `share_picker.rs`, supprimé par T176, ni les écrans d'admin, laissés à T181.
- Étape 95 : T168 déplace le lecteur de SPS hors de `platform/share/windows/h264/` ; T169 ne touche pas à ce dossier.
- Étape 97 : T172 ajoute `webcam` à `ChannelKind`, donc retouche les endroits de `client-core` qui le construisent ; T173 n'y va pas.
- Étape 98 : `video_views_served` ajoute un `match` dans `client-core`, seul fichier du client touché par T184.
- Étape 100 : `views/call_bar.rs` à T176, `views/viewer.rs` et `app/viewer_window.rs` à T177. L'aperçu du lanceur passe par la table de rectangles écrite par T175.
- Étape 101 : `views/viewer.rs`, `views/mosaic.rs` et `app/model/webcam.rs` : T178 a l'envoi, T179 l'affichage. T179 fusionne en second.
- Étape 102 : T187 ne touche ni aux écrans d'administration ni au modèle de T180.
- Étape 103 : T182 ne touche pas à `crates/client`.

**Niveaux** : T166, T168, T170 à T176, T184 et T186 sont **sensibles** (protocole, serveur, droits, base, son ; T174 à T176 et T186 parce qu'elles portent F486 ou la règle qui décide de ce qui s'entend). T167, T169, T177 à T180, T182 et T187 sont **normales** ; pour T177, l'orchestrateur lit en plus le diff de `video_plan`. T181 est **simple**.

**Windows** ne se compile pas sur ce Mac : T169, T174 et T187 passent par une PR brouillon pour avoir la CI. **Fichiers proches de 400 lignes** (relevé des décisions) : chaque tâche découpe ceux qu'elle touche avant d'y ajouter.

### Tâches

T164 et T165 (prototypes) sont faites : [v1.12/historique.md](v1.12/historique.md).

- [ ] **T166** — Protocole 12 (sensible).
  - Types, messages, version 12, `PROTOCOL.md` ; rôles dans l'offre et leur contrôle côté serveur, réduits aux pistes d'aujourd'hui ; `watch_share`, `unwatch_share`, `share_bitrate_changed` et `share_max_bitrate` retirés ; `match` exhaustifs complétés (client, bot, ligne de commande, serveur). Les limites nouvelles valent leur défaut jusqu'à T172.
  - Le comportement ne change pas : le client regarde toujours un seul partage, par `set_video_views` à une vue pleine sur l'emplacement 0, et le serveur en refuse plus d'une jusqu'à T168. Les autres requêtes répondent `invalid_state` jusqu'à leur tâche.
  - Exigences : types et messages de F456, F460, F468 à F473, F477, F487. Tests : bornes de chaque type, forme JSON de chaque message, offre dont le rôle ne va pas avec le sens refusée, partage regardé de bout en bout comme avant.
- [ ] **T167** — Client : menu déroulant (normale).
  - `views/select.rs` au-dessus de `floating_menu` ; un seul menu ouvert, tenu par le modèle ; gpui le garde dans la fenêtre, une fonction pure ne calcule que sa hauteur. Clavier une fois ouvert, Échap traité en premier, valeur hors liste affichée. Jamais dans un élément déjà flottant (carte de membre) : gpui s'arrête.
  - Exigences : F484. Tests : ouverture, choix, fermeture sans effet, clavier, liste vide, valeur hors liste, Échap qui ne ferme que le menu.
- [ ] **T168** — Serveur : vues, versions, contrôle des images (sensible, après T164). Deux livraisons.
  - (a) `voice/views.rs`, `Fanout` par flux, pistes par rôle, ancienne version gardée jusqu'à l'image clé de la nouvelle, son lié au partage et non à la version, images et sons marqués du numéro de vue, `video_versions_wanted`, `update_share`, limite d'images clés par spectateur.
  - (b) Lecteur de SPS dans `crates/protocol`, `limits.rs`, vrai SPS dans les fausses images des tests et du test de charge.
  - Exigences : F456, F461, F465, F466, F468 (serveur), F474 (partages et version légère). Tests : ceux de F474 sur les partages, trois partages vus à la fois par un même client, passage de version sans renégociation ni trou de son, version arrêtée quand plus personne ne la reçoit, vue en pause qui ne reçoit rien puis repart d'une image clé, vue sur une vidéo absente ignorée, spectateur qui perd des images sans effet sur les autres, source qui répète une image par seconde et dont la première image clé se perd.
- [ ] **T169** — Système : sources et vignettes (normale, après T165).
  - Windows : vignettes, clés stables, fenêtres réduites retirées (le test `minimized_windows_are_listed_and_marked` est remplacé), fenêtre figée sans effet sur les autres. macOS : sélecteur ouvert sur les écrans ou sur les fenêtres, sans celles de Disvoice, rouvert pendant un partage, réponse tardive ignorée, fenêtre fermée signalée (`on_inactive`). Ouvrir une source ne ferme pas la précédente.
  - Exigences : F448 (sélecteur de macOS), F451, F452 (système), F456 (deux sources ouvertes). Tests : tri, filtre et clés en fonctions pures, compilés partout ; deux faux sélecteurs pour T176, un par système. Essais à la main : sélecteur de macOS ouvert, annulé, rouvert pendant un partage ; vignettes et bordure sous Windows.
- [ ] **T170** — Serveur : webcams et spectateurs (sensible).
  - `voice/webcams.rs`, `rights/video.rs`, une fonction commune qui arrête les vidéos de quelqu'un, appelée sur chaque départ ; extinction par un admin ; `share_watchers` à la bonne audience, `Scope` complété ; webcams dans le relais et dans `may_open`. Droit du canal « tout le monde » jusqu'à T172.
  - Exigences : F457, F460, F470, F474 (webcams), F476, F477. Tests avec un vrai serveur : 8 webcams puis refus de la neuvième, webcam et partage d'une même personne, chaque cause d'arrêt de F476, liste des spectateurs jamais reçue par un membre qui n'est pas le partageur, admin nommé puis rétrogradé.
- [ ] **T171** — Client : session et envoi du partage (sensible). Deux livraisons.
  - (a) Pistes par rôle et par groupe, signaux propres à chaque version, `set_bitrate`, ordres hors de la file des images, liste des vues renvoyée à la réouverture.
  - (b) Distributeur (horloge, dernière image réencodée à la demande et répétée une fois par seconde, numéro de source), une ou deux versions encodées à la demande, réduction d'image, partage du débit, source et qualité remplacées en direct, image captée publiée pour l'aperçu. Trait `CameraSource` et sa fausse caméra, pour T174 et T186.
  - Exigences : F456, F459 (image), F468 (client), F486 (envoi du partage). Tests : fausses sources, dont une lente, une en échec, une immobile et un encodeur qui rend une image en retard ; aucune image de l'ancienne source après la nouvelle, sur les deux versions ; fenêtre immobile partagée depuis l'aperçu, première image clé perdue puis reçue ; remplacement après 10 minutes de partage simulées, image et son ; une version encodée seulement si voulue ; répartition du débit ; bout en bout avec le vrai serveur.
- [ ] **T172** — Serveur : limites et configuration (sensible).
  - Migration `0024`, `webcam` dans `ChannelKind` et `set_channel_webcam`, chemin complet du fichier (lecture, écriture, comparaison, plan, application à chaud, miroir), `set_video_limits`, `video_limits_changed`, webcams éteintes quand le droit part, `crates/server/config/disvoice.toml` commenté. L'annonce d'une limite et sa prise en compte par le relais passent dans le même tour, comme l'atténuation (`Announcements::in_turn`). Au premier démarrage, tous les réglages du fichier sont repris, anciens et nouveaux : `mirror/startup.rs::empty_like` est corrigé pour de bon, et un réglage ajouté plus tard ne doit pas pouvoir y être oublié.
  - Exigences : F469, F470, F472 à F475. Tests : chaque clé dans les deux sens, valeur hors bornes refusée avec sa ligne, membre refusé, limite baissée pendant une webcam et pendant un partage, deux changements rapprochés annoncés dans l'ordre, premier démarrage avec un fichier où chaque réglage, ancien ou nouveau, a une autre valeur que son défaut.
- [ ] **T173** — Client : réception de plusieurs vidéos (sensible).
  - Un décodeur par vidéo ouvert hors de la boucle, images et sons au mauvais numéro de vue jetés, socket lue par lots, image gardée pendant un changement de version, 3 voies de son avec volume, rampe et parole prioritaire, voie rendue dès que le partage quitte le plan, libération à la fermeture.
  - Exigences : F461, F463 (son), F465 (image figée), F466, F468 (réception). Tests : trois partages et quatre webcams (client de test) de bout en bout, sons mélangés puis coupés un à un, quatrième partage après l'arrêt d'un des trois, casque coupé, baisse par un prioritaire, mémoire rendue, aucune image sous le mauvais nom après un échange, aucune allocation dans le callback audio, temps d'un pas du fil audio.
- [ ] **T184** — Serveur : spectateur trop lent (sensible, après T164, T168 et T170).
  - `enable_bwe` et `set_bitrate` par spectateur, `fit.rs`, `video_views_served` ; l'état arrive dans `client-core`, l'affichage est fait par T175.
  - Exigences : F487. Tests : ordre des baisses et des remontées en fonction pure, pas d'aller-retour autour d'un seuil ; vrai serveur : un spectateur bridé, les autres sans perte, voix intactes, qualité revenue quand le lien remonte, aucune image sous le mauvais nom après un échange chez le spectateur bridé.
- [ ] **T186** — Client : envoi de la webcam et limites (sensible, après T170, T171 et T172).
  - La webcam passe par le distributeur de T171, avec une première image captée après le clic, une seule capture par caméra pour l'envoi et l'aperçu, webcam et partage ensemble, réglage sur `video_limits_changed`, arrêt sur chaque cause.
  - Exigences : F456 (caméra), F457, F471 (réduction), F472 et F473 (client), F476 (client), F486 (caméra). Tests : fausse caméra fermée dans chaque cas de F486, limite baissée pendant l'envoi, réglage refusé par la caméra puis ancien réglage rendu, webcam et partage de bout en bout avec le vrai serveur, pas de rallumage après une reconnexion.
- [ ] **T174** — Système : caméras (sensible, après T165 et T171). Deux livraisons.
  - (a) macOS : `platform/src/camera/`, `NSCameraUsageDescription`, effets de gestes coupés, autorisation, ouverture des réglages. (b) Windows : Media Foundation par le chargeur existant, conversion et réduction par le système, accès refusé, caméra occupée.
  - Les deux : choix du format, identifiant stable, caméra débranchée ou déjà prise signalée, relâchée quand on la lâche, jamais ouverte sur le fil principal. `ci.yml` : tests `camera::` ajoutés au job Linux, contrôle des imports gardé.
  - Exigences : F449 (caméra), F453 (liste), F471, F486 (relâche), F488. Tests : choix du format en fonction pure (4:3, 1080p et 360p seulement, rien au-dessus), clé des effets de gestes présente dans le paquet. Essais à la main, depuis le `.app` : voyant éteint, caméra prise par une autre application, accès refusé puis rendu, geste sans effet.
- [ ] **T175** — Client : mosaïque (sensible, après T167, T173 et T184). Deux livraisons.
  - (a) Chaque action nomme sa vidéo, une place par vidéo, `app/video_plan.rs` écrit en entier (ses entrées de fenêtre et de plein écran arrivent avec T177), taille affichée remontée. Fenêtre à part et plein écran d'aujourd'hui marchent toujours pour une vidéo.
  - (b) Couche vidéo à plusieurs rectangles, `model/mosaic.rs`, `views/mosaic.rs`, « Regarder », « Tout regarder », grille, un en grand, son et volume par partage, petite rangée du haut, place de mon propre partage prévue dans la disposition, images retirées sous un panneau, marque « Connexion lente ».
  - Exigences : F461 à F463, F467, F468 (choix de la version), F487 (affichage). Tests : disposition en fonction pure (1, 2, 3 partages, avec et sans le mien, fenêtre étroite), son par défaut et avec « Tout regarder », partage qui s'arrête, chat ouvert puis fermé, petite fenêtre par-dessus l'appel sans effet, fenêtre redimensionnée autour du seuil.
- [ ] **T176** — Client : lanceur (sensible, après T167, T169, T174, T175 et T186).
  - `model/launcher.rs`, `views/launcher/` : onglets, aperçu (en miroir pour la caméra), vignettes ou bouton « Choisir » selon le système, étape des réglages, limites et droits, accès à la caméra ; préférences nouvelles (qualité du partage, définition de la caméra) ; menu du bouton pour arrêter ou ajouter. `share_picker.rs` supprimé.
  - Exigences : F448 à F455, F458 (sauf « Changer »), F469 (onglet grisé), F480 (aperçu), F486 (lanceur). Tests : les relevés de F486, aucune source présélectionnée, onglet « Caméras » ouvert sans allumer de caméra, caméra relâchée au changement d'onglet, source disparue, source gardée pendant un rafraîchissement, choix gardé au-dessus de la limite, webcam arrêtée depuis le menu.
- [ ] **T177** — Client : fenêtres et plein écran (normale, après T175).
  - Une fenêtre par vidéo, plein écrans multiples ouverts sur l'écran de la vidéo, fait « cachée par un plein écran » (`platform/window` sous macOS, ordre d'activation sous Windows), état réel de chaque fenêtre suivi même quand le système le change, places gardées par genre et décalées.
  - Exigences : F464 à F466, F467 (fenêtre réduite). Tests : le tableau du § 3 de la spec en entier, deux écrans, retour à Disvoice sans quitter le plein écran, fenêtre recouverte par une autre application sans plein écran puis avec un plein écran ouvert dans un autre espace, espaces macOS communs aux écrans, sortie par le bouton du système, voix jamais coupées. Essais à la main : deux écrans, macOS et Windows.
- [ ] **T178** — Client : pendant le partage (normale, après T176).
  - « Changer de source ou de qualité » (lanceur ouvert aux réglages, source en cours gardée), aperçu de son partage dans l'appel, nombre et liste des spectateurs.
  - Exigences : F456, F458 (« Changer »), F459, F460. Tests : lignes du menu dans chaque état, qualité changée sans rouvrir le sélecteur, écran et webcam ensemble, échec d'un changement, liste cachée à un membre, aperçu masqué puis remis.
- [ ] **T179** — Client : webcams dans l'appel (normale, après T175, T177 et T186). Deux livraisons.
  - (a) Rectangles, masquage, miroir, rangée du haut. (b) Bulle, mise en grand, fenêtre, son « Webcam allumée », extinction par un admin.
  - Exigences : F477 à F483. Tests : webcams reçues dès l'entrée, masquée donc non reçue, rectangle qui garde nom, état et anneau, webcam dans la rangée du haut quand je regarde un partage, mise en grand, en fenêtre et en plein écran, place de la bulle bornée à l'image, bulle dans les trois lieux, son joué une fois et jamais pour la mienne, miroir des deux formats d'image et absent de l'image envoyée.
- [ ] **T180** — Client : réglages d'admin (normale, après T167 et T172).
  - Droit des webcams par canal ; limites vidéo dans l'onglet « Serveur », en menus déroulants.
  - Exigences : F469, F470, F472, F473, F475. Tests : valeur du serveur affichée, changement venu du fichier, refus affiché.
- [ ] **T187** — Client : pas de veille pendant un partage regardé (normale, après T177).
  - Un trait dans `crates/platform` (demander, rendre), une version par système ; règle pure dans `client-core`, à partir de l'état des fenêtres tenu par T177. Ne touche pas aux écrans d'administration.
  - Exigences : F489. Tests : ceux de F489. Essais à la main : macOS et Windows, délai de veille réglé au plus court.
- [ ] **T181** — Client : menus déroulants ailleurs (simple, après T167 et T180).
  - Les boutons listés par F485, un par un, avec un titre et des valeurs courtes dans les deux langues ; `step_chip` ne sert plus qu'aux flèches de déplacement. Les tests qui lisent le texte de `admin.rs` et `admin_lists.rs` sont adaptés.
  - Exigences : F485. Tests : chaque réglage envoie la même demande qu'avant.
- [ ] **T182** — Outils, charge et documentation (normale).
  - `disvoice-cli loadtest` : webcams et vues multiples à partir du générateur de T164, passe finale à 8 et à 16 webcams, chiffres dans les décisions ; `admin_tools/spec.rs`, `docs/MCP.md`, guide d'administration avec la consommation du § « Consommation » corrigée par les mesures, accès à la caméra.
  - Exigences : F475 (outils), exigences non fonctionnelles.
- [ ] **T183** — Recette V1.12 et version `0.12.0-beta.1` (dev senior).
  - Chaque exigence F448 à F489 rattachée à son test ou à son essai, essais rangés dans [ESSAIS.md](ESSAIS.md) avec ceux des versions passées dont la V1.12 dépend (T29.1, T29.6, T30.1 à T30.6, T87.6 à T87.8), choix pris en route rassemblés pour Bastien, README et `SPEC.md` relus.

### Refus à la relecture

Ceux des versions précédentes s'appliquent ([v1.2/plan.md](v1.2/plan.md) à [v1.10/plan.md](v1.10/plan.md)), avec `docs/v1.12/spec.md` comme périmètre. S'ajoutent :

- Une image, un son ou un message qui part avant « Partager » ; une caméra encore ouverte après la fin de son usage ; une caméra ouverte pour faire une vignette ou sans clic sur elle.
- Une limite tenue par le client seul ; une taille d'image crue sur parole ; un lecteur de SPS qui panique ou lit hors bornes ; un second lecteur de SPS.
- Le serveur qui décode, réduit ou réencode une image ; du simulcast RTP ; une seconde session ou un port de plus.
- La liste des spectateurs envoyée à un autre que le partageur ou un admin, ou filtrée par le client.
- Un second endroit qui décide de ce qui est reçu, coupé ou entendu, hors de `video_plan` côté client et de `fit.rs` côté serveur ; une voix coupée par la règle du plein écran.
- Une vidéo peinte hors de la couche de `views/viewer.rs` ; l'image brute d'une caméra donnée à gpui (il s'arrête si le format n'est pas le sien).
- Un spectateur lent qui dégrade les autres ; une baisse de qualité que l'interface ne dit pas.
- Une version encodée que personne ne reçoit ; un décodeur gardé pour une vidéo fermée.
- Une renégociation pour changer de version, de source ou de qualité.
- Une webcam qui se rallume seule ; une image retournée en miroir avant l'envoi.
- Un appel qui demande « Enregistrement de l'écran » sous macOS (liste ou capture sans le sélecteur du système).
- Un historique des sources, en mémoire ou sur le disque ; un titre de fenêtre dans un journal ou un message.
- Une allocation ou un verrou bloquant dans le callback audio ; un second endroit qui décide si un son est joué (hors `cue_allowed`).
- Un champ, une migration ou un chemin gardé pour un ancien client ; une dépendance qui n'est pas dans les décisions.
- Hors périmètre : flou et image de fond, sons du partage choisis par application, débit choisi par un membre, limite de spectateurs, partage privé, P2P, webcam en message privé.

## V1.13

« Thèmes » : trois thèmes de plus, thèmes importés, thème de serveur. Exigences F490 à F513 de [v1.13/exigences.md](v1.13/exigences.md) ; F80, F81, F90, F156, F157, F159 à F161, F171, F176, F181, F255, F259, F262 et F439 étendues. Choix fonctionnels arrêtés : `docs/v1.13/spec.md`, qui fait foi. Choix techniques, valeurs des thèmes et choix de cadrage à valider : [v1.13/decisions.md](v1.13/decisions.md). Commence quand la V1.12 est finie. Deux livraisons, chacune avec sa version : `0.13.0-beta.1` (thèmes et import, sans toucher au protocole ni au serveur), puis `0.13.0-beta.2` (thème de serveur, protocole 13).

F493 (« Clair » et « Sombre » ne bougent pas) et F511 (sortir d'un thème illisible) sont exigées avec leurs tests.

**Consigne de Bastien (24/12/2026)** : la maquette est une direction artistique ; aucune fonctionnalité n'est ajoutée ; ni « Cyberpunk » ni « Tron » dans le produit ; un cas fonctionnel non prévu se tranche au plus logique, se note dans `docs/v1.13/decisions.md` et se signale à la fin ; un problème technique critique arrête la tâche et se demande.

**Polices** : Bastien a accepté le 24/12/2026 le téléchargement d'Instrument Serif 400 et de Geist Mono Medium, pour T191.

### Architecture V1.13

Un crate de plus, `crates/theme`, pur. Pas de nouveau binaire, pas de nouveau port.

- **`crates/theme`** : clés, types validés, lecture TOML, liste des problèmes, contraste, bornes de l'image, les cinq thèmes intégrés (`themes/*.toml`, en `include_str!`) et l'exemple de la documentation. Ni E/S, ni gpui, ni décodage d'image. Pris par `client`, `client-core` (en option, comme `crates/text`) et `server`.
- **Client, modèle** (`client-core/app`) : `themes/` (nouveau) : bibliothèque des thèmes importés, choix, repli sur « Système » ; `themes/shown.rs` (pur) : la seule règle qui dit quel thème s'applique, d'après l'écran, le panneau et « Ignorer » ; `themes/server.rs` : copies des thèmes de serveur, sur le modèle de `server_photos/` ; `backdrop/drift.rs` (pur) : position des taches et règle « le fond bouge-t-il ? ». `Appearance` ne désigne plus que le thème du système.
- **Client, interface** : `theme/` convertit un thème du crate en couleurs gpui, un seul thème appliqué à la fois ; `backdrop.rs` dessine taches, motifs et image du thème appliqué ; `views/appearance.rs` a le menu (`views/select.rs` de T167), l'aperçu et l'import ; `views/admin_theme.rs` (nouveau).
- **Système** (`crates/platform`) : `motion/` (nouveau) lit « moins d'animations », sur le modèle de `quiet/`.
- **Serveur** : `server_theme/` (nouveau), sur le modèle de `server_photo/` ; `rights/server_theme.rs`, seul point de contrôle, avec `Action::ManageServer` ; route `GET /themes/<ThemeId>` ; annonces dans le même tour que l'atténuation. Migration `0025` : table `server_theme` à une ligne, déclencheurs sur `blobs`, table `uploads` reconstruite avec la cible de plus.

### Protocole 13

- **Types** : `ThemeId` (32 hexa, neuf à chaque import) ; `ThemeValues` (texte de 1 à 16 384 octets, sans caractère de contrôle hors fins de ligne et tabulations) ; `ServerTheme` : `{ id, values, background: { size, format: "png" | "jpeg", width, height } | null }`.
- **Envoi de l'image** : `UploadTarget` gagne `theme_background` ; `UploadContent::Background { format, width, height }`, côtés de 1 à 2 560, 1 Mio au plus.
- **Instantané** : `theme: ThemeId | null`. **Stockage** : `server_theme_bytes`.
- **Client → serveur**, sous `ClientMessage::Theme(ThemeRequest)` : `set_server_theme { values, background: UploadId | null }` et `remove_server_theme` (admin) ; `fetch_server_theme`.
- **Serveur → client**, sous `ServerMessage::Theme(ThemeEvent)` : `server_theme { request_id, theme: ServerTheme | null }` au demandeur ; `server_theme_changed { theme: ThemeId | null }` à tous.
- **HTTP** : `GET /themes/<ThemeId>`, l'image de fond, avec le jeton de session ; `404` si le thème est inconnu, remplacé, retiré ou sans image.
- **Refus** : `forbidden`, `unknown_upload`, `upload_incomplete`, `not_an_image`, `not_found`, `storage_quota_reached`, et deux codes nouveaux : `invalid_theme` et `background_too_large`. `invalid_theme` aussi quand les valeurs nomment une image sans `background`, ou l'inverse. `fetch_server_theme` sans thème répond `null`. Un refus garde l'ancien thème.

### Prototype et replis

Code jetable, branche `proto/v1.13`, jamais fusionnée ; les mesures entrent dans [v1.13/decisions.md](v1.13/decisions.md). La partie à faire à la main ne bloque aucune tâche (règle du 29/11/2026).

**T188 — fond animé.** Niveau : dev senior. Le fond de « Néon » en taches qui dérivent à 12 images par seconde, dans le vrai client, salon chargé. Sur ce Mac, machine libre ; sous Windows, un petit programme par Bastien.

| Ce qu'on mesure | Attendu | Repli, dans l'ordre |
| --- | --- | --- |
| Processeur et carte graphique, fond animé contre fixe, fenêtre en grand | moins de 3 % d'un cœur et de 5 % de la carte en plus | 8 images par seconde ; fond figé pendant une vidéo ; fixe par défaut sous Windows, sur décision de Bastien |
| Fenêtre au second plan, réduite, couverte | aucune image dessinée par le fond | — |
| Vidéo 1080p60 regardée en même temps | aucune image perdue de plus | fond figé pendant une vidéo |
| 50 changements de thème, image de fond comprise | mémoire stable, client sous 150 Mo | image réduite à 1 920 pixels |
| Mouvement vu à l'œil | fluide, discret | dérive plus lente |

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 105 | T188 — prototype : fond animé | T189 — `crates/theme` |
| 106 | T190 — client : les thèmes actuels en fichiers | T193 — système : moins d'animations |
| 107 | T191 — client : trois thèmes, clés, polices | T192 — client : fond |
| 108 | T194 — client : import | T196 — documentation : créer un thème |
| 109 | T195 — client : menu, aperçu ; version `0.13.0-beta.1` | — |
| 110 | T197 — protocole 13 | — |
| 111 | T198 — serveur : thème du serveur | — |
| 112 | T199 — client : thème de serveur | — |
| 113 | T200 — client : import par l'admin | — |
| 114 | T201 — recette V1.13 et version `0.13.0-beta.2` | — |

Les règles des étapes à deux agents s'appliquent (un worktree par agent, branche `v1.13/tNNN`). Aucune tâche ne dépend d'une tâche de sa propre étape. Croisements connus :

- Étape 107 : `theme/mod.rs`. T191 a les couleurs, les ombres et les polices ; T192 n'y ajoute que le fond. T191 fusionne en premier.
- Étape 106 : `interface_prefs.rs` est à T190 seul ; T193 ne touche que `platform` et son trait.

**Niveaux** : T189, T197, T198 et T199 sont **sensibles** (vérification partagée avec le serveur, protocole, droits, base, contenu reçu d'un serveur). T190 à T195 et T200 sont **normales** ; pour T190, l'orchestrateur lit en plus les tests d'identité. T196 est **simple**. T188 et T201 vont à un dev senior.

**Windows** : T193 passe par une PR brouillon pour avoir la CI. **Fichiers proches de 400 lignes** : `theme/metrics.rs`, `app/runtime/execute.rs`, `app/model/events.rs`, `protocol/messages/client.rs`, `messages/server.rs`, `server/view.rs`, `app/view/types.rs`, `app/panels/settings.rs`, `main.rs`, `views/widgets.rs` (relevé avant la V1.12, à refaire) ; chaque tâche découpe ceux qu'elle touche avant d'y ajouter.

### Tâches

**Première livraison : thèmes et import**

- [ ] **T188** — Prototype : fond animé. Tableau ci-dessus.
- [ ] **T189** — `crates/theme` (sensible).
  - Format du § « Choix techniques » des décisions, lecture par `toml_edit` clé par clé, problèmes typés avec leur ligne (50 au plus), avertissements de contraste, règle pure des bornes de l'image, cinq fichiers de thème, deux copies figées des tables actuelles pour les tests. Reprise d'une clé proche pour un fichier d'un format plus ancien (F513).
  - Exigences : F492, F493 (valeurs), F499 à F502 (vérification), F513 (reprise). Tests : chaque clé absente, inconnue ou mal écrite, chaque borne, plusieurs erreurs dans un fichier toutes listées, arrêts de tache égaux ou décroissants, TOML à 100 niveaux, `nan`, fichier de 16 385 octets, nom invisible ou réservé, nom d'image avec un chemin ; contraste des trois thèmes ; « Clair » et « Sombre » égaux aux tables d'avant ; liste des clés figée avec le numéro de format.
- [ ] **T190** — Client : les thèmes actuels en fichiers (normale, après T189).
  - `Theme` construit depuis le crate, tables en dur supprimées, fond lu dans le thème (taches avec leur opacité, grain par thème), `Appearance` réduite au système, choix gardé étendu aux cinq thèmes intégrés (sans bouton avant T195 : les essais de T191 passent par `interface.json`). **Aucun changement visible.**
  - Exigences : F493. Tests : couleurs et ombres converties égales à la copie figée, sans tolérance ; mêmes octets pour les taches et le grain ; « Système » suit toujours le système.
- [ ] **T193** — Système : moins d'animations (normale).
  - `platform/motion` pour macOS, Windows et ailleurs, trait à une méthode côté `client-core`, relu au retour au premier plan. L'appel système Windows est en `unsafe` : la liste de `CLAUDE.md` gagne ce cas dans le même changement.
  - Exigences : F497 (système). Tests : faux système. Essais à la main : réglage changé sur les deux systèmes.
- [ ] **T191** — Client : trois thèmes, clés, polices (normale, après T190).
  - Clés dédoublées dans les vues (alerte et suppression, « Quitter », anneaux, dossiers, bouton d'interrupteur, barre du salon courant), y compris les écrans de la V1.12 ; halo de parole ; polices embarquées avec leurs licences et leur ligne dans le README ; titres de section abrégés ; barre système des fenêtres à part sombre avec un thème sombre, si un appel simple suffit (C12). Endroits relevés : [v1.13/decisions.md](v1.13/decisions.md).
  - Exigences : F490, F491, F495, F439. Tests : aucune vue ne lit `danger` pour une erreur, les deux anneaux diffèrent dans chaque thème, glyphes français présents dans chaque police, `f156_style` étendu aux ombres et aux polices, « Clair » et « Sombre » inchangés sauf l'anneau. Essais à la main : les trois thèmes sur tous les écrans.
- [ ] **T192** — Client : fond (normale, après T188, T190 et T193).
  - Taches, grille, lignes, vignette, horizon et image du thème appliqué ; dérive par minuterie, `backdrop/drift.rs` ; image de l'ancien thème libérée une seule fois ; préférence « Fond fixe » gardée (l'affichage est fait par T195).
  - Exigences : F496, F497, F498 (préférence et effet), F502 (affichage). Tests : position bornée et continue, sans saut après un arrêt ; flou nul ; préférence illisible ; règle « le fond bouge-t-il ? » dans chaque cas ; aucune minuterie quand elle répond non ; « Clair » et « Sombre » sans minuterie.
- [ ] **T194** — Client : import (normale, après T190 et T192).
  - Lecture du fichier et de son image, préparation de l'image (sur le modèle de `profile/photo.rs`), dossier `themes/`, remplacement, retrait, thème illisible au démarrage, préférence du thème choisi.
  - Exigences : F499 à F504 (logique). Tests : import complet, image absente, lourde ou piégée, doublon, remplacement, 33e thème, disque refusé, fichier abîmé au démarrage, fichier d'origine supprimé.
- [ ] **T196** — Documentation : créer un thème (simple, après T189).
  - `docs/THEMES.md` : chaque clé et ce qu'elle colore, bornes, image, erreurs, exemple complet partant de « Néon ». Ligne dans le README. La CI ignore `docs/**` : une exception fait passer ce fichier. Le code ne lit `docs/` que dans les tests.
  - Exigences : F505. Tests : exemple importable sans avertissement ; clés documentées égales à celles du code.
- [ ] **T195** — Client : menu, aperçu, version (normale, après T191 à T194).
  - Menu déroulant, un seul aperçu, « Importer un thème », liste des problèmes et avertissements, retrait, « Fond fixe » ; textes dans les deux langues. Puis version `0.13.0-beta.1`.
  - Exigences : F494, F498, F500, F501, F503, F504 (écrans). Tests : ordre du menu, thème illisible grisé avec sa raison, chaque problème a son texte dans les deux langues, liste longue qui défile.

**Seconde livraison : thème de serveur**

- [ ] **T197** — Protocole 13 (sensible).
  - Types, messages, version 13, `PROTOCOL.md`, `match` complétés. Les requêtes répondent `invalid_state` jusqu'à T198. Test, dans `crates/server`, qui lie la liste des clés du format à la version du protocole.
  - Exigences : types et messages de F506, F507, F512, F513. Tests : bornes et forme JSON de chaque message.
- [ ] **T198** — Serveur : thème du serveur (sensible, après T197).
  - Migration `0025`, `server_theme/`, droits, contrôle des valeurs et de l'en-tête de l'image, route, quota, ligne du stockage (client, MCP et bot).
  - Exigences : F506, F507, F512, F513 (serveur). Tests avec un vrai serveur : import, remplacement, retrait, membre refusé à chaque étape, admin rétrogradé entre l'envoi et l'import, valeurs et images hostiles, ancien thème gardé après un refus, rien avant le mot de passe, jeton d'un banni, valeurs et image qui ne vont pas ensemble, thème d'un ancien format toujours servi, deux changements rapprochés annoncés dans l'ordre, redémarrage, quota atteint. Mesure : voix pendant que 50 clients téléchargent l'image.
- [ ] **T199** — Client : thème de serveur (sensible, après T197 et T198).
  - Demande, téléchargement, copie sur disque, revérification, règle du thème affiché, « Ignorer les thèmes des serveurs », attente au hasard avant l'image.
  - Exigences : F507 (client), F508 à F511. Tests : règle pure écran par écran ; bout en bout avec le vrai serveur ; copie qui évite toute demande ; thème invalide envoyé par un faux serveur ; « Ignorer » ne télécharge rien ; ceux de F511.
- [ ] **T200** — Client : import par l'admin (normale, après T194, T198 et T199).
  - `views/admin_theme.rs` : import avec la même liste de problèmes, avertissements, remplacement, retrait.
  - Exigences : F506. Tests : membre sans l'écran, erreurs montrées avant tout envoi, refus du serveur affiché.
- [ ] **T201** — Recette V1.13 et version `0.13.0-beta.2` (dev senior).
  - Chaque exigence F490 à F513 rattachée à son test ou à son essai, essais rangés dans [ESSAIS.md](ESSAIS.md), choix pris en route rassemblés pour Bastien, `docs/MCP.md`, README et `SPEC.md` relus.

### Refus à la relecture

Ceux des versions précédentes s'appliquent, avec `docs/v1.13/spec.md` comme périmètre. S'ajoutent :

- « Clair » ou « Sombre » qui change ailleurs qu'à l'anneau d'un prioritaire ; un test d'identité avec une tolérance.
- Une couleur, une ombre ou une police écrite dans une vue ; un `if` sur le nom d'un thème.
- Une taille, un rayon ou une disposition qui dépend du thème.
- Une animation à la cadence de l'écran ; une minuterie qui tourne quand le fond ne bouge pas ; `refresh_windows` pour animer.
- Une image rendue deux fois à l'atlas, ou libérée ailleurs que par la vue qui la dessine.
- Une seconde vérification écrite à part de `crates/theme`, au client ou au serveur ; un import qui s'arrête au premier problème.
- Un second endroit qui décide du thème affiché, hors de `themes/shown.rs`.
- Un thème de serveur appliqué sans avoir été revérifié par le client ; les valeurs d'un thème dans l'instantané.
- Du CSS, du code, une adresse ou un chemin dans un thème ; une police importée.
- « Cyberpunk » ou « Tron » dans le client, le code ou `docs/THEMES.md`.
- Une clé absente acceptée dans un thème du format courant ; une clé ajoutée sans clé de reprise (F513) ; un champ ou un chemin gardé pour un ancien client.
- Hors périmètre : bibliothèque en ligne, éditeur, dossier de dépôt au serveur, couleur d'accent au choix, version claire des trois thèmes, clé de thème dans `disvoice.toml`.

## V1.14

« Musique et vidéos YouTube ». Exigences F514 à F554 de [v1.14/exigences.md](v1.14/exigences.md) ; F118, F381, F385, F400, F427, F434, F435, F465, F467 et F489 étendues. Choix fonctionnels arrêtés : `docs/v1.14/spec.md`, qui fait foi. Choix techniques, limites et choix à valider : [v1.14/decisions.md](v1.14/decisions.md). Commence quand la V1.13 est finie. Deux livraisons, chacune avec sa version : `0.14.0-beta.1` (vidéos par lien), puis `0.14.0-beta.2` (musique, recherche, playlists).

F531 (rien vers YouTube sans accord), F533 (jamais de lecture cachée) et F548 (la voix n'y perd rien) sont exigées avec leurs tests.

**Consigne de Bastien (24/12/2026)** : prototype du lecteur d'abord ; un cas fonctionnel non prévu se tranche au plus logique, se note dans `docs/v1.14/decisions.md` et se signale à la fin ; un problème technique critique arrête la tâche et se demande. **Rester simple** : le but est de regarder une vidéo ensemble ; entre deux façons de faire, prendre la plus simple.

**Deux arrêts prévus**, qui demandent Bastien :

- après T202, si le lecteur échoue sur un système malgré les replis du tableau : les vidéos sont alors reportées (Q3) ;
- avant T218, seulement si les mesures de T203 sur le NAS de Bastien sont mauvaises (Q2).

### Architecture V1.14

Un crate et un binaire de plus, `crates/music`. Aucun port de plus.

- **Serveur, lecture** : `playback/` (nouveau) : `model.rs` (file, contrôle), `clock.rs` et `reports.rs` (durée, blocage) purs ; `task.rs`, tâche propriétaire de tous les canaux, prévenue par `VoiceEvent::Seated | Left`, où `Seated` gagne le canal ; `start.rs`, résolution d'un lien hors de la tâche, par `Outbound` et l'oEmbed ; `notes.rs`. `rights/playback.rs`, seul point de contrôle.
- **Serveur, musique** : `music/` (nouveau) : session du programme sur `/music`, demandes en cours, état. `voice/music.rs` (nouveau) : avance de 10 s et cadence, partie pure à horloge injectée ; `TrackSource` dans `tracks.rs`.
- **Base**, migration `0026` : `channels.playback`, `playback_enabled`, `companion_key`, table `playback_notes`.
- **Client, modèle** (`client-core`) : `state/playback.rs` ; `app/playback/` (purs : position, volume, contrôle, disposition, rattrapage) ; `app/composer/command.rs` (pur) ; `player/` (nouveau) : traits du lecteur, faux lecteur, messages de la page validés ; `video_plan` et `covered()` étendus ; `audio/music.rs` : voie stéréo à part des trois partages.
- **Client, système** (`crates/platform`) : `player/macos` et `player/windows`, page locale partagée. La liste des usages permis d'`unsafe` de `CLAUDE.md` gagne le lecteur et le réglage du rendu Windows, dans le même changement.
- **Client, interface** : `views/playback.rs` (tuile, bandeau), `views/queue.rs`, `views/player.rs` (place du lecteur), `views/watch_notice.rs` (accord), `views/admin_playback.rs`.
- **`crates/music`** : connexion, exécution bornée de `yt-dlp` derrière un trait `Extractor`, démultiplexeur WebM, cache, mise à jour. Dépend de `protocol`, jamais de `server`.

### Protocole 14

Écrit en entier par T204, musique comprise : la seconde livraison n'en change pas la forme.

- **Types** : `VideoId` (11 caractères `A-Za-z0-9_-`), `PlaylistId`, lecture d'un lien YouTube (partagée par le client et le serveur), `PlaybackEntryId`, `PlaybackMedia` (`music`, `video`), `PlaybackPolicy` (`everyone`, `admins`, `nobody`), `PlaybackSpeed` (quatre valeurs), `PlaybackVolume` (0 à 100), horloge `waiting { position_ms } | loading | paused { position_ms } | playing { position_ms, speed }`, `TrackSource` (`member`, `music`), `opus_duration` (durée d'une trame d'après son premier octet).
- **Client → serveur**, sous `ClientMessage::Playback(PlaybackRequest)` :
  - `start_playback { text_channel_id, media, target }`, où `target` est une vidéo, une playlist ou l'identifiant du message d'un aperçu ; le canal vocal est celui de la session ;
  - `search_playback { text }` ;
  - `control_playback { entry_id, action }` : `pause`, `resume`, `seek { position_ms }`, `skip`, `remove`, `set_speed` ;
  - `set_playback_volume { channel_id, volume }`, `clear_playback_queue { channel_id }` et `stop_playback { channel_id }` ;
  - `watch_playback` et `unwatch_playback { entry_id }` : mon lecteur est affiché, ou retiré ;
  - `report_playback { entry_id, report }` : `playing { duration_ms }`, `blocked` ou `live` ;
  - `fetch_playback { channel_id }` : état et file, pour un présent (reprise après une coupure, position fraîche) ou un admin ;
  - `set_channel_playback { channel_id, policy }`, `set_playback_enabled { enabled }` et `get_playback_status` (admin).
- **Serveur → client**, sous `ServerMessage::Playback(PlaybackEvent)`. Accusé immédiat, résultat par événement :

| Événement | Champs | À qui |
| --- | --- | --- |
| `playback_changed` | `channel_id`, `current` : `{ entry_id, media, video_id, title, requester, duration_ms, clock }` (durée `null` si inconnue), ou `null` quand plus rien ne joue | ceux qui voient le canal vocal |
| `playback_queue_changed` | `channel_id`, `volume`, `entries` : les mêmes sans `clock` | les présents et les admins |
| `playback_stopped` | `channel_id`, `reason` : `music_lost`, `removed` (nombre) | les présents |
| `playback_queued` | `request_id`, `position`, `added`, `requested` | le demandeur |
| `playback_failed` | `request_id`, `reason` | le demandeur |
| `playback_search_results` | `request_id`, `results` : 5 au plus, `{ video_id, title, channel, duration_ms }` | le demandeur |
| `playback_status` | `enabled`, programme : `not_configured`, `absent`, `ready { version, yt_dlp }` ou `degraded { reason }` | les admins |

- **À l'arrivée dans le canal** : `playback_changed` **et** `playback_queue_changed`. Un membre sorti d'un canal réservé où il était invité (F110) n'a pas eu l'instantané de ce canal.
- **Raisons d'un échec** : `music_not_installed`, `music_unavailable`, `not_found`, `not_playable`, `live`, `adults_only`, `too_long`, `queue_full`, `rate_limited`, `youtube_unavailable`. Droits et état : codes existants.
- **Messages** : `MessageContent` devient texte et fichiers, **ou** note de lecture `{ media, video_id, title, outcome: played | blocked | live | failed }`.
- **Instantané** : lectures en cours des canaux visibles ; `ChannelKind::Voice` gagne `playback: PlaybackPolicy` ; `ServerFeatures` gagne `playback` et `music`, et `server_features_changed` les met à jour. `voice_track` porte un `TrackSource`. Description du serveur : `playback` par canal, `[playback]`.
- **Programme de musique** : `GET /music` en WebSocket, types à part (`crates/protocol/src/companion/`). `hello { protocol_version, challenge }`, `auth { public_key, signature, version }`. Serveur → programme : `describe`, `search`, `list`, `open { stream, video_id }`, `read { stream, from, count }`, `close`, `refused { reason }`, `replaced`. Programme → serveur : `described`, `found`, `listed`, `opened`, trames en binaire, `end`, `failed`, `status`.

### Prototypes et replis

Code jetable, branche `proto/v1.14`, jamais fusionnée ; les mesures entrent dans [v1.14/decisions.md](v1.14/decisions.md). La partie à faire à la main ne bloque aucune tâche (règle du 29/11/2026), sauf les deux arrêts ci-dessus et le petit programme Windows de T202 : sans lui, T210 et T213 ne commencent pas.

**T202 — lecteur YouTube.** Niveau : dev senior. Une fenêtre gpui 0.2.2 avec le lecteur, puis deux synchronisées par un petit serveur. macOS sur ce Mac ; Windows par un programme de la CI que Bastien lance.

| Ce qu'on mesure | Attendu | Repli, dans l'ordre |
| --- | --- | --- |
| Identité | aucune erreur 153 sur 10 vidéos | en-tête posé à la main ; sinon, arrêt |
| Affichage : redimensionnement, 100, 150 et 200 %, deux écrans, menus | visible, à sa place, aucun plantage | Windows : fenêtre possédée qui suit le client ; gpui modifié d'une ligne ou gpui 0.3.0, avec l'accord de Bastien ; partout : fenêtre à part pour le lecteur |
| Windows, `GPUI_DISABLE_DIRECT_COMPOSITION=1` : client entier et vidéos de la V1.12 | 55 images par seconde ; pas plus de 10 % de perte sur les mesures de T165 | comme ci-dessus |
| Lecture avec le son sans clic dans la page | 10 sur 10 | un clic dans la vidéo, dit à la personne |
| Écart entre deux clients, hors publicité | moins de 1 s dans 95 % des mesures | seuils réglés ; au-delà de 2 s, arrêt |
| Après une publicité, un chargement | rattrapage en moins de 5 s | « Resynchroniser » |
| `getDuration()`, position et état sur un direct et pendant une publicité ; code d'une vidéo pour adultes | relevés | règles de F520 et F536 ajustées |
| Pause, position et vitesse changées dans le lecteur par la personne, distinguées d'une publicité, d'un chargement et de nos propres commandes | 20 sur 20, aucune fausse pause | pause seule reconnue ; sinon, s'arrêter et demander |
| Mémoire en 1080p ; 10 s après la fermeture | moins de 600 Mo ; rendus | processus fermé de force |
| Clavier rendu après un clic hors de la vidéo ; touche pour parler et Échap dans la vidéo | oui | — |
| Son de la vidéo dans un partage d'écran | absent | avertissement, ou son du partage coupé pendant la vidéo |

**T203 — `yt-dlp`.** Niveau : dev senior. Sur ce Mac et dans une image de test, puis 48 h sur le NAS de Bastien. Aucun essai sur un serveur loué. Cette mesure ne bloque que la seconde livraison.

| Ce qu'on mesure | Attendu | Repli, dans l'ordre |
| --- | --- | --- |
| **48 h depuis le NAS de Bastien**, une demande toutes les 5 minutes | 95 % de réussites | musique reportée, sur décision de Bastien |
| 100 vidéos variées : Opus présent, trames, tailles | 98 % ; toutes à 20 ms ; moins de 1 000 octets | autres trames redécoupées ; réencodage dans le programme |
| Recherche ; lien jusqu'au premier son | 4 s ; 8 s, dans 95 % des cas | Deno et image Debian |
| WebM lu au fil de l'eau, fichiers hostiles | aucune panique, moins de 32 Mo | `webm-iterable` |
| Mise à jour : archive altérée, fausse signature | ancienne version gardée | — |
| 5 téléchargements et 3 recherches | moins de 512 Mo | moins de processus à la fois |

**T218 — musique dans le relais.** Niveau : dev senior. Trames réelles, dans le vrai relais.

| Ce qu'on mesure | Attendu | Repli |
| --- | --- | --- |
| 5 canaux de 10 avec musique, 50 clients en vocal | 0 trame de voix perdue, p95 sous 5 ms | cadence dans une tâche à part |
| Écart de cadence | moins de 5 ms au p99 | idem |
| Programme coupé 5 s | rien d'audible | avance de 30 s |
| Saut, pause d'une heure, morceau suivant | ni silence de plus de 60 ms, ni accélération | fondu de 10 ms au client |

### Ordre des tâches

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 115 | T202 — prototype : lecteur YouTube | T203 — prototype : `yt-dlp` |
| 116 | T204 — protocole 14 | — |
| 117 | T205 — serveur : droits et configuration | T206 — client : état et règles |
| 118 | T207 — serveur : messages de lecture | T208 — système : lecteur macOS et page |
| 119 | T209 — serveur : file et horloge | T210 — système : lecteur Windows |
| 120 | T211 — serveur : lancer par un lien | T212 — client : commandes et bandeau |
| 121 | T213 — client : lecteur dans l'appel | T214 — client : messages, aperçu, réglages |
| 122 | T215 — client : fenêtre à part, plein écran | T216 — confidentialité, outils, documentation |
| 123 | T217 — recette des vidéos et version `0.14.0-beta.1` | — |
| 124 | T218 — prototype : musique dans le relais | T219 — programme de musique : connexion, recherche |
| 125 | T220 — serveur : session du programme, recherche | T221 — programme de musique : son et cache |
| 126 | T222 — serveur : musique dans le vocal | T223 — programme de musique : mises à jour |
| 127 | T224 — client : écouter la musique | T225 — client : `!play`, résultats, états |
| 128 | T226 — image, publication, documentation | — |
| 129 | T227 — recette V1.14 et version `0.14.0-beta.2` | — |

Les règles des étapes à deux agents s'appliquent (un worktree par agent, branche `v1.14/tNNN`). Aucune tâche ne dépend d'une tâche de sa propre étape. Croisements connus :

- Étape 118 : T207 est tout serveur et bot ; `MessageContent` et ses `match` sont déjà faits par T204. T208 ne touche que `platform` et la page.
- Étape 120 : T211 est tout serveur, T212 tout client.
- Étape 121 : `views/call.rs` est à T213 ; T214 a le chat, l'aperçu et l'administration.
- Étape 127 : T224 a l'audio, T225 le modèle et les vues.

**Niveaux** : T204, T205, T207, T209, T211, T213, T219 à T224 sont **sensibles** (protocole, droits, base, contenu reçu du réseau, exécution d'un programme extérieur, ce qui joue et s'entend). T206, T208, T210, T212, T214, T215, T225 et T226 sont **normales** ; pour T208 et T210, l'orchestrateur relit en plus l'`unsafe` et l'isolement de la page. T216 est **simple**. T202, T203, T217, T218 et T227 vont à un dev senior.

**Windows** : T210 et T213 passent par une PR brouillon pour avoir la CI. **Fichiers proches de 400 lignes** : `messages/client.rs`, `messages/server.rs`, `server/view.rs`, `voice/relay.rs`, `rights.rs`, `config/describe.rs`, `config/parse.rs`, `provisioning/mod.rs`, `hub/roster.rs`, `model/chat.rs`, `model/events.rs`, `runtime/execute.rs`, `composer.rs`, `views/channels.rs` (relevé avant la V1.12, à refaire) ; chaque tâche découpe ceux qu'elle touche avant d'y ajouter.

### Tâches

**Première livraison : les vidéos**

- [ ] **T202** — Prototype : lecteur YouTube. Tableau ci-dessus.
- [ ] **T203** — Prototype : `yt-dlp`. Tableau ci-dessus.
- [ ] **T204** — Protocole 14 (sensible, après T202 et T203).
  - Types, messages des deux connexions, `MessageContent` à deux cas, version 14, `PROTOCOL.md`, `match` complétés partout, client et bot compris, sans rien dessiner de neuf. Les demandes répondent `invalid_state` jusqu'à leur tâche.
  - Exigences : types et messages de F514 à F523, F539, F545. Tests : bornes et forme JSON ; chaque forme de lien, liens hostiles ; `opus_duration`.
- [ ] **T205** — Serveur : droits et configuration (sensible).
  - Migration `0026` en entier (`playback_notes` comprise), `rights/playback.rs`, droit par canal, interrupteur, `companion_key`, fichier, plan, miroir, premier démarrage, textes de `read_config`.
  - Exigences : F541, F542. Tests : droits par rôle et par valeur ; changement par le client et par le fichier ; premier démarrage avec un fichier rempli ; plan lisible.
- [ ] **T206** — Client : état et règles (normale).
  - `state/playback.rs`, `app/playback/`, traits du lecteur et faux lecteur, rattrapage, `video_plan` et `covered()` étendus, volume personnel gardé.
  - Exigences : F522, F526, F533, F534 (règles). Tests, horloge fausse : pause, vitesse, saut, fin ; publicité et chargement simulés ; trois échecs ; « ça joue » envoyé seulement quand la position avance ; geste dans le lecteur par qui contrôle et par un autre ; pause de publicité, de chargement ou du client jamais envoyée ; vidéo suivante lecteur affiché ou caché ; chaque ligne de visibilité ; volume combiné ; disposition à 860 × 600.
- [ ] **T207** — Serveur : messages de lecture (sensible, après T205).
  - Lecture et écriture de `playback_notes`, non-lu (SQLite et mémoire), recherche, citation, ménage, bot.
  - Exigences : F539, F540 (serveur). Tests avec un vrai serveur : aucun non-lu à la reconnexion, trouvé par son titre, non modifiable, supprimé par le demandeur ou un admin, ignoré par le bot.
- [ ] **T208** — Système : lecteur macOS et page (normale, après T202 et T206).
  - Page locale, politique de contenu, messages validés, `WKWebView`, session non gardée, navigation bornée, clavier rendu, libération.
  - Exigences : F530, F537, F538 (macOS). Tests : messages hostiles de la page, adresses permises et refusées. Essais à la main : ceux du prototype.
- [ ] **T209** — Serveur : file et horloge (sensible, après T205 et T207).
  - `VoiceEvent::Seated` avec le canal ; `playback/` : modèle, horloge, vie d'une vidéo, tâche, contrôle, départs, droits changés à chaud, regarder et ne plus regarder, volume.
  - Exigences : F519, F521 à F526, F534 (serveur), F541 (effet), F543. Tests avec un vrai serveur : deux « suivant » en même temps ; personne ne regarde pendant une heure, rien n'est passé ; tous arrêtent puis l'un revient, même position ; durée fausse puis corrigée ; chargement sans fin ; admin hors du canal ; admin rétrogradé ; arrivée d'un invité dans un canal réservé ; demandeur parti puis revenu ; canal vide avec et sans retour ; canal supprimé ; droit fermé pendant une lecture ; deux canaux indépendants ; membre qui ne voit pas le canal vocal.
- [ ] **T210** — Système : lecteur Windows (normale, après T202, T206 et T208).
  - WebView2 dans la fenêtre selon le mode retenu (variable posée par une fonction de `platform`, au début de `main`), présence du composant, dossier de données vidé, contrôle des DLL de la CI.
  - Exigences : F530, F537, F538 (Windows). Essais à la main : ceux du prototype.
- [ ] **T211** — Serveur : lancer par un lien (sensible, après T207 et T209).
  - oEmbed sans les réglages des aperçus, 10 lancements par minute et par membre, « Regarder ensemble » par l'identifiant du message, durée et blocage rapportés, message au début de l'élément. Titre, `!play` et playlist répondent `music_not_installed`.
  - Exigences : F515, F516, F518, F520, F536, F539, F546. Tests avec un faux YouTube : chaque refus ; hors vocal ; conversation privée ; fausse durée ; faux blocage ; un bloqué sur trois ; direct rapporté ; onzième lancement de la minute ; canal texte devenu interdit ; aperçus coupés.
- [ ] **T212** — Client : commandes et bandeau (normale, après T204 et T206).
  - `composer/command.rs`, liste d'aide, brouillon gardé, tuile, ligne des canaux, bandeau, file, un dessin par seconde.
  - Exigences : F514, F516, F523 et F524 (client), F527 à F529. Tests : chaque commande, mal écrite, casse, `!!!`, réponse, fichier ; listes `@` et `:` coupées pendant une commande ; double clic sur « Suivant » ; aucun réveil en pause.
- [ ] **T213** — Client : lecteur dans l'appel (sensible, après T208, T210, T211 et T212).
  - Accord, « Regarder », place dans la mosaïque, trois dispositions, pause et reprise, volume et baisse, veille, casque conseillé, composant absent.
  - Exigences : F526, F530 à F534, F535 (mosaïque), F536, F538. Tests avec le faux lecteur : rien de créé avant l'accord ; chaque cas de F533 ; vidéos enchaînées ; libération après une minute.
- [ ] **T214** — Client : messages, aperçu, réglages (normale, après T207 et T211).
  - Message d'un élément, sans non-lu ni son, « Regarder ensemble », droit par canal, coupure, son « Vidéo lancée ».
  - Exigences : F518, F539 à F542 (écrans), F554. Tests : un seul son pour trois vidéos à la suite, phrase dans les deux langues, chaque état du bouton, aucune notification.
- [ ] **T215** — Client : fenêtre à part, plein écran (normale, après T213).
  - Passage du lecteur d'une fenêtre à l'autre, plein écran avec le bandeau hors de l'image, taille minimale, rappel dans le chat.
  - Exigences : F533, F535. Tests : règle de place ; un seul lecteur à la fois. Essais à la main : deux écrans, Échap après un clic dans la vidéo.
- [ ] **T216** — Confidentialité, outils, documentation (simple, après T211).
  - `docs/CONFIDENTIALITE.md`, textes de F400, `docs/SPEC.md`, `docs/MCP.md`, README, sous-commande de la CLI pour lancer et contrôler.
  - Exigences : F381, F400, F531 (textes).
- [ ] **T217** — Recette des vidéos et version `0.14.0-beta.1` (dev senior).
  - Exigences de la première livraison rattachées à leur test ou à leur essai, essais rangés dans [ESSAIS.md](ESSAIS.md).

**Seconde livraison : la musique**

- [ ] **T218** — Prototype : musique dans le relais (après T203). Tableau ci-dessus.
- [ ] **T219** — Programme de musique : connexion, recherche (sensible, après T203 et T204).
  - `crates/music` : clé créée au premier lancement, connexion et reconnexion, `Extractor`, arguments fixes, processus bornés et arrêtés de force avec leurs enfants, inactivité après un remplacement, recherche, informations, playlists.
  - Exigences : F545, F547 (programme). Tests avec un faux `yt-dlp` : arguments reçus, lenteur, blocage, sortie énorme, texte de recherche hostile ; serveur coupé.
- [ ] **T220** — Serveur : session du programme, recherche (sensible, après T209, T211 et T219).
  - `/music`, preuve de la clé, un seul programme, état, recherche, playlists, refus au lancement, durée connue.
  - Exigences : F517, F519 (playlists), F520, F545 à F547. Tests avec un faux programme : mauvaise clé et version différente refusées avec leur raison sans bloquer l'adresse, clé retirée à chaud, remplacement, onzième recherche de la minute, réponse non demandée ou hors bornes, absent des listes et du nombre de places, rien d'une conversation envoyé.
- [ ] **T221** — Programme de musique : son et cache (sensible, après T219).
  - Téléchargement au fil de l'eau, WebM, trames vérifiées, lecture par blocs, morceau suivant préparé, cache borné.
  - Exigences : F544, F551. Tests avec des WebM fabriqués : tronqué, hostile, saut avant et arrière, disque plein, nettoyage au démarrage.
- [ ] **T222** — Serveur : musique dans le vocal (sensible, après T218 et T220).
  - `voice/music.rs`, `TrackSource`, pistes, cadence, vérification des trames, attente et reprise, file commune avec les vidéos.
  - Exigences : F544, F547 à F549. Tests : horloge injectée ; trame trop grosse, trop longue ou non demandée ; coupure de 5 s, 30 s et 90 s avec dix morceaux en file ; musique puis vidéo ; auditeurs du canal seulement ; charge de F548.
- [ ] **T223** — Programme de musique : mises à jour (sensible, après T219).
  - Signature, somme, vidéo témoin, retour en arrière, chaque jour et après trois échecs.
  - Exigences : F550. Tests avec un faux serveur de versions : somme ou signature fausse ou absente, témoin en échec, mise à jour pendant une musique.
- [ ] **T224** — Client : écouter la musique (sensible, après T222).
  - Voie stéréo à part, volumes, baisse, casque coupé, changement de canal.
  - Exigences : F526, F544. Tests : aucune allocation dans le callback, baisse par la parole prioritaire, casque coupé, trois partages et une musique.
- [ ] **T225** — Client : `!play`, résultats, états (normale, après T212 et T220).
  - Cinq résultats, états de chargement et d'attente, playlist, état détaillé pour l'admin.
  - Exigences : F514, F517, F519, F546, F549 (écrans). Tests : réponse dépassée jetée, canal changé, Échap, échec qui rend le texte.
- [ ] **T226** — Image, publication, documentation (normale, après T221 à T223).
  - `Dockerfile.music`, profil `music` de `docker-compose.yml`, CI et `release.yml`, `docs/MUSIQUE.md` avec l'avertissement et l'installation sur une autre machine, débit.
  - Exigences : F552, F553. Tests : image construite en CI pour amd64 et arm64, serveur sans `yt-dlp`.
- [ ] **T227** — Recette V1.14 et version `0.14.0-beta.2` (dev senior).
  - Chaque exigence F514 à F554 rattachée à son test ou à son essai, essais rangés dans [ESSAIS.md](ESSAIS.md), choix pris en route rassemblés pour Bastien.

### Refus à la relecture

Ceux des versions précédentes s'appliquent, avec `docs/v1.14/spec.md` comme périmètre. S'ajoutent :

- Un composant web créé, ou une requête vers YouTube depuis le client, avant l'accord et le clic ; une miniature chargée par le client.
- Quoi que ce soit dessiné sur le lecteur ; un lecteur caché qui joue encore ; un élément de la page de YouTube modifié ou une publicité touchée.
- Un second endroit qui décide de ce qui joue, hors de `video_plan`, ou du droit de lancer, hors de `rights/playback.rs`.
- Une commande interprétée par le serveur dans le texte d'un message ; une commande publiée dans le chat.
- Une heure murale envoyée pour synchroniser ; une position envoyée en continu.
- La lecture ou le programme de musique représentés par un faux membre ou un `UserId` réservé.
- Un lien reçu passé tel quel à `yt-dlp` ou à l'oEmbed ; un shell ; une option de `yt-dlp` qui lance un programme ou lit une configuration.
- Une trame de musique relayée sans contrôle de sa durée et de sa taille ; la musique cadencée ailleurs que par le serveur.
- Une mise à jour de `yt-dlp` acceptée sans signature ou sans somme.
- Un message de lecture écrit en toutes lettres par le serveur, compté comme non lu, ou qui nomme le canal vocal.
- `ffmpeg`, `wry`, un compte ou une clé YouTube ; `yt-dlp` dans l'image du serveur ; un test de la CI qui contacte YouTube.
- Un champ ou un chemin gardé pour un ancien client.
- Hors périmètre : regarder sans être en vocal, directs, mélanger et répéter la file, vote, sous-titres, autres sources, égalisation du niveau, droits par rôle (V1.15).

## Boucle de travail

Trois rôles : l'**orchestrateur** (session principale, Opus 5.6), le **dev senior** (Opus) et le **dev junior** (Sonnet, tâches simples). L'orchestrateur ne code pas les tâches lui-même. Chaque tâche du plan porte un niveau, fixé quand la version est préparée, qui décide du modèle et des relectures :

| Niveau | Quand | Dev | Revue par le dev | Vérification de l'orchestrateur |
| --- | --- | --- | --- | --- |
| **Simple** | Côté client seulement (`client-core`, `client`, catalogues i18n, et dans `crates/platform` une image ou une valeur de plus dans un code qui existe, sans nouvel appel système), le besoin est entièrement décrit et suit un mécanisme qui existe déjà : un bouton déplacé, une confirmation, un texte, un état de plus, un test, la plupart des retours d'essais | Dev junior (Sonnet) | Non ; un agent Opus en effort `medium` lance `code-review medium` sur son diff, et ce qui est fondé retourne au dev junior | Aucune |
| **Normale** | Côté client, mais avec un mécanisme nouveau ou un choix de conception à faire, ou un nouvel appel système ou un nouveau module dans `crates/platform` | Dev senior (Opus), effort `medium` | `code-review medium` | Lit la liste des fichiers modifiés (`git diff --stat`) et le rapport du dev ; build, lint et tests complets ; n'ouvre le diff que si un fichier, le rapport ou un test l'inquiète |
| **Sensible** | Protocole, serveur, droits, base de données ou chaîne audio temps réel touchés | Dev senior (Opus), effort `high` | `code-review medium` | Lit le diff contre les exigences F et « Refus à la relecture » ; build, lint et tests complets |

Chaque vérification ne se fait qu'une fois : la revue du dev (`code-review`, la commande intégrée à Claude Code) cherche les bugs et les écarts aux règles de `CLAUDE.md`, l'orchestrateur vérifie la spec et que tout tient ensemble. Pas d'autre relecture. Le niveau se décide sur le risque, pas sur le nombre de crates ni de lignes. Le côté Sensible est strict : un doute sur le protocole, le serveur, les droits, la base ou l'audio, et la tâche est Sensible. Hors de ce côté Sensible, un doute ne fait pas monter la tâche : si le mécanisme existe déjà, elle est Simple. Une tâche qui sort de son périmètre en cours de route, ou devient nettement plus grosse que prévu, est reprise au niveau au-dessus.

1. L'orchestrateur lance un dev par tâche (deux en parallèle quand l'étape le prévoit), avec la tâche, les exigences F concernées et les fichiers autorisés. Deux tâches simples d'une même étape qui touchent les mêmes fichiers vont au même dev junior.
2. Le dev implémente (pour une tâche simple, la revue est faite par l'agent Opus `medium` lancé par l'orchestrateur, pas par le dev junior), fait passer `cargo fmt`, `cargo clippy` et les tests, lance la revue prévue par le niveau, corrige ce qu'il juge fondé, puis rend la main avec un rapport court : ce qui est fait, ce qui ne l'est pas, les remarques de revue écartées et pourquoi. Il ne commite pas.
3. L'orchestrateur vérifie selon le niveau. Si c'est insuffisant, il renvoie le dev corriger. Les tests complets du workspace et les deux `clippy` à part tournent au moins une fois par étape, même si elle ne contient que des tâches simples.
4. Il coche la tâche, la déplace dans `historique.md` du dossier de la version en cours, note les décisions dans son `decisions.md` et les essais à la main dans son `essais.md`, avec une ligne dans la liste vivante [ESSAIS.md](ESSAIS.md), commite le code et ses documents ensemble, pousse sur `main` une seule fois par tâche (une seule fois par étape quand deux agents travaillent en parallèle), supprime le worktree du dev (`git worktree remove`, la branche reste), puis lance la tâche suivante. Filet de sécurité : `scripts/clean-worktrees.sh`, lancé par un hook Claude local, retire les worktrees propres déjà fusionnés et vide le `target/` des autres après une heure sans activité.
