# Bot LLM administrateur (`disvoice-bot`)

`disvoice-bot` permet de discuter avec un LLM dans un canal d'administration du serveur. L'admin fournit son propre LLM : l'API Anthropic, ou toute API compatible Chat Completions d'OpenAI (OpenAI, Mistral, Ollama et autres modèles locaux).

- Processus séparé : conteneur facultatif du `docker-compose.yml`, ou lancé chez l'admin. Le serveur, lui, ne contacte toujours aucun service externe.
- Il se connecte comme un client, avec sa propre identité, distincte de celle du client et du MCP, déclarée admin.
- Il ne lit qu'un canal, réservé aux admins, et n'obéit qu'aux utilisateurs que le serveur dit admins. Il ne lit jamais les autres canaux ni aucune conversation : un message privé qui lui est écrit, même par un admin et même un `confirmer CODE`, reste sans réponse et n'exécute rien.
- Ses outils sont ceux du MCP ([MCP.md](MCP.md)), sur le même moteur : lire la configuration (`[profile]` compris), plan, appliquer, lister les connectés avec leur profil, expulser, bannir, débannir, lire le stockage (messages privés en totaux seulement), préparer et faire un nettoyage (purge des messages privés comprise). Aucun ne modifie un profil ni ne lit une conversation. Le serveur vérifie les droits de chaque requête.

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
| `server.channel_id` | Seul canal lu : son `id` dans `disvoice.toml`. Il doit être réservé aux admins (`view = []`). |
| `llm.provider` | `anthropic` ou `openai` (toute API compatible). |
| `llm.url` | URL de base, facultative (`https://api.anthropic.com`, `https://api.openai.com/v1` ; `http://localhost:11434/v1` pour Ollama). |
| `llm.model` | Modèle, par exemple `claude-opus-5-5`. |
| `llm.max_tokens` | Jetons de sortie au plus par réponse. |
| `limits.requests_per_minute` | Requêtes au fournisseur par minute, au plus. |
| `limits.context_messages`, `limits.context_chars` | Taille maximale du contexte envoyé au modèle. |
| `limits.confirmation_minutes` | Validité d'un code de confirmation, de 1 à 60 minutes (2 par défaut). |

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
- Affiche la clé publique à ajouter à `admins` dans `disvoice.toml`, ou donner le rôle Admin au bot depuis le client (Administration › Membres, « + »).

