# Disvoice — Plan

Le travail en cours, et rien d'autre : 200 lignes au plus ([règles](WORKFLOW.md#ranger-les-documents)).

| Pour savoir | Lire |
| --- | --- |
| Ce qui arrive, version par version | [ROADMAP.md](ROADMAP.md) |
| Ce que fera la version en cours | [v1.15/spec.md](v1.15/spec.md) et [server-header.md](v1.15/server-header.md) |
| Ses exigences, ses choix techniques | [requirements.md](v1.15/requirements.md), [decisions.md](v1.15/decisions.md) |
| Comment on travaille | [WORKFLOW.md](WORKFLOW.md) |
| Ce qui reste à essayer à la main | [MANUAL-TESTS.md](MANUAL-TESTS.md) |
| Ce qui est fini | [HISTORY.md](HISTORY.md), et `plan.md` du dossier de chaque version |

## Reprise — état au 30/12/2026

- **Publiée** : `0.14.0-beta.3`, le 29/12/2026 ([plan](v1.14/plan.md#0140-beta3--refus-de-youtube-et-retours-dessais), [recette](v1.14/acceptance.md#recette-des-retours-dessais-0140-beta3)). Dernier passage complet : 6 627 tests réussis, 0 échec, 5 ignorés, CI verte.
- **En cours** : V1.15, préparée le 30/12/2026, rien n'est codé. Prochaine étape : 144.
- **À côté** : essais à la main de la `0.14.0-beta.3` par Bastien ([liste](v1.14/manual-tests.md#nouveautés-de-la-0140-beta3)). L'issue [#29](https://github.com/smbpunt/disvoice/issues/29) reste ouverte jusque-là. Ils ne bloquent pas la V1.15.

## En attente

**Défauts connus**

- Après environ 60 arrivées dans un canal vocal, moins s'il est peuplé, ceux qui y sont restés n'entendent plus les nouveaux venus. Cause prouvée le 30/12/2026 ([analyse](v1.15/decisions.md#voix-perdue--cause-prouvée)) ; corrigé par T252.
- La liste d'`unsafe` permis dans `CLAUDE.md` ne cite ni la veille (T187) ni la barre de titre des fenêtres (T191).

**Reste à Bastien** : les essais à la main et les choix à valider ([MANUAL-TESTS.md](MANUAL-TESTS.md)). Liste plus ancienne, non retriée : [V1.10](v1.10/history.md#état-gardé-dans-le-plan-jusquau-29122026).

## V1.15 — écran d'administration et gestes communs

Livraison `0.15.0-beta.1`. Exigences F568 à F591 et celles qu'elles modifient ; choix techniques et X167 à X172, acceptés : [decisions.md](v1.15/decisions.md). F569 (second clic), F586 (Invisible) et F591 (voix) sont exigées avec leurs tests.

**Règles** : la spec l'emporte sur les maquettes, qui montrent surtout la 1.17. Un cas fonctionnel non prévu se tranche au plus logique, se note dans `decisions.md` et se signale à la fin ; un problème technique critique arrête la tâche et se demande.

**Arrêts prévus**, qui demandent Bastien :

- T253, si « un clic ailleurs enregistre » ne tient pas malgré son repli ; T252, T254 et T255 continuent ;
- T264, avant de poser le tag.

### Étapes

| Étape | Agent 1 | Agent 2 |
| --- | --- | --- |
| 144 | T252 — serveur : voix perdue | T254 — client : en-tête et maison |
| 145 | T253 — client : crayon et corbeille | T255 — serveur : dernière connexion |
| 146 | T256 — client : page d'administration | T257 — protocole 16 et membres au serveur |
| 147 | T258 — client : gestes hors administration | T259 — client : onglet « Canaux » |
| 148 | T260 — client : ranger les canaux | T261 — client : onglet « GIF » |
| 149 | T262 — client : onglet « Membres » | T263 — client : autres onglets |
| 150 | T264 — recette et version `0.15.0-beta.1` | — |

Croisements :

- Étape 145 : T253 est tout client ; T255, tout serveur.
- Étape 146 : T257 n'ajoute au client que les cas des `match` (rien n'y lit encore les nouveaux messages) ; `model/events.rs` est à T256 pour le reste.
- Étape 147 : T259 a l'administration et la rétention : `admin*` dans `views`, `view`, `model`, `panels` et `intent`, `storage*` dans `view`, `model`, `panels` et `intent`. T258 a le reste, fiche comprise.
- Étapes 148 et 149 : chaque tâche a les modules de son onglet, découpés par T256. T260 a `admin_lists` et `admin/moves.rs` ; T261, `admin_gifs` et `model/gifs` ; T262, « Membres » ; T263, « Serveur », « Stockage », « Aperçus de liens » et « Thème ». Dans `focus.rs` et la racine de `panels/admin`, chacune n'ajoute que ses lignes.
- Les catalogues i18n et `icons.rs` sont partagés : chaque tâche y ajoute les siens, sans rien ranger.

**Niveaux** ([définitions](WORKFLOW.md#boucle-de-travail)) :

| Niveau | Tâches | Raison |
| --- | --- | --- |
| Sensible | T252 | vocal : une erreur coupe ou mélange les voix |
| Sensible | T255 | base, et présence d'un Invisible |
| Sensible | T257 | protocole, droits, présence d'un Invisible |
| Normale | T253, T256, T258 à T262, T264 | mécanismes nouveaux côté client ; recette |
| Simple | T254, T263 | besoin décrit, mécanismes existants |

**Fichiers proches de 400 lignes** : `model/mod.rs`, `view/mod.rs`, `model/servers.rs`, `widgets.rs`, `intent.rs`, `controls.rs`, `model/admin.rs`, `metrics.rs`. Le nouveau code va dans de nouveaux modules.

### Tâches

Les essais Tnnn.k sont [à la main](v1.15/manual-tests.md) et ne bloquent rien.

- [ ] **T252** — **Serveur : voix perdue** (F591).
  - Réutiliser les lignes libérées, repos d'une seconde, plafond de 50, avertissement au journal, retour au repos si l'offre est abandonnée ([choix](v1.15/decisions.md#vocal)). Fichiers : `server/voice/tracks.rs`, `sdp.rs`, `peer.rs` ; l'heure passe par `relay/seats.rs`, `relay/sessions.rs` et `relay/music.rs` ; commentaires de `constants.rs` et `loadtest/music/passers.rs`. Préciser dans `PROTOCOL.md` qu'un `mid` est réutilisé.
  - Le test qui montre la panne s'écrit d'abord, et échoue à la 61e arrivée.
  - Tests : 100 arrivées sans réseau ; canal plein dont tout le monde change, réponses en retard ; offre abandonnée avec une ligne rouverte, puis nouvel essai ; paquet en retard jamais sous un autre nom ; 50 lignes et de grands identifiants sous `MAX_SDP_CHARS` ; 70 arrivées sur un vrai serveur, le dernier entendu. Ceux de `tracks.rs` sont adaptés, pas supprimés. Mesurer une fois 1 000 arrivées.
- [ ] **T253** — **Client : crayon et corbeille** (F568 à F572).
  - Logique dans `client-core/app` (`arming.rs`, `inline_edit.rs`), deux composants dans `client/views/widgets`, icône de la coche.
  - Premiers usages, un par forme : nom d'un groupe et d'un dossier (crayon), lien de mon profil (corbeille), « Supprimer le dossier » (menu).
  - **D'abord**, dans un test gpui, sans rien d'autre :

    | À prouver | Repli |
    | --- | --- |
    | Un clic dans le vide enregistre ; un clic sur une commande enregistre, puis l'exécute | écoute posée sur toute la fenêtre |
    | Entrée tenue ou répétée ne confirme rien | second appui refusé tant que la touche n'est pas relâchée |
    | Le menu reste ouvert après le premier clic | — |

  - Tests : ceux de F568 à F570, avec une horloge fausse.
- [ ] **T254** — **Client : en-tête et maison** (F165, F589, F590). `top_bar`, `channels`, `chat`, `call`, `main_area`, `notifications`, `metrics` ; icône `house`. La maison est posée à part, pour ne pas décentrer la recherche. Tests : place à 860 pixels et hors ligne, hauteurs égales.
- [ ] **T255** — **Serveur : dernière connexion** (F586). Migration `0028`, date écrite au départ et au passage en Invisible, à l'entrée au registre et à la sortie d'Invisible ([choix](v1.15/decisions.md#serveur-et-base)). Tests : migration (membre existant sans date, nouveau membre avec) ; connexion Invisible, passage dans les deux sens, vocal en Invisible, serveur plein, session remplacée ; départ, expulsion, arrêt du serveur ; départ d'un Invisible sans trace.
- [ ] **T256** — **Client : page d'administration** (F68, F575, F577 à F579, F587).
  - Page, onglets, bandeau, bloc vocal, Échap, Tab, fermeture et reconnexion. Les onglets gardent leur contenu actuel ; la colonne de droite vient avec T259.
  - Fiche par-dessus la page, avec ses gestes actuels.
  - D'abord, découper par onglet `admin.rs` dans `view`, `model`, `panels` et `intent`, sans rien changer à ce qu'ils font, pour les étapes suivantes.
  - Tests : F578 pour ce qui existe déjà ; droit perdu ; expulsé ; message non lu derrière la page ; Tab ne sort pas de la page.
- [ ] **T257** — **Protocole 16 et membres au serveur** (F584, F586).
  - Types, deux demandes, `members_changed` ([choix](v1.15/decisions.md#protocole-16)) ; `server/members/` ; règle de recherche dans `crates/text` ; tous les `match` ; `PROTOCOL.md`, dont la ligne sur `set_role` hors ligne, devenue fausse.
  - Tests : pages quand la liste bouge ; droits (`tests/roles.rs`) ; banni jamais venu, bannissement expiré ; messages privés coupés ; page au pire cas sous 48 Kio ; `members_changed` pour chaque origine et après chaque date de départ, aux admins seuls ; **Invisible et hors ligne impossibles à distinguer**. Mesurer une page sur 1 000 identités.
- [ ] **T258** — **Client : gestes hors administration** (F283, F310, F570, F571, F574, F587). La fiche : crayon, corbeilles, « Expulser ? », clic dehors, ma propre fiche. Message et aperçu dans leur menu, « Retirer du groupe », ma photo et celle du serveur, thème importé, « Vider la file », « Tout arrêter », croix à la place des textes. Tests : pour chacun, un seul clic n'envoie rien, le second envoie une fois.
- [ ] **T259** — **Client : onglet « Canaux »** (F258, F576, F578, F580, F582, F583). Liste par catégorie, gestes, création sur une ligne, panneau de réglages, colonnes et seuil de 1 140, durées sans « Appliquer ». Les flèches ↑ ↓ et le menu « Catégorie » restent jusqu'à T260. Tests : largeurs de F576 ; Échap avec les réglages ouverts ; ordre égal à celui de la barre de gauche ; durée allongée, raccourcie ; canal supprimé pendant ses réglages.
- [ ] **T260** — **Client : ranger les canaux** (F581). Glisser, défilement au bord, flèches sur la poignée ; les anciens moyens disparaissent. Tests : ceux de F581, avec la position envoyée au serveur.
- [ ] **T261** — **Client : onglet « GIF »** (F251, F571, F588). Grille, recherche, gestes, place gardée, croix des résultats d'import. Tests : ceux de F588, recherche d'une lettre, « Voir plus » pendant une recherche.
- [ ] **T262** — **Client : onglet « Membres »** (F584 à F586). Trois groupes, recherche, rôle, bannissement sous la ligne, levée, mise à jour, dates en français et en anglais. Tests : arrivée et départ pendant « Voir plus », puis pendant une relecture ; nombre juste quand quelqu'un d'une page non chargée arrive ; plus de 50 bannis ; ma ligne ; fin d'un bannissement ; refus du dernier admin.
- [ ] **T263** — **Client : autres onglets** (F573, F574). Nom du serveur au crayon ; domaine et thème du serveur à la corbeille ; « Rendre public ? » ; rien d'étiré en plein écran. Tests : comme T258.
- [ ] **T264** — **Recette et version `0.15.0-beta.1`**. Recette de F568 à F591 dans `v1.15/acceptance.md`, index, essais triés, tests complets, mesures de [requirements.md](v1.15/requirements.md#exigences-non-fonctionnelles). Le tag attend l'accord de Bastien.

### Refus à la relecture

Ceux de [WORKFLOW.md](WORKFLOW.md#refus-à-la-relecture), avec `v1.15/spec.md` et `v1.15/server-header.md` comme périmètre. S'ajoutent :

- Un crayon ou une corbeille refaits à la main, hors des deux composants ; un élément désigné par son rang.
- Une suppression qui part au premier clic, ou qui reste armée après son départ de l'écran.
- Quoi que ce soit qui distingue un Invisible d'un hors ligne : message, ordre, date, journal, refus.
- Un droit de membre vérifié ailleurs que dans `rights`.
- La limite de l'offre vocale agrandie ; une ligne réutilisée sans repos quand une autre est possible.
- Un `deferred` dans le panneau de réglages.
- Hors périmètre : rôles, réglages par catégorie, invitations, places, journal des admins ; sélection multiple ; annuler une suppression.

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

Choix fonctionnels arrêtés avec Bastien, dans cet ordre : [V1.12](v1.12/spec.md) (partage d'écran, mosaïque, webcam ; faite, T164 à T187), [V1.13](v1.13/spec.md) (thèmes ; faite, T188 à T201), [V1.14](v1.14/spec.md) (musique et vidéos YouTube ; faite, T202 à T251), [V1.15](v1.15/spec.md) (écran d'administration ; T252 à T264), [V1.16](v1.16/spec.md) (rôles et droits), [V1.17](v1.17/spec.md) (invitations et suivi). La V1.11 n'existe pas.
