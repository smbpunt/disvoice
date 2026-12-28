# Disvoice — Plan d'implémentation

La spec est dans [SPEC.md](SPEC.md). Ce fichier ne contient que le travail en cours : l'architecture, l'état de reprise et les tâches qui restent. La V1.10, T153 à T163, est faite le 22/12/2026 (comme la V1.9, T140 à T152, la V1.8, T116 à T134, et sa passe de fixes, T135 à T139). La V1.12, T164 à T187, est faite le 25/12/2026. La V1.13, T188 à T201, est faite le 26/12/2026. La V1.14, T202 à T245, est en cours. Une tâche vérifiée et commitée est cochée, puis déplacée dans l'historique.

Les documents de suivi sont rangés par version, dans `docs/v1.x/` : `spec.md` (choix fonctionnels arrêtés avec Bastien), `exigences.md` (exigences F numérotées), `plan.md` (versions passées), `historique.md`, `decisions.md`, `recette.md`, `essais.md`. Les fichiers du même nom à la racine de `docs/` n'en sont que l'index. Les exigences numérotées (F) sont dans `exigences.md` du dossier de leur version ; [SPEC.md](SPEC.md) ne garde que l'objectif, les principes, les choix techniques, les exigences non fonctionnelles et le périmètre. Une tâche de la version en cours ne lit que ce fichier, [SPEC.md](SPEC.md) et le dossier de sa version ; une exigence F d'une version passée se retrouve par une recherche dans `docs/`.

| Fichier | Contenu |
| --- | --- |
| [HISTORIQUE.md](HISTORIQUE.md) | Tâches terminées, par version |
| [DECISIONS.md](DECISIONS.md) | Décisions prises en cours de route et mesures des prototypes, par version |
| [ESSAIS.md](ESSAIS.md) | Liste unique de ce que Bastien doit encore essayer à la main, par thème ; détail dans les pages par version |
| [RECETTE.md](RECETTE.md) | Ce qui ne se vérifie pas automatiquement, et les recettes par version |

Quand une nouvelle version commence, la section de la version terminée part dans `docs/v1.x/plan.md`.

## Versions cadrées

