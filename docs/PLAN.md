# Disvoice — Plan d'implémentation

La spec est dans [SPEC.md](SPEC.md). Ce fichier ne contient que le travail en cours : l'architecture, l'état de reprise et les tâches qui restent. La V1.10, T153 à T163, est faite le 22/12/2026 (comme la V1.9, T140 à T152, la V1.8, T116 à T134, et sa passe de fixes, T135 à T139) : il ne reste aucune tâche ouverte. Une tâche vérifiée et commitée est cochée, puis déplacée dans l'historique.

Les documents de suivi sont rangés par version, dans `docs/v1.x/` : `spec.md` (choix fonctionnels arrêtés avec Bastien), `exigences.md` (exigences F numérotées), `plan.md` (versions passées), `historique.md`, `decisions.md`, `recette.md`, `essais.md`. Les fichiers du même nom à la racine de `docs/` n'en sont que l'index. Les exigences numérotées (F) sont dans `exigences.md` du dossier de leur version ; [SPEC.md](SPEC.md) ne garde que l'objectif, les principes, les choix techniques, les exigences non fonctionnelles et le périmètre. Une tâche de la version en cours ne lit que ce fichier, [SPEC.md](SPEC.md) et le dossier de sa version ; une exigence F d'une version passée se retrouve par une recherche dans `docs/`.

| Fichier | Contenu |
| --- | --- |
| [HISTORIQUE.md](HISTORIQUE.md) | Tâches terminées, par version |
| [DECISIONS.md](DECISIONS.md) | Décisions prises en cours de route et mesures des prototypes, par version |
| [ESSAIS.md](ESSAIS.md) | Liste unique de ce que Bastien doit encore essayer à la main, par thème ; détail dans les pages par version |
| [RECETTE.md](RECETTE.md) | Ce qui ne se vérifie pas automatiquement, et les recettes par version |

Quand une nouvelle version commence, la section de la version terminée part dans `docs/v1.x/plan.md`.

## Architecture

Workspace Cargo, un crate par responsabilité :

| Crate | Rôle |
| --- | --- |
| `crates/protocol` | Messages WebSocket (serde, JSON), types partagés, constantes. Aucune E/S. |
| `crates/server` | Binaire `disvoice-server` : config TOML, SQLite, WebSocket TLS, auth, canaux, chat, modération, relais vocal str0m. |
| `crates/client-core` | Bibliothèque sans interface : identité, connexion multi-serveurs, reconnexion, chat, transport vocal (str0m côté client), chaîne audio. |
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

## Reprise — état au 22/12/2026

**La V1.10 « Vocal » est codée et recettée sur papier** : T153 à T163 faites le 22/12/2026 (étapes 87 à 92), exigences F429 à F447, protocole 11. Version `0.10.0-beta.1` dans `Cargo.toml`, **sans tag** : il est posé par Bastien. Recette : [v1.10/recette.md](v1.10/recette.md) ; tâches : [v1.10/historique.md](v1.10/historique.md) ; choix : [v1.10/decisions.md](v1.10/decisions.md).

**Dernier état vérifié (V1.10)** : `main` après la fusion de T163 : `cargo fmt`, les trois `clippy`, `cargo test --workspace` : 4 284 réussis, 0 échec, 1 ignoré (passage fait sur le worktree de T163, avant l'ajout de deux lignes à `.config/nextest.toml`). **CI verte sur `3e89bc6`** (run 51149745055, les neuf jobs, images Docker comprises), et avant sur le commit de T160 (run 51140127874, relancé). Pendant la version, le job macOS a été annulé cinq fois faute de runner disponible (relancé vert à chaque fois), et le job Linux a échoué deux fois sur un test instable (`a_mute_while_the_settings_are_being_written_stops_the_voice`, run 51133599781 ; `a_restart_erases_what_nothing_references`, premier passage du run 51140127874) : aucun correctif de code n'a été nécessaire. Image Docker de 24,2 Mo (arm64), serveur démarré, base neuve à la migration 23 avec l'atténuation à 70. Aucun renvoi à un dev senior sur toute la version ; un renvoi au dev junior (T162, remarque de la revue).

**F447 (micro fermé, aucune voix ne quitte la machine)** : tous ses tests existent et passent, rapprochés phrase par phrase dans la recette. Ce que la recette dit plus faible que la phrase : aucun test ne coupe le micro pendant la reconnexion d'un serveur ; client occupé, les tests de bout en bout ne jugent pas les 400 ms qui suivent la coupure (« tout de suite » n'est prouvé que dans le fil audio) ; la coupure pendant une commande lente non audio et pendant le démarrage de la chaîne n'est testée que sous Unix ; les sept façons d'ouvrir sont jouées en push-to-talk, l'ouverture par la voix n'étant vérifiée que sur la porte ; « Bob ne reçoit aucune trame » est mesuré sur ce qu'il entend, le compteur d'envoi d'Alice restant immobile.

