# Disvoice

Serveur vocal auto-hébergé, en Rust : le modèle TeamSpeak (chacun héberge son serveur) avec l'ergonomie Discord (canaux vocaux et texte rangés par catégories, chat persistant, plusieurs serveurs ouverts à la fois dans le client).

- **Serveur** `disvoice-server` : une image Docker de 16 Mo, aucune dépendance externe, SQLite dans un volume.
- **Client** `disvoice` : application native (GPUI), sans navigateur embarqué.
- **Client en ligne de commande** `disvoice-cli` : connexion, chat, administration, vocal synthétique, test de charge.

Pas de compte central : chaque utilisateur a une identité locale (paire de clés Ed25519) et chaque serveur gère ses membres. Signalisation et chat en WebSocket TLS (certificat auto-signé épinglé comme SSH), audio Opus en WebRTC chiffré (DTLS-SRTP).

Documentation : [cahier des charges](docs/SPEC.md), [plan et recette](docs/PLAN.md), [protocole](docs/PROTOCOL.md).

## Installer le serveur avec Docker

Le serveur ouvre **2 ports** : `7443/tcp` (WebSocket TLS : connexion, canaux, chat) et `7444/udp` (audio). Ouvrez-les dans le pare-feu et redirigez-les sur la box.

```bash
git clone https://gitlab.com/smbpunt/disvoice.git
cd disvoice
echo DISVOICE_PUBLIC_AUDIO_ADDRESS=203.0.113.7 > .env
docker compose up -d
docker compose logs disvoice
```

- `DISVOICE_PUBLIC_AUDIO_ADDRESS` (dans `.env`, lu par toutes les commandes `docker compose`) est **obligatoire** sous Docker : l'adresse IP par laquelle les clients joignent la machine (IP publique, IP du réseau local, ou `127.0.0.1` pour un essai sur la même machine). Elle est annoncée aux clients pour l'audio, car l'adresse du conteneur n'est pas joignable. Si le port UDP vu de l'extérieur n'est pas 7444, écrivez `IP:port`. Pas de nom de domaine.
- Les logs du premier démarrage donnent l'**empreinte du certificat** (à comparer avec celle que le client affiche) et le **jeton admin** à usage unique : le premier qui le saisit dans son client devient admin. Le jeton est réaffiché à chaque démarrage tant qu'il n'a pas servi.
- Tout l'état est dans le volume `disvoice-data` (monté sur `/data`) : `disvoice.toml` (configuration), `disvoice.sqlite` (base), `cert.pem` et `key.pem` (certificat TLS).

Arrêt : `docker compose down` (les données restent dans le volume). Tout effacer : `docker compose down -v`.

### Configuration

Au premier démarrage, le serveur écrit `/data/disvoice.toml`, entièrement commenté ([modèle](crates/server/config/disvoice.toml)) : nom, mot de passe, nombre maximum d'utilisateurs (50 par défaut), débit audio par défaut, clés publiques des admins, ports, adresse audio publique, canaux initiaux. Pour le modifier :

```bash
docker compose cp disvoice:/data/disvoice.toml .   # l'image n'a pas de shell : on copie le fichier
# … éditer disvoice.toml …
docker compose cp disvoice.toml disvoice:/data/disvoice.toml
docker compose restart
```

Nom, mot de passe et canaux ne sont lus qu'au premier démarrage (base vide) ; ensuite les admins les changent depuis le client. Ports, nombre maximum d'utilisateurs, débit par défaut et admins sont relus à chaque démarrage.

### Sans Docker

```bash
cargo build --release -p disvoice-server
./target/release/disvoice-server --config disvoice.toml --data-dir data
```

Le fichier de configuration est créé s'il n'existe pas. Derrière une box, renseignez `public_audio_address` dans le fichier (ou `--public-audio-address`).

## Compiler et lancer le client

Prérequis : Rust stable (1.100 ou plus récent), `cmake` (libopus), `meson` et `ninja` (annulation d'écho de WebRTC, compilée avec le client). Sous macOS : `brew install cmake meson ninja`.

```bash
cargo run --release -p disvoice-client
```

- Le binaire est `target/release/disvoice`. Identité, serveurs ajoutés, empreintes et réglages sont dans le dossier de données de l'utilisateur (`~/Library/Application Support/disvoice` sous macOS) ; `--data-dir` (ou `DISVOICE_DATA_DIR`) en choisit un autre.
- macOS : les shaders de l'interface sont compilés au lancement (pas besoin de Xcode complet) ; la fenêtre peut mettre un peu plus longtemps à s'ouvrir la première fois.
- Ajouter un serveur : bouton « + » de la barre latérale, puis hôte, port (7443), pseudo et mot de passe éventuel. À la première connexion, le client mémorise l'empreinte du certificat et alerte si elle change.
- Devenir admin : bouton « Jeton admin » du panneau utilisateur, puis le jeton des logs du serveur ; le bouton « Administration » le remplace.
- Sauvegarder son identité : bouton « Identité » (export, puis import sur un autre poste). Sans elle, on perd ses rôles.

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
- **Hors périmètre V1** : client web, push-to-talk, messages privés, Markdown, emojis, mentions, permissions par canal, partage d'écran, vidéo, fichiers, chiffrement de bout en bout, sous-canaux, recherche, bots et API publique, notifications système, compte central. Pas de débannissement non plus (un nouveau bannissement remplace le précédent).

## Licence

Disvoice est un logiciel libre sous [AGPL-3.0-or-later](LICENSE) : usage, modification et redistribution libres, à condition de publier les sources de toute version modifiée, y compris quand elle est proposée comme service en ligne.
