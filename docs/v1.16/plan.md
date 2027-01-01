# Disvoice V1.16 — Plan de la livraison

Partie V1.16 de [PLAN.md](../PLAN.md), sortie du plan le 01/01/2027, textes d'origine : tout est codé, recetté et publié. Tâches T265 à T281 : [history.md](history.md). Architecture : inchangée, dans [PLAN.md](../PLAN.md#architecture).

## `0.16.0-beta.1` — rôles, droits et réglages par catégorie

Livraison `0.16.0-beta.1`. Exigences F592 à F618 et celles qu'elles modifient ; choix techniques et cas tranchés : [decisions.md](decisions.md). F594, F598, F602, F605, F607 et F608 sont exigées avec leurs tests.

**Règles** : la spec l'emporte sur les maquettes, où « Places », « Invitations » et « Journal » sont pour la 1.18. Aucune règle à part : les rôles et les droits décident. Un cas fonctionnel non prévu se tranche au plus logique, se note dans `decisions.md` et se signale à la fin ; un problème technique critique arrête la tâche et se demande.

**Arrêts prévus**, qui demandent Bastien :

- T265, si une seule publication ordonnée, depuis le fil de la base, ne tient pas ;
- T269, si l'état de connexion ne tient pas dans 128 Kio à 100 canaux et 50 connectés (D83) ;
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

**Niveaux** ([définitions](../WORKFLOW.md#boucle-de-travail)) :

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

Toutes faites : T265 à T281 ([history.md](history.md)). Chaque tâche écrit ses essais Tnnn.k dans `v1.16/manual-tests.md` ; ils ne bloquent rien.

### Refus à la relecture

Ceux de [WORKFLOW.md](../WORKFLOW.md#refus-à-la-relecture) et du [plan de la V1.15](../v1.15/plan.md#refus-à-la-relecture), avec `v1.16/spec.md` comme périmètre : leurs « hors périmètre » sur les rôles, les droits et les réglages par catégorie ne valent plus. S'ajoutent :

- Un droit décidé hors de `rights`, ou recalculé par le client ; une raison calculée à part de la décision.
- Une exception pour un rôle, Visiteur et Membre compris ; un droit gardé par défaut pour un inconnu.
- Un geste contre quelqu'un qui ne passe pas par `act_on` ; un refus qui dit si la cible existe, est absente ou Invisible.
- Un membre envoyé à un visiteur puis masqué par le client.
- Une table des droits publiée hors du fil de la base ; un droit jugé avant l'écriture plutôt qu'avec elle.
- Un canal ouvert à plus de monde, ou une garde raccourcie, sans l'accord vérifié par le serveur, sauf par le fichier (X212).
- Un `DROP TABLE channels` ; une liste vide prise pour « suit la catégorie » ; les listes de rôles envoyées à un non-admin.
- « Hérite de » à l'écran.
- Hors périmètre : invitations, places, journal ; interdire une action ; droit donné à une seule personne ; rôle temporaire ; mention d'un rôle ; mot de passe par canal.