**Revue `code-review medium` (commande intégrée à Claude Code)** : elle se lance bien depuis un sous-agent, par l'outil Skill, dans son worktree ; l'orchestrateur n'a jamais eu à la lancer lui-même. À T153 comme à T156, le dev l'a lancée après `git add -N .`, donc nouveaux fichiers dans le diff. Son rapport ne liste pas les fichiers lus : à T153 rien ne prouve qu'elle a couvert les six nouveaux fichiers (ses deux remarques visent un fichier modifié) ; à T156, deux de ses quatre remarques visent des fichiers nouveaux. Sur la version, elle a rendu des remarques fondées à chaque tâche sauf T161. Pour une tâche simple (T162), un agent Opus en effort `medium` la lance sur le worktree du dev junior : cela marche aussi.

**Écarts à la boucle** : `main` a été poussé après chaque tâche et non une fois par étape, pour lancer la tâche suivante sans attendre (T154 pendant T157, T155 et T161 pendant T159, T162 pendant T160). Deux retouches faites par l'orchestrateur lui-même : un `_ =>` sur `ServerMessage` remplacé par un `if let` (T159, `servers/link/online.rs`), et deux lignes de `.config/nextest.toml`.

**Rien de la V1.10 n'a été entendu ni vu à l'écran** : 28 essais dans [v1.10/essais.md](v1.10/essais.md), rangés dans [ESSAIS.md](ESSAIS.md) (section 11 sexies). Choix à valider : les 34 de cadrage (P, M, E) et X1 à X25 ; à regarder d'abord : M1, P1, P9, X12 (l'alerte ne se voit que dans la barre d'appel, pas dans le panneau du bas, contre la lettre de F445), X4 (fondu d'entrée de 10 ms à l'ouverture du micro), X20 (tracé du mégaphone repris de Lucide, licence ISC), X23.

**Limites connues de la V1.10** (détail dans [v1.10/historique.md](v1.10/historique.md) et [v1.10/recette.md](v1.10/recette.md)) : touche de parole prioritaire relâchée pendant que la boucle du client est occupée, la fin n'atteint le serveur qu'une fois la boucle libre et les autres restent baissés d'ici là ; à l'arrivée dans un canal pendant une parole prioritaire, les autres peuvent être entendus à plein un court instant ; liaison audio perdue sans fermeture propre, la parole prioritaire dure jusqu'à l'expiration ICE (15 à 20 s, non mesuré) ; en réduction de bruit « Avancée », le premier bloc d'après une ouverture attend la purge du réducteur sur le fil qui alimente aussi le haut-parleur (effet audible non mesuré) ; une alerte micro coupé est perdue si le dernier autre participant part juste avant son traitement ; à la toute première entrée en vocal, la chaîne démarre « non coupée par un admin » jusqu'à la réponse du serveur.

**Défaut antérieur confirmé par T155, non corrigé, à décider par Bastien** : au premier démarrage sur une base neuve avec un fichier miroir, les réglages du fichier sont perdus et le fichier est réécrit avec les valeurs par défaut (`mirror/startup.rs::empty_like`) ; évité pour `link_previews` et pour l'atténuation seulement. **Corrigé au passage** : `client-core` avec la seule feature `audio` ne compilait plus depuis T159 (import corrigé par T163 ; ni la CI ni la boucle ne couvrent cette configuration).

