# Disvoice

Serveur vocal auto-hébergé, écrit en Rust : chacun héberge son serveur, comme TeamSpeak, avec des canaux vocaux et texte rangés par catégories, comme Discord.

> [!WARNING]
> Bêta : le son n'a pas été validé en conditions réelles et le code n'a pas eu d'audit de sécurité.

## Fonctionnalités

- Canaux vocaux (Opus, WebRTC chiffré DTLS-SRTP) et canaux texte avec historique persistant.
- Pas de compte central : une identité locale par utilisateur (clés Ed25519), des membres et des admins par serveur.
- Signalisation en WebSocket TLS, certificat auto-signé épinglé à la première connexion, comme SSH.
- Canaux réservés aux admins, historique complet ou visible depuis l'arrivée, messages non lus.
- Configuration dans un fichier TOML, appliquée à chaud et tenue à jour par le serveur.
- Administration par un LLM : serveur MCP ou bot dans un canal admin.

| Programme | Rôle |
| --- | --- |
| `disvoice-server` | Serveur : image Docker de 17 Mo, SQLite, aucune dépendance externe |
| `disvoice` | Client natif (GPUI) pour macOS et Windows, plusieurs serveurs à la fois |
| `disvoice-cli` | Client en ligne de commande : chat, administration, test de charge |
| `disvoice-mcp` | Serveur MCP d'administration |
| `disvoice-bot` | Bot LLM administrateur |

## Installer le serveur

Dans un dossier `disvoice/`, créez `compose.yaml` :

```yaml
services:
  disvoice:
    image: smbpunt/disvoice-server:0.2.0-beta.1
    restart: unless-stopped
    # Votre utilisateur et votre groupe (commande `id`) : ils possèdent data/
    user: "1000:1000"
    environment:
      # IP par laquelle les clients joignent la machine. Pas de nom de domaine.
      DISVOICE_PUBLIC_AUDIO_ADDRESS: 203.0.113.7
    volumes:
      - ./data:/data
    ports:
      - 7443:7443/tcp # connexion, canaux, chat
      - 7444:7444/udp # audio
    stop_grace_period: 10s
```

```bash
mkdir data
docker compose up -d
docker compose logs
```

Les logs donnent :

- l'**empreinte du certificat**, à comparer avec celle que le client affiche à la première connexion ;
- le **jeton admin** à usage unique : le premier qui le saisit dans son client devient admin.

Ouvrez les deux ports dans le pare-feu. Pour construire l'image depuis les sources, le dépôt fournit un [`docker-compose.yml`](docker-compose.yml) :

```bash
echo DISVOICE_PUBLIC_AUDIO_ADDRESS=203.0.113.7 > .env
docker compose up -d --build
```

### Variables d'environnement

| Variable | Rôle |
| --- | --- |
| `DISVOICE_PUBLIC_AUDIO_ADDRESS` | Obligatoire. IP annoncée aux clients pour l'audio, `IP` ou `IP:port` si le port UDP publié n'est pas 7444 |
| `DISVOICE_INITIAL_PASSWORD` | Mot de passe du serveur, lu au premier démarrage seulement |
| `RUST_LOG` | Niveau des logs : `error`, `warn`, `info` (défaut), `debug` |

### Configuration

`data/disvoice.toml` décrit tout le serveur : nom, nombre maximum d'utilisateurs, débit, admins, bannissements, catégories, canaux, réseau. Il est créé au premier démarrage, entièrement commenté ([modèle](crates/server/config/disvoice.toml)).

- Une modification du fichier est appliquée à chaud. Seule la section `[network]` attend un redémarrage.
- Un changement fait depuis un client est réécrit dans le fichier.
- Un fichier invalide est ignoré, jamais écrasé : la ligne et la raison sont dans les logs.
- Retirer un canal du fichier le supprime avec son historique. La base est sauvegardée avant dans `data/backups/`.
- Chaque canal et chaque catégorie porte un `id` écrit par le serveur : ne pas le changer.

### Sans Docker

```bash
cargo build --release -p disvoice-server
./target/release/disvoice-server --config disvoice.toml --data-dir data
```

## Client

