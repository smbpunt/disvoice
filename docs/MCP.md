# Administrer Disvoice par un LLM (MCP)

`disvoice-mcp` est un serveur [MCP](https://modelcontextprotocol.io) (transport stdio) lancé chez l'admin, à côté de son LLM (Claude Code, Claude Desktop ou tout client MCP). Il se connecte au serveur Disvoice par le WebSocket, comme un client, avec sa propre identité. Le serveur vérifie les droits de chaque requête : tant que cette identité n'est pas admin, chaque outil est refusé, avec la clé à déclarer.

## Compiler

```bash
cargo build --release -p disvoice-mcp
```

Le binaire est `target/release/disvoice-mcp`. Il se compile sans la chaîne audio : ni cmake, ni meson, ni ninja.

## Créer son identité

```bash
disvoice-mcp init vocal.example.org:7443
```

- Crée l'identité du MCP dans son propre dossier (`~/Library/Application Support/disvoice-mcp` sous macOS, `~/.local/share/disvoice-mcp` sous Linux ; `--data-dir` ou `DISVOICE_MCP_DIR` en choisit un autre). Elle est distincte de celle du client : une identité n'a qu'une session à la fois.
- Se connecte une fois pour épingler le certificat du serveur. Comparer l'empreinte affichée avec celle des logs du serveur.
- Affiche la clé publique et la ligne `admins` à compléter.
- Pseudo : `disvoice-mcp` par défaut, `--nickname` pour un autre (le même pour `init` et `serve`).
- Serveur protégé : mot de passe dans `DISVOICE_SERVER_PASSWORD`, jamais en argument.

## Déclarer la clé admin

Au choix :

- ajouter la clé à la liste `admins` du fichier `disvoice.toml` du serveur, à côté des clés déjà présentes : `admins = ["3d40…660c", "<clé du MCP>"]` ;
- ou, une fois le MCP connecté, le promouvoir admin depuis le client (Administration › Membres).

## Installer dans Claude Code

```bash
claude mcp add disvoice \
  --env DISVOICE_SERVER_PASSWORD="$DISVOICE_SERVER_PASSWORD" \
  -- /chemin/vers/disvoice-mcp serve vocal.example.org:7443
```

Sans mot de passe, omettre `--env`. Pour un projet partagé, un fichier `.mcp.json` à la racine, le mot de passe venant de l'environnement de chacun :

```json
{
  "mcpServers": {
    "disvoice": {
      "command": "/chemin/vers/disvoice-mcp",
      "args": ["serve", "vocal.example.org:7443"],
      "env": { "DISVOICE_SERVER_PASSWORD": "${DISVOICE_SERVER_PASSWORD}" }
    }
  }
}
```

Les journaux vont sur la sortie d'erreur (niveau réglable par `RUST_LOG`), la sortie standard est réservée au protocole MCP. Le MCP apparaît comme un utilisateur connecté tant qu'il tourne, et se reconnecte seul si le serveur redémarre.

## Outils

| Outil | Effet |
| --- | --- |
| `read_config` | Configuration complète en TOML commenté (même texte que `disvoice.toml`) et sa révision. |
| `plan_config` | Ce qu'un TOML changerait, en clair (« supprime #général et ses 340 messages »), sans rien modifier. |
| `apply_config` | Applique un TOML, en entier ou pas du tout. Toute suppression est refusée sans `allow_deletions: true`. |
| `list_users` | Utilisateurs connectés : identifiant, pseudo, rôle (refusé, comme les autres, tant que le MCP n'est pas admin). |
| `kick` | Expulse un utilisateur connecté. |
| `ban` | Bannit un utilisateur, définitivement ou pour `duration_seconds`. |
| `unban` | Lève le bannissement d'une clé publique (lue dans `[[bans]]`). |

- Le TOML envoyé est la configuration complète voulue : un canal ou une catégorie absent est supprimé, avec son historique. Le serveur sauvegarde sa base avant.
- `plan_config` et `apply_config` prennent la révision lue par `read_config` : si la configuration a changé entre-temps, ils refusent et il faut relire.
- `[network]` ne se change que dans le fichier, sur le serveur.
- Les mêmes outils servent au bot (`disvoice-bot`) : ils sont définis une fois, dans `client-core` (`admin_tools`).

## État

- Vérifié par les tests, contre un vrai serveur : chaque outil, le refus sans `allow_deletions`, la révision périmée, l'identité non admin refusée et expliquée (`client-core/tests/admin_tools.rs`) ; `init`, `serve` sans `init`, et le dialogue MCP par les tubes du binaire : `initialize`, `tools/list`, `tools/call` (`crates/mcp/tests/stdio.rs`).
- Non vérifié : l'installation et l'usage dans un vrai Claude Code, et la façon dont un vrai LLM choisit les outils et comprend le fichier commenté.
- Le binaire n'est pas publié dans les releases : il se compile depuis les sources.
- Le MCP compte comme un utilisateur connecté (maximum d'utilisateurs) tant qu'il tourne.
