# Disvoice — Plan d'implémentation

La spec est dans [SPEC.md](SPEC.md). Ce fichier ne contient que le travail en cours : l'architecture, l'état de reprise et les tâches qui restent (aucune pour l'instant). Une tâche vérifiée et commitée est cochée, puis déplacée dans l'historique.

Les documents de suivi sont rangés par version, dans `docs/v1.x/` : `spec.md` (choix fonctionnels arrêtés avec Bastien), `plan.md` (versions passées), `historique.md`, `decisions.md`, `recette.md`, `essais.md`. Les fichiers du même nom à la racine de `docs/` n'en sont que l'index. Une tâche de la version en cours ne lit que ce fichier, [SPEC.md](SPEC.md) et le dossier de sa version ; une exigence F d'une version passée se retrouve par une recherche dans `docs/`.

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

## Reprise — état au 18/12/2026

T74 à T92 et T94 à T98 sont faites. Version `0.6.0-beta.4` dans `Cargo.toml`, **sans tag** (retours d'essais du 18/12/2026, étape 57 : T96 envoi de fichiers, T97 visionneuse, T98 miniature des GIF déposés) ; le dernier tag est `v0.6.0-beta.3`, sur `2e4f814`. Protocole 7, inchangé depuis `beta.3`. Plan de la version : [v1.6/plan.md](v1.6/plan.md) ; recette : [v1.6/recette.md](v1.6/recette.md). Les versions passées sont dans `docs/v1.x/plan.md`.

**Tags posés** : `v0.6.0-beta.1` sur `191037c` (release incomplète : ni `.dmg` universel ni release GitHub) et `v0.6.0-beta.2` sur `bb1dbd4` (`beta.1` + test et workflow Release corrigés ; release complète : image du serveur `amd64` et `arm64`, `.dmg` universel, `.zip` Windows). `v0.6.0-beta.3` sur `2e4f814` : release complète (image du serveur `amd64` et `arm64`, `.dmg` universel, `.zip` Windows) ; la mémoire des GIF animés n'y est pas mesurée (T93).

**Retours d'essais du 15/12/2026** : [v1.6/spec.md § 8](v1.6/spec.md#8-retours-dessais-du-15122026) (R1 à R11), tâches T89 à T95 dans [v1.6/plan.md](v1.6/plan.md#étape-56--retours-dessais-du-15122026). Reste **T93** (mesure de la mémoire des GIF animés par défaut, R8) : lancée à part, par son propre `/goal`, machine libre ; sa ligne de la recette est à compléter.

**Reste à Bastien** :

- la suite de la séance d'essais à la main, sur `0.6.0-beta.4` construite depuis `main` : [ESSAIS.md](ESSAIS.md), en commençant par T96.1 (dire si le serveur du 18/12 tournait sous Docker), T97 et T98, puis le reste de la section V1.6. Rien de la V1.6 n'a été vu à l'écran par un humain, et rien n'a tourné sous Windows ;
- les « Choix à valider (V1.6) » : [v1.6/essais.md](v1.6/essais.md#choix-à-valider-v16), qui renvoie à [v1.6/decisions.md](v1.6/decisions.md) ; d'abord Z1 (serveur du 18/12 sous Docker ou non), puis X6 (protocole 7) et X8 (redessin deux fois par seconde du curseur) ; X7 est tranché (T98), puis les deux points sur la banque de GIF (X1, X2) ;
- les choix à valider des versions précédentes ([ESSAIS.md](ESSAIS.md), « Choix à valider »).

**Script de vérification** du chef d'orchestre : `.claude/verify.sh <worktree> <journal>` (hors dépôt), à lancer par `zsh`.

**À savoir pour la suite** :

- après chaque fusion : `cargo clippy -p disvoice-bot -p disvoice-mcp --all-targets -- -D warnings`, `cargo clippy -p disvoice-client-core --no-default-features --all-targets -- -D warnings`, puis `gh run list --branch main`. `cargo test --workspace` ne voit pas ces configurations ;
- un worktree d'agent part de `origin/main`, pas du `main` local : pousser `main` avant de lancer un agent ;
- la CI ne se lance pas pour un push qui ne touche que `docs/` ou des `.md` (`paths-ignore` de `ci.yml`) : la CI à lire est alors celle du dernier commit de code ;
- le code Windows de `crates/platform` et de `crates/client` ne se compile pas sur le Mac : seule la CI le vérifie ;
- aucune mesure du client ne peut tourner pendant que Bastien utilise la machine (fenêtre recouverte non dessinée).

## Boucle de travail

Le chef d'orchestre (session principale) ne code pas les tâches lui-même :

1. Il lance un agent Opus par tâche (deux en parallèle quand l'étape le prévoit), avec la tâche, les exigences F concernées et les fichiers autorisés.
2. L'agent implémente, fait passer `cargo fmt`, `cargo clippy` et `cargo test`, lance le skill `code-review` sur ses changements (depuis `HEAD`), corrige ce qu'il juge fondé, puis rend la main avec un rapport : ce qui est fait, ce qui ne l'est pas, les remarques de revue écartées et pourquoi. Il ne commite pas.
3. Pour une grosse tâche seulement (protocole, serveur ou droits touchés, plusieurs crates, ou plus de 300 lignes de diff), un sous-agent Fable relit le diff sans voir ce rapport : exigences F, `CLAUDE.md`, « Refus à la relecture » de la version en cours. Ce qu'il trouve de fondé retourne à l'agent Opus. Sinon, le chef d'orchestre passe directement au point 4.
4. Le chef d'orchestre vérifie : relit le diff, relance build, lint et tests lui-même, compare aux exigences F. Si c'est insuffisant, il renvoie l'agent corriger.
5. Il coche la tâche, la déplace dans `historique.md` du dossier de la version en cours, note les décisions dans son `decisions.md` et les essais à la main dans son `essais.md`, avec une ligne dans la liste vivante [ESSAIS.md](ESSAIS.md), commite le code et ses documents ensemble, pousse sur `main` une seule fois par tâche (une seule fois par étape quand deux agents travaillent en parallèle), supprime le worktree de l'agent (`git worktree remove`, la branche reste), puis lance la tâche suivante. Filet de sécurité : `scripts/clean-worktrees.sh`, lancé par un hook Claude local, retire les worktrees propres déjà fusionnés et vide le `target/` des autres après une heure sans activité.