Téléchargement sur la [page des releases](https://github.com/smbpunt/disvoice/releases) : `.dmg` pour macOS (Apple Silicon et Intel), `.zip` pour Windows. Les binaires ne sont pas signés : macOS et Windows demandent une confirmation au premier lancement.

Depuis les sources, avec Rust 1.100 ou plus récent, `cmake`, `meson` et `ninja` :

```bash
cargo run --release -p disvoice-client
```

- **Ajouter un serveur** : bouton « + », puis hôte, port (7443), pseudo et mot de passe éventuel.
- **Devenir admin** : menu sur le nom du serveur › « Jeton admin ».
- **Réglages** : engrenage du panneau utilisateur (audio, identité, journaux). Exportez votre identité pour la retrouver sur un autre poste.

## Ligne de commande

```bash
cargo build --release -p disvoice-client-cli
CLI=./target/release/disvoice-cli
SERVER=127.0.0.1:7443

$CLI identity show
$CLI connect $SERVER --nickname alice
$CLI redeem-admin-token $SERVER --nickname alice --token <jeton>
$CLI channels $SERVER --nickname alice list
$CLI chat $SERVER --nickname alice send 1 "Salut"
$CLI admin $SERVER --nickname alice ban 3 --seconds 3600
```

Mot de passe du serveur : `--password` ou `DISVOICE_PASSWORD`. Chaque commande accepte `--help`.

Test de charge (50 clients, 5 canaux, 30 s) :

```bash
cargo build --release -p disvoice-server -p disvoice-client-cli
./target/release/disvoice-cli --data-dir "$(mktemp -d)" loadtest \
  --server-bin ./target/release/disvoice-server --seconds 30
```

## Administration par un LLM

Les deux programmes se connectent comme un client, avec leur propre identité, à déclarer dans `admins`. Le serveur vérifie leurs droits. Ils se compilent depuis les sources, sans la chaîne audio.

### MCP

`disvoice-mcp` donne à un client MCP (Claude Code, par exemple) les outils d'administration : lire, planifier et appliquer la configuration, lister les connectés, expulser, bannir, débannir.

```bash
cargo build --release -p disvoice-mcp
./target/release/disvoice-mcp init vocal.example.org:7443
claude mcp add disvoice -- "$PWD/target/release/disvoice-mcp" serve vocal.example.org:7443
```

Détails : [docs/MCP.md](docs/MCP.md).

### Bot

`disvoice-bot` répond aux admins dans un canal réservé, avec l'API Anthropic ou une API compatible OpenAI (OpenAI, Mistral, Ollama…). Il a les mêmes outils que le MCP et n'expulse, ne bannit ni ne supprime rien sans confirmation d'un admin.

```bash
cargo build --release -p disvoice-bot
cp crates/bot/disvoice-bot.example.toml disvoice-bot.toml
./target/release/disvoice-bot init
DISVOICE_BOT_API_KEY=… ./target/release/disvoice-bot run
```

Sous Docker : service `bot` du `docker-compose.yml` (profil `bot`). Détails : [docs/BOT.md](docs/BOT.md).

## Développement

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Les tests d'intégration démarrent de vrais serveurs sur des ports libres. Documentation : [cahier des charges](docs/SPEC.md), [plan](docs/PLAN.md), [décisions et mesures](docs/DECISIONS.md), [recettes](docs/RECETTE.md), [protocole](docs/PROTOCOL.md), [règles de code](CLAUDE.md).

## Limites connues

- Développé et testé sous macOS seulement. Le client Windows n'est pas testé.
- Qualité du son, annulation d'écho et latence réelle non mesurées. Le délai logiciel de bout en bout est de 66 à 68 ms, hors cartes son.
- Rendu de l'interface non contrôlé visuellement.
- MCP et bot testés avec des flux scénarisés seulement, pas avec un vrai LLM.
- Sur haut-parleurs, un son d'interface peut repartir par le micro.
- Hors périmètre : client web, push-to-talk, messages privés, Markdown, partage d'écran, vidéo, fichiers, chiffrement de bout en bout.

## Licence

[AGPL-3.0-or-later](LICENSE).
