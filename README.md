# Disvoice

Serveur vocal auto-hébergé, en Rust : le modèle TeamSpeak (chacun héberge son serveur) avec l'ergonomie Discord (canaux vocaux et texte rangés par catégories, chat persistant, plusieurs serveurs ouverts à la fois dans le client).

- **Serveur** `disvoice-server` : une image Docker de 17 Mo, aucune dépendance externe, SQLite dans un volume.
- **Client** `disvoice` : application native (GPUI), sans navigateur embarqué.
- **Client en ligne de commande** `disvoice-cli` : connexion, chat, administration, vocal synthétique, test de charge.

Pas de compte central : chaque utilisateur a une identité locale (paire de clés Ed25519) et chaque serveur gère ses membres. Signalisation et chat en WebSocket TLS (certificat auto-signé épinglé comme SSH), audio Opus en WebRTC chiffré (DTLS-SRTP).

Documentation : [cahier des charges](docs/SPEC.md), [plan et recettes V1 et V1.1](docs/PLAN.md), [protocole](docs/PROTOCOL.md), [MCP d'administration](docs/MCP.md), [bot LLM](docs/BOT.md).

## Installer le serveur avec Docker

> [!WARNING]
> Disvoice est en bêta : le son n'a pas encore été validé en conditions réelles et le code n'a pas eu d'audit de sécurité.

Pas besoin de cloner le dépôt. Tout tient dans un dossier `disvoice/` :

```
disvoice/
├── compose.yaml
├── disvoice.env    # vos réglages
└── data/           # configuration, base SQLite, certificat TLS
```

```bash
mkdir -p disvoice/data
cd disvoice
```

Dans `disvoice/`, créez `disvoice.env` et remplacez `CHANGE_ME` :

```dotenv
# Adresse IP par laquelle les clients joignent la machine : IP publique, IP du
# réseau local, ou 127.0.0.1 pour un essai sur la même machine. Pas de nom de domaine.
DISVOICE_PUBLIC_AUDIO_ADDRESS=CHANGE_ME

# Niveau des logs : error, warn, info, debug
RUST_LOG=info

# Facultatif : mot de passe du serveur, lu au premier démarrage seulement.
# DISVOICE_INITIAL_PASSWORD=
```

Puis `compose.yaml`, dans le même dossier :

```yaml
services:
  disvoice:
    image: smbpunt/disvoice-server:0.1.0-beta.3
    container_name: disvoice
    env_file: disvoice.env
    # Votre utilisateur et votre groupe, donnés par la commande `id` : ils possèdent data/
    user: "1000:1000"
    volumes:
      - ./data:/data # configuration, base SQLite, certificat TLS
    ports:
      - 7443:7443/tcp # WebSocket TLS : connexion, canaux, chat
      - 7444:7444/udp # audio
    stop_grace_period: 10s
    restart: unless-stopped
```

Puis `docker compose up -d` depuis `disvoice/`, et `docker compose logs` pour lire :

- l'**empreinte du certificat**, à comparer avec celle que le client affiche à la première connexion ;
- le **jeton admin** à usage unique : le premier qui le saisit dans son client devient admin. Il est réaffiché à chaque démarrage tant qu'il n'a pas servi.

Ouvrez les deux ports dans le pare-feu et redirigez-les sur la box. Dans le client, ajoutez le serveur avec son adresse et le port 7443.

Pour mettre à jour : changez la version de l'image dans `compose.yaml`, puis `docker compose pull && docker compose up -d`. Pour arrêter : `docker compose down` (les données restent dans `data/`).

### Autres ports

Pour le port TCP, changez seulement le nombre de gauche, par exemple `8443:7443/tcp`. Pour le port audio, changez-le aussi dans `disvoice.env` : `DISVOICE_PUBLIC_AUDIO_ADDRESS=203.0.113.7:7555` avec `7555:7444/udp`.

### Construire l'image soi-même

```bash
git clone https://github.com/smbpunt/disvoice.git
cd disvoice
echo DISVOICE_PUBLIC_AUDIO_ADDRESS=203.0.113.7 > .env
docker compose up -d --build
```

Le [`docker-compose.yml`](docker-compose.yml) du dépôt range les données dans le volume `disvoice-data` au lieu du dossier `data/`.

### Configuration

`data/disvoice.toml` décrit tout le serveur, entièrement commenté ([modèle](crates/server/config/disvoice.toml)) : nom, nombre maximum d'utilisateurs, débit par défaut, admins, bannissements, catégories et canaux, réseau. C'est un miroir vivant :

- **premier démarrage** : s'il manque, le fichier par défaut est écrit, et le serveur est créé d'après lui ;
- **modifier le fichier** : appliqué à chaud, sans redémarrage. Seule la section `[network]` attend le prochain redémarrage ;
- **changement depuis un client** : réécrit dans le fichier, commentaires conservés ;
- **fichier invalide** : ignoré, jamais écrasé ; la ligne et la raison sont dans `docker compose logs` ;
- **élément retiré du fichier** : supprimé, historique compris. La base est sauvegardée avant dans `data/backups/` (10 copies gardées).

Chaque canal et chaque catégorie porte un `id` écrit par le serveur : ne pas le changer. Le mot de passe n'est pas dans le fichier : il se change dans le client, ou vient de `DISVOICE_INITIAL_PASSWORD` au premier démarrage (base vide).

Un ancien fichier (sans `config_version = 2`) est mis de côté en `disvoice.toml.v1` et remplacé par un fichier écrit depuis la base, qui garde ses ports et ses admins.

### Sans Docker

```bash
cargo build --release -p disvoice-server
./target/release/disvoice-server --config disvoice.toml --data-dir data
```

Le fichier de configuration est créé s'il n'existe pas, puis surveillé (voir ci-dessus). Derrière une box, renseignez `public_audio_address` dans le fichier (ou `--public-audio-address`).

## Télécharger le client

Le client est publié sur la [page des releases](https://github.com/smbpunt/disvoice/releases) : `.dmg` pour macOS (Apple Silicon et Intel), `.zip` pour Windows.

Les binaires ne sont pas signés par Apple ni par Microsoft. Au premier lancement, macOS bloque l'application : l'autoriser dans Réglages système › Confidentialité et sécurité › « Ouvrir quand même » ; sous Windows, SmartScreen affiche « Informations complémentaires », puis « Exécuter quand même ».

## Compiler et lancer le client

Prérequis : Rust stable (1.100 ou plus récent), `cmake` (libopus), `meson` et `ninja` (annulation d'écho de WebRTC, compilée avec le client). Sous macOS : `brew install cmake meson ninja`.

```bash
cargo run --release -p disvoice-client
```

- Le binaire est `target/release/disvoice`. Identité, serveurs ajoutés, empreintes et réglages sont dans le dossier de données de l'utilisateur (`~/Library/Application Support/disvoice` sous macOS) ; `--data-dir` (ou `DISVOICE_DATA_DIR`) en choisit un autre.
- macOS : les shaders de l'interface sont compilés au lancement (pas besoin de Xcode complet) ; la fenêtre peut mettre un peu plus longtemps à s'ouvrir la première fois.
- Ajouter un serveur : bouton « + » de la barre latérale, puis hôte, port (7443), pseudo et mot de passe éventuel. À la première connexion, le client mémorise l'empreinte du certificat et alerte si elle change.
- Devenir admin : menu sur le nom du serveur, en haut de la liste des canaux › « Jeton admin », puis le jeton des logs du serveur ; « Administration » le remplace dans ce menu.
- Réglages : engrenage du panneau utilisateur, page à onglets « Audio et micro » (périphériques, gain, seuil, bruit, écho, sons d'interface), « Identité » (export, puis import sur un autre poste ; sans elle, on perd ses rôles) et « Journaux » (dernières lignes de `disvoice.log`, filtre par niveau, « Copier », « Ouvrir le fichier »).
- « Audio injoignable » dans la barre vocale : le chat passe mais pas l'audio ; vérifier `DISVOICE_PUBLIC_AUDIO_ADDRESS` côté serveur.

## Client en ligne de commande

```bash
cargo build --release -p disvoice-client-cli
CLI=./target/release/disvoice-cli
SERVER=127.0.0.1:7443

$CLI identity show                                    # clé publique, à mettre dans `admins`
$CLI connect $SERVER --nickname alice                 # affiche les événements jusqu'à Ctrl+C
$CLI redeem-admin-token $SERVER --nickname alice --token <jeton des logs>
$CLI channels $SERVER --nickname alice list           # catégories, canaux (identifiants), en ligne
$CLI channels $SERVER --nickname alice create-channel --voice "Raid"
$CLI chat $SERVER --nickname alice send 1 "Salut"
$CLI chat $SERVER --nickname alice history 1
$CLI voice $SERVER --nickname alice --channel "Salon vocal" --seconds 10   # trames Opus factices
$CLI admin $SERVER --nickname alice ban 3 --seconds 3600
```

Le mot de passe d'un serveur protégé se donne par `--password` ou `DISVOICE_PASSWORD`. Chaque commande accepte `--help`.

### Test de charge

50 clients en vocal sur 5 canaux, 5 locuteurs simultanés par canal, pendant 30 s ; mesure pertes, délai de relais et mémoire du serveur :

```bash
cargo build --release -p disvoice-server -p disvoice-client-cli
./target/release/disvoice-cli --data-dir "$(mktemp -d)" loadtest \
  --server-bin ./target/release/disvoice-server --seconds 30
```

Contre un serveur déjà lancé : `loadtest <hôte:port> --admin-token <jeton>` (et `--docker-container <nom>` ou `--server-pid <pid>` pour mesurer sa mémoire).

## Administrer par un LLM (MCP)

`disvoice-mcp` donne à un LLM (Claude Code, par exemple) les outils d'administration : lire, planifier et appliquer la configuration en TOML, lister les connectés, expulser, bannir et débannir. Il se connecte au serveur comme un client, avec sa propre identité, et le serveur vérifie ses droits.

```bash
cargo build --release -p disvoice-mcp
./target/release/disvoice-mcp init vocal.example.org:7443   # identité, empreinte, clé à déclarer admin
claude mcp add disvoice -- "$PWD/target/release/disvoice-mcp" serve vocal.example.org:7443
```

Ajoutez la clé affichée par `init` à `admins` dans `disvoice.toml`. Mot de passe éventuel du serveur : `DISVOICE_SERVER_PASSWORD`. Détails : [docs/MCP.md](docs/MCP.md).

## Bot LLM dans un canal admin

`disvoice-bot` discute avec les admins dans un canal réservé aux admins, avec le LLM de votre choix (API Anthropic, ou toute API compatible OpenAI : OpenAI, Mistral, Ollama…). Il a les mêmes outils que le MCP, ne lit que son canal, n'obéit qu'aux admins, et n'expulse, ne bannit ni ne supprime rien sans « confirmer CODE » d'un admin.

```bash
cargo build --release -p disvoice-bot
cp crates/bot/disvoice-bot.example.toml disvoice-bot.toml   # serveur, canal, fournisseur, modèle
./target/release/disvoice-bot init                          # identité, empreinte, clé à déclarer admin
DISVOICE_BOT_API_KEY=… ./target/release/disvoice-bot run
```

Sous Docker : service `bot` du `docker-compose.yml` (profil `bot`). Détails : [docs/BOT.md](docs/BOT.md).

## Développement

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Les tests d'intégration démarrent de vrais serveurs sur des ports libres ; la chaîne audio est testée sur des périphériques simulés, sans carte son. Organisation du code et règles : [CLAUDE.md](CLAUDE.md) et [docs/PLAN.md](docs/PLAN.md).

## Limites connues

- **Windows non testé** : développement et tests sous macOS uniquement (le code vise Windows et macOS, Linux devrait compiler).
- **Son réel non vérifié** : qualité audio à l'oreille, micro et haut-parleurs réels, annulation d'écho en situation, latence bouche-oreille réelle et latence sur Internet ne sont pas mesurées. Seul le délai logiciel de bout en bout est mesuré : 66 à 68 ms (voir la recette dans [docs/PLAN.md](docs/PLAN.md)), hors tampons des cartes son. Avec eux, la cible de 80 ms bouche-oreille en réseau local n'est **pas démontrée** et sera probablement dépassée.
- **Interface non vérifiée visuellement** : le rendu GPUI n'a pas été contrôlé par capture d'écran ; seuls le modèle d'écran et ses états sont testés.
- **« Qui parle » à la connexion** : un utilisateur qui parlait déjà quand on se connecte n'est marqué qu'à sa prochaine prise de parole.
- **Sons d'interface sur haut-parleurs** : l'annulation d'écho n'efface pas toujours un son court ; il peut ouvrir l'activation vocale et repartir par le micro. Avec un casque, aucun effet.
- **MCP et bot** : chacun compte comme un utilisateur connecté (maximum d'utilisateurs) ; chaque message du bot affiche « modifié », puisqu'il est édité au fil de la réponse. Les releases ne publient ni l'image du bot ni les binaires `disvoice-mcp` et `disvoice-bot` : ils se compilent depuis les sources (ou `docker compose --profile bot up -d --build`).
- **Fichier de configuration** : un éditeur qui réenregistre un ancien contenu sans les `id` écrits par le serveur provoque une suppression suivie d'une recréation (historique perdu, base sauvegardée avant).
- **LLM réels non vérifiés** : le MCP dans Claude Code et le bot avec un vrai fournisseur n'ont été essayés qu'avec des flux scénarisés (voir la recette V1.1).
- **Hors périmètre** : client web, push-to-talk, messages privés, Markdown, emojis, mentions, permissions par canal au-delà de « réservé aux admins », partage d'écran, vidéo, fichiers, chiffrement de bout en bout, sous-canaux, recherche, bots non admins et API publique, notifications système, compte central. Un nouveau bannissement remplace le précédent.

## Licence

Disvoice est un logiciel libre sous [AGPL-3.0-or-later](LICENSE) : usage, modification et redistribution libres, à condition de publier les sources de toute version modifiée, y compris quand elle est proposée comme service en ligne.
