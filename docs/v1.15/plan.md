# Disvoice V1.15 — Plan de la livraison

Partie V1.15 de [PLAN.md](../PLAN.md), sortie du plan le 31/12/2026, textes d'origine : tout est codé et recetté, la publication attend l'accord de Bastien. Tâches T252 à T264 : [history.md](history.md). Architecture : inchangée, dans [PLAN.md](../PLAN.md#architecture).

## `0.15.0-beta.1` — écran d'administration et gestes communs

Livraison `0.15.0-beta.1`. Exigences F568 à F591 et celles qu'elles modifient ; choix techniques et X167 à X172, acceptés : [decisions.md](decisions.md). F569 (second clic), F586 (Invisible) et F591 (voix) sont exigées avec leurs tests.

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

**Niveaux** ([définitions](../WORKFLOW.md#boucle-de-travail)) :

| Niveau | Tâches | Raison |
| --- | --- | --- |
| Sensible | T252 | vocal : une erreur coupe ou mélange les voix |
| Sensible | T255 | base, et présence d'un Invisible |
| Sensible | T257 | protocole, droits, présence d'un Invisible |
| Normale | T253, T256, T258 à T262, T264 | mécanismes nouveaux côté client ; recette |
| Simple | T254, T263 | besoin décrit, mécanismes existants |

**Fichiers proches de 400 lignes** : `model/mod.rs`, `view/mod.rs`, `model/servers.rs`, `widgets.rs`, `intent.rs`, `controls.rs`, `model/admin.rs`, `metrics.rs`. Le nouveau code va dans de nouveaux modules.

### Tâches

Toutes faites : T252 à T264 ([history.md](history.md)). Les essais Tnnn.k sont [à la main](manual-tests.md) et ne bloquent rien.

### Refus à la relecture

Ceux de [WORKFLOW.md](../WORKFLOW.md#refus-à-la-relecture), avec `v1.15/spec.md` et `v1.15/server-header.md` comme périmètre. S'ajoutent :

- Un crayon ou une corbeille refaits à la main, hors des deux composants ; un élément désigné par son rang.
- Une suppression qui part au premier clic, ou qui reste armée après son départ de l'écran.
- Quoi que ce soit qui distingue un Invisible d'un hors ligne : message, ordre, date, journal, refus.
- Un droit de membre vérifié ailleurs que dans `rights`.
- La limite de l'offre vocale agrandie ; une ligne réutilisée sans repos quand une autre est possible.
- Un `deferred` dans le panneau de réglages.
- Hors périmètre : rôles, réglages par catégorie, invitations, places, journal des admins ; sélection multiple ; annuler une suppression.