**La V1.9 « Aperçus de liens » est codée et recettée sur papier** : T140 à T152 faites (étapes 80 à 86, le 21 et le 22/12/2026), exigences F381 à F428, protocole 10. Version `0.9.0-beta.1` dans `Cargo.toml`, **sans tag** : il est posé par Bastien. Recette : [v1.9/recette.md](v1.9/recette.md) ; tâches : [v1.9/historique.md](v1.9/historique.md) ; choix : [v1.9/decisions.md](v1.9/decisions.md).

**Dernier état vérifié (V1.9)** : `main` à `7f57417` (recette T152) : `cargo fmt`, les trois `clippy`, `cargo test --workspace` : 4 094 réussis, 0 échec, 1 ignoré ; **CI verte sur `7f57417`** (run 50954279414, les six jobs), et avant sur `202b2e4`, `a652c85`, `3862019`, `6629b24`, `df441e2`, `b353b6d`. Le run de `202b2e4` (50881189585) avait d'abord échoué faute de runner macOS, relancé vert. Image Docker de 24,1 Mo (arm64). Un seul renvoi au dev sur toute la version (T146 : plafonds par domaine et domaines fermés non appliqués aux redirections ni aux miniatures, test de migration en échec).

**Rien de la V1.9 n'a été vu à l'écran ni essayé contre un vrai site** : trente-sept essais dans [v1.9/essais.md](v1.9/essais.md), rangés dans [ESSAIS.md](ESSAIS.md) (section 11 quinquies). Seul le prototype T140 a contacté de vrais sites. Choix à valider : les 34 de cadrage, P1, P2, P4, P6 et X1 à X20 ; le plus lourd est X20 (mémoire résidente de +145,2 Mio pour un JPEG progressif CMYK au plafond de décodage, tas à +97,9 Mio pour une cible de 128).

