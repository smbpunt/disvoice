# Disvoice — Plan d'implémentation

La spec est dans [SPEC.md](SPEC.md). Ce fichier ne contient que le travail en cours : l'architecture, l'état de reprise et les tâches qui restent. La V1.10, T153 à T163, est faite le 22/12/2026 (comme la V1.9, T140 à T152, la V1.8, T116 à T134, et sa passe de fixes, T135 à T139). La V1.12, T164 à T187, est faite le 25/12/2026. La V1.13, T188 à T201, est faite le 26/12/2026. La V1.14, T202 à T227, est en cours. Une tâche vérifiée et commitée est cochée, puis déplacée dans l'historique.

Les documents de suivi sont rangés par version, dans `docs/v1.x/` : `spec.md` (choix fonctionnels arrêtés avec Bastien), `exigences.md` (exigences F numérotées), `plan.md` (versions passées), `historique.md`, `decisions.md`, `recette.md`, `essais.md`. Les fichiers du même nom à la racine de `docs/` n'en sont que l'index. Les exigences numérotées (F) sont dans `exigences.md` du dossier de leur version ; [SPEC.md](SPEC.md) ne garde que l'objectif, les principes, les choix techniques, les exigences non fonctionnelles et le périmètre. Une tâche de la version en cours ne lit que ce fichier, [SPEC.md](SPEC.md) et le dossier de sa version ; une exigence F d'une version passée se retrouve par une recherche dans `docs/`.

| Fichier | Contenu |
| --- | --- |
| [HISTORIQUE.md](HISTORIQUE.md) | Tâches terminées, par version |
| [DECISIONS.md](DECISIONS.md) | Décisions prises en cours de route et mesures des prototypes, par version |
| [ESSAIS.md](ESSAIS.md) | Liste unique de ce que Bastien doit encore essayer à la main, par thème ; détail dans les pages par version |
| [RECETTE.md](RECETTE.md) | Ce qui ne se vérifie pas automatiquement, et les recettes par version |

Quand une nouvelle version commence, la section de la version terminée part dans `docs/v1.x/plan.md`.

## Versions cadrées