Choix fonctionnels arrêtés avec Bastien le 24/12/2026, dans cet ordre : [V1.12](v1.12/spec.md) (partage d'écran, mosaïque, webcam ; faite, T164 à T187), [V1.13](v1.13/spec.md) (thèmes ; faite, T188 à T201), [V1.14](v1.14/spec.md) (musique et vidéos YouTube ; découpée ci-dessous, T202 à T245). La V1.11 n'existe pas : « Rôles et salons » est repoussée en V1.15.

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

**V1.14 : première livraison publiée, seconde préparée, prête à coder** (session `/goal` du 24/12/2026, T164 à T227). V1.12 et V1.13 finies : tags `v0.12.0-beta.1` et `v0.13.0-beta.1` posés et publiés le 25/12/2026 ; `v0.13.0-beta.2` posé le 26/12/2026 sur `b1316066`, CI verte partout, macOS compris (run 51865649078), publication : run 51868277264.

- **T202** (prototype du lecteur) : bon sous macOS et sous Windows (T202.1 fait par Bastien le 26/12/2026), mesures dans [v1.14/decisions.md](v1.14/decisions.md).
- **T203** (prototype `yt-dlp`) : fini le 28/12/2026. Sur le NAS, 96,5 % de réussites, mais des temps au-dessus des seuils, acceptés par Bastien. Pas de moteur JavaScript ; Deno en secours est une piste pour plus tard. Mesures et décision dans [v1.14/decisions.md](v1.14/decisions.md).
- **Faites** : T204, protocole 14 (étape 116) ; T205, droits et configuration du serveur, et T206, état et règles du client (étape 117) ; T207, messages de lecture au serveur, et T208, lecteur macOS et page (étape 118) ; T209, file et horloge du serveur (étape 119) ; T210, lecteur Windows (étape 119) ; T211, lancement par un lien, et T212, commandes et bandeau (étape 120) ; T213, lecteur dans l'appel, et T214, messages, aperçu et réglages (étape 121) ; T215, fenêtre à part et plein écran, et T216, confidentialité, outils et documentation (étape 122) ; T217, recette des vidéos (étape 123) ; T219, programme de musique, connexion et recherche (étape 124) ; T220, session du programme et recherche au serveur (étape 125) ; T221, son et cache du programme (étape 125) ; T223, mises à jour de `yt-dlp` (étape 126) ; T225, `!play`, résultats et états du client (étape 127) ; T226, image, publication et documentation (étape 128).
- **Hors plan** : tests fiables sous charge, et T228, trois corrections du partage, faits le 26/12/2026.
- **Première livraison, les vidéos** : codée et recettée, version `0.14.0-beta.1`. Recette, choix et limites : [v1.14/recette.md](v1.14/recette.md). Tag `v0.14.0-beta.1` posé le 26/12/2026 sur `2e3e4393`, publié (run 51989623948) : client macOS, client Windows, image du serveur. L'image de musique n'est pas publiée, comme prévu (X58).
- **Arrêt depuis le 26/12/2026** : aucun travail en cours, aucune branche ni PR ouverte pour la V1.14, sauf les prototypes.
- **Pour reprendre** : la `0.14.0-beta.2`, musique YouTube, corrections et interface ([feuille de route](FEUILLE-DE-ROUTE.md)). Choix de Bastien : D1 à D32 de [v1.14/decisions.md](v1.14/decisions.md), [maquettes](v1.14/maquettes.html). Partie technique préparée le 28/12/2026 par quatre sous-agents, vérifiée et tranchée ; choix X77 à X91 acceptés, sauf X80 et X87, annulés. **Musique et vidéo sont séparées depuis le 28/12/2026 (D31)** : le code de la `0.14.0-beta.1` les met encore dans une seule file. Restent T222, T224 et T229 à T245, puis T227, qui pose le tag `v0.14.0-beta.2`. Première étape : 129.
- **À ne pas oublier** : le dépôt Docker Hub public `disvoice-music` et un jeton qui peut y écrire sont à préparer par Bastien **avant le tag** : la publication attend les deux images, et un dépôt manquant bloque aussi le serveur et les clients. T226.4 (lancement à la main de `release.yml`) ne vérifie ni l'un ni l'autre. Toute version publiée avant T222 s'ajoute à la condition de `release.yml`.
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

« Musique et vidéos YouTube ». Exigences F514 à F564 de [v1.14/exigences.md](v1.14/exigences.md) ; F118, F381, F385, F400, F427, F434, F435, F465, F467 et F489 étendues ; pour la `0.14.0-beta.2`, F126, F134, F136, F171, F181, F185, F218, F306, F440 et F481 modifiées. Choix fonctionnels arrêtés : `docs/v1.14/spec.md`, qui fait foi. Choix techniques, limites et choix à valider : [v1.14/decisions.md](v1.14/decisions.md). Commence quand la V1.13 est finie. Deux livraisons, chacune avec sa version : `0.14.0-beta.1` (vidéos par lien), puis `0.14.0-beta.2` (musique, recherche, playlists).

F531 (rien vers YouTube sans accord), F533 (jamais de lecture cachée) et F548 (la voix n'y perd rien) sont exigées avec leurs tests.

**Consigne de Bastien (24/12/2026)** : prototype du lecteur d'abord ; un cas fonctionnel non prévu se tranche au plus logique, se note dans `docs/v1.14/decisions.md` et se signale à la fin ; un problème technique critique arrête la tâche et se demande. **Rester simple** : le but est de regarder une vidéo ensemble ; entre deux façons de faire, prendre la plus simple.

**Arrêts prévus**, qui demandent Bastien : les deux de la première livraison (T202, et T203 sur le NAS) sont levés. Restent :

- T222, si une mesure de T218 échoue malgré son repli : la voix passe avant la musique ;
- T233, si la sélection sur plusieurs messages ne tient pas (D17) ; les autres tâches continuent ;
- T227, avant le tag : Bastien confirme que le dépôt Docker Hub `disvoice-music` et son jeton sont prêts ;
- T241, si la vidéo clignote quand la barre du plein écran disparaît (D18) ; les autres tâches continuent, barre laissée visible.

### Architecture V1.14

Un crate et un binaire de plus, `crates/music`. Aucun port de plus.

- **Serveur, lecture** : `playback/` (nouveau) : `model.rs` (file, contrôle), `clock.rs` et `reports.rs` (durée, blocage) purs ; `task.rs`, tâche propriétaire de tous les canaux, avec une musique et une vidéo séparées par canal (D31, T234), prévenue par `VoiceEvent::Seated | Left`, où `Seated` gagne le canal ; `start.rs`, résolution d'un lien hors de la tâche, par `Outbound` et l'oEmbed ; `notes.rs`. `rights/playback.rs`, seul point de contrôle.
- **Serveur, musique** : `music/` (nouveau) : session du programme sur `/music`, demandes en cours, état. `voice/music.rs` (nouveau) : avance de 10 s et cadence, partie pure à horloge injectée ; `TrackSource` dans `tracks.rs`.
- **Base**, migration `0026` : `channels.playback`, `playback_enabled`, `companion_key`, table `playback_notes`. Migration `0027` (T237) : `playback_notes` refaite.
- **Client, modèle** (`client-core`) : `state/playback.rs` ; `app/playback/` (purs : position, volume, contrôle, disposition, rattrapage) ; `app/composer/command.rs` (pur) ; `player/` (nouveau) : traits du lecteur, faux lecteur, messages de la page validés ; `video_plan` et `covered()` étendus ; `audio/music.rs` : voie stéréo à part des trois partages.
- **Client, système** (`crates/platform`) : `player/macos` et `player/windows`, page locale partagée. La liste des usages permis d'`unsafe` de `CLAUDE.md` gagne le lecteur et le réglage du rendu Windows, dans le même changement.
- **Client, interface** : `views/playback.rs` (tuile, bandeau), `views/queue.rs`, `views/player.rs` (place du lecteur), `views/watch_notice.rs` (accord), `views/admin_playback.rs`.
- **`crates/music`** : connexion, exécution bornée de `yt-dlp` derrière un trait `Extractor`, démultiplexeur WebM, cache, mise à jour. Dépend de `protocol`, jamais de `server`.

### Protocole 14

Écrit en entier par T204, musique comprise. Ce que la `0.14.0-beta.2` y change est dans « Protocole 15 ».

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

### Protocole 15

Avec la `0.14.0-beta.2`, écrit en entier par T237, programme de musique compris. Raisons : [decisions.md](v1.14/decisions.md#v114--choix-techniques-de-la-0140-beta2-28122026).

- **Retiré** : `set_playback_volume`, `PlaybackVolume`, `MAX_PLAYBACK_VOLUME`, `volume` de `playback_queue_changed`. Le volume **personnel** du client reste.
- **Deux lectures par canal (D31)** : `media` (`music` ou `video`) s'ajoute à `playback_changed`, `playback_queue_changed`, `clear_playback_queue`, `stop_playback` et aux lectures de l'instantané (16 au plus en tout). Il sort de `PlaybackEntry` : dit une seule fois, un message de musique ne peut pas porter une vidéo. `playback_stopped` ne le porte pas : sa seule raison, `music_lost`, ne touche que la musique. `fetch_playback` et l'arrivée donnent les deux. Les demandes qui visent un `entry_id` ne changent pas.
- **Bornes** : 200 éléments par file, celui en cours compris (`PlaybackQueue` 199, `QueuePlace` 0 à 199, `PlaybackCount` 1 à 200) ; `requested` est la longueur de la playlist, qui peut dépasser 200.
- **Demande ajoutée** : `move_playback_entry { entry_id, before: PlaybackEntryId | null }`, admins ; `null` : à la fin. Élément parti ou en cours, voisin parti, en cours, dans l'autre file ou l'élément lui-même : `ack`, sans effet.
- **`playback_queue_changed { channel_id, media, change }`**, `change` : `replaced { entries }`, `added { entries }` (à la fin), `removed { entry_ids }`, `moved { entry_id, before }`. 50 éléments au plus par message. L'état entier, à l'arrivée et sur `fetch_playback`, est un `replaced` suivi d'`added`, remis d'un bloc au registre des sessions. Un `replaced` vide dit que la file est finie. Un changement sur une file jamais reçue est ignoré ; qui sort du canal oublie sa file, sauf un admin qui l'a ouverte.
- **`CurrentPlayback`** gagne `note: MessageId | null` (message du chat de cet élément, ou de sa playlist) et `hold: null | refused { retry_in_ms } | lost | ready` (musique retenue, horloge en pause). `control_playback` `resume`, `pause` et `seek` pendant `refused` ou `lost` : `ack`, sans effet. Les passages d'un état à l'autre sont dans [decisions.md](v1.14/decisions.md#v114--choix-techniques-de-la-0140-beta2-28122026).
- **Note de lecture** : un élément `{ media, video_id, title, outcome }`, ou une playlist `{ media, playlist_id, title | null, added }`. `outcome: played` devient `launched` : c'était son tour. Un refus tardif envoie `message_edited`, `edited_at` restant `null`.
- **`playback_failed`** : raison de plus, `youtube_refuses { retry_in_ms }`. `youtube_unavailable` reste pour le reste.
- **`playback_stopped`** `music_lost` : après 10 minutes.
- **`speaking_changed`** : aux seuls présents du canal ; ceux qui parlent déjà sont dits à qui arrive, et après `view_refreshed`.
- **`history`** gagne `pins: [MessageId]`, 50 au plus : les épinglés du canal ou de la conversation que ce lecteur peut lire.
- **Programme de musique** : `CompanionFailure` gagne `address_refused { retry_in_ms }` ; l'état dégradé `youtube_refuses` porte aussi `retry_in_ms` ; `listed` arrive en plusieurs messages de 50 vidéos au plus, avec `last`, et le `title` de la playlist ou `null`. Un `list` compte comme une seule demande.
- **Base**, migration `0027` : `playback_notes` refaite pour porter un élément ou une playlist, les notes existantes sont recopiées en une requête : les effacer demanderait d'effacer aussi leurs messages.

### Prototypes et replis

Code jetable, branche `proto/v1.14`, jamais fusionnée ; les mesures entrent dans [v1.14/decisions.md](v1.14/decisions.md). La partie à faire à la main ne bloque aucune tâche (règle du 29/11/2026), sauf les arrêts ci-dessus et le petit programme Windows de T202 : sans lui, T210 et T213 ne commencent pas.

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

**T218 — musique dans le relais.** Première étape de T222, par le même dev, avec l'outil de charge de `client-cli` : le code est gardé. Le dev s'arrête et le dit si une ligne échoue malgré son repli.

| Ce qu'on mesure | Attendu | Repli |
| --- | --- | --- |
| 5 canaux de 10, musique **et voix ensemble**, 50 clients | 0 trame de voix perdue, p95 sous 5 ms | cadence dans une tâche à part |
| Écart de cadence pendant 10 minutes, avec arrivées et départs | moins de 5 ms au p99, 40 ms au plus | idem |
| Dérive sur une heure (horloge injectée) | moins de 20 ms | recalage |
| 10 canaux ouverts d'un coup | aucun bloc freiné | file de blocs à part |
| Arrivée en cours de morceau | premier son en moins d'une seconde | piste ouverte dès l'entrée |
| Saut, pause d'une heure, morceau suivant déjà prêt | ni silence de plus de 60 ms, ni accélération | fondu de 10 ms au client |

**T241 — lecteur : souris et volume.** Mesuré au début de la tâche, sous macOS ici, sous Windows par un programme de la CI que Bastien lance (essai à la main, ne bloque pas).

| Ce qu'on mesure | Attendu | Repli |
| --- | --- | --- |
| Retour de la barre quand la souris bouge sur la vidéo | moins de 200 ms, sur deux écrans et à 150 % | macOS : moniteur d'événements de l'application |
| Image noire quand la vidéo change de taille | moins de 100 ms, ni pause ni saut | barre laissée visible : D18 n'est plus tenue, demander à Bastien |
| Volume changé dans YouTube : curseur, touche M, casque coupé puis rendu | vu en moins de 500 ms, jamais écrasé | — |
| Volume relevé pendant une publicité, si l'on en voit une | juste | ne rien en conclure pendant la publicité |

**T233 — sélection du texte.** Contrôles à faire avant le reste de la tâche.

| Ce qu'on mesure | Attendu | Repli |
| --- | --- | --- |
| Hauteur d'un message avec et sans sélection | identique | — |
| Défiler et changer la taille de la fenêtre pendant le geste | aucun plantage | zones lues seulement une fois placées |
| Image pendant le geste, écran plein de messages | 16 ms au plus au p95 | ne redessiner que les messages touchés |
| Clic sur un lien juste après un geste | 20 sur 20 | — |
| Émojis composés, accents, chinois | texte copié exact | — |
| Geste au-delà du bord de la liste | elle défile, la sélection suit | sélection limitée à ce qui est affiché, à signaler |

Si la sélection sur plusieurs messages ne tient pas, le dev s'arrête et Bastien décide ; les autres tâches continuent.

**À mesurer sur le NAS de Bastien, sans bloquer** : une playlist de 200 vidéos (moins de 10 s ; repli : 100 demandées), et les limites de processus de T240 (aucun `yt-dlp` refusé ; repli : 512).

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
| 124 | T218, déplacée à l'étape 133 | T219 — programme de musique : connexion, recherche |
| 125 | T220 — serveur : session du programme, recherche | T221 — programme de musique : son et cache |
| 126 | T222, déplacée à l'étape 133 | T223 — programme de musique : mises à jour |
| 127 | T224, déplacée à l'étape 135 | T225 — client : `!play`, résultats, états |
| 128 | T226 — image, publication, documentation | — |
| 129 | T237 — protocole 15 | T230 — partage sous Windows 10, webcam |
| 130 | T234 — serveur : musique et vidéo séparées | T244 — client : musique et vidéo séparées |
| 131 | T245 — serveur : files longues et playlists | T232 — anneau de parole, épinglés |
| 132 | T238 — serveur : messages de lecture | T240 — programme de musique : refus de YouTube |
| 133 | T222 — serveur : musique dans le vocal (T218 d'abord) | T231 — client : bandeaux d'information |
| 134 | T235 — serveur : musique retenue | T241 — lecteur : volume et souris |
| 135 | T224 — client : écouter la musique | T229 — client : corrections d'affichage |
| 136 | T236 — client : écrans de la vidéo | T233 — client : sélection du texte |
| 137 | T242 — client : le bot et sa carte | T239 — réduction de bruit |
| 138 | T243 — client : files et messages | — |
| 139 | T227 — recette V1.14 et version `0.14.0-beta.2` | — |

Les règles des étapes à deux agents s'appliquent (un worktree par agent, branche `v1.14/tNNN`). Aucune tâche ne dépend d'une tâche de sa propre étape. Croisements connus :

- Étape 118 : T207 est tout serveur et bot ; `MessageContent` et ses `match` sont déjà faits par T204. T208 ne touche que `platform` et la page.
- Étape 120 : T211 est tout serveur, T212 tout client.
- Étape 121 : `views/call.rs` est à T213 ; T214 a le chat, l'aperçu et l'administration.
- Étape 129 : T237 touche au client la lecture seulement ; T230, la webcam et `platform/share`.
- Étape 130 : T234 est tout serveur, avec `disvoice-cli` et les tests du bot ; T244 est tout client (`client-core/app` et `client`).
- T234, T245, T238, T222 et T235 touchent tous `server/playback/` : jamais ensemble. T245 et T240 touchent `crates/music` : T245 d'abord.
- Étape 131 : T245 a `server/playback/` et le programme ; T232, `voice/relay.rs`, `hub/` et l'historique du chat.
- Étape 137 : T242 a les vues de l'appel ; T239, la chaîne audio du micro et son réglage. T232 passe avant T222 (`voice/relay.rs`).
- Étape 133 : T231 touche environ 35 fichiers de `client-core` ; T222 ne touche pas au client, sauf l'outil de charge.
- Étape 135 : T224 a `audio/`, les préférences et le volume de la musique ; T229, la disposition et les vues.
- Étape 136 : `views/playback.rs`, `view/banner.rs` et `model/playback/` sont à T236 ; T233 a le fil du chat et `rich_text`.

**Niveaux** : T204, T205, T207, T209, T211, T213, T219 à T224 sont **sensibles** (protocole, droits, base, contenu reçu du réseau, exécution d'un programme extérieur, ce qui joue et s'entend). T206, T208, T210, T212, T214, T215, T225 et T226 sont **normales** ; pour T208 et T210, l'orchestrateur relit en plus l'`unsafe` et l'isolement de la page. T216 est **simple**. T232, T234, T235, T237 à T240 et T245 sont **sensibles** ; T229, T230, T231, T233, T236 et T241 à T244 sont **normales** ; pour T230 et T241, l'orchestrateur relit en plus l'`unsafe`, et pour T236 la place du lecteur (F532, F533). T202, T203, T217 et T227 vont à un dev senior.

**Windows** : T210, T213, T229, T230 et T241 passent par une PR brouillon pour avoir la CI. GitHub n'a pas de Windows 10 : la preuve de T230 vient du testeur, et l'issue #18 reste ouverte jusque-là. **Fichiers proches de 400 lignes** : `messages/client.rs`, `messages/server.rs`, `server/view.rs`, `voice/relay.rs`, `rights.rs`, `config/describe.rs`, `config/parse.rs`, `provisioning/mod.rs`, `hub/roster.rs`, `model/chat.rs`, `model/events.rs`, `runtime/execute.rs`, `composer.rs`, `views/channels.rs` (relevé avant la V1.12). Relevé du 28/12/2026 : `playback/model.rs`, `voice/relay.rs`, `rights.rs`, `hub/roster.rs`, `hub/mod.rs`, `storage/memory/chat.rs`, `messages/client.rs`, `messages/server.rs`, `state/mod.rs`, `view/banner.rs`, `app/model/mod.rs`, `model/playback/mod.rs`, `model/alerts.rs`, `views/playback.rs`, `views/player.rs`, `views/member_card.rs`, `chat_list.rs`, `icons.rs`, `client/main.rs` ; chaque tâche découpe ceux qu'elle touche avant d'y ajouter.

### Tâches

**Première livraison : les vidéos**

- [x] **T203** — Prototype : `yt-dlp`. Tableau ci-dessus. Mesuré sur ce Mac le 26/12/2026 et sur le NAS de Bastien du 26 au 28/12/2026 (T203.1).

**Seconde livraison : la musique**

- [ ] **T237** — Protocole 15 (sensible, en premier).
  - Tout « Protocole 15 » et `PROTOCOL.md`, migration `0027`, volume commun retiré partout (serveur, client, `disvoice-cli`). Comportement minimal : le serveur n'envoie que `replaced` et `added`, `note` et `hold` à `null` ; le client applique déjà les quatre changements de file.
  - État provisoire, jusqu'à T234 : le serveur garde la file mêlée, mais l'annonce par genre. Pour chaque `media` : `current` s'il est de ce genre, sinon `null`, et les seuls éléments de ce genre ; `clear` et `stop` n'agissent que sur ce genre. Côté client, `state/playback.rs` et `disvoice-cli` rangent tout de suite par canal **et** par genre : avec une seule case, le `null` d'un genre effacerait l'autre. L'application montre la lecture en cours, comme avant.
  - Exigences : F514, F519 et F526 (protocole). Tests : la plus grande trame de chaque message, dans les deux connexions ; mêmes changements au hasard, même file des deux côtés ; un `null` d'un genre n'efface pas l'autre.
- [ ] **T234** — Serveur : musique et vidéo séparées (sensible, après T237).
  - Musique et vidéo séparées : files, horloges, fins et ordre des lancements rangés par canal et par genre : `channels.rs`, `channels/orders.rs`, `channels/told.rs` (ce qui reste à annoncer), `requests.rs`, `launches.rs`, `task.rs`, et `held` dans `handle.rs` et `view.rs` (lectures de l'instantané à démentir). Le délai de 30 secondes d'un canal vide vaut pour les deux. `disvoice-cli` et ses tests, tests du bot.
  - Exigences : F521, F524, F525. Tests : chaque action sur l'une laisse l'autre inchangée ; l'une s'arrête pendant un `view_refreshed`, l'autre reste ; canal vidé puis retrouvé avec les deux ; plus de 16 lectures à la connexion.
- [ ] **T245** — Serveur : files longues et playlists (sensible, après T234).
  - 200 éléments dont 100 par personne ; différences ; ordre changé par un admin (`rights/playback.rs`) ; playlist de 200, du programme au serveur, par paquets de 50.
  - Exigences : F519, F562. Tests : 1 000 changements au hasard, même file chez le client ; arrivée au milieu d'un ajout ; un membre ne change pas l'ordre ; un voisin de l'autre file, sans effet.
- [ ] **T238** — Serveur : messages de lecture (sensible, après T245).
  - Message dès le tour d'une vidéo, corrigé si YouTube refuse après ; message unique d'une playlist ; numéro du message dans la lecture en cours ; recherche, rétention, stockage en mémoire.
  - Exigences : F539, F540, F543, F563. Tests : ordre créer puis corriger ; message supprimé entre les deux ; une playlist donne un seul message, avec le bon nombre d'ajouts, même si des éléments sont refusés ; même vidéo lancée deux fois ; vocal que le lecteur du message ne voit pas.
- [ ] **T240** — Programme de musique : refus de YouTube et processus (sensible, après T245).
  - Attente de 10 puis 30 minutes, partagée avec les essais de mise à jour, gardée dans `/data` ; `address_refused` ; compte propre à l'image et limite du système sur les processus.
  - [MUSIQUE.md](MUSIQUE.md) et `docker-compose.yml` : NAS dont les conteneurs n'ont pas Internet (`network_mode: host`, adresse `127.0.0.1:7443` au lieu de `disvoice:7443`, moins d'isolement, à n'utiliser que dans ce cas), `pids_limit` ignoré par certains noyaux, l'attente.
  - Exigences : F547, F550, F564 (programme). Tests : horloge injectée, faux `yt-dlp` qui compte ses lancements ; mise à jour reportée sans marquer la version refusée.
- [ ] **T222** — Serveur : musique dans le vocal (sensible, après T220, T232 et T238). **T218 d'abord** : tableau ci-dessus.
  - Demandes de trames au programme, blocs hors de la limite de messages, `voice/music.rs`, `TrackSource`, cadence, vérification des trames, fin donnée par le programme, morceau suivant préparé, une seconde avant d'ouvrir après un passage ou un échec.
  - Exigences : F544, F547, F548. Tests : horloge injectée ; trame trop grosse, trop longue ou non demandée ; musique et vidéo en même temps ; auditeurs du canal seulement ; charge de F548. Si la tâche déborde, la couper entre `music/` (demandes, blocs) et `voice/music.rs` (piste, cadence).
- [ ] **T235** — Serveur : musique retenue (sensible, après T222 et T240).
  - Une seule machine d'états, `refused`, `lost`, `ready` ; tableau des passages dans [decisions.md](v1.14/decisions.md#v114--choix-techniques-de-la-0140-beta2-28122026) ; réponse immédiate à `!play` pendant l'attente ; troisième échec général de suite ; délai de chargement au-dessus de `OPEN_LIMIT`.
  - Exigences : F525, F544, F549, F564 (serveur). Tests : chaque ligne du tableau ; coupure de 5 s (rien d'audible ; repli : avance de 30 s), 30 s, 90 s et 11 minutes avec dix morceaux ; perte pendant une attente ; vidéo en cours pendant une attente, inchangée ; canal vidé.
- [ ] **T224** — Client : écouter la musique (sensible, après T222).
  - Voie stéréo à part, tampon plus long, volume de la musique (celui du lecteur est déjà à part, T241), baisse, casque coupé, changement de canal.
  - Exigences : F526, F544. Tests : baisse appliquée une seule fois, casque coupé, trois partages et une musique, deux volumes relus après relance.
- [ ] **T244** — Client : musique et vidéo séparées (normale, après T237, avec T234).
  - Par canal et par genre, dans `client-core/app` : `model/playback/` (dont l'anti-double-clic d'`orders.rs` : « Suivant » sur la musique puis sur la vidéo compte deux fois), `playback/rules.rs`, `composer/command.rs`, `intent/slider.rs`, `model/side.rs` (quelle file est ouverte), `model/alerts/playback.rs`, `view/banner.rs`, `view/call_types.rs`, `view/server_types.rs`. Commandes qui demandent `musique` ou `vidéo` quand les deux sont en cours ; le lecteur ne suit que la vidéo, la fenêtre à part ne se ferme plus pour une musique (X76). Affichage provisoire : deux lignes dans la liste des canaux, deux bandeaux dans l'appel ; T236, T242 et T243 font les vrais écrans.
  - Exigences : F514, F521, F529, F530, F554. Tests : une musique lancée, passée ou finie ne touche pas au lecteur ; le son « Vidéo lancée » part même si une musique joue ; chaque commande avec une lecture, deux ou aucune, avec et sans le mot, et avec une vidéo que personne ne regarde. Les deux à la fois se testent avec des messages fabriqués, sans attendre T234.
- [ ] **T241** — Lecteur : volume et souris (normale, après T244). Tableau ci-dessus d'abord.
  - `page.html` dit son volume ; volume posé à l'ouverture puis laissé à la personne, plus aucune baisse prioritaire (D32), casque coupé par `mute()` ; règle pure branchée sur le lecteur (`model/playback/follow.rs`, `facts.rs`) ; préférence de volume du lecteur, à part de celle de la musique, enregistrée une seconde après le dernier geste ; position de la souris ; règle pure des 3 secondes. La liste d'`unsafe` de `CLAUDE.md` gagne la position de la souris, dans le même changement.
  - Exigences : F526, F528 (règles). Tests : chaque cas de F526 ; 3 secondes, souris sur la barre, glissé, touche, faux mouvement.
- [ ] **T236** — Client : écrans de la vidéo (normale, après T229, T241 et T244).
  - Maquettes 1 et 2, D4 à D6, D10, D18 : barre sous la vidéo, avant « Regarder », forme étroite, fenêtre à part, plein écran. États absents des maquettes à placer : en attente, chargement, en pause, « Rejoindre », « Regarder » grisé avec sa raison, pas assez de place. Essai T215.2 à réécrire.
  - Exigences : F528, F532, F535. Tests : lecteur d'au moins 200 × 200 à 860 × 600 et dans la plus petite fenêtre à part, avec un bandeau, en français et en anglais.
- [ ] **T242** — Client : le bot et sa carte (normale, après T224, T235 et T236).
  - Maquettes 3 et 4, D3, D19, D23 : tuile, liste des canaux, carte avec volume, avancement, « Pause », « Suivant », « File », musique retenue et « Reprendre ». Pendant qu'on regarde une vidéo, la carte s'ouvre dans la colonne de droite (X90).
  - Exigences : F526, F527, F549, F564. Tests : ce que montre la carte avec et sans le contrôle, et pour chaque valeur de `hold` ; elle se ferme quand la musique s'arrête, une vidéo n'y change rien ; pendant une vidéo, l'ouvrir ne retire ni ne met en pause le lecteur ; la musique n'est pas comptée parmi les personnes.
- [ ] **T243** — Client : files et messages (normale, après T235, T238 et T242).
  - Une file pour la musique, ouverte par la carte du bot, une pour les vidéos, ouverte par la barre ; les deux depuis le menu du canal. Maquette 5, D11, D15, D20, D22, D30 : boutons de la file, ordre en faisant glisser, 200 lignes ; « Aller voir la vidéo » et « Rejoindre et voir la vidéo », qui ramène devant la fenêtre de la vidéo si elle est à part ; message d'une playlist ; réponse pendant l'attente.
  - Exigences : F528 (files), F539, F562 à F564. Tests : boutons selon le rôle ; une file dont le seul élément est en cours s'ouvre depuis le menu ; confirmation de « Vider la file » seulement ; file changée pendant le geste ; bouton du message selon que l'on est dans le vocal, dehors, ou qu'on ne le voit pas ; message d'une playlist.

**Corrections et interface**

- [ ] **T229** — Client : corrections d'affichage (normale). Causes et pistes déjà trouvées : [essais.md](v1.14/essais.md#retours-à-corriger-dans-la-0140-beta2).
  - Boutons de la fenêtre : zones réinscrites à chaque image, clic laissé passer par les cinq menus. Curseurs : `track` en `flex`. Avatars : `centred`. Rangée sans webcam : ni place, ni écart (`stage.rs`, `mosaic.rs`).
  - Exigences : F181, F185, F306, F481, F556, F557. Tests : sans webcam, ni rangée ni écart ; avec une webcam pas encore vue, la rangée reste ; ce qui laisse passer le clic ; gardes sur le code des vues pour `track` et `centred`, faute de test de rendu.
- [ ] **T230** — Partage sous Windows 10 et fausse erreur de webcam (normale, tôt : le testeur est le délai le plus long).
  - Source créée, lue, démarrée et libérée sur un seul fil ; règles de F555 inchangées, essais T228.1 à T228.5 à refaire. Webcam : même règle que le partage à la coupure, pour la mienne seulement ; la demande de l'admin devient distincte.
  - Exigences : F555, F558, F561.
- [ ] **T231** — Client : bandeaux d'information (normale). Un type par texte ([classement](v1.14/decisions.md#v114--choix-techniques-de-la-0140-beta2-28122026)), horloge injectée de `runtime/run.rs`, bandeau d'une ligne. Exigences : F134, F559. Tests : type de chaque texte de F134, retour du message important, bandeau caché, vidéo à 860 × 600.
- [ ] **T232** — Anneau de parole et bouton des épinglés (sensible, après T237). Le serveur retient qui parle ; le client l'oublie en partant ; épinglés lisibles donnés avec l'historique. Exigences : F171, F181, F218, F440.
- [ ] **T239** — Réduction de bruit (sensible : chaîne audio, client seul). Un retard isolé ne compte pas, la cause est gardée, le niveau montré est celui appliqué, recliquer réessaie. Seuils à régler : départ à 10 retards en 5 secondes. Le fil audio n'attend jamais 30 ms à chaque bloc. Exigence : F126.
- [ ] **T233** — Client : sélection du texte du chat (normale, après T229). Tableau ci-dessus d'abord. Contraste de la sélection vérifié dans chaque thème. Exigence : F560.

**Fin de version**

- [ ] **T227** — Recette V1.14 et version `0.14.0-beta.2` (dev senior).
  - Chaque exigence F514 à F564 rattachée à son test ou à son essai, essais rangés dans [ESSAIS.md](ESSAIS.md), choix pris en route rassemblés pour Bastien. Limites de [SPEC.md](SPEC.md) et essais mis à jour.
  - Avant le tag : T226.4, et la confirmation de Bastien pour Docker Hub.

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
- Une demande vers YouTube pendant l'attente de F564, essai de mise à jour compris ; un morceau perdu parce que YouTube refuse l'adresse ou que le programme est absent.
- Un lien entre la musique et la vidéo : une file commune, l'une qui attend, arrête ou met en pause l'autre ; le volume d'une vidéo changé par Disvoice.
- La file entière renvoyée à chaque changement ; un déplacement donné par un rang.
- Un message du chat qui dit à qui ne voit pas le vocal que sa vidéo est en cours.
- Une opération sur la source de capture Windows hors de son fil ; un type de bandeau fixé par l'endroit du code plutôt que par le texte.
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
