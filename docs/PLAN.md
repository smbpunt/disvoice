# Disvoice — Plan

Le travail en cours, et rien d'autre : 200 lignes au plus ([règles](WORKFLOW.md#ranger-les-documents)).

| Pour savoir | Lire |
| --- | --- |
| Ce qui arrive, version par version | [ROADMAP.md](ROADMAP.md) |
| Ce que fera la version en cours | [v1.14/spec.md](v1.14/spec.md) |
| Comment on travaille | [WORKFLOW.md](WORKFLOW.md) |
| Ce qui reste à essayer à la main | [MANUAL-TESTS.md](MANUAL-TESTS.md) |
| Ce qui est fini | [HISTORY.md](HISTORY.md), et `plan.md` du dossier de chaque version |

## Reprise — état au 29/12/2026

- **Publiée** : `0.14.0-beta.3`, tag sur `d0317a4e`, le 29/12/2026 (run 52607589106). Dernier passage complet : 6 627 tests réussis, 0 échec, 5 ignorés, CI verte. [Plan](v1.14/plan.md#0140-beta3--refus-de-youtube-et-retours-dessais), [recette](v1.14/acceptance.md#recette-des-retours-dessais-0140-beta3).
- **En cours** : rien.
- **Prochaine étape** : essais à la main de la `0.14.0-beta.3` par Bastien ([liste](v1.14/manual-tests.md#nouveautés-de-la-0140-beta3)). L'issue [#29](https://github.com/smbpunt/disvoice/issues/29) reste ouverte jusque-là (décidé le 29/12/2026).

## En attente

**Défauts connus**

- Après environ 90 arrivées dans un canal vocal, ceux qui y sont restés n'entendent plus les nouveaux venus ([historique](v1.14/history.md)). À placer par Bastien.
- La liste d'`unsafe` permis dans `CLAUDE.md` ne cite ni la veille (T187) ni la barre de titre des fenêtres (T191).

**Reste à Bastien** : les essais à la main et les choix à valider ([MANUAL-TESTS.md](MANUAL-TESTS.md)). Liste plus ancienne, non retriée : [V1.10](v1.10/history.md#état-gardé-dans-le-plan-jusquau-29122026).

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

Architecture de la musique et des vidéos : [v1.14/plan.md](v1.14/plan.md#architecture-v114).

## Versions

Choix fonctionnels arrêtés avec Bastien le 24/12/2026, dans cet ordre : [V1.12](v1.12/spec.md) (partage d'écran, mosaïque, webcam ; faite, T164 à T187), [V1.13](v1.13/spec.md) (thèmes ; faite, T188 à T201), [V1.14](v1.14/spec.md) (musique et vidéos YouTube ; faite, T202 à T251). La V1.11 n'existe pas : « Rôles et salons » est repoussée en V1.15.
