# Disvoice — Méthode de travail

Comment les tâches de [PLAN.md](PLAN.md) sont faites, vérifiées et rangées. Change rarement.

## Boucle de travail

Trois rôles : l'**orchestrateur** (session principale, Opus 5.6), le **dev senior** (Opus) et le **dev junior** (Sonnet, tâches simples). L'orchestrateur ne code pas les tâches lui-même. Chaque tâche du plan porte un niveau, fixé quand la version est préparée, qui décide du modèle et des relectures :

| Niveau | Quand | Dev | Revue par le dev | Vérification de l'orchestrateur |
| --- | --- | --- | --- | --- |
| **Simple** | Documentation, ou côté client seulement (`client-core`, `client`, catalogues i18n, et dans `crates/platform` une image ou une valeur de plus dans un code qui existe, sans nouvel appel système), le besoin est entièrement décrit et suit un mécanisme qui existe déjà : un bouton déplacé, une confirmation, un texte, un état de plus, un test, la plupart des retours d'essais | Dev junior (Sonnet) | Non ; un agent Opus en effort `medium` lance `code-review medium` sur son diff, et ce qui est fondé retourne au dev junior | Aucune |
| **Normale** | Tout le reste : mécanisme nouveau ou choix de conception côté client, nouvel appel système ou nouveau module dans `crates/platform`, programme de musique (`crates/music`), recette et version. Aussi un journal, un texte ou un découpage de fichier dans une zone sensible, si son comportement ne change pas | Dev senior (Opus), effort `medium` | `code-review medium` | Lit la liste des fichiers modifiés (`git diff --stat`) et le rapport du dev ; build, lint et tests complets ; n'ouvre le diff que si un fichier, le rapport ou un test l'inquiète |
| **Sensible** | La tâche change ce que fait une de ces zones : protocole, serveur, droits, base de données, son (capture, traitement, volume, mixage, envoi), liaison du programme de musique avec le serveur | Dev senior (Opus), effort `high` | `code-review medium` | Lit le diff contre les exigences F et « Refus à la relecture » ; build, lint et tests complets |

Chaque vérification ne se fait qu'une fois : la revue du dev (`code-review`, la commande intégrée à Claude Code) cherche les bugs et les écarts aux règles de `CLAUDE.md`, l'orchestrateur vérifie la spec et que tout tient ensemble. Pas d'autre relecture. Le niveau se décide sur le risque, pas sur le nombre de crates ni de lignes. La question à se poser : si un bug passe, peut-il casser le vocal, ouvrir un droit, perdre des données ou faire mal aux oreilles ? Oui ou peut-être : Sensible. Non : Normale, ou Simple si elle en remplit les conditions. Le plan écrit la raison en quelques mots à côté de chaque « Sensible ». Une tâche qui sort de son périmètre en cours de route, devient nettement plus grosse que prévu ou se met à changer le comportement d'une zone sensible est reprise au niveau au-dessus.

1. L'orchestrateur lance un dev par tâche (deux en parallèle quand l'étape le prévoit), avec la tâche, les exigences F concernées et les fichiers autorisés. Deux tâches simples d'une même étape qui touchent les mêmes fichiers vont au même dev junior.
2. Le dev implémente (pour une tâche simple, la revue est faite par l'agent Opus `medium` lancé par l'orchestrateur, pas par le dev junior), fait passer `cargo fmt`, `cargo clippy` et les tests, lance la revue prévue par le niveau, corrige ce qu'il juge fondé, puis rend la main avec un rapport court : ce qui est fait, ce qui ne l'est pas, les remarques de revue écartées et pourquoi. Il ne commite pas.
3. L'orchestrateur vérifie selon le niveau. Si c'est insuffisant, il renvoie le dev corriger. Les tests complets du workspace et les deux `clippy` à part tournent au moins une fois par étape, même si elle ne contient que des tâches simples.
4. Il coche la tâche, la déplace dans `history.md` du dossier de la version en cours, note les décisions dans son `decisions.md` et les essais à la main dans son `manual-tests.md`, avec une ligne dans la liste vivante [MANUAL-TESTS.md](MANUAL-TESTS.md), commite le code et ses documents ensemble, pousse sur `main` une seule fois par tâche (une seule fois par étape quand deux agents travaillent en parallèle), supprime le worktree du dev (`git worktree remove`, la branche reste), puis lance la tâche suivante. Filet de sécurité : `scripts/clean-worktrees.sh`, lancé par un hook Claude local, retire les worktrees propres déjà fusionnés et vide le `target/` des autres après une heure sans activité.

