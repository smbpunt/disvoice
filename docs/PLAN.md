# Disvoice — Plan

Le travail en cours, et rien d'autre : 200 lignes au plus ([règles](WORKFLOW.md#ranger-les-documents)).

| Pour savoir | Lire |
| --- | --- |
| Ce qui arrive, version par version | [ROADMAP.md](ROADMAP.md) |
| Ce que fera la version en cours | [v1.16/spec.md](v1.16/spec.md) |
| Ses exigences, ses choix techniques | [requirements.md](v1.16/requirements.md), [decisions.md](v1.16/decisions.md) |
| Comment on travaille | [WORKFLOW.md](WORKFLOW.md) |
| Ce qui reste à essayer à la main | [MANUAL-TESTS.md](MANUAL-TESTS.md) |
| Ce qui est fini | [HISTORY.md](HISTORY.md), et `plan.md` du dossier de chaque version |

## Reprise — état au 31/12/2026

- **Publiée** : `0.14.0-beta.3`, le 29/12/2026 ([plan](v1.14/plan.md#0140-beta3--refus-de-youtube-et-retours-dessais), [recette](v1.14/acceptance.md#recette-des-retours-dessais-0140-beta3)).
- **V1.15 codée et recettée**, version `0.15.0-beta.1`, pas publiée ([recette](v1.15/acceptance.md), [plan](v1.15/plan.md)). Dernier passage complet : 6 935 tests réussis, 0 échec. Ce qu'elle attend est [plus bas](#en-attente).
- **V1.16 préparée**, rien n'est codé. Prochaine étape : 151. Avant de commencer : la V1.15 taguée, car la V1.16 change le protocole et la base sur `main`, et les cas X193 à X218 relus par Bastien ([liste](v1.16/decisions.md#cas-non-prévus-tranchés-en-préparant-à-valider-par-bastien)).
- **CI macOS** : elle manque parfois de machine chez GitHub (« not acquired by Runner ») ; la relancer suffit.

## En attente

**V1.15, attend Bastien**

- son accord pour le tag `v0.15.0-beta.1` (sur le commit de T264, CI verte) ;
- les choix X173 à X192 à valider ([decisions.md](v1.15/decisions.md#choix-pris-pendant-le-développement)) ;
- les 55 essais à la main ([liste](v1.15/manual-tests.md)). Rien de la version n'a encore été vu à l'écran ; un retour d'essai passe avant la V1.16.

**V1.14** : essais à la main de la `0.14.0-beta.3` par Bastien ([liste](v1.14/manual-tests.md#nouveautés-de-la-0140-beta3)). L'issue [#29](https://github.com/smbpunt/disvoice/issues/29) reste ouverte jusque-là. Ils ne bloquent rien.

**Défauts connus**

- Dans la `0.14.0-beta.3`, voix perdue après environ 60 arrivées ([analyse](v1.15/decisions.md#voix-perdue--cause-prouvée)) ; corrigé par T252, à publier avec la `0.15.0-beta.1`.
- Test Windows instable : `the_system_says_by_itself_that_a_window_closed` (CI du 30/12/2026, « Could not capture the given window »), vert relancé.
- La liste d'`unsafe` permis dans `CLAUDE.md` ne cite ni la veille (T187) ni la barre de titre des fenêtres (T191).

**Reste à Bastien** : les essais à la main et les choix à valider ([MANUAL-TESTS.md](MANUAL-TESTS.md)). Liste plus ancienne, non retriée : [V1.10](v1.10/history.md#état-gardé-dans-le-plan-jusquau-29122026).

## V1.16 — rôles, droits et réglages par catégorie

Livraison `0.16.0-beta.1`. Exigences F592 à F618 et celles qu'elles modifient ; choix techniques et cas tranchés : [decisions.md](v1.16/decisions.md). F598, F602, F605, F607 et F608 sont exigées avec leurs tests.

**Règles** : la spec l'emporte sur les maquettes, où « Places », « Invitations » et « Journal » sont pour la 1.17. Aucune règle à part : les rôles et les droits décident. Un cas fonctionnel non prévu se tranche au plus logique, se note dans `decisions.md` et se signale à la fin ; un problème technique critique arrête la tâche et se demande.

**Arrêts prévus**, qui demandent Bastien :

- T265, si une seule publication ordonnée, depuis le fil de la base, ne tient pas ;
- T269, si l'état de connexion ne tient pas dans 64 Kio à 100 canaux et 50 connectés ;
- T281, avant de poser le tag.

### Étapes

| Étape | Agent 1 (serveur) | Agent 2 (client) |
| --- | --- | --- |
| 151 | T265 — un seul chemin pour les droits | T266 — les droits lus à un seul endroit |
| 152 | T267 — protocole 17, rôles et droits du serveur | T268 — composants de la page |
| 153 | T269 — « Qui peut ? » et réglages hérités | T270 — onglet « Rôles » |
| 154 | T271 — accord, durées de garde, « Voir comme » | T272 — onglet « Membres » et page d'un non-admin |
| 155 | T273 — lire depuis l'accès | T274 — demander d'abord, « Voir comme » |
| 156 | T275 — écrire, réagir, parler et effet immédiat | T276 — panneau des réglages |
| 157 | T277 — visiteur et messages privés | T278 — couleur des pseudos |
| 158 | T279 — rôles dans le fichier, MCP, bot, ligne de commande | T280 — l'application selon mes droits |
| 159 | T281 — recette et version `0.16.0-beta.1` | — |

Croisements :

- Étape 151 : ni T265 ni T266 ne changent ce que fait l'application.
- Quand une tâche serveur change le protocole (T267, T269, T271, T275, T277), elle adapte le client au plus court : `state/rights.rs` et les `match`. Elle ne touche pas aux fichiers de l'agent 2.
- T267 garde un menu Membre ou Admin qui marche dans « Membres », jusqu'à T272. T269 retire du panneau les menus d'accès, sans rien à la place jusqu'à T276 ; les autres réglages y restent. Entre T271 et T274, la confirmation de garde actuelle envoie l'accord ; les autres demandes d'accord s'affichent comme un refus.
- T270 a les nouveaux modules `roles` ; T272, `admin/members`, `admin_nav` et `admin/page` ; T276, `admin/channels`, `admin_settings` et `storage`. Dans `panels/admin` et `views/admin`, chacune n'ajoute que ses lignes.
- Les catalogues i18n et `icons.rs` sont partagés : chaque tâche y ajoute les siens, sans rien ranger.

**Niveaux** ([définitions](WORKFLOW.md#boucle-de-travail)) :

| Niveau | Tâches | Raison |
| --- | --- | --- |
| Sensible | T265, T267, T269, T271 | droits, base, protocole ; des messages effacés |
| Sensible | T273 | un message lu par qui ne le doit pas |
| Sensible | T275 | voix relayée ou coupée à tort |
| Sensible | T277 | vie privée, présence d'un Invisible |
| Sensible | T279 | un fichier peut ouvrir un canal ou supprimer un rôle |
| Normale | T266, T268, T270, T272, T274, T276, T278, T280, T281 | mécanismes nouveaux côté client, où le serveur décide des droits ; recette |

**Fichiers proches de 400 lignes** : dans `client-core`, `state/mod.rs`, `view/mod.rs`, `model/mod.rs`, `member_picker.rs`, `intent.rs`, `composer.rs` ; dans `client`, `widgets.rs`, `controls.rs`, `root.rs`, `main.rs`, `metrics.rs`. Le nouveau code va dans de nouveaux modules.

### Tâches

Chaque tâche écrit ses essais Tnnn.k dans `v1.16/manual-tests.md` ; ils ne bloquent rien.

- [ ] **T265** — **Serveur : un seul chemin pour les droits** ([choix](v1.16/decisions.md#un-seul-chemin-quand-les-droits-changent)), à droits égaux.
  - `Caller.role` disparaît ; tout droit se lit dans une table numérotée, envoyée du fil de la base au registre, au vocal et à la lecture. Rôle, canaux et fichier passent par elle. Les étapes d'un changement de canaux tiennent dans une transaction.
  - Écrire se juge avec l'écriture ; entrer et partager, dans la tâche vocale. Identité inconnue : aucun droit.
  - Tests : admin rétrogradé pendant qu'il supprime, bannit, applique une configuration ; droit perdu pendant un envoi, une entrée, un partage ; canal supprimé en même temps ; rôle et canal changés ensemble ; première connexion.
- [ ] **T266** — **Client : les droits lus à un seul endroit**, à comportement égal. `state/rights.rs` (`may`, `may_in`, `may_on`) remplace les lectures de `Role` et des politiques dans `state`, `playback`, `model` et `view`. « Réagir » et « Répondre » ne dépendent plus du même état de la saisie. Tests : table des droits d'aujourd'hui ; un test qui refuse une lecture de rôle ailleurs.
- [ ] **T267** — **Protocole 17, rôles et droits du serveur** (F592 à F598, F600).
  - Migration `0029` pour les rôles ; droits du serveur, masques, décision et raison ; `act_on` ; demandes sur les rôles ; rôles et rang dans les membres, les fiches et les messages ; filtre « visiteurs » ; changement du rôle affiché, annoncé de même pour un absent ; suppression d'un rôle, son accord venant avec T271 ; `PROTOCOL.md`.
  - Les actions du § 3 de la spec changent de main ; les canaux gardent leurs anciens réglages. « Voir les membres » n'a pas encore d'effet (T277).
  - Tests : ceux de F592 à F594 et F598 ; droits venus d'un parent, de deux rôles, de « Tout le monde » ; dernier admin ; nouveau venu ; membre absent et Invisible, mêmes messages.
  - Tests existants : le serveur de test ouvre à « Tout le monde » ce que faisait un membre ; une aide donne un rôle.
- [ ] **T268** — **Client : composants de la page.** Cadre du panneau de droite sorti des canaux ; glisser commun à la file, aux canaux et aux rôles ; liste à cocher avec lignes grisées et raison ; pastille avec croix ; fenêtre de confirmation dans la page ; choix parmi neuf couleurs. Sans nouvel écran. Tests : clavier, Échap et 860 pixels pour chacun ; les gestes de T260 inchangés.
- [ ] **T269** — **Serveur : « Qui peut ? » et réglages hérités** (F597, F599, F604, F606, F611, F613).
  - Migration `0030`, **sans reconstruire `channels`** ; dix listes, autres réglages, valeur et origine ; `fetch_settings`, `set_setting`, `reset_*` ; `can` par canal ; banque de GIF (F249, F250).
  - Voir, fichiers, `@tous`, partage, webcam, lancer et contrôler suivent leur liste. Écrire, réagir et parler sont gardés et affichés, mais appliqués par T275.
  - Le fichier passe en version 3 pour `[defaults]`, les catégories et les canaux ; celui de la `0.15` est mis de côté et réécrit ([piège](v1.16/decisions.md#configuration-version-3)) ; « accueil » ouvert dans le fichier fourni ; le bot vérifie que son canal est « Admin seulement ». Les blocs `[[roles]]` viennent avec T279.
  - Tests : ceux de ces exigences ; migration avec des messages, aucun perdu, puis vocal créé ; démarrage avec le fichier de la `0.15` ; **non-admin dont le déplacement ouvrirait un canal, refusé** ; tailles et temps de [requirements.md](v1.16/requirements.md#exigences-non-fonctionnelles).
- [ ] **T270** — **Client : onglet « Rôles »** (F592, F593, F595, F615). Création, liste, ordre, crayon, corbeille, réglages à droite, porteurs. La fenêtre de F596 vient avec T274. Tests : droits du parent grisés ; parents proposés sans cycle ; rôle disparu pendant ses réglages ; rôles d'office.
- [ ] **T271** — **Serveur : accord, durées de garde, « Voir comme »** (F596, F609, F610, F614).
  - `confirmation_required` pour chaque cas, calculé dans la transaction ; garde additionnée canal par canal ; nettoyage lancé après tout changement qui raccourcit, déplacement compris ; `explain_access`.
  - Tests : chaque cas de F609 et F614 ; accord périmé, deux admins en même temps ; accord d'un non-admin, sans aucun rôle dans la réponse ; canal à durée propre exclu ; raisons de « Voir comme », comparées à de vraies demandes pour les actions déjà appliquées.
- [ ] **T272** — **Client : onglet « Membres » et page d'un non-admin** (F594, F601, F616). Pastilles, croix, « + », filtre et nombre, fiche en lecture (F310) ; onglets selon les droits, repli quand un droit se perd. Tests : chaque droit seul ; filtre avec recherche et « Voir plus » ; ligne sur laquelle je ne peux rien ; droit perdu pendant une saisie.
- [ ] **T273** — **Serveur : lire depuis l'accès** (F54 à F56, F608). Migration `0031`, `channel_access`, `reconcile_access` à chaque changement et à la première connexion ; un plancher par canal dans les pages, la recherche, les épinglés, les citations, les fichiers, les aperçus, les mentions et les non-lus ; `history_floor` disparaît. Tests : ceux de F608 pour chaque cause ; invité du vocal ; membre absent, banni, jamais venu ; mesure à 1 000 identités et 100 canaux.
- [ ] **T274** — **Client : demander d'abord et « Voir comme »** (F596, F609, F610, F614). La fenêtre pour chaque cas, mise à jour si l'état a changé ; l'œil sur les rôles, les membres et les canaux, la page et ses raisons. Tests : chaque cas de F609 ; annuler remet la ligne à sa place ; Échap ; chaque raison en français et en anglais.
- [ ] **T275** — **Serveur : écrire, réagir, parler et effet immédiat** (F110, F429, F543, F600, F605, F607).
  - Les cinq chemins d'écriture (envoi, modification, fichier, lancement depuis le chat, message de lecture) ; « Parler » par le booléen de la session, distinct de la coupure ; droits d'un invité ; modérer selon les canaux vus ; envois coupés ; éléments de la file retirés.
  - Tests : chaque droit × chaque cause de perte ; aucune trame relayée sans « Parler », puis de nouveau après l'avoir reçu ; déplacé sans « Parler », entendu pendant le passage, plus après (D80) ; perte pendant qu'on écrit, partage et lance ; « Voir comme » comparé à de vraies demandes pour les dix actions (F610).
- [ ] **T276** — **Client : panneau des réglages** (F611 à F614). Serveur, catégorie, canal ; deux volets ; valeur suivie ou propre, flèche, « Tout reprendre », « Sauf… », point sur l'engrenage ; liste de rôles, « Membre +2 ». Tests : chaque réglage à chaque niveau ; un autre admin change la valeur ; largeurs de F576.
- [ ] **T277** — **Serveur : visiteur et messages privés** (F602, F603, F112, F316).
  - `presence(lecteur, cible)` pour l'état de connexion, arrivées, départs, statuts, pseudos, photos, rôles, coupures ; nom et photo des présents d'un vocal ; fiche, recherche, nombre, mentions, et noms cités dans un canal (X218) ; droit testé en tête de `admit`.
  - Tests : ceux de F602, où **tout ce que reçoit un visiteur est relu** pendant un scénario complet ; groupes compris ; Invisible et absent impossibles à distinguer.
- [ ] **T278** — **Client : couleur des pseudos** (F617). Teinte par thème dans `crates/theme` ; chat et liste des membres ; messages déjà chargés mis à jour. Tests : contraste sur les cinq thèmes, un thème importé et une image de fond ; rôle recoloré, déplacé, supprimé ; auteur absent.
- [ ] **T279** — **Serveur : rôles dans le fichier, MCP, bot et ligne de commande** (F597, F618). Blocs `[[roles]]`, refus avec la ligne, lignes `expose` du plan, commandes de `disvoice-cli` ; fichier fourni et ses commentaires ; serveur neuf. Tests : ceux de F618 ; serveur neuf vu par un nouveau venu ; suppression d'un rôle sans `allow_deletions`.
- [ ] **T280** — **Client : l'application selon mes droits** (F321, F375, F378, F602, F603, F605, F607). Saisie remplacée par sa raison, micro grisé, « écoute seulement », réagir sans écrire, conversation en lecture seule, liste des admins et modérateurs, canal fermé pendant qu'on le lit, aucun canal. Tests : chaque droit retiré à chaud, brouillon gardé ; visiteur en vocal ; un droit rendu.
- [ ] **T281** — **Recette et version `0.16.0-beta.1`.** Recette de F592 à F618 et des exigences modifiées dans `v1.16/acceptance.md`, tests complets, mesures, spec comparée au code, essais triés, index (`SPEC.md`, `DECISIONS.md`, `HISTORY.md`, `ROADMAP.md`), `PRIVACY.md`, `MCP.md`, `BOT.md`. Dans les notes de version : refermer les canaux réservés avant de donner Membre (X193). Le tag attend l'accord de Bastien.

### Refus à la relecture

Ceux de [WORKFLOW.md](WORKFLOW.md#refus-à-la-relecture) et du [plan de la V1.15](v1.15/plan.md#refus-à-la-relecture), avec `v1.16/spec.md` comme périmètre : leurs « hors périmètre » sur les rôles, les droits et les réglages par catégorie ne valent plus. S'ajoutent :

- Un droit décidé hors de `rights`, ou recalculé par le client ; une raison calculée à part de la décision.
- Une exception pour un rôle, Visiteur et Membre compris ; un droit gardé par défaut pour un inconnu.
- Un geste contre quelqu'un qui ne passe pas par `act_on` ; un refus qui dit si la cible existe, est absente ou Invisible.
- Un membre envoyé à un visiteur puis masqué par le client.
- Une table des droits publiée hors du fil de la base ; un droit jugé avant l'écriture plutôt qu'avec elle.
- Un canal ouvert à plus de monde, ou une garde raccourcie, sans l'accord vérifié par le serveur, sauf par le fichier (X212).
- Un `DROP TABLE channels` ; une liste vide prise pour « suit la catégorie » ; les listes de rôles envoyées à un non-admin.
- « Hérite de » à l'écran.
- Hors périmètre : invitations, places, journal ; interdire une action ; droit donné à une seule personne ; rôle temporaire ; mention d'un rôle ; mot de passe par canal.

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

Choix fonctionnels arrêtés avec Bastien, dans cet ordre : [V1.12](v1.12/spec.md) (partage d'écran, mosaïque, webcam ; faite, T164 à T187), [V1.13](v1.13/spec.md) (thèmes ; faite, T188 à T201), [V1.14](v1.14/spec.md) (musique et vidéos YouTube ; faite, T202 à T251), [V1.15](v1.15/spec.md) (écran d'administration ; codée, T252 à T264), [V1.16](v1.16/spec.md) (rôles et droits ; T265 à T281), [V1.17](v1.17/spec.md) (invitations et suivi). La V1.11 n'existe pas.