**Limites connues de la V1.9** : le test de F427 ne prouve pas grand-chose pour le lien qui reçoit l'aperçu ; une échéance atteinte pendant la résolution du nom d'une redirection est comptée contre le domaine précédent ; F416 et le code divergent sur un titre vide (pas d'aperçu, comme F384) ; `mirror/startup.rs::empty_like` copierait les autres réglages du fichier au premier démarrage sur une base neuve (relevé par T148, non vérifié). Détail dans [v1.9/recette.md](v1.9/recette.md).

**Disque** : le 22/12/2026, `target/debug/build` du dépôt principal pesait 260 Go et `target/*/incremental` 63 Go ; les deux ont été supprimés (régénérables), ainsi que 19 anciens worktrees d'agents déjà fusionnés. `scripts/clean-worktrees.sh` ne regarde pas le `target/` principal : à surveiller au début d'une session (`df -h`). Restent les worktrees `proto/v1.4` et `proto/v1.6`.

**Branche `proto/v1.9`** (prototype T140, `c43fe5d`) : poussée, jamais fusionnée.

**La V1.8 « Rester joignable » est codée et recettée sur papier** : T116 à T134 faites (étapes 68 à 77), exigences F315 à F378, protocole 9. Version `0.8.0-beta.2` dans `Cargo.toml` depuis la passe de fixes du 20/12/2026 (T135 à T139 : exigences F319, F322, F339, F344, F349, F351, F358 modifiées, F379 et F380 ajoutées ; protocole toujours 9, avec l'état `refused` en plus), **sans tag** : il est posé par Bastien. Recette : [v1.8/recette.md](v1.8/recette.md) ; tâches : [v1.8/historique.md](v1.8/historique.md) ; choix : [v1.8/decisions.md](v1.8/decisions.md) ; plan : [v1.8/plan.md](v1.8/plan.md). Les plans des versions passées sont dans `docs/v1.x/plan.md`.

**Aucun essai à la main n'est fait** : une seule séance à prévoir, liste dans [ESSAIS.md](ESSAIS.md) (section 11 quater) et ordre dans [v1.8/essais.md](v1.8/essais.md) (67 essais). Les 59 « Choix à valider (V1.8) » et ceux pris en route (« à valider par Bastien » dans [v1.8/decisions.md](v1.8/decisions.md)) attendent Bastien.

**Dernier état vérifié** : `main` après la passe de fixes (`0.8.0-beta.2`) : `cargo fmt`, les trois `clippy`, `cargo test --workspace` : 3 753 réussis, 0 échec, 1 ignoré ; CI verte sur `3549e1f` (T135, T137, T138 ; run 50648211716) et sur `2f6eb81` (T136 et version ; run 50651710270). Avant la passe : `main` à `6e76e74` (recette T134) : `cargo fmt`, les trois `clippy`, `cargo test --workspace` : 3 726 réussis, 0 échec, 1 ignoré. CI : verte sur `5a61736` ; en échec sur `800cb9a` (T133) par le seul test `the_autostart_box_reads_and_sets_the_system`, corrigé depuis (`721ea99`) ; en échec sur `6e76e74` par manque de place sur le disque du runner Linux, tests passés ; **verte sur `af7b245`** (run 50580038139), qui libère de la place avant les compilations du job Linux. Recette T134 : voir les résultats de [v1.8/recette.md](v1.8/recette.md#résultats) ; image Docker de 21,3 Mo (arm64).

**Code jamais exécuté** : les notifications et l'icône sous Windows (compilées par la CI seulement) ; aucune notification réelle émise sous macOS ; icône, pastille, fenêtre cachée et lancement au démarrage vus seulement dans les prototypes T116 et T118, pas dans le client livré.

**Tests instables sous charge**, réussis relancés seuls (pendant la V1.9 : le délai vocal, `a_cap_changed_by_the_configuration_applies_live` et `a_place_set_to_all_notifies_and_its_level_survives_a_relaunch`, nouveau ; `hostile_pages_of_one_mib_are_read_in_bounded_linear_time` a été durci par T146) : `software_delay_of_the_voice_chain_stays_under_80_ms`, `a_viewer_switches_from_one_share_to_another`, `the_mic_test_records_the_processed_voice_and_sends_nothing`, `a_cap_changed_by_the_configuration_applies_live`, `advanced_noise_reduction_is_applied_mid_call_by_the_full_engine`, `changed_certificate_raises_the_alert_then_trust_reconnects` ; pendant la V1.10 : `the_server_answers_during_a_decode` (50,7 ms pour une limite de 50) et, sur la CI Linux, `a_mute_while_the_settings_are_being_written_stops_the_voice` (run 51133599781, témoin « la voix part, micro ouvert » dépassé ; cause non prouvée), tous deux rangés dans le groupe `load-sensitive` de nextest avec les tests de `closed_mic_busy`. Sur la CI Linux, `a_restart_erases_what_nothing_references` a échoué une fois (run 50543552480 : 2 fichiers au lieu de 3 ; cause non prouvée, course supposée à l'arrêt du serveur). `a_profile_with_100_000_messages_answers_in_less_than_50_ms` était une vraie régression, corrigée (`5a61736`, index couvrant). `the_autostart_box_reads_and_sets_the_system` était un défaut du test (le faux système n'était relu qu'à un nouvel écran), corrigé le 20/12/2026.

**Branche `proto/v1.8`** (exemples des prototypes T116 à T118) : non fusionnée, PR brouillon [smbpunt/disvoice#5](https://github.com/smbpunt/disvoice/pull/5) ; sa dernière CI est verte (run 50504991007, relue le 20/12/2026).

**Limites connues de la V1.8** : listées dans [v1.8/decisions.md](v1.8/decisions.md) et dans « Limites connues (V1.8) » de [PROTOCOL.md](PROTOCOL.md).

**La V1.7** : tag `v0.7.0-beta.1` posé sur son commit de recette ; recette [v1.7/recette.md](v1.7/recette.md). **Tags plus anciens** : `v0.6.0-beta.3` sur `2e4f814` (release complète). `0.6.0-beta.4` n'a jamais eu de tag. **T93** (mémoire des GIF animés, R8 de la V1.6) reste à lancer à part, machine libre. T100 reste ouverte jusqu'à l'essai T114.1.

**Reste à Bastien** :

- poser le tag `v0.10.0-beta.1` ;
- la séance d'essais de la V1.10 (section 11 sexies de [ESSAIS.md](ESSAIS.md) ; trois postes dont deux admins, un partage avec son, un micro Bluetooth) et ses choix à valider ;
- décider du défaut du premier démarrage avec un fichier miroir (voir plus haut) ;
- poser le tag `v0.9.0-beta.1` ;
- la séance d'essais de la V1.9 (section 11 quinquies de [ESSAIS.md](ESSAIS.md)) et ses choix à valider, X20 d'abord ;
- committer ses notes d'essais du 21/12/2026 (`docs/ESSAIS.md` et `docs/v1.8/essais.md`, laissées non commitées) ;
- poser le tag `v0.8.0-beta.2` (aucun tag `v0.8.0-beta.1` n'a été posé) ;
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

La V1.9 est dans [v1.9/plan.md](v1.9/plan.md). La V1.8 est dans [v1.8/plan.md](v1.8/plan.md). La V1.7 est dans [v1.7/plan.md](v1.7/plan.md).

## Passe de fixes V1.8 (étapes 78 et 79)

Faite le 20/12/2026 : T135 à T139, les six points « À corriger » de la séance Windows. Détail dans [v1.8/historique.md](v1.8/historique.md), choix dans [v1.8/decisions.md](v1.8/decisions.md) (« passe de fixes »), essais T135.1 à T138.4 dans [v1.8/essais.md](v1.8/essais.md).

## V1.10

« Vocal » : la parole prioritaire d'un admin, qui baisse les autres voix chez les auditeurs de son canal, et l'alerte micro coupé, qui prévient qu'on parle dans le vide. Exigences F429 à F447 de [v1.10/exigences.md](v1.10/exigences.md) ; F20, F25, F59, F62, F65, F76, F90, F102, F138 à F140, F142, F145, F181, F262 et F357 étendues. Choix fonctionnels arrêtés : `docs/v1.10/spec.md`, qui fait foi. Choix techniques et choix de cadrage à valider : [v1.10/decisions.md](v1.10/decisions.md). Protocole 11, décrit ci-dessous et écrit dans [PROTOCOL.md](PROTOCOL.md) par T153. Version visée à la fin : `0.10.0-beta.1`.

F447 (micro fermé, aucune voix ne quitte la machine) est exigée avec ses tests : T156 et T157 ne sont finies que s'ils existent tous et passent (sauf ceux de la touche de parole prioritaire, portés par T159), et aucune tâche suivante ne les affaiblit.

### Architecture V1.10

Pas de nouveau crate, pas de nouveau binaire, pas de nouveau port, pas de dépendance ajoutée, pas de prototype. Le serveur ne décode toujours aucun son : la baisse est faite par chaque auditeur.

- **Ce qui existe déjà** (relevé du 22/12/2026, [v1.10/decisions.md](v1.10/decisions.md)) : une porte d'émission unique et pure (`MicGate`), un seul point d'encodage, tout le mixage dans le fil de traitement audio (pas dans le callback), un état « parle » déclaré par le client et rediffusé à ceux qui voient le canal, aucune portée « présents dans le canal vocal », un volume par utilisateur sans rampe, une règle unique pour les sons (`cue_allowed`). Micro fermé, rien ne part aujourd'hui, mais la première trame après la réouverture peut porter 10 à 40 ms de son d'avant.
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

Toutes faites : voir [v1.10/historique.md](v1.10/historique.md).


### Refus à la relecture

Ceux des versions précédentes s'appliquent ([v1.2/plan.md](v1.2/plan.md) à [v1.9/plan.md](v1.9/plan.md)), avec `docs/v1.10/spec.md` comme périmètre. S'ajoutent :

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

## Boucle de travail

Trois rôles : l'**orchestrateur** (session principale, Fable), le **dev senior** (Opus) et le **dev junior** (Sonnet, tâches simples). L'orchestrateur ne code pas les tâches lui-même. Chaque tâche du plan porte un niveau, fixé quand la version est préparée, qui décide du modèle et des relectures :

| Niveau | Quand | Dev | Revue par le dev | Vérification de l'orchestrateur |
| --- | --- | --- | --- | --- |
| **Simple** | Côté client seulement (`client-core`, `client`, catalogues i18n, et dans `crates/platform` une image ou une valeur de plus dans un code qui existe, sans nouvel appel système), le besoin est entièrement décrit et suit un mécanisme qui existe déjà : un bouton déplacé, une confirmation, un texte, un état de plus, un test, la plupart des retours d'essais | Dev junior (Sonnet) | Non ; un agent Opus en effort `medium` lance `code-review medium` sur son diff, et ce qui est fondé retourne au dev junior | Aucune |
| **Normale** | Côté client, mais avec un mécanisme nouveau ou un choix de conception à faire, ou un nouvel appel système ou un nouveau module dans `crates/platform` | Dev senior (Opus) | `code-review medium` | Lit la liste des fichiers modifiés (`git diff --stat`) et le rapport du dev ; build, lint et tests complets ; n'ouvre le diff que si un fichier, le rapport ou un test l'inquiète |
| **Sensible** | Protocole, serveur, droits, base de données ou chaîne audio temps réel touchés | Dev senior (Opus) | `code-review medium` | Lit le diff contre les exigences F et « Refus à la relecture » ; build, lint et tests complets |

Chaque vérification ne se fait qu'une fois : la revue du dev (`code-review`, la commande intégrée à Claude Code) cherche les bugs et les écarts aux règles de `CLAUDE.md`, l'orchestrateur vérifie la spec et que tout tient ensemble. Pas d'autre relecture. Le niveau se décide sur le risque, pas sur le nombre de crates ni de lignes. Le côté Sensible est strict : un doute sur le protocole, le serveur, les droits, la base ou l'audio, et la tâche est Sensible. Hors de ce côté Sensible, un doute ne fait pas monter la tâche : si le mécanisme existe déjà, elle est Simple. Une tâche qui sort de son périmètre en cours de route, ou devient nettement plus grosse que prévu, est reprise au niveau au-dessus.

1. L'orchestrateur lance un dev par tâche (deux en parallèle quand l'étape le prévoit), avec la tâche, les exigences F concernées et les fichiers autorisés. Deux tâches simples d'une même étape qui touchent les mêmes fichiers vont au même dev junior.
2. Le dev implémente (pour une tâche simple, la revue est faite par l'agent Opus `medium` lancé par l'orchestrateur, pas par le dev junior), fait passer `cargo fmt`, `cargo clippy` et les tests, lance la revue prévue par le niveau, corrige ce qu'il juge fondé, puis rend la main avec un rapport court : ce qui est fait, ce qui ne l'est pas, les remarques de revue écartées et pourquoi. Il ne commite pas.
3. L'orchestrateur vérifie selon le niveau. Si c'est insuffisant, il renvoie le dev corriger. Les tests complets du workspace et les deux `clippy` à part tournent au moins une fois par étape, même si elle ne contient que des tâches simples.
4. Il coche la tâche, la déplace dans `historique.md` du dossier de la version en cours, note les décisions dans son `decisions.md` et les essais à la main dans son `essais.md`, avec une ligne dans la liste vivante [ESSAIS.md](ESSAIS.md), commite le code et ses documents ensemble, pousse sur `main` une seule fois par tâche (une seule fois par étape quand deux agents travaillent en parallèle), supprime le worktree du dev (`git worktree remove`, la branche reste), puis lance la tâche suivante. Filet de sécurité : `scripts/clean-worktrees.sh`, lancé par un hook Claude local, retire les worktrees propres déjà fusionnés et vide le `target/` des autres après une heure sans activité.