Étapes à deux agents : un worktree par agent, branche `v1.x/tNNN`. Aucune tâche ne dépend d'une tâche de sa propre étape.

## Publier

Deux branches : `main` (développement, versions `-beta.N`, tag mobile `beta`) et `stable` (versions sans suffixe, tags mobiles `stable` et `latest`). Chaque tag `vX.Y.Z…` poussé publie ; les tags mobiles suivent seuls. Bastien donne son accord avant chaque tag.

- **Bêta** : commit « Version 0.17.0-beta.N » sur `main`, tag.
- **Passage en stable** : essais essentiels de Bastien faits sur la dernière bêta, et quelques jours d'usage sans défaut bloquant. Commit « Version 0.17.0 » sur `main`, `git push origin main:stable` (avance simple), tag. Si `main` a déjà avancé, partir du tag de cette bêta, puis fusionner `stable` dans `main`.
- **Correctif urgent** : branche depuis `origin/stable`, version `0.17.1`, poussée sur `stable`, tag ; puis **fusion** de `stable` dans `main`, jamais de cherry-pick, en gardant la version de `main`.
- **Fichiers figés** (F626, F632) : avant une stable, `scripts/freeze.sh 0.17` écrit ce que les versions suivantes devront relire, à commiter au plus tard avec « Version 0.17.0 » :
  - `crates/protocol/tests/frozen/0.17/` : tous les messages, les blocs de musique et les signatures ;
  - `crates/server/tests/frozen/0.17/` : le `disvoice.toml` fourni, la base d'un petit serveur, et `annotated.toml`, repris de la version d'avant puis complété à la main avec les options nouvelles, avant de relancer le script.
  - Jusqu'au tag, on relance le script autant qu'il faut. Après, ces fichiers ne changent plus jamais : la CI les compare aux tags (`scripts/release/check-frozen.sh`). Si un test qui les relit échoue, c'est le code qu'on corrige.
  - Correctif urgent : rien à figer, sauf si le protocole, le modèle ou la base change ; un test le dit (`scripts/freeze.sh 0.17.1`).
- **Notes de version** : ce qui change, ce que l'admin doit faire, et toute rupture prévue dans la stable suivante.
- **Commit de version** : `Cargo.toml`, `Cargo.lock`, et l'image d'exemple de `README.md` et de `docs/MUSIC.md`.
- **Avant le tag** : CI et CI macOS vertes sur ce commit, puis « Release » lancé à la main (passage à blanc). Ne rien pousser sur `main` avant la fin de « Channels ».
- **Tag `beta` refusé par GitHub** : `git push --force origin 'vX.Y.Z-beta.N^{commit}:refs/tags/beta'`, puis relancer les jobs en échec.

## Ranger les documents

- [PLAN.md](PLAN.md) ne contient que la livraison en cours, l'architecture et ce qui attend.
- **200 lignes et 30 000 caractères au plus** pour les documents à lire : `PLAN.md`, `WORKFLOW.md`, `ROADMAP.md`, `SPEC.md`, `IDEAS.md` et le `spec.md` de chaque version. Vérifié à chaque commit par `.githooks/pre-commit`.
- À chaque version publiée, ce qui est fini sort du plan : tâches dans `history.md`, architecture et ordre des étapes dans `plan.md` du dossier de la version. La « Reprise » est réécrite, pas allongée : 10 lignes au plus.
- Un dossier par livraison, à partir de la suivante : `docs/v1.14-beta.4/`, par exemple.
- Noms de fichiers en anglais ; textes en français.

| Fichier d'une version | Contenu |
| --- | --- |
| `spec.md` | Choix fonctionnels arrêtés avec Bastien ; fait foi |
| `requirements.md` | Exigences F numérotées |
| `plan.md` | Plan d'une livraison publiée |
| `decisions.md` | Décisions, analyses et mesures |
| `history.md` | Tâches terminées |
| `manual-tests.md` | Essais à la main |
| `acceptance.md` | Recette |

## Refus à la relecture