Choix fonctionnels arrêtés avec Bastien le 24/12/2026, dans cet ordre : [V1.12](v1.12/spec.md) (partage d'écran, mosaïque, webcam ; faite, T164 à T187), [V1.13](v1.13/spec.md) (thèmes ; faite, T188 à T201), [V1.14](v1.14/spec.md) (musique et vidéos YouTube ; découpée ci-dessous, T202 à T227). La V1.11 n'existe pas : « Rôles et salons » est repoussée en V1.15.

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

## Reprise — état au 28/12/2026

**V1.14 : première livraison publiée, seconde en attente des retours de Bastien** (session `/goal` du 24/12/2026, T164 à T227). V1.12 et V1.13 finies : tags `v0.12.0-beta.1` et `v0.13.0-beta.1` posés et publiés le 25/12/2026 ; `v0.13.0-beta.2` posé le 26/12/2026 sur `b1316066`, CI verte partout, macOS compris (run 51865649078), publication : run 51868277264.

- **T202** (prototype du lecteur) : bon sous macOS et sous Windows (T202.1 fait par Bastien le 26/12/2026), mesures dans [v1.14/decisions.md](v1.14/decisions.md).
- **T203** (prototype `yt-dlp`) : fini le 28/12/2026. Sur le NAS, 96,5 % de réussites, mais des temps au-dessus des seuils, acceptés par Bastien. Pas de moteur JavaScript ; Deno en secours est une piste pour plus tard. Mesures et décision dans [v1.14/decisions.md](v1.14/decisions.md).
- **Faites** : T204, protocole 14 (étape 116) ; T205, droits et configuration du serveur, et T206, état et règles du client (étape 117) ; T207, messages de lecture au serveur, et T208, lecteur macOS et page (étape 118) ; T209, file et horloge du serveur (étape 119) ; T210, lecteur Windows (étape 119) ; T211, lancement par un lien, et T212, commandes et bandeau (étape 120) ; T213, lecteur dans l'appel, et T214, messages, aperçu et réglages (étape 121) ; T215, fenêtre à part et plein écran, et T216, confidentialité, outils et documentation (étape 122) ; T217, recette des vidéos (étape 123) ; T219, programme de musique, connexion et recherche (étape 124) ; T220, session du programme et recherche au serveur (étape 125) ; T221, son et cache du programme (étape 125) ; T223, mises à jour de `yt-dlp` (étape 126) ; T225, `!play`, résultats et états du client (étape 127) ; T226, image, publication et documentation (étape 128).
- **Hors plan** : tests fiables sous charge, et T228, trois corrections du partage, faits le 26/12/2026.
- **Première livraison, les vidéos** : codée et recettée, version `0.14.0-beta.1`. Recette, choix et limites : [v1.14/recette.md](v1.14/recette.md). Tag `v0.14.0-beta.1` posé le 26/12/2026 sur `2e3e4393`, publié (run 51989623948) : client macOS, client Windows, image du serveur. L'image de musique n'est pas publiée, comme prévu (X58).
- **Arrêt depuis le 26/12/2026** : aucun travail en cours, aucune branche ni PR ouverte pour la V1.14, sauf les prototypes.
- **Pour reprendre** : prochaine étape choisie par Bastien le 28/12/2026, la musique YouTube, avec des corrections et des améliorations d'interface dans la même version ([feuille de route](FEUILLE-DE-ROUTE.md)). Liste cadrée avec lui le 28/12/2026 : choix D1 à D30 de [v1.14/decisions.md](v1.14/decisions.md), [maquettes](v1.14/maquettes.html). Restent T218, T222, T224 et T229 à T236, puis T227, qui pose le tag `v0.14.0-beta.2`.
- **À ne pas oublier** : [MUSIQUE.md](MUSIQUE.md) doit traiter le NAS sans Internet pour ses conteneurs (`network_mode: host`) et `pids_limit` ignoré par son noyau ; le dépôt Docker Hub de `disvoice-music` et son jeton sont à préparer par Bastien (T226.4) ; toute version publiée avant T222 s'ajoute à la condition de `release.yml`.
- **Dernier état vérifié** : `main` à `2e3e4393` (T217) : 6 078 réussis, 0 échec, 4 bancs ignorés ; CI verte partout, macOS et images Docker compris (runs 51986284105 et 51986284075).
- **Écart** : T225 (`e8c1f391`) a été poussée avec un test rouge, `software_delay_of_the_voice_chain_stays_under_80_ms` (86,3 ms, machine chargée). Rejoué au calme : 10 réussites sur 10, entre 66,7 et 68,5 ms.
- **À signaler** : la liste d'`unsafe` permis dans `CLAUDE.md` ne cite ni la veille (T187) ni la barre de titre des fenêtres (T191).

### Avant la V1.14

**La V1.13 « Thèmes » est codée et recettée sur papier** : T188 à T201 faites les 25 et 26/12/2026 (étapes 105 à 114), exigences F490 à F513, protocole 13, migration 0025. Versions `0.13.0-beta.1` et `0.13.0-beta.2`. Recette, choix X1 à X36 et limites : [v1.13/recette.md](v1.13/recette.md) ; tâches : [v1.13/historique.md](v1.13/historique.md). **Dernier passage complet** : 5 350 réussis, 4 bancs ignorés, 1 échec sous charge : `the_server_answers_during_a_decode` (V1.9), dont le décodage dépasse le délai d'attente du test quand la machine compile à côté ; réussi seul au calme. Rien vu à l'écran ni sous Windows : 52 essais dans [v1.13/essais.md](v1.13/essais.md). À regarder d'abord : T188.1 (fond fixe par défaut sous Windows ou non), l'émoji composé refusé (X6), la mémoire avec une image de fond, 188 Mo pour une cible de 150 (X8). Deux tests instables corrigés pendant T200 et T201, dans les tests et l'outil de charge seulement : `an_invisible_reading_goes_out_at_a_visible_connection` et `eight_clients_on_two_channels_pass_the_load_test`. Défaut corrigé au passage dans la 0.13.0-beta.1 : un spectateur pouvait rester figé après une mauvaise passe du réseau (présent dans la 0.12.0-beta.1).

**La V1.12 « Partage et webcam » est codée et recettée sur papier** : T164 à T184, T186 et T187 faites les 24 et 25/12/2026 (étapes 93 à 104), exigences F448 à F489, protocole 12, migration 0024. Version `0.12.0-beta.1`. Recette, choix X1 à X54 et limites : [v1.12/recette.md](v1.12/recette.md) ; tâches : [v1.12/historique.md](v1.12/historique.md). **Dernier passage complet** : 4 981 réussis, 0 échec, 4 bancs ignorés. CI verte sur `c41a53bf` (run 51788096089), avant le commit de version. Aucune vraie caméra ni aucun partage réel essayé : 144 essais dans [v1.12/essais.md](v1.12/essais.md). À regarder d'abord : la phrase de F474 tenue en partie (X7), la mémoire du client dans les premières minutes (T183.1), et la limite au-delà de 50 personnes par canal (T182).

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

**Tests instables sous charge**, réussis relancés seuls (pendant la V1.9 : le délai vocal, `a_cap_changed_by_the_configuration_applies_live` et `a_place_set_to_all_notifies_and_its_level_survives_a_relaunch`, nouveau ; `hostile_pages_of_one_mib_are_read_in_bounded_linear_time` a été durci par T146) : `software_delay_of_the_voice_chain_stays_under_80_ms`, `a_viewer_switches_from_one_share_to_another`, `the_mic_test_records_the_processed_voice_and_sends_nothing`, `a_cap_changed_by_the_configuration_applies_live`, `advanced_noise_reduction_is_applied_mid_call_by_the_full_engine`, `changed_certificate_raises_the_alert_then_trust_reconnects` ; pendant la V1.10 : `the_server_answers_during_a_decode` (50,7 ms pour une limite de 50) et, sur la CI Linux, `a_mute_while_the_settings_are_being_written_stops_the_voice` (run 51133599781, témoin « la voix part, micro ouvert » dépassé ; cause non prouvée), tous deux rangés dans le groupe `load-sensitive` de nextest avec les tests de `closed_mic_busy`. Sur la CI Linux, `a_restart_erases_what_nothing_references` a échoué une fois (run 50543552480 : 2 fichiers au lieu de 3 ; cause non prouvée, course supposée à l'arrêt du serveur). `a_profile_with_100_000_messages_answers_in_less_than_50_ms` était une vraie régression, corrigée (`5a61736`, index couvrant). `the_autostart_box_reads_and_sets_the_system` était un défaut du test (le faux système n'était relu qu'à un nouvel écran), corrigé le 20/12/2026. **Corrigés le 26/12/2026** (lot hors plan, [v1.14/historique.md](v1.14/historique.md)) : test du micro, réduction avancée, décodage d'images, sons d'interface (`kick_and_ban_are_heard_and_shown` et sa famille), import d'un thème refusé, voix baissée par un admin.

**Branche `proto/v1.8`** (exemples des prototypes T116 à T118) : non fusionnée, PR brouillon [smbpunt/disvoice#5](https://github.com/smbpunt/disvoice/pull/5) ; sa dernière CI est verte (run 50504991007, relue le 20/12/2026).

**Limites connues de la V1.8** : listées dans [v1.8/decisions.md](v1.8/decisions.md) et dans « Limites connues (V1.8) » de [PROTOCOL.md](PROTOCOL.md).

**La V1.7** : tag `v0.7.0-beta.1` posé sur son commit de recette ; recette [v1.7/recette.md](v1.7/recette.md). **Tags plus anciens** : `v0.6.0-beta.3` sur `2e4f814` (release complète). `0.6.0-beta.4` n'a jamais eu de tag. **T93** (mémoire des GIF animés, R8 de la V1.6) reste à lancer à part, machine libre. T100 reste ouverte jusqu'à l'essai T114.1.

**Corrigé par T228, relevé par Bastien sous Windows le 26/12/2026** (V1.12, `0.13.0-beta.2` ; corrections dans la `0.14.0-beta.1`, essais T228.1 à T228.9) : partage qui continue quand la fenêtre partagée est fermée, liste des applications absente de « Changer de source ou de qualité », message d'erreur au changement de canal pendant un partage. Détail : [v1.12/essais.md](v1.12/essais.md). **À recadrer avec lui** (V1.13) : des thèmes plus gaming, plus proches des maquettes, un fond animé qui se voit (aucun mouvement vu sous Windows), et le halo de parole dans tous les thèmes. Détail : [v1.13/essais.md](v1.13/essais.md).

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
- la CI ne se lance pas pour un push qui ne touche que `docs/` ou des `.md`, sauf `docs/THEMES.md` (`paths` de `ci.yml`) : la CI à lire est alors celle du dernier commit de code ;
- macOS a son propre workflow (`ci-macos.yml`, « CI macOS ») et ne bloque plus rien : la release sort avec le serveur et le `.zip` Windows, le `.dmg` s'y ajoute quand il est prêt. Faute de runner macOS, relancer les jobs en échec ;
- le code Windows de `crates/platform` et de `crates/client` ne se compile pas sur le Mac : seule la CI le vérifie ;
- aucune mesure du client ne peut tourner pendant que Bastien utilise la machine (fenêtre recouverte non dessinée) ;
- le serveur n'attend pas la fin des sessions à l'arrêt : un test ne doit rien affirmer sur le disque juste après `shutdown()`.

La V1.13 est dans [v1.13/plan.md](v1.13/plan.md). La V1.12 est dans [v1.12/plan.md](v1.12/plan.md). La V1.10 est dans [v1.10/plan.md](v1.10/plan.md). La V1.9 est dans [v1.9/plan.md](v1.9/plan.md). La V1.8 est dans [v1.8/plan.md](v1.8/plan.md). La V1.7 est dans [v1.7/plan.md](v1.7/plan.md).

## Passe de fixes V1.8 (étapes 78 et 79)

Faite le 20/12/2026 : T135 à T139, les six points « À corriger » de la séance Windows. Détail dans [v1.8/historique.md](v1.8/historique.md), choix dans [v1.8/decisions.md](v1.8/decisions.md) (« passe de fixes »), essais T135.1 à T138.4 dans [v1.8/essais.md](v1.8/essais.md).

## V1.14

« Musique et vidéos YouTube ». Exigences F514 à F564 de [v1.14/exigences.md](v1.14/exigences.md) ; F118, F381, F385, F400, F427, F434, F435, F465, F467 et F489 étendues. Choix fonctionnels arrêtés : `docs/v1.14/spec.md`, qui fait foi. Choix techniques, limites et choix à valider : [v1.14/decisions.md](v1.14/decisions.md). Commence quand la V1.13 est finie. Deux livraisons, chacune avec sa version : `0.14.0-beta.1` (vidéos par lien), puis `0.14.0-beta.2` (musique, recherche, playlists).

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

Écrit en entier par T204, musique comprise.

**Protocole 15, avec la `0.14.0-beta.2`** (cadrage du 28/12/2026, F514 à F564) ; ce qui suit décrit encore le 14 :

- retiré : `set_playback_volume`, `PlaybackVolume` et `volume` de `playback_queue_changed` ;
- ajouté : déplacer un élément de la file (admin), message d'une playlist, message d'une vidéo dès son tour et qui peut changer, vidéo d'un message encore en cours ou non, attente après un refus de YouTube avec le temps restant, nombre d'épinglés d'un canal ;
- changé : 200 éléments par file, envoyée par morceaux si elle dépasse une trame ; `speaking_changed` aux seuls présents du canal.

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
| 124 | T218, déplacée à l'étape 129 | T219 — programme de musique : connexion, recherche |
| 125 | T220 — serveur : session du programme, recherche | T221 — programme de musique : son et cache |
| 126 | T222, déplacée à l'étape 131 | T223 — programme de musique : mises à jour |
| 127 | T224, déplacée à l'étape 132 | T225 — client : `!play`, résultats, états |
| 128 | T226 — image, publication, documentation | — |
| 129 | T218 — prototype : musique dans le relais | T229 — client : corrections d'affichage |
| 130 | T234 — serveur : file, playlists et messages | T230 — partage sous Windows 10, webcam |
| 131 | T222 — serveur : musique dans le vocal | T231 — client : bandeaux d'information |
| 132 | T224 — client : écouter la musique | T235 — serveur et programme : attentes |
| 133 | T236 — client : écrans vidéo et musique | T232 — anneau, épinglés, réduction de bruit |
| 134 | T233 — client : sélection du texte | — |
| 135 | T227 — recette V1.14 et version `0.14.0-beta.2` | — |

Les règles des étapes à deux agents s'appliquent (un worktree par agent, branche `v1.14/tNNN`). Aucune tâche ne dépend d'une tâche de sa propre étape. Croisements connus :

- Étape 118 : T207 est tout serveur et bot ; `MessageContent` et ses `match` sont déjà faits par T204. T208 ne touche que `platform` et la page.
- Étape 120 : T211 est tout serveur, T212 tout client.
- Étape 121 : `views/call.rs` est à T213 ; T214 a le chat, l'aperçu et l'administration.
- Étape 127 : T224 a l'audio, T225 le modèle et les vues.

**Niveaux** : T204, T205, T207, T209, T211, T213, T219 à T224 sont **sensibles** (protocole, droits, base, contenu reçu du réseau, exécution d'un programme extérieur, ce qui joue et s'entend). T206, T208, T210, T212, T214, T215, T225 et T226 sont **normales** ; pour T208 et T210, l'orchestrateur relit en plus l'`unsafe` et l'isolement de la page. T216 est **simple**. T232, T234 et T235 sont **sensibles** ; T229, T230, T231, T233 et T236 sont **normales**. T202, T203, T217, T218 et T227 vont à un dev senior.

**Windows** : T210 et T213 passent par une PR brouillon pour avoir la CI. **Fichiers proches de 400 lignes** : `messages/client.rs`, `messages/server.rs`, `server/view.rs`, `voice/relay.rs`, `rights.rs`, `config/describe.rs`, `config/parse.rs`, `provisioning/mod.rs`, `hub/roster.rs`, `model/chat.rs`, `model/events.rs`, `runtime/execute.rs`, `composer.rs`, `views/channels.rs` (relevé avant la V1.12, à refaire) ; chaque tâche découpe ceux qu'elle touche avant d'y ajouter.

### Tâches

**Première livraison : les vidéos**

- [x] **T203** — Prototype : `yt-dlp`. Tableau ci-dessus. Mesuré sur ce Mac le 26/12/2026 et sur le NAS de Bastien du 26 au 28/12/2026 (T203.1).

**Seconde livraison : la musique**

- [ ] **T218** — Prototype : musique dans le relais (après T203). Tableau ci-dessus.
- [ ] **T222** — Serveur : musique dans le vocal (sensible, après T218 et T220).
  - `voice/music.rs`, `TrackSource`, pistes, cadence, vérification des trames, attente et reprise, file commune avec les vidéos.
  - Exigences : F544, F547 à F549. Tests : horloge injectée ; trame trop grosse, trop longue ou non demandée ; coupure de 5 s, 30 s, 90 s et 11 minutes avec dix morceaux en file (F549 modifiée) ; musique puis vidéo ; auditeurs du canal seulement ; charge de F548.
- [ ] **T224** — Client : écouter la musique (sensible, après T222).
  - Voie stéréo à part, volume de chacun (plus de volume commun), baisse, casque coupé, changement de canal.
  - Exigences : F526, F544. Tests : aucune allocation dans le callback, baisse par la parole prioritaire, casque coupé, trois partages et une musique.
- [ ] **T234** — Serveur : file, playlists et messages (sensible).
  - Protocole 15 et `PROTOCOL.md` ; volume commun retiré partout, `disvoice-cli` compris ; 200 éléments dont 100 par membre ; ordre changé par un admin ; message d'une vidéo dès son tour ; message unique d'une playlist.
  - Exigences : F514, F519, F524, F526, F539, F543, F562, F563.
- [ ] **T235** — Serveur et programme de musique : attentes (sensible, après T222 et T234).
  - Attente de 10 puis 30 minutes après un refus de YouTube, file gardée et « Reprendre » ; [MUSIQUE.md](MUSIQUE.md) : NAS sans Internet pour ses conteneurs, `pids_limit` ignoré, attente.
  - Exigences : F549, F564.
- [ ] **T236** — Client : écrans vidéo et musique (normale, après T224, T234 et T235).
  - Maquettes, choix D1 à D11, D15, D18 à D20 et D23 : barre sous la vidéo, bot et sa carte, boutons de la file, bouton du chat, plein écran, volume du lecteur.
  - Exigences : F526 à F528, F535, F539, F562 à F564.

**Corrections et interface**

- [ ] **T229** — Client : corrections d'affichage (normale). Boutons de la fenêtre, curseurs, avatars centrés, rangée pendant un partage. Exigences : F181, F481, F556, F557.
- [ ] **T230** — Partage sous Windows 10 et fausse erreur de webcam (normale). À faire réessayer par le testeur. Exigences : F558, F561.
- [ ] **T231** — Client : bandeaux d'information (normale). Un type par message, les 64 endroits classés un par un. Exigences : F134, F559.
- [ ] **T232** — Anneau de parole, bouton des épinglés, réduction de bruit (sensible, après T234). Exigences : F126, F171, F181, F218, F440.
- [ ] **T233** — Client : sélection du texte du chat (normale). Vérifier d'abord ce que gpui 0.2.2 permet ; s'il ne permet pas la sélection sur plusieurs messages, s'arrêter et demander. Exigence : F560.

**Fin de version**

- [ ] **T227** — Recette V1.14 et version `0.14.0-beta.2` (dev senior).
  - Chaque exigence F514 à F564 rattachée à son test ou à son essai, essais rangés dans [ESSAIS.md](ESSAIS.md), choix pris en route rassemblés pour Bastien.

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
