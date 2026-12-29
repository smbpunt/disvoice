# Disvoice V1.4 — Exigences numérotées

Sorties de `docs/SPEC.md` le 20/12/2026. Une exigence modifiée par une version suivante l'est dans le fichier de cette version (« Exigences modifiées »).

## Spécifications fonctionnelles V1.4

La V1.4 s'ajoute à la V1.3 et porte sur l'identité visuelle, la navigation et la traduction. Les choix fonctionnels viennent de `docs/v1.4/spec.md` (le § cité entre parenthèses) et de la maquette de `docs/design/v1.4/` ; le découpage en tâches est dans [v1.4/plan.md](../v1.4/plan.md). Le serveur, le protocole, l'audio et la vidéo ne changent pas. Les textes entre guillemets sont les textes français, à reprendre mot pour mot ; leur traduction anglaise est dans les catalogues (F187). Les choix faits là où `docs/v1.4/spec.md` ne dit rien sont notés « à valider par Bastien » dans [v1.4/decisions.md](../v1.4/decisions.md), section « V1.4 — choix du cadrage ».

### Exigences modifiées

- **F05 (modifiée)** — La barre latérale des serveurs disparaît : les serveurs ajoutés sont dans l'onglet « Vos serveurs » (F173).
- **F61 (étendue)** — Un onglet « Apparence » s'ajoute aux réglages, entre « Raccourcis » et « Identité » (F161, F186).
- **F120, F123, F154 (modifiées)** — Le partage regardé s'affiche dans la vue d'appel et plus dans un panneau à droite (F185). « Ramener » le remet dans la vue d'appel.
- **F150 (modifiée)** — L'accueil s'ouvre par l'onglet « Accueil » (F164) et plus par une icône de la barre des serveurs.
- **F151 (modifiée)** — « À lire » devient la bande de chiffres de F168 ; « Tout est lu » devient l'accueil calme (F171). La ligne des serveurs injoignables reste.
- **F153 (modifiée)** — Les cartes prennent la forme de F169. Là où le tri s'appuyait sur l'ordre de la barre, il s'appuie sur l'ordre de `servers.json`.

### Identité visuelle (§ 1)

- **F156** — Toutes les couleurs, tailles de texte, graisses, rayons, espacements et ombres viennent d'un seul thème, en deux variantes (claire et sombre) relevées sur la maquette. Aucune de ces valeurs n'est écrite dans une vue. Le style s'applique à tout le client : accueil, serveurs, appel, chat, réglages, administration, fenêtres bloquantes, sélecteur et fenêtres du partage.
- **F157** — Le fond est un blanc cassé chaud (`#F6F5F2`) en clair, un noir bleuté (`#101115`) en sombre. Il porte deux taches de dégradé, corail en haut à droite et pervenche en bas à gauche, sous un grain léger (0,22). Il ne coûte rien quand la fenêtre est au repos. Le rendu retenu et ses replis sortent du prototype T43.
- **F158** — Les panneaux sont translucides, arrondis, bordés d'un trait fin, et flottent au-dessus du fond. Les grands titres sont en deux tons : la première phrase dans la couleur du texte, la seconde dans la couleur atténuée.
- **F159** — La police est Geist (graisses 400, 500 et 600), embarquée dans le client : rien n'est lu sur le disque ni téléchargé au lancement. Sa licence (OFL) est dans le dépôt, à côté des fichiers, avec une ligne dans le README.
- **F160** — L'accent est corail (`#E2552F`), fixe. Un serveur ou une personne sans image est montré par ses initiales (deux lettres) sur une teinte prise parmi cinq (corail, pervenche, vert, sable, violet), toujours la même pour un même nom. *Étendue en V1.7.* *Étendue en V1.8.*

### Thème (§ 2)

- **F161** — L'onglet « Apparence » propose « Thème » : « Système » (par défaut), « Clair » ou « Sombre ». Le choix s'applique tout de suite, à toutes les fenêtres du client, et il est gardé d'un lancement à l'autre.
- **F162** — Avec « Système », le client suit le thème du système, y compris quand il change pendant que le client est ouvert.

### Icône (§ 3)

- **F163** — Le logo de la maquette (trois barres de son et un point corail) est l'icône de l'application sous macOS (bundle) et sous Windows (exécutable et fenêtre), et le logo affiché dans le client, à côté de « disvoice ».

### Navigation (§ 4)