Ceux des versions précédentes s'appliquent (« Refus à la relecture » de leur `plan.md`), avec `docs/v1.14/spec.md` comme périmètre. S'ajoutent :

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
- Un morceau du texte reçu de YouTube ou de `yt-dlp` écrit dans la ligne d'un refus ; un moyen d'effacer l'attente proposé avant de changer le réseau.
- Le niveau de la musique changé ailleurs que dans `heard_level`, ou qui touche la vidéo ; un dessin répété sans titre qui défile.
- À partir de la `0.17.0` : un champ, un type ou une option retiré, renommé ou changé de sens sans l'accord de Bastien ; un champ ajouté sans valeur par défaut ; un changement de protocole sans nouveau numéro de version ; une migration publiée modifiée, même sortie seulement en bêta.
- Une variante `Unknown` avalée en silence, ou acceptée dans une requête d'un client.
- Une option ajoutée au fichier sans son commentaire dans le modèle, ou avec une valeur qui change l'installation.
- Hors périmètre : regarder sans être en vocal, directs, mélanger et répéter la file, vote, sous-titres, autres sources, égalisation du niveau, droits par rôle (V1.16).

## À savoir

- après chaque fusion : `cargo clippy -p disvoice-bot -p disvoice-mcp --all-targets -- -D warnings`, `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings`, puis `gh run list --branch main`. `cargo test --workspace` ne voit pas ces configurations ;
- le worktree d'un dev part de `origin/main`, pas du `main` local : pousser `main` avant de lancer un dev ;
- la CI ne se lance pas pour un push qui ne touche que `docs/` ou des `.md`, sauf `docs/THEMES.md` (`paths` de `ci.yml`) : la CI à lire est alors celle du dernier commit de code ;
- macOS a son propre workflow (`ci-macos.yml`, « CI macOS ») et ne bloque plus rien : la release sort avec le serveur et le `.zip` Windows, le `.dmg` s'y ajoute quand il est prêt. Faute de runner macOS, relancer les jobs en échec ;
- le code Windows de `crates/platform` et de `crates/client` ne se compile pas sur le Mac : seule la CI le vérifie ;
- aucune mesure du client ne peut tourner pendant que Bastien utilise la machine (fenêtre recouverte non dessinée) ;
- le serveur n'attend pas la fin des sessions à l'arrêt : un test ne doit rien affirmer sur le disque juste après `shutdown()`.

**Script de vérification** de l'orchestrateur : `.claude/verify.sh <worktree> <journal>` (hors dépôt), à lancer par `zsh`.

**Tests instables sous charge**, réussis relancés seuls (pendant la V1.9 : le délai vocal, `a_cap_changed_by_the_configuration_applies_live` et `a_place_set_to_all_notifies_and_its_level_survives_a_relaunch`, nouveau ; `hostile_pages_of_one_mib_are_read_in_bounded_linear_time` a été durci par T146) : `software_delay_of_the_voice_chain_stays_under_80_ms`, `a_viewer_switches_from_one_share_to_another`, `the_mic_test_records_the_processed_voice_and_sends_nothing`, `a_cap_changed_by_the_configuration_applies_live`, `advanced_noise_reduction_is_applied_mid_call_by_the_full_engine`, `changed_certificate_raises_the_alert_then_trust_reconnects` ; pendant la V1.10 : `the_server_answers_during_a_decode` (50,7 ms pour une limite de 50) et, sur la CI Linux, `a_mute_while_the_settings_are_being_written_stops_the_voice` (run 51133599781, témoin « la voix part, micro ouvert » dépassé ; cause non prouvée), tous deux rangés dans le groupe `load-sensitive` de nextest avec les tests de `closed_mic_busy`. Sur la CI Linux, `a_restart_erases_what_nothing_references` a échoué une fois (run 50543552480 : 2 fichiers au lieu de 3 ; cause non prouvée, course supposée à l'arrêt du serveur). `a_profile_with_100_000_messages_answers_in_less_than_50_ms` était une vraie régression, corrigée (`5a61736`, index couvrant). `the_autostart_box_reads_and_sets_the_system` était un défaut du test (le faux système n'était relu qu'à un nouvel écran), corrigé le 20/12/2026. **Corrigés le 26/12/2026** (lot hors plan, [v1.14/history.md](v1.14/history.md)) : test du micro, réduction avancée, décodage d'images, sons d'interface (`kick_and_ban_are_heard_and_shown` et sa famille), import d'un thème refusé, voix baissée par un admin.
