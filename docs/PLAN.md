# Disvoice — Plan

Le travail en cours, et rien d'autre : 200 lignes au plus ([règles](WORKFLOW.md#ranger-les-documents)).

| Pour savoir | Lire |
| --- | --- |
| Ce qui arrive, version par version | [ROADMAP.md](ROADMAP.md) |
| Ce que fait la dernière version | [v1.16/spec.md](v1.16/spec.md) |
| Ses exigences, ses choix techniques | [requirements.md](v1.16/requirements.md), [decisions.md](v1.16/decisions.md) |
| Comment on travaille | [WORKFLOW.md](WORKFLOW.md) |
| Ce qui reste à essayer à la main | [MANUAL-TESTS.md](MANUAL-TESTS.md) |
| Ce qui est fini | [HISTORY.md](HISTORY.md), et `plan.md` du dossier de chaque version |

## Reprise — état au 01/01/2027

- **Publiée** : `0.16.0-beta.1`, le 01/01/2027 ([page](https://github.com/smbpunt/disvoice/releases/tag/v0.16.0-beta.1), [recette](v1.16/acceptance.md), [plan](v1.16/plan.md)) : serveur, musique, Windows et macOS. T265 à T281 faites, CI verte. Avant elle, la `0.15.0-beta.1` n'a pas eu de `.dmg`.
- **Essais de la V1.16, commencés le 01/01/2027** sous Windows : onze faits et un en partie, sans défaut bloquant ; onze choix validés, aucun refusé.
- **Suite** : corriger le nom du serveur coupé sans « … » ([retours](v1.16/manual-tests.md#retours-de-la-séance-du-01012027)), puis préparer la V1.17, avec le déplacement de quelqu'un en le glissant ([feuille de route](ROADMAP.md#117--invitations-et-suivi-du-serveur)), à ajouter à sa [spec](v1.17/spec.md).
- **V1.16, attend Bastien**, sans rien bloquer : 52 essais à faire et un à finir ([liste](v1.16/manual-tests.md)) ; 27 choix ouverts ([decisions.md](v1.16/decisions.md#choix-pris-pendant-le-développement)).
- L'état de connexion peut faire 128 Kio ([D83](v1.16/decisions.md#arrêt-prévu-de-t269--taille-de-létat-de-connexion)). Les cas X193 à X219 sont acquis ([liste](v1.16/decisions.md#cas-non-prévus-tranchés-en-préparant-acquis-le-31122026)).
- **CI macOS** : elle manque parfois de machine chez GitHub (« not acquired by Runner ») ; la relancer suffit.

## En attente

**V1.15, attend Bastien** ; rien ne bloque

- les choix X173 à X192 à valider ([decisions.md](v1.15/decisions.md#choix-pris-pendant-le-développement)) ;
- le reste des 55 essais à la main ([liste](v1.15/manual-tests.md)) : cinq faits et un en partie le 31/12/2026, sans défaut.

**V1.14** : essais à la main de la `0.14.0-beta.3` par Bastien ([liste](v1.14/manual-tests.md#nouveautés-de-la-0140-beta3)). L'issue [#29](https://github.com/smbpunt/disvoice/issues/29) reste ouverte jusque-là. Ils ne bloquent rien.

**Défauts connus**

- Dans la `0.14.0-beta.3`, voix perdue après environ 60 arrivées ([analyse](v1.15/decisions.md#voix-perdue--cause-prouvée)) ; corrigé par T252 dans la `0.15.0-beta.1`, à confirmer par T252.1.
- Test Windows instable : `the_system_says_by_itself_that_a_window_closed` (CI du 30/12/2026, « Could not capture the given window »), vert relancé.
- La liste d'`unsafe` permis dans `CLAUDE.md` ne cite ni la veille (T187) ni la barre de titre des fenêtres (T191).

**Reste à Bastien** : les essais à la main et les choix à valider ([MANUAL-TESTS.md](MANUAL-TESTS.md)). Liste plus ancienne, non retriée : [V1.10](v1.10/history.md#état-gardé-dans-le-plan-jusquau-29122026).

## En cours

Rien : la prochaine version se prépare d'après la [feuille de route](ROADMAP.md).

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

Choix fonctionnels arrêtés avec Bastien, dans cet ordre : [V1.12](v1.12/spec.md) (partage d'écran, mosaïque, webcam ; faite, T164 à T187), [V1.13](v1.13/spec.md) (thèmes ; faite, T188 à T201), [V1.14](v1.14/spec.md) (musique et vidéos YouTube ; faite, T202 à T251), [V1.15](v1.15/spec.md) (écran d'administration ; faite, T252 à T264), [V1.16](v1.16/spec.md) (rôles et droits ; faite, T265 à T281), [V1.17](v1.17/spec.md) (invitations et suivi). La V1.11 n'existe pas.
