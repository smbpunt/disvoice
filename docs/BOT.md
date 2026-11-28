# Bot LLM administrateur (`disvoice-bot`)

`disvoice-bot` permet de discuter avec un LLM dans un canal d'administration du serveur. L'admin fournit son propre LLM : l'API Anthropic, ou toute API compatible Chat Completions d'OpenAI (OpenAI, Mistral, Ollama et autres modèles locaux).

- Processus séparé : conteneur facultatif du `docker-compose.yml`, ou lancé chez l'admin. Le serveur, lui, ne contacte toujours aucun service externe.
- Il se connecte comme un client, avec sa propre identité, distincte de celle du client et du MCP, déclarée admin.
- Il ne lit qu'un canal, réservé aux admins, et n'obéit qu'aux utilisateurs que le serveur dit admins. Il ne lit jamais les autres canaux.
- Ses outils sont ceux du MCP ([MCP.md](MCP.md)), sur le même moteur : lire la configuration, plan, appliquer, lister les connectés, expulser, bannir, débannir. Le serveur vérifie les droits de chaque requête.

## Compiler

```bash
cargo build --release -p disvoice-bot
```

Le binaire est `target/release/disvoice-bot`. Il se compile sans la chaîne audio (ni cmake, ni meson, ni ninja) et sans OpenSSL : TLS par rustls, racines de certificats embarquées.

## Configurer

Copier [`crates/bot/disvoice-bot.example.toml`](../crates/bot/disvoice-bot.example.toml) en `disvoice-bot.toml` (ou le chemin donné par `--config` / `DISVOICE_BOT_CONFIG`) et le remplir :

| Champ | Effet |
| --- | --- |
| `server.address` | Serveur Disvoice (`hôte:port`). |
| `server.nickname` | Pseudo du bot (`disvoice-bot` par défaut). |
| `server.channel_id` | Seul canal lu : son `id` dans `disvoice.toml`. Il doit être réservé aux admins (`audience = "admins"`). |
| `llm.provider` | `anthropic` ou `openai` (toute API compatible). |
| `llm.url` | URL de base, facultative (`https://api.anthropic.com`, `https://api.openai.com/v1` ; `http://localhost:11434/v1` pour Ollama). |
| `llm.model` | Modèle, par exemple `claude-opus-5-5`. |
| `llm.max_tokens` | Jetons de sortie au plus par réponse. |
| `limits.requests_per_minute` | Requêtes au fournisseur par minute, au plus. |
| `limits.context_messages`, `limits.context_chars` | Taille maximale du contexte envoyé au modèle. |
| `limits.confirmation_minutes` | Validité d'un code de confirmation. |

Les secrets ne sont jamais dans un fichier :

- clé API du fournisseur : `DISVOICE_BOT_API_KEY` (obligatoire pour Anthropic, facultative pour un modèle local) ;
- mot de passe du serveur, s'il en a un : `DISVOICE_SERVER_PASSWORD`.

La clé n'apparaît ni dans les journaux ni dans les messages d'erreur postés dans le canal.

## Créer son identité et la déclarer admin

```bash
disvoice-bot init
```

- Crée l'identité du bot dans son propre dossier (`~/Library/Application Support/disvoice-bot` sous macOS, `~/.local/share/disvoice-bot` sous Linux ; `--data-dir` ou `DISVOICE_BOT_DIR` en choisit un autre).
- Se connecte une fois pour épingler le certificat du serveur. Comparer l'empreinte affichée avec celle des logs du serveur.
- Affiche la clé publique à ajouter à `admins` dans `disvoice.toml`, ou promouvoir le bot admin depuis le client pendant qu'il est connecté.

Réserver ensuite son canal aux admins : `audience = "admins"` dans `disvoice.toml`, ou depuis le client (Administration). Sur un canal ouvert à tous, le bot refuse de servir et le dit dans le canal.

## Lancer

```bash
DISVOICE_BOT_API_KEY=… disvoice-bot run
```

Les journaux vont sur la sortie d'erreur (niveau par `RUST_LOG`). Le bot se reconnecte seul si le serveur redémarre ; s'il est expulsé ou banni, il s'arrête.

### Sous Docker

Le service `bot` du `docker-compose.yml` est dans le profil `bot` : il ne démarre pas avec `docker compose up` seul.

```bash
cp crates/bot/disvoice-bot.example.toml disvoice-bot.toml   # address = "disvoice:7443"
echo DISVOICE_BOT_API_KEY=… >> .env
docker compose --profile bot run --rm bot init
docker compose --profile bot up -d
```

L'image (`Dockerfile.bot`) est un binaire statique musl dans une image vide ; l'identité et l'empreinte sont dans le volume `disvoice-bot`.

## Dans le canal

- Le contexte est formé des derniers messages du canal reçus depuis le lancement du bot, ceux des admins et les siens, dans la limite réglée.
- La réponse s'affiche au fil de l'eau, en éditant le message du bot au plus une fois par seconde. Au-delà de 2 000 caractères, elle continue dans un nouveau message.
- Suppression (`apply_config` avec `allow_deletions`), expulsion et bannissement ne sont jamais faits tout de suite : le bot poste le plan en clair et un code. Un admin répond `confirmer CODE` dans le canal. C'est le bot qui vérifie le code et son expiration, jamais le LLM, qui ne voit pas le code. Un code faux ou expiré ne fait rien.
- Au-delà de la limite de requêtes par minute, le bot le dit et indique quand réessayer. Une erreur du fournisseur (clé invalide, quota, réseau) est expliquée dans le canal.
- Chaque message du bot affiche « modifié », puisqu'il est édité au fil de la réponse. Le bot compte comme un utilisateur connecté.

## État

- Vérifié par les tests, contre un vrai serveur et un fournisseur scénarisé (`crates/bot/tests/scenario.rs`, `confirmation.rs`) : réponse éditée au fil de l'eau et découpée, confirmation par code (faux, expiré, bon), messages des membres et des autres canaux ignorés, canal non réservé refusé, erreur d'API expliquée, limite par minute, clé absente du canal et des journaux, mêmes outils que le MCP. Les deux formats de flux (Anthropic, compatible OpenAI), les appels d'outils et les codes 401 et 429 sont joués par un faux serveur HTTP local (`providers.rs`).
- Non vérifié : un vrai fournisseur (Anthropic, OpenAI, Mistral, Ollama), la qualité des réponses et la résistance à l'injection de prompt, l'image Docker en marche (certificats, accès sortant).
- L'image du bot n'est pas publiée par les releases : elle se construit avec `docker compose --profile bot up -d --build` (`Dockerfile.bot`).