- **F164** — La barre des serveurs disparaît. Hors d'un serveur, une barre en haut montre le logo, deux onglets, « Accueil » et « Vos serveurs », et le bouton « Réglages ». Le client s'ouvre sur l'accueil. La recherche et les notifications de la maquette n'existent pas. *Étendue en V1.8.*
- **F165** — Ouvrir un serveur (carte, pastille, mention) ne montre que ce serveur, sans la barre du haut. « ← Accueil », en haut du panneau des salons, ramène à l'accueil. Un serveur hors ligne s'ouvre sur son état de connexion, comme aujourd'hui.
- **F166** — Tant qu'on est dans un vocal, la barre d'appel (F182) reste visible en bas de tous les écrans, réglages exclus. Hors de la vue d'appel, elle nomme le salon et le serveur, et un clic sur ce nom ramène à la vue d'appel.

### Accueil (§ 5)

- **F167** — L'accueil s'ouvre sur « Bon retour, {pseudo}. » suivi, en second ton, de « Voici ce qui vous attend. », et au-dessus « Depuis votre dernier passage · {jour}, {heure} ». Le jour est « aujourd'hui », « hier », le nom du jour dans les sept derniers jours, sinon la date. Le client garde la date de la dernière visite pour lui, dans son dossier, uniquement pour cette phrase ; au tout premier lancement la ligne n'apparaît pas. Le pseudo est celui du premier serveur de la liste ; sans serveur, le titre est « Bienvenue. ».
- **F168** — Une bande de chiffres, sur les serveurs connectés et en direct : « messages non lus », « mentions de votre nom », « mentions @tous », « serveurs actifs », « personnes en vocal ». Les mentions de votre nom sont en corail quand il y en a. *Étendue en V1.8.*
- **F169** — « Vos serveurs » : les cartes de F153 (5 au plus, même tri, même canal ouvert au clic). Une carte montre les initiales, le nom, « {n} en ligne », « {n} non lus », la pastille « @ {n} » des mentions (personnelles et `@tous` ensemble) et, si un vocal est en cours, le salon le plus peuplé avec « {salon} · {n} en vocal » et « Rejoindre », qui ouvre le serveur et rejoint ce salon. « Tout voir et ranger » ouvre l'onglet « Vos serveurs » ; « Ajouter un serveur » ouvre l'ajout. L'aperçu du dernier message et le nombre total de membres de la maquette n'existent pas. *Étendue en V1.7.* *Étendue en V1.8.*
- **F170** — « On parle de vous » : une entrée par salon qui a des mentions non lues, avec « {serveur} · #{salon} » et le nombre de mentions. Si le dernier message qui me mentionne a été reçu depuis le lancement, l'entrée montre aussi son auteur, son heure et son texte (deux lignes au plus). Tri : mentions personnelles, puis `@tous`, puis ordre de `servers.json`. Trois entrées, puis « Voir les {n} autres mentions », qui déplie le reste. Un clic ouvre le salon. Sans mention, la colonne n'apparaît pas. *Étendue en V1.8.*
- **F171** — Accueil calme : sans aucune mention non lue et avec 10 non-lus au plus sur l'ensemble des serveurs connectés, l'accueil devient « Tout est calme, {pseudo}. », suivi en second ton de « {n} salons parlent en ce moment. » (ou « Un salon parle en ce moment. », « Personne ne parle en ce moment. »), puis « {n} messages non lus, aucune mention. » ou « Tout est lu. ». « En direct » montre une grande carte par salon vocal occupé (les plus peuplés d'abord) : salon, serveur, quatre avatars au plus avec l'anneau corail sur qui parle, les noms (« Rom, Shadow, Kita et 2 autres »), « Rejoindre l'appel » (« Revenir à l'appel » si j'y suis) et « Ouvrir le serveur ». Les autres serveurs sont réduits à une pastille (initiales, nom, non-lus), sous « Ailleurs, tout est à jour », avec « Voir tous vos serveurs ». La durée du vocal de la maquette n'existe pas. *Étendue en V1.8.*
- **F172** — Sans serveur, l'accueil montre l'invitation à en ajouter un (F150), dans le nouveau style.

### Vos serveurs (§ 6)

- **F173** — L'onglet « Vos serveurs » montre tous les serveurs ajoutés, connectés ou non : en haut « Favoris » (s'il y en a), puis les dossiers, puis « Sans dossier ». Sous le titre : « {n} serveurs rangés dans {m} dossiers. Glissez une carte pour la déplacer. ». « Ajouter un serveur » ouvre l'ajout.
- **F174** — Une carte montre les initiales, le nom, « {n} non lus · @ {m} » (ou « À jour », ou l'état d'un serveur qui n'est pas connecté), la pastille « {n} en vocal » quand un vocal est en cours, et l'étoile. Un clic ouvre le serveur. *Étendue en V1.8.*
- **F175** — L'étoile ajoute un serveur aux favoris ou l'en retire (« Ajouter aux favoris », « Retirer des favoris »). Un favori apparaît dans « Favoris » et reste dans son dossier.
- **F176** — « Nouveau dossier » crée un dossier nommé « Nouveau dossier », ouvert en renommage. Un dossier a un nom (1 à 32 caractères, sur une ligne), une couleur parmi les cinq de F160, et se replie. Son menu propose « Renommer », « Couleur » et « Supprimer le dossier » ; supprimer remet ses serveurs dans « Sans dossier », sans confirmation. Un serveur est dans un dossier au plus.
- **F177** — « Trier » : « Activité » (par défaut : mentions personnelles, puis `@tous`, puis non-lus, puis nom ; serveurs non connectés en dernier), « Nom » ou « Ordre manuel ». Le tri s'applique dans chaque section. *Étendue en V1.8.*
- **F178** — Glisser une carte sur un dossier ou sur « Sans dossier » l'y range ; la glisser sur « Déposez un serveur ici pour créer un dossier » crée un dossier qui la contient. En « Ordre manuel », la déposer sur une autre carte la place juste avant.
- **F179** — Favoris, dossiers (nom, couleur, replié, contenu), tri et ordre manuel sont gardés par le client dans un fichier à côté de `servers.json`, lu avec tolérance. Rien n'est envoyé à un serveur. Un serveur retiré disparaît du rangement ; un serveur ajouté arrive dans « Sans dossier ».

### Dans un serveur, pendant un appel (§ 7)

- **F180** — À gauche, le panneau des salons : « ← Accueil », le serveur (initiales, nom, « {n} en ligne », menu de F65), les salons dans les catégories du serveur avec leurs non-lus et mentions, le nombre de participants de chaque salon vocal, et en bas mon pseudo, mon état et « Réglages ». Le salon vocal où je suis est mis en avant, avec ses participants en dessous (anneau corail sur qui parle, pictogrammes de F139 et F140). Hors appel, micro et casque restent réglables depuis ce panneau. *Étendue en V1.8.*
- **F181** — Au centre, quand le salon affiché est le vocal où je suis : son nom, le nombre de participants, et les avatars en grand. Un anneau corail entoure celui qui parle ; un pictogramme marque un micro ou un casque coupé. Sous le nom de chacun, un seul état : « Parle », « Micro coupé », « Casque coupé », « Coupé par un admin », « Partage son écran », « Vous », sinon « Écoute ». Un clic sur un avatar ouvre la fiche de l'utilisateur, comme aujourd'hui.
- **F182** — En bas, une barre flottante : le volume des voix (0 à 100 %, appliqué par-dessus le volume de chaque utilisateur, gardé d'un lancement à l'autre), le micro, le casque, le partage d'écran et « Quitter ». Micro et casque montrent leur état comme aujourd'hui (F139).
- **F183** — À droite, les membres en ligne : « En ligne · {n} », chacun avec ses initiales, son pseudo et « En vocal · {salon} » s'il y est. Le protocole ne donnant pas les membres hors ligne, ils ne sont pas affichés. *Étendue en V1.7.*
- **F184** — Chat pendant un appel : cliquer sur un salon textuel ouvre son chat sans quitter l'appel, qui se réduit à la barre du bas (F166). Un clic sur le salon vocal ramène la vue d'appel. Le chat du salon vocal lui-même s'ouvre par un bouton de la vue d'appel.
- **F185** — Un partage regardé prend la place des avatars, qui passent en petit au-dessus, avec les commandes de F123 et F154 (volume du partage, plein écran, fenêtre à part, arrêter de regarder). La fenêtre à part et le plein écran ne changent pas.

### Langue (§ 8)

- **F186** — L'onglet « Apparence » propose « Langue » : « Système » (par défaut), « Français » ou « English ». Avec « Système », le client prend le français si la langue du système est le français, l'anglais dans tous les autres cas. Le choix s'applique tout de suite, sans relancer, et il est gardé.
- **F187** — Tout texte de l'interface vient des catalogues de traduction, un par langue. Une clé absente d'une langue empêche la construction, et un test échoue si un texte d'interface est écrit hors des catalogues.
- **F188** — Les erreurs et raisons envoyées par le serveur (codes) et les erreurs du client affichées à l'utilisateur sont traduites par le client. Nombres, pluriels, dates et heures suivent la langue. Les heures déjà affichées gardent leur forme en français (« 27/11/2026 21:40 ») et prennent la forme américaine en anglais (« 11/27/2026 9:40 PM ») ; « 21 h 40 » ne vaut que pour la phrase de la dernière visite (F167).
- **F189** — Le bot, le MCP, `disvoice-cli`, les journaux et l'export de débogage ne sont pas traduits ; les messages du bot dans le chat restent en français.

### Rôles (V1.4)

Aucun droit nouveau.

### Exigences non fonctionnelles V1.4

Celles de la V1.3 ne changent pas. Le serveur et `crates/protocol` ne changent pas. La mémoire du client reste sous 150 Mo et son démarrage sous 2 s, fond et police compris.