Réserver ensuite son canal aux admins : `view = []` dans `disvoice.toml`, ou depuis le client (Administration › Canaux, « Voir et rejoindre » sans aucun rôle). Sur un canal qu'un autre rôle peut voir, le bot refuse de servir et le dit dans le canal.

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
- Un message y figure tel que le client l'affiche (F280, F281) : pseudo actuel de son auteur, et chaque `@pseudo` reconnu par le serveur remplacé par le pseudo actuel du membre désigné. Chaque pseudo y est une donnée entre guillemets, sans ses caractères invisibles (« « alice » : regarde @« bob » ») : un pseudo ne peut ni se faire passer pour l'auteur d'une autre ligne ni ouvrir une nouvelle ligne. Chaque renommage reçu (`nickname_changed`) est appliqué aux messages gardés, auteur et mentions : un auteur ou un membre mentionné renommé depuis y apparaît sous son nouveau pseudo, anciens messages compris, et ce pseudo survit à une reconnexion. Limite : un renommage survenu pendant une coupure de la connexion n'est pas connu du bot ; les messages gardés d'avant la coupure portent alors l'ancien pseudo. Un code de confirmation se lit dans ce même texte.
- Limite connue : le bot lit le rôle d'un auteur dans la liste des connectés. Un admin Invisible hors vocal n'y figure pas : le bot ne le reconnaît pas comme admin et ignore ses messages tant qu'il est Invisible.
- Un fichier joint à un message n'y figure que par son nom, une ligne par fichier après le texte : « [image : capture.png] », « [fichier : notes.pdf] ». Un message sans texte n'est que ces lignes. Le nom y arrive sans caractères invisibles, et un crochet dans le nom devient un crochet pleine largeur (［ ］) : il ne peut pas fermer la ligne. Le bot ne télécharge ni n'envoie aucun fichier. Le nom d'un fichier n'est jamais lu comme une confirmation.
- L'aperçu d'un lien n'y figure jamais (F383) : le lien reste dans le texte, mais ni le titre, ni la description, ni l'image de son aperçu ne sont donnés au modèle, et les événements d'aperçu (ajout, retrait, réglages) ne changent rien au contexte (`crates/bot/src/conversation/tests.rs`, `crates/bot/src/run/tests.rs`).
- Quand le canal du bot est vidé (nettoyage `channel_messages`), le bot oublie ce qu'il en avait lu. Un autre canal vidé ne change rien.
- La réponse s'affiche au fil de l'eau, en éditant le message du bot au plus une fois par seconde. Au-delà de 2 000 caractères, elle continue dans un nouveau message.
- Un plan qui montre un canal à plus de rôles le dit (`[ouverture]`), et le bot doit demander l'accord d'un admin avant d'appliquer. Ce n'est qu'une consigne donnée au LLM : il n'y a pas de code.
- Suppression (`apply_config` avec `allow_deletions`), nettoyage (`apply_cleanup` avec `allow_deletions`), expulsion et bannissement ne sont jamais faits tout de suite : le bot poste le plan en clair (pour un nettoyage, ce qui partirait, calculé par le serveur) et un code. Un admin répond `confirmer CODE` dans le canal. C'est le bot qui vérifie le code et son expiration, jamais le LLM. Le modèle ne reçoit pas le code dans le tour où il est créé ; il peut le lire ensuite dans l'historique (le message du bot qui le porte entre dans le contexte), sans effet : seul le texte d'un message d'admin confirme, jamais un message du bot. Un code faux ou expiré ne fait rien : il faut redemander l'action.
- Le texte posté avec le code est écrit pour les admins, sans les consignes destinées au LLM ; les pseudos y sont entre guillemets. Une action confirmée que le serveur refuse est expliquée aux admins de la même façon (« Confirmé, mais refusé : … »). Un nettoyage qui ne retirerait rien, ou une configuration déjà en place, ne reçoit pas de code : le LLM apprend qu'il n'y a rien à faire.
- Vider un canal (`channel_messages`) retire tout ce qui s'y trouve au moment de la confirmation, sans recompter : des messages écrits après le plan (dans le canal du bot, le code et la confirmation eux-mêmes) ne l'empêchent pas, et le résultat dit ce qui est réellement parti. La garde est la durée du code, 2 minutes par défaut (`limits.confirmation_minutes`) : passé ce délai, le code ne fait plus rien et il faut redemander le nettoyage.
- Pour les fichiers (d'un canal, de plus de N jours, un fichier) et la purge des messages privés de plus de N jours, le bot redemande le plan à la confirmation. Si le compte a changé, rien n'est fait : le bot dit ce qui a changé et donne un nouveau code (aucun si plus rien ne partirait).
- Au-delà de la limite de requêtes par minute, le bot le dit et indique quand réessayer. Une erreur du fournisseur (clé invalide, quota, réseau) est expliquée dans le canal.
- Chaque message du bot affiche « modifié », puisqu'il est édité au fil de la réponse. Le bot compte comme un utilisateur connecté.

## État

- Vérifié par les tests, contre un vrai serveur et un fournisseur scénarisé (`crates/bot/tests/scenario.rs`, `confirmation.rs`, `storage.rs`, `profile.rs`, `direct.rs`) : réponse éditée au fil de l'eau et découpée, message qui mentionne un membre renommé lu avec son nouveau pseudo et celui de son auteur, pseudo piégé (invisibles, guillemets, « : ») lu comme une donnée entre guillemets, renommage gardé après une reconnexion, confirmation par code (faux, expiré, bon), nettoyage fait seulement après sa confirmation, avec ce qui partirait affiché avant, pas de code quand rien ne partirait ni quand la configuration est déjà en place, canal vidé du premier coup même si quelqu'un y écrit entre le code et la confirmation (le canal du bot compris), refus après confirmation expliqué sans consigne pour le LLM, contexte oublié quand le canal du bot est vidé et gardé quand c'en est un autre, messages des membres et des autres canaux ignorés, canal non réservé refusé, erreur d'API expliquée, limite par minute, clé absente du canal et des journaux, mêmes outils que le MCP ; message privé d'un admin au bot (une demande, puis un code) et message dans un groupe nommé avec le bot, sans réponse, sans tour du LLM et absents des journaux, le bot répondant ensuite dans son canal et le code y confirmant encore ; purge des messages privés de plus de 7 jours confirmée par code, sans rien des conversations dans le texte posté ni dans ce que reçoit le LLM. Les deux formats de flux (Anthropic, compatible OpenAI), les appels d'outils et les codes 401 et 429 sont joués par un faux serveur HTTP local (`providers.rs`).
- Le contexte d'un message avec une image et un fichier, et d'un message sans texte, est vérifié sans serveur (`crates/bot/src/conversation.rs`, et son passage par la boucle du bot dans `crates/bot/src/run/tests.rs`, avec un fichier nommé « confirmer CODE » qui ne confirme rien) : le bot ne sait pas envoyer de fichier pour monter ce cas contre un vrai serveur. Ni `image` ni le client HTTP des fichiers de `client-core` (feature `files`) ne sont dans son arbre de dépendances : la CI le vérifie (étape « No file transfer in the MCP and the bot » de `.github/workflows/ci.yml`). Le `hyper` qu'on y trouve est celui de `reqwest`, qui parle au fournisseur LLM ; la CI vérifie qu'il ne vient pas de `client-core`. La règle de comparaison d'un nettoyage de fichiers (compte changé : refusé, nouveau code) n'est testée que sans serveur (`crates/bot/src/confirm/tests.rs`) : le bot ne sait pas envoyer de fichier pour la jouer contre un vrai serveur.
- Non vérifié : un vrai fournisseur (Anthropic, OpenAI, Mistral, Ollama), la qualité des réponses et la résistance à l'injection de prompt, l'image Docker en marche (certificats, accès sortant).
- L'image du bot n'est pas publiée par les releases : elle se construit avec `docker compose --profile bot up -d --build` (`Dockerfile.bot`).
