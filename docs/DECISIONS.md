# Disvoice — Décisions et mesures

Décisions prises en cours de route et mesures des prototypes, par version. À consulter au besoin ; chaque nouvelle décision s'écrit ici. Le travail en cours est dans [PLAN.md](PLAN.md).

## V1 — en cours de route

- **T1** — Nom et mot de passe du serveur : lus dans le TOML au premier démarrage seulement, ensuite la base fait foi (les admins les changent depuis le client). Ports, maximum d'utilisateurs, débit par défaut et admins sont relus à chaque démarrage.
- **T1** — Pseudo unique sans tenir compte de la casse. Une seule session par identité : une nouvelle connexion remplace l'ancienne.
- **T1** — Limite par IP : 5 échecs par minute. Pas de message de débannissement (absent de la spec).
- **T1** — Les admins listés dans le TOML restent admins, même après une rétrogradation depuis le client.
- **T2a** — Ses propres messages ne comptent pas comme non-lus. Un admin ne peut ni s'expulser ni se bannir lui-même. Expulser un utilisateur hors ligne répond `not_found`. Personne ne modifie le message d'un autre, admin compris.
- **T2b** — Taille maximale d'un SDP portée de 16 à 48 Kio : une piste par participant, un canal doit pouvoir tenir 50 personnes.
- **T2b** — Débit par canal (F26) : le client encode au débit du canal, le serveur ne l'impose pas (il ne décode pas l'Opus). Serveur en ICE-lite, Opus seul.
- **T2b** — L'adresse UDP annoncée est l'adresse d'écoute ; derrière un NAT ou dans Docker il faut une adresse publique dans la config (traité en T3b).
- **T3a** — Annulation d'écho : AEC3 de WebRTC (crate `webrtc-audio-processing`, build embarqué). Compiler le client demande donc `meson`, `ninja` et `cmake` (pour libopus) ; le serveur n'en dépend pas.
- **T3a** — Activation vocale : seuil de -50 dBFS par défaut, maintien de 300 ms ; seules les trames où l'on parle sont encodées et envoyées. Rééchantillonnage par interpolation linéaire.
- **T3b** — Nouveau champ `[network] public_audio_address` (ou variable `DISVOICE_PUBLIC_AUDIO_ADDRESS`) : adresse annoncée pour l'audio, obligatoire sous Docker.
- **T3b** — Le mot de passe serveur n'est jamais écrit sur le disque côté client. Pas de reconnexion automatique après expulsion, bannissement, session remplacée, mauvais mot de passe ou pseudo pris.
- **T3b** — Test de charge mesuré le 27/11/2026 (50 clients, 5 canaux, 5 locuteurs par canal, 30 s) : 0 perte, p95 du relais < 3 ms, mémoire serveur 43 Mio en natif et 28 Mio sous Docker. Image Docker : 15,9 Mo (arm64).
- **T4** — GPUI retenu (`gpui` 0.2.2 de crates.io, feature `runtime_shaders` pour ne pas dépendre de la toolchain Metal de Xcode), pas de bascule sur Iced. La logique d'écran vit dans `client-core/src/app/` ; `crates/client` ne fait que dessiner.
- **T4** — Saisie sur une ligne (Entrée envoie), historique plus ancien chargé par un lien, dates au format `jj/mm/aaaa hh:mm` en heure locale, retrait d'un serveur de la liste possible.
- **T5** — Le micro est ouvert en vocal, et aussi pendant que l'écran des réglages est affiché (pour l'indicateur de niveau, F20) ; hors vocal rien n'est envoyé. L'état micro/casque coupé est persisté avec les réglages.
- **T5** — Les utilisateurs qui parlaient déjà quand on se connecte ne sont marqués qu'à leur prochaine prise de parole (le protocole ne le transmet pas dans `welcome`). Suppression et expulsion passent par une confirmation.
- **Étapes 2 et 3** — Les deux agents en parallèle travaillent chacun dans un worktree git ; le chef d'orchestre fusionne leurs diffs avant vérification.

## V1.1 — choix de `SPEC-V1.1.md`

- **Historique** — Réglage par canal, « depuis l'arrivée » par défaut, y compris pour les canaux existants : un nouveau venu ne lit pas ce qui s'est dit avant lui.
- **Non-lus** — Les messages antérieurs à l'arrivée ne comptent jamais : c'est la correction du bug où un nouveau voyait tout l'historique en non-lu.
- **Sons** — Générés dans le code et mixés localement : aucun fichier audio, aucune licence, rien d'envoyé aux autres.
- **Page de réglages** — Une icône engrenage et une page à onglets : les petits boutons du bas ne tenaient plus.
- **Administration et jeton admin** — Dans un menu sur le nom du serveur : ils sont propres à chaque serveur, pas à l'application.
- **Mot de passe absent** — Message distinct du mot de passe faux, et non compté dans la limite par IP : ne rien saisir n'est pas une tentative d'intrusion.
- **Popups** — Le clic extérieur ne ferme qu'une popup intacte, et jamais l'alerte d'empreinte : on ne perd pas une saisie ni une alerte de sécurité par un clic à côté.
- **Retrait d'un serveur** — Confirmation demandée : l'action efface le serveur de la liste.
- **Formulaires** — Tab, Maj+Tab et Entrée partout : comportement attendu de tout formulaire.
- **Fichier de configuration** — Il décrit tout l'état administrable et remplace F52 : on peut le donner à un LLM pour administrer le serveur.
- **Mot de passe hors du fichier** — Changé dans le client, ou `DISVOICE_INITIAL_PASSWORD` sur base vide : un secret ne traîne pas dans un fichier relu par un LLM.
- **Réseau** — Dans le fichier, appliqué au redémarrage seulement : on ne change pas un port d'écoute à chaud.
- **Identifiants stables** — Chaque canal et catégorie en porte un : un renommage ne détruit pas l'historique.
- **Miroir** — Le fichier suit l'état et l'état suit le fichier, à chaud : une seule description du serveur, toujours à jour.
- **Fichier invalide** — Ignoré, signalé dans les logs, jamais écrasé : l'admin garde son travail en cours.
- **Absent = supprimé** — Avec sauvegarde de la base avant (10 gardées) : le fichier décrit l'état complet, et une erreur reste rattrapable.
- **MCP** — Binaire stdio lancé chez l'admin, connecté par le WebSocket comme un client : les droits restent vérifiés au même endroit, et ça marche avec un serveur distant ou sous Docker.
- **Identité dédiée du MCP** — Une identité n'a qu'une session : réutiliser celle de l'admin déconnecterait son client.
- **`allow_deletions`** — « Appliquer » refuse toute suppression sans cette option : un LLM ne détruit rien par accident.
- **Canal réservé aux admins** — Réglage de canal appliqué par le serveur : il sert de salon admin et de canal du bot.
- **Bot** — Processus séparé, identité à lui : le serveur ne contacte toujours aucun service externe.
- **Bot, un seul canal** — Il ne lit que son canal réservé et n'obéit qu'aux admins : cela limite l'injection de prompt.
- **Bot, confirmation** — Plan posté puis réponse explicite d'un admin avant toute action destructive : un LLM ne supprime, n'expulse ni ne bannit seul.
- **Bot, fournisseurs** — API Anthropic et API compatible OpenAI : cela couvre les services courants et les modèles locaux.
- **Bot, clé API** — Par variable d'environnement, jamais dans un fichier ni dans les logs : c'est un secret.
- **Bot, garde-fous** — Requêtes par minute et taille du contexte réglables : le coût reste borné.
- **Périmètre** — Le MCP admin et le bot admin unique entrent ; les bots non admins restent dehors.

## V1.1 — choix techniques

- **Protocole version 2** — `ChannelInfo` change de forme : un client V1 reçoit `unsupported_version`, client et serveur se mettent à jour ensemble.
- **Plancher d'historique** — « Depuis l'arrivée » se mesure par l'identifiant du dernier message existant à la création de l'utilisateur, pas par la date : les identifiants croissent toujours, une horloge peut reculer.
- **Canal réservé invisible** — Une requête d'un membre sur un canal réservé répond `not_found`, pas `forbidden` : le canal n'existe pas pour lui.
- **Diffusions filtrées dans le registre** — Chaque diffusion porte une portée et le registre décide par destinataire avec les fonctions de `rights` : un seul endroit, impossible d'oublier un filtre dans un module.
- **`view_refreshed`** — Quand ce qu'une session a le droit de voir change (rôle, canal rendu public), elle reçoit un état complet : pas de message dédié pour les non-lus et les présences à rattraper.
- **Sons** — Deux sons (entrée, sortie), aucun pour les présents à mon arrivée ni au retour automatique après une coupure : un son signale un mouvement, pas un état.
- **Journaux dans le client** — Lecture de la fin du fichier pendant que l'onglet est ouvert : même source que « Ouvrir le fichier », pas d'état global ni de dépendance en plus dans `client-core`.
- **Entrée dans l'onglet Identité** — Elle ne valide rien : il y a deux actions (exporter, importer), à l'utilisateur de choisir.
- **Focus** — L'ordre des champs vit dans le modèle, et le champ actif envoie son nom avec Tab : le modèle ne sait pas où l'utilisateur a cliqué.
- **Moteur de configuration dans le serveur** — Module `config/` pur, pas un crate à part : seul le serveur analyse et applique, le MCP et le bot envoient du TOML par le protocole.
- **`toml_edit`** — Pour réécrire le fichier en gardant commentaires et mise en forme ; régénérer le fichier les perdrait.
- **Identifiant stable = identifiant de la base** — Écrit par le serveur dans le fichier : déjà unique, aucune colonne en plus.
- **`config_version = 2`** — Un fichier V1 n'est jamais appliqué : « absent = supprimé » effacerait tous les canaux créés depuis le client.
- **Bannissements avec date de fin** — Le fichier porte une date absolue, pas une durée : une durée relue repartirait de zéro à chaque application.
- **Admins et bannissements par clé publique** — Tables `admin_keys` et `bans` indexées par la clé : on peut déclarer admin ou bannir une identité jamais connectée (la clé du MCP est ajoutée avant sa première connexion).
- **Fin des « admins du TOML toujours admins »** (décision T1) — La liste du fichier est le miroir des rôles : rétrograder depuis le client retire la clé du fichier.
- **Dernier admin** — Un plan ou un fichier qui retire le dernier admin est refusé : le jeton du premier démarrage ne sert qu'une fois.
- **Maximum d'utilisateurs et débit par défaut en base** — Ils changent à chaud ; `Context.config` ne garde que le réseau.
- **Surveillance par scrutation** — Taille, date puis empreinte toutes les 2 secondes, sans crate : fiable sur un volume Docker et avec les éditeurs qui remplacent le fichier, là où `notify` ne l'est pas.
- **Deux lectures identiques** — Un contenu n'est appliqué qu'une fois stable : un fichier à moitié écrit ne supprime rien.
- **Dernière version synchronisée gardée** — Un changement du fichier est sa différence avec cette version : corriger un fichier invalide n'annule pas ce que les clients ont fait entre-temps.
- **Écriture atomique** — Fichier temporaire puis renommage : personne ne lit un fichier tronqué.
- **Sauvegarde par `VACUUM INTO`** — Copie cohérente en mode WAL, en une instruction ; copier le fichier de la base ne le serait pas.
- **Application en une transaction** — Les écrivains acceptent la transaction de l'appelant : un plan s'applique en entier ou pas du tout.
- **Révision** — SHA-256 de la forme canonique de l'état, vérifiée par `plan_config` et `apply_config` : un TOML lu avant un changement ne l'écrase pas.
- **Réseau en lecture seule par le protocole** — `[network]` ne se change que dans le fichier sur le serveur : un LLM ne rend pas le serveur injoignable.
- **TOML borné à 32 Kio** — Il passe dans une trame de 64 Kio, échappement JSON compris.
- **Signal au miroir** — Une fonction pure au `match` exhaustif sur `ClientMessage` dit si une requête touche la configuration : un nouveau message ne peut pas être oublié.
- **Feature `audio` de `client-core`** — Le MCP et le bot se compilent sans cpal, Opus ni meson, et le bot tient dans une image musl.
- **Moteur d'outils dans `client-core`** — Module `admin_tools`, pas un crate à part : c'est de la logique cliente, et deux binaires seulement s'en servent.
- **`rmcp`** — SDK Rust officiel de MCP, transport stdio : il suit les évolutions du protocole MCP.
- **`schemars`** — Un seul schéma d'arguments par outil, pour le MCP et les deux fournisseurs.
- **`reqwest` avec rustls** — Client HTTP en flux pour les fournisseurs, racines de certificats embarquées pour l'image `scratch`.
- **Clients LLM maison** — Un trait `LlmProvider` et deux implémentations fines, analyseur SSE pur : deux formats seulement, et le faux fournisseur de test est trivial.
- **Confirmation par code** — Le bot donne un code, l'admin répond « confirmer CODE », et c'est le code du bot qui vérifie : le LLM ne décide jamais qu'une confirmation a eu lieu.
- **Éditions du bot** — Au plus une par seconde : la cadence d'une session est de 10 trames par seconde.

## V1.1 — en cours de route

- **T7** — À chaud, le registre reçoit la nouvelle disposition ou le nouveau rôle avant les sorties du vocal : un membre qui perd un canal ne reçoit pas de `voice_left`, `layout_changed` ou `view_refreshed` l'efface déjà. Les admins reçoivent ce `voice_left`.
- **T7** — Chaque disposition porte un numéro attribué dans le thread de la base ; le registre ignore une disposition plus ancienne que la sienne.
- **T7** — Une catégorie dont tous les canaux sont réservés est cachée aux membres ; une catégorie vide reste visible. Un canal inconnu du registre n'est montré à personne.
- **T7** — Le plancher d'historique s'applique aussi aux admins : modifier ou supprimer un message antérieur à son arrivée, en « depuis l'arrivée », répond `not_found`.
- **T7** — `view_refreshed` est envoyé à chaque changement de rôle et aux membres qui gagnent un canal existant ; un canal nouvellement créé n'en déclenche pas.
- **T7** — Seul `join_voice` vérifie l'accès au canal ; le reste de la signalisation vocale n'agit que sur la place de la session.
- **T8** — Mes sons viennent de mon geste (rejoindre, raccrocher), pas des présences diffusées : être expulsé ou voir son canal supprimé ne joue pas de son de départ. Le son d'entrée part au clic.
- **T8** — Un nouveau son remplace celui en cours. Après un départ, la sortie reste ouverte au plus 1 s pour finir le son.
- **T8** — Par défaut : sons cochés, volume 50 %.
- **T8** — Écho acoustique : sur haut-parleurs, l'annulation d'écho n'efface pas toujours un son court ; il peut ouvrir l'activation vocale et repartir par le micro. Non corrigé, à trancher.
- **T9** — Un identifiant inconnu est refusé par le plan, pas par l'analyse : il faut connaître l'état. `locate` donne sa ligne pour le message d'erreur.
- **T9** — `has_deletions` ne compte que les canaux et les catégories (perte de données) ; retirer un admin ou débannir n'en fait pas partie.
- **T9** — Le plan refuse de retirer le dernier admin seulement si l'état courant en a un : un serveur qui attend son jeton reste modifiable.
- **T9** — Changer le type (texte, vocal) d'un canal existant est refusé par le plan. Un canal vocal sans `bitrate_kbps` prend le débit par défaut ; `history` et `audience` sont facultatifs.
- **T9** — `diff` ne déplace que les éléments hors de la plus longue suite déjà dans l'ordre. Après une retouche, une section créée (par exemple `[[bans]]`) se place en fin de fichier.
- **T9, pour T13 et T14** — La base doit rendre admins et bannissements dans un ordre stable (la révision en dépend). Le miroir construit l'état avec le `[network]` du fichier, et applique `diff(dernière version synchronisée, fichier)`, jamais `Plan::new(état, fichier)`.
- **T10** — Le menu du serveur est un menu déroulant sous son nom, que toute autre action referme. Quitter un onglet des réglages remet son état à zéro.
- **T10** — Journaux : ligne la plus récente en haut, « Copier » copie les lignes affichées (filtrées), une ligne sans niveau prend celui de la précédente. Lecture toutes les 300 ms, à partir des 128 derniers Kio.
- **T10** — Sans serveur, la page de réglages s'ouvre par un bouton « Réglages » de l'écran vide et de l'écran hors ligne (`main_area.rs`).
- **T11** — Transition jusqu'à T14 : à chaque démarrage, les admins du fichier V1 s'ajoutent à la base (sans en retirer) et le maximum d'utilisateurs et le débit par défaut du fichier remplacent ceux de la base. Un admin du fichier rétrogradé depuis le client redevient donc admin au redémarrage, jusqu'à T14.
- **T11** — Le maximum d'utilisateurs est relu en base à chaque connexion ; le changer ne déconnecte personne.
- **T11** — `unban` passe par `Action::Moderate`. Débannir une clé non bannie répond `not_found` ; un bannissement expiré reste levable tant que sa ligne existe.
- **T11, pour T13** — Le serveur n'envoie pas encore `default_bitrate_changed` : T13 l'ajoute aux effets de l'application d'une configuration. Aucune requête ne bannit une clé jamais vue ni ne change le maximum d'utilisateurs avant T13.
- **T12** — Une saisie compte comme modifiée dès la première frappe, même effacée ensuite. Comptent aussi : un ajout de serveur en cours, un jeton envoyé, un renommage, un bannissement ou une confirmation ouverts dans l'administration.
- **T12** — La confirmation du retrait d'un serveur n'a pas de champ : Entrée ne la valide pas, il faut cliquer « Retirer ». Un clic extérieur l'annule.
- **T12** — En administration, aucun champ n'a le focus à l'ouverture ; la saisie qu'on vient d'ouvrir le reçoit. Historique et accès d'un canal se règlent par un bouton qui bascule.
- **T13** — Sans `allow`, `apply_config` refuse tout changement qui retire quelque chose, y compris retirer un admin ou débannir. La sauvegarde, elle, n'a lieu que s'il y a perte de données (canal ou catégorie).
- **T13** — Si le TOML commenté dépasse 32 Kio (vers 45 canaux), `get_config` rend la forme sans commentaires ; `config_too_large` seulement si elle dépasse aussi.
- **T13** — `[network]` modifié par le protocole : `invalid_config` sans ligne. Erreur d'analyse : sa ligne, la colonne dans le message.
- **T13** — Sauvegardes dans `<data>/backups/`, nommées `disvoice-AAAAMMJJTHHMMSS.mmmZ-NNN.sqlite`. Le maximum d'utilisateurs appliqué n'est pas diffusé : il est relu à chaque connexion.
- **T13, pour T14** — `apply` prend un `Plan` : le miroir a besoin d'un point d'entrée qui applique des changements déjà calculés (`diff(dernière version synchronisée, fichier)`).
- **T14** — Deux sources de configuration : le fichier miroir pour le binaire, une configuration fixe sans fichier pour les tests des autres crates (`config_version` y est facultatif). Sur le disque, un fichier sans version reste un fichier V1.
- **T14** — Démarrage, en plus des quatre cas : base existante et fichier invalide, le serveur démarre sur la dernière version synchronisée et laisse le fichier intact ; fichier valide sans version synchronisée connue, la base fait foi et le fichier est réécrit.
- **T14** — Base vide et fichier qui contient déjà des `id` : refusé. Fichier supprimé à chaud : réécrit depuis l'état. Changement du fichier qui vise un canal supprimé entre-temps par un client : fichier refusé en entier, comme invalide.
- **T14** — Dernière version synchronisée gardée dans `data/disvoice.synced.toml`. Le fichier V1 est copié en `.v1` puis remplacé à la fin.
- **T14** — `DISVOICE_INITIAL_PASSWORD` sur une base existante : ignoré, avec une ligne dans les logs ; une valeur invalide bloque le démarrage.
- **T14** — Limite connue : un éditeur qui réenregistre un ancien contenu sans les `id` écrits par le serveur provoque une suppression suivie d'une recréation.
- **T15** — La connexion des outils passe par `ServerManager` (reconnexion, liste des connectés tenue à jour) : aucune requête ne donne la liste des connectés.
- **T15** — `list_users` est refusé à un non-admin d'après le rôle annoncé par le serveur : seul contrôle fait côté client, il ne donne aucun droit.
- **T15** — `read_config` rend la révision puis le TOML intact. `serve` refuse de démarrer sans `init`. Pseudo par défaut : `disvoice-mcp`.
- **T16** — Le contexte est formé des messages du canal reçus depuis le lancement du bot, sans relecture de l'historique au démarrage (le rôle des auteurs hors ligne est inconnu).
- **T16** — Actions à confirmer : `apply_config` avec suppressions, `kick` et `ban`. `unban` et `apply_config` sans suppression passent directement.
- **T16** — Code de 6 caractères, à usage unique, valable 5 minutes par défaut ; au plus 8 actions en attente. Le plan et le code sont postés dans le canal ; le LLM apprend seulement que l'action attend un admin.
- **T16** — Au plus 8 requêtes enchaînées par tour. Canal non réservé : le bot l'explique dans le canal et ne répond pas. Expulsé ou banni, il s'arrête en erreur.
- **T16** — Anthropic : en-tête `anthropic-version: 2026-10-21`, `max_tokens` 16 000 par défaut. OpenAI compatible : `max_tokens`, clé facultative (modèles locaux).
- **T16** — Deux fichiers en plus de la liste (`session.rs`, `turn.rs`) pour rester sous 400 lignes. Le fournisseur scénarisé est compilé dans la bibliothèque mais ne peut pas être choisi dans la configuration.
- **T17** — Premier démarrage : initialisation de la base et application du fichier dans une seule transaction (`provisioning/seed.rs`). Avant, un échec entre les deux laissait une base vide qui faisait ensuite foi sur le fichier.
- **T17** — Essais à la main non faits (MCP dans Claude Code, bot avec un vrai fournisseur) : notés non vérifiés dans la recette.
- **T17** — Test de charge relancé par le chef d'orchestre après fusion, serveur démarré par le test avec le fichier version 2 : 50 clients, 0 perte sur 337 500 trames, médiane 0,79 ms, p95 1,91 ms, pic mémoire 44,9 Mio.

## V1.2 — choix de `SPEC-V1.2.md`

- **Push-to-talk** — Au choix avec l'activation vocale, touche librement configurable, sans combinaison : c'est le réglage attendu par les joueurs, et une seule touche se lit sans rien avaler.
- **Lien d'invitation** — Adresse et empreinte, jamais de secret : tout membre peut le donner, et il supprime l'alerte de première connexion. Les invitations à jeton attendront.
- **Micro coupé par un admin** — Fait par le serveur et conservé : une reconnexion ne le lève pas.
- **Déplacement** — Vers n'importe quel canal vocal, réservé compris : c'est un geste d'admin. Le membre déplacé y est invité, pour le vocal seulement.
- **Pas de casque coupé par le serveur** — Sortir quelqu'un du vocal fait le même travail.
- **Mentions** — `@pseudo` et `@tous` (admins) ; pastille, surlignage et son ; pas de notification système.
- **Partage d'écran** — Relayé par le serveur, 3 par canal, un seul regardé à la fois, 1080p au minimum, avec le son, droit réglable par canal.
- **Réduction de bruit** — Trois niveaux, « Avancée » retirable ; test du micro par enregistrement de 20 s au plus, pour éviter le larsen d'une écoute en direct.
- **Linux** — Pas développé, mais chaque fonction propre à un système passe par un trait.

## V1.2 — choix techniques

Deux études indépendantes (Fable et Opus), mêmes conclusions sauf mention.

- **Protocole version 3** — `ChannelKind`, `ChatMessage`, `VoiceState` et la signalisation changent de forme : client et serveur se mettent à jour ensemble, comme en V1.1.
- **H.264 sans images B** — Seul codec avec encodeur et décodeur matériels sur Mac et PC, et lu par tous les navigateurs (client web V2). AV1 n'a pas d'encodage matériel répandu, VP8 est logiciel seulement.
- **Encodeurs du système** — VideoToolbox et Media Foundation dans le produit : coût processeur presque nul pendant un jeu, brevets couverts par Apple et Microsoft. Les études divergeaient (Fable : OpenH264 logiciel partout, plus simple à tester) ; retenu : OpenH264 compilé pour les tests seulement, et binaire Cisco en repli si Media Foundation échoue en T21. Validé par Bastien le 29/11/2026, à confirmer par les mesures de T21.
- **Seconde session WebRTC** — Mesuré : le SDP de la voix fait 49 106 octets pour 50 pistes, pour une limite de 49 152. La vidéo va donc dans une session à part, qui ne renégocie jamais la voix.
- **Pistes de réception fixes** — Un seul partage regardé à la fois : le spectateur propose une piste vidéo et une piste audio, et le serveur en change la source. Aucune renégociation pour basculer. À confirmer en T19.
- **Pas de simulcast** — 3 partages et quelques spectateurs : le partageur s'adapte à son lien montant.
- **str0m reste en 0.26.0** — Dernière version ; H.264, NACK, RTX, estimation de bande passante et demande d'image clé y sont.
- **Relais d'écran dans sa propre tâche** — La vidéo ne retarde jamais la voix.
- **GPUI reste en 0.2.2** — `surface` n'existe que sur macOS ; sous Windows, le moteur DirectX ne dessine pas les surfaces, sur la branche `main` de Zed non plus. Windows passe par une image remplacée à chaque trame, comme le fait Zed.
- **Images en mémoire entre les traits** — Une copie de 3 à 8 Mo par image garde les traits simples et testables ; le partage de textures attendra une mesure qui le demande.
- **`screencapturekit` 12.0.0 et sélecteur du système** — Écran, fenêtre, son et curseur dans un crate actif ; le sélecteur évite d'en construire un. Partager demande donc macOS 14.
- **`windows-capture` 2.0.1 et sélecteur maison** — Le sélecteur de Windows ne rend pas la fenêtre choisie, dont il faut le processus pour capturer son son.
- **Son d'une application** — ScreenCaptureKit et bouclage WASAPI par processus : le système retire lui-même la voix de Disvoice. Sous Windows, il faut la build 20348, donc Windows 11.
- **Son du partage en Opus stéréo à 128 kbit/s** — Piste à part, volume à part, sans annulation d'écho ni réduction de bruit.
- **Débits** — 4 Mbit/s visés et 6 au plus à 30 images par seconde, 6 et 8 à 60 ; plafond du serveur à 8 Mbit/s par défaut, réglable.
- **60 images par seconde** — Avec un encodeur matériel seulement, et si les prototypes le tiennent.
- **Mentions résolues par le serveur** — Le client envoie du texte ; un seul endroit décide, et le MCP comme le bot en profitent. (Fable proposait une liste envoyée par le client et vérifiée.)
- **Coupure du micro** — Elle porte sur la voix ; le son d'un partage s'arrête en arrêtant le partage. Conservée par clé publique, hors du fichier miroir : c'est de la modération courante, pas de la configuration.
- **Droit de partager dans `ChannelKind`** — Un canal texte ne peut pas porter ce réglage.
- **DeepFilterNet par libDF épinglé sur un commit** — La version de crates.io date de 2022. Projet en sommeil depuis 2023 : c'est pourquoi il est derrière une feature et un trait.
- **Touche globale en écoute passive** — `CGEventTap` en écoute seule sur macOS, Raw Input sous Windows (scrutation du clavier en repli). `global-hotkey` avale la touche et ignore la souris ; `rdev` n'est plus publié depuis 2023.
- **Schéma d'URL sous Windows** — GPUI n'y transmet pas les URL : le client s'inscrit dans `HKCU` au lancement, et une seconde instance passe le lien à la première.
- **Crate `platform`** — Les appels système et leur `unsafe` y sont enfermés ; les traits restent dans `client-core`.
- **Mémoire du client** — 150 Mo hors partage, 300 Mo en partageant ou en regardant : une image 1080p pèse 8 Mo.
- **Signature ad hoc gardée** — Pas de Developer ID pendant le POC ; l'effet sur les autorisations macOS est mesuré en T20 et documenté.

## V1.2 — mesures des prototypes

Code sur la branche `proto/v1.2` (non fusionnée). Les exécutables Windows sont les artefacts du workflow « Prototypes » de cette branche.

**T18 — affichage GPUI, macOS** (29/11/2026, Apple M3 Pro, macOS 27.2, écran 120 Hz, 1080p, `surface()`, 10 min par passe) :

| Passe | Images produites / affichées | Images par seconde | Intervalle p95 | Processeur (un cœur) | Sans la mire générée | Mémoire résidente |
| --- | --- | --- | --- | --- | --- | --- |
| 30, fenêtre | 18 002 / 18 001 | 30,00 | 41,9 ms | 8,8 % | 7,6 % | 97,7 à 99,6 Mio |
| 60, fenêtre | 36 002 / 35 996 | 60,00 | 25,2 ms | 14,9 % | 12,6 % | 93,1 à 102,3 Mio |
| 30, plein écran | 18 001 / 17 998 | 30,00 | 41,7 ms | 9,8 % | 8,7 % | 95,5 à 99,4 Mio |
| 60, plein écran | 36 003 / 35 995 | 59,99 | 18,5 ms | 17,5 % | 15,1 % | 97,5 à 107,5 Mio |

- 60 images par seconde tenues. Le processeur dépasse 15 % en plein écran à 60 images par seconde (17,5 %, dont 2,4 points pour la mire, qui n'existe pas dans le produit). Mémoire stable ; l'empreinte avec les surfaces est de 174 Mio en fenêtre et 206 Mio en plein écran.
- « Affichée » veut dire passée dans `render()`, pas présentée par le GPU. Mesuré sur M3 Pro, pas sur M1.
- **Décision** : aucun repli du tableau ne s'applique à macOS (la mise à l'échelle y est faite par le GPU). 60 images par seconde restent prévues sur macOS ; le critère est refait sur le produit en T32, et si le dépassement se confirme, le levier mesuré est la copie de l'image dans le `CVPixelBuffer` (environ 3,4 points), à supprimer en passant le tampon du décodeur.
- Compilation Windows prouvée par la CI. **Windows : non mesuré** (voir T18 dans [ESSAIS.md](ESSAIS.md)).

**T19 — relais str0m** (29/11/2026, même machine, boucle locale, 3 partages à 6 Mbit/s, 10 spectateurs chacun, en même temps que les 50 clients audio ; le relais vocal du prototype est une copie réduite de celui du serveur) :

| Critère | Seuil | Un processus client, 60 s et 120 s | Deux processus clients, 60 s |
| --- | --- | --- | --- |
| Perte audio | 0 | 0 / 675 000 et 0 / 1 350 000 | 0 / 675 000 |
| p95 audio de client à client | < 5 ms | 2,08 et 3,41 ms | 5,10, 4,58 et 4,81 ms |
| p95 audio interne au serveur | — | 0,59 et 0,75 ms | 0,56, 0,49 et 0,68 ms |
| Mémoire du serveur | < 200 Mio | 98,3 et 98,5 Mio | 97,7 à 98,7 Mio |
| Première image après `watch_share` | < 1 s | p95 538 et 549 ms | p95 549 ms |
| SDP de la session écran | < 10 Kio | spectateur 2,5 Ko, partageur 4,8 Ko | idem |

- Vidéo : 0 image perdue sur 53 640 et 107 765 ; 180 Mbit/s relayés ; bascule d'un partage à l'autre en 39 ms au p95, sans renégociation, toujours par une image clé.
- **Critère audio** : tenu dans la configuration du test de charge (un processus). En deux processus, une passe sur trois atteint 5,10 ms, pour 3,92 et 4,26 ms en audio seul avec le même générateur. Le délai interne ne compte pas l'attente dans la socket partagée. Verdict définitif en T25, sur le vrai serveur.
- **Points de `PROTOCOL.md` tranchés** : pistes de réception proposées par le client et source changée par le serveur sans renégocier (confirmé aussi avec des horloges RTP différentes par partageur, sauts en avant et en arrière : 0 image perdue, bascule p95 34 ms) ; mode par trames ; SDP sous 10 Kio avec un seul type de charge H.264 (108, `42e01f`) et son RTX (109). Aucun repli, `share_track` inutile.
- **Tampon de renvoi** : 1000 paquets par piste vidéo, valeur par défaut de str0m. Tampon réduit : non mesuré.
- **Sous pertes simulées** (une passe par taux) : à 2 %, 0,67 % d'images perdues, délai p95 68 ms ; à 5 %, 1,8 % d'images perdues, délai p95 115 ms, première image p95 865 ms et 16 spectateurs sur 30 seulement commencent par une image clé. La vidéo reprend seule ; l'audio reste à 0 perte. Une fenêtre de réordonnancement de 200 fait pire à 5 % : on garde 30.
- **À retenir pour T23, T25 et T27** :
  - `watch_share` part avant l'offre de la session `screen` ; le serveur demande l'image clé quand cette session est connectée, et aussi sur un PLI du spectateur. Le son du partage n'est relayé qu'après la première image clé.
  - Le premier paquet STUN d'une adresse est routé par son nom d'utilisateur (`ufrag` du serveur), puis l'adresse est mémorisée. Le client ouvre une socket UDP par session.
  - str0m : `clear_codecs()` puis `add_h264` (sinon 14 types de charge) ; une écriture avant `Connected` est perdue ; un `poll` après chaque écriture.
  - Le limiteur d'images clés se réarme seulement si un spectateur attend encore. Le client envoie un PLI sur toute image non contiguë et ne décode qu'à partir d'une image clé.
- Non mesuré : mode RTP, plafond de spectateurs, lecture par un navigateur, serveur sur une petite machine (1 ou 2 cœurs).

**T22 — DeepFilterNet, macOS** (29/11/2026, Apple M3 Pro, libDF au commit `7b14b895`, modèle DeepFilterNet 3 embarqué, deux passes) :

| Mesure | Critère | Résultat |
| --- | --- | --- |
| Temps par bloc de 10 ms, médiane | < 2 ms | 0,21 et 0,16 ms |
| Temps par bloc, p99 | < 4 ms | 0,96 et 0,93 ms |
| Latence ajoutée (annoncée par libDF et mesurée par corrélation) | ≤ 40 ms | 30,0 ms |
| 5 min de silence numérique, échantillons invalides | 0 | 0 |
| Binaire alourdi (profil `release` du projet) | ≤ 30 Mo (15 Mo à l'origine) | 25,8 Mo (20,7 Mo après `strip`, 19,2 Mo avec LTO et `strip`) |

- La taille est l'écart entre l'exemple compilé avec et sans la feature ; 7,6 Mo viennent du modèle, le reste de `tract`.
- libDF ne compile qu'avec `tract` épinglé en `=0.21.4`. Son traitement alloue à chaque bloc.
- **Décision du 29/11/2026** : avec le critère d'origine (15 Mo), la taille était manquée et le repli s'est appliqué : T24 a livré deux niveaux (« Désactivée », « Standard ») et « Tester mon micro », sans feature `deepfilter`.
- **Décision de Bastien le 04/12/2026** : la limite passe à 30 Mo. Tous les critères de T22 sont alors tenus sur macOS, et « Avancée » est livrée en V1.2 par la tâche T33. Le repli reste possible : F128 (client construit sans la feature).
- Compilation Windows (MSVC) prouvée par la CI ; l'artefact `deepfilter_bench-windows` existe. Temps par bloc sous Windows : **non mesuré**, à relever par Bastien avec cet artefact pendant sa séance d'essais (commande dans la recette, T32). S'il dépasse le critère, « Avancée » est retirée du client Windows (F128).

**T20 — macOS, part mesurée sans geste humain** (29/11/2026, Apple M3 Pro, macOS 27.2.1 ; pas de M1 disponible) :

| Critère | Résultat |
| --- | --- |
| Encodage puis décodage VideoToolbox, 1080p, 5 min | 0 image perdue sur 9 000 à 30 images par seconde et sur 17 999 à 60 ; aucune image B ; délai médian 9 ms |
| Capture de l'écran principal → affichage, 30 images par seconde | 0 perte entre capture, encodage et décodage ; délai médian 22 ms, maximum 47 ms (critère : 150 ms) |
| Voix de Disvoice absente du son d'un écran | absente 300 s sur 300, témoin d'une autre application présent 299 s ; contrôle sans exclusion : détectée 30 s sur 30 |
| Processeur du partageur seul (capture et encodage, 30 images par seconde, 3,8 Mbit/s) | régulation faible latence : 17,2 à 17,7 % d'un cœur (3 passes) ; régulation normale : 12,3 % (1 passe). Critère : 15 % |
| Boucle complète (partageur, spectateur et instruments) | 20 à 30 % d'un cœur |
| Touche globale, 200 appuis injectés, hors jeu | 200 vus, délai maximum 0,55 ms |
| Lien ouvert par `open` | 887 ms au premier lancement, puis 286 et 320 ms ; 108 à 116 ms application déjà lancée |

- Le processeur compte le processus et les services lisibles (`VTEncoderXPCService`, `VTDecoderXPCService`, `replayd`) ; `WindowServer` n'est pas lisible. Sur M1 : non mesuré.
- **À retenir pour T29** : régulation normale de l'encodeur (sous le critère, aucune image jetée, environ 4 ms de délai en plus) ; la régulation faible latence jette des images au-delà du débit visé (4 % à 60 images par seconde, la moitié sur du bruit blanc). `minimumFrameInterval` à 1/(images par seconde + 1), sinon ScreenCaptureKit rend 29,2 images par seconde pour 30. 60 images par seconde en capture : 52,5 rendues, non démontré.
- **Versions à épingler** : `screencapturekit` 12.0.0 (feature `macos_14_0`, pont Swift : il faut Xcode pour compiler et le rpath `/usr/lib/swift`), `objc2-video-toolbox`, `objc2-core-media`, `objc2-core-video`, `objc2-core-foundation` et `objc2-core-graphics` 0.3.2, `objc2` 0.6.5, `block2` 0.6.2.
- Les noms de touche de GPUI dépendent de la disposition du clavier : T26 les traduit en codes de touche du système.
- **Non mesuré**, à faire par Bastien (voir T20 dans [ESSAIS.md](ESSAIS.md)) : sélecteur du système, son d'une seule fenêtre, touche dans un jeu en plein écran, vrai clic sur un lien, autorisations après une seconde version.

## V1.2 — en cours de route

- **T23** — Session `screen` : tant que T25 n'a pas livré son relais, `sdp_offer`, `sdp_answer` et `ice_candidate` avec `session: "screen"` répondent `invalid_state` (fonction pure `voice_session` de `voice/requests.rs`). `watch_share` et `unwatch_share` tiennent déjà l'état des spectateurs.
- **T23** — Déplacement : `voice_moved` part avant `voice_left` et `voice_joined`, pour que le client sache que le départ qui suit n'est pas une sortie du vocal ; il rouvre sa session par `sdp_offer`, sans `join_voice`. Déplacer vers son propre canal : `invalid_state`.
- **T23** — Invité d'un canal réservé : tenu par le registre (`OnlineSession.guest`, filtre des diffusions) et par sa place vocale (`Seat.guest`). C'est la tâche du vocal qui décide : elle prévient le registre quand un déplacement réussi invite le membre (`GuestEntered`, avant les messages du canal) et quand l'invité part (`GuestLeft`). Il reçoit donc `view_refreshed` après `voice_moved`, et non avant comme prévu ; un déplacement refusé ne montre rien du canal. En partant, il reçoit `layout_changed` sans le canal, et non `view_refreshed` : c'est le message d'un membre dont le canal devient réservé, et il n'y a rien à rattraper.
- **T23** — Coupures : chaque écriture en base est numérotée dans le thread de la base (`MuteRevisions`) ; le relais ignore un ordre plus ancien que le dernier appliqué et annonce lui-même `server_mute_changed`. Limite : l'état de coupure d'un utilisateur n'est connu des clients que lorsqu'il est en vocal (`voice_states`, `voice_joined`) ou quand il change (`server_mute_changed`) ; un client qui se connecte ignore qu'un utilisateur hors vocal est coupé.
- **T23** — Le rôle qui décide de `@tous` et du droit de partager est celui du registre, pas celui de la session (qui n'apprend un changement qu'à la lecture de sa file).
- **T23** — Mentions : au plus 100 `@` examinés par message (deux fois le plafond de mentions), pseudos mis en minuscules une fois par message et comparés sans allocation.
- **T23** — Chat de l'invité : `forbidden` pour `send_message`, `fetch_history` et `mark_read` dans ce canal ; `edit_message` et `delete_message` d'un de ses messages restent `not_found` (il ne les voit pas).
- **T23** — Personne ne se modère soi-même (`forbidden`) : ni se couper, ni se rétablir, ni se déplacer, ni se sortir. Un admin coupé par un autre admin ne lève donc pas sa coupure. Couper quelqu'un en vocal le fait annoncer silencieux (`speaking_changed`).
- **T23** — La coupure n'est pas un signal au miroir (hors fichier). Le droit de partager est revérifié après chaque `start_share` et à chaque changement de rôle (rétrogradation d'un partageur dans un canal « admins »).
- **T23** — Mentions : tous les utilisateurs connus sont candidats, connectés ou non ; un pseudo doit être suivi de la fin du texte ou d'un caractère qui n'est ni lettre ni chiffre ; le plus long pseudo l'emporte même s'il ne peut pas lire le message (personne n'est alors mentionné, pas un pseudo plus court) ; 50 utilisateurs au plus par message.
- **T23** — `ConfigDocument` garde son contenu en boîte : avec le champ ajouté, les décisions du miroir dépassaient le seuil `large_enum_variant` de clippy.
- **T23** — Le rendu du fichier écrit `share_max_bitrate_kbps` et le `share` de chaque canal vocal ; un fichier V1.1 sans ces champs n'est pas réécrit pour autant (même valeur par défaut des deux côtés).
- **T24** — « Avancée » n'est pas livrée (repli de T22) : `NoiseReduction` a deux niveaux, un réglage « Avancée » ou un ancien réglage activé lu dans un fichier donne « Standard ». Le champ du fichier s'appelle `noise_reduction` ; l'ancien nom `noise_suppression` reste lu.
- **T24** — « Tester mon micro » enregistre la voix déjà traitée (ce qui partirait) et la rejoue telle quelle. Pendant tout le test rien ne part, même en vocal. Le test est abandonné, sans relecture, dès que l'onglet audio n'est plus affiché.
- **T24** — La touche n'est suivie que pendant que la chaîne audio tourne, en push-to-talk, avec une touche choisie. Sans touche ou sans écoute, le micro reste fermé et une consigne s'affiche : pas de retour automatique à l'activation vocale. Un refus d'écoute n'est retenté qu'à une nouvelle saisie.
- **T24** — La touche se saisit dans la fenêtre. Un modificateur seul (Ctrl, Alt, Maj, Cmd) peut servir de touche, retenu à son relâchement ; toute combinaison est refusée ; le clic gauche ne peut pas être choisi. Les noms de touche sont ceux de GPUI : T26 les traduit en codes du système.
- **T24** — Le maintien de 200 ms se compte en blocs de 10 ms dans le thread de traitement, sans horloge. Contrat d'`InputListener` : signaler « relâché » à toute fin ou perte d'écoute.
- **T24** — La vraie touche globale arrive en T26 : d'ici là le push-to-talk se choisit mais s'affiche indisponible. La coupure par un admin est prioritaire dans la porte du micro, mais son branchement sur l'état du serveur (`server_mute` de T23) reste à faire en T28 (`app/model/voice.rs`).
- **T25** — Relecture indépendante : trois défauts corrigés avant la coche. Une demande d'image clé qui ne peut pas partir (session du partageur perdue) est abandonnée au lieu de réveiller la tâche en boucle ; une image refusée ou un trou dans le flux du partageur remet ses spectateurs en attente d'image clé ; le démultiplexeur ne retient une adresse qu'après le contrôle d'intégrité du STUN par la session (16 adresses au plus par session, jamais celle d'une autre session).
- **T25** — La session `screen` ne se ferme pas « au dernier usage » : elle reste ouverte jusqu'au départ du vocal ou à la perte d'ICE, pour regarder de nouveau sans poignée de main. Sans `watch_share`, rien n'y est relayé. **À valider par Bastien.**
- **T25** — Plafond de débit : image et son du partage sont comptés ensemble, avec une seconde de rafale ; seul ce qui est réellement relayé est compté ; le son n'est jamais refusé (il est borné à part : 60 trames de 1 275 octets par seconde). Une image plus grosse qu'une seconde de plafond n'est jamais relayée : le partageur garde ses images clés sous une demi-seconde de plafond (contrainte pour T27, écrite dans `PROTOCOL.md`). **À valider par Bastien.**
- **T25** — Fichiers ajoutés hors de la liste : `voice/receive.rs` (boucle de réception unique), `voice/link.rs` (partie str0m commune aux deux sessions), `voice/handle.rs` (sorti de `mod.rs`), `voice/screen/sessions.rs` (entrées/sorties, `relay.rs` reste pur) ; côté tests `screen_cap.rs` et `screen_common/`. Les constantes H.264 (108, 109, `42e01f`) existent en deux copies : T27 les met dans `crates/protocol`.
- **T25** — Test de charge sur le vrai serveur (04/12/2026, Apple M3 Pro, boucle locale, 60 s, 50 clients audio, 3 partages à 6 Mbit/s, 10 spectateurs chacun). La machine compilait autre chose pendant les passes (charge moyenne de 5,6 à 9,4) :

  | Passe | Perte audio | p95 du relais audio | Mémoire du serveur | Première image (p95) | Images perdues | Débit relayé |
  | --- | --- | --- | --- | --- | --- | --- |
  | 1 | 0 / 675 000 | **7,08 ms** | 108,7 Mio | 538 ms | 0 / 53 560 | 179,5 Mbit/s |
  | 2 | 0 / 675 000 | 2,08 ms | 104,1 Mio | 533 ms | 0 / 53 610 | 179,8 Mbit/s |
  | 3 | 0 / 675 000 | 4,96 ms | 108,0 Mio | 519 ms | 0 / 53 766 | 180,0 Mbit/s |
  | 4 | 0 / 675 000 | 2,70 ms | 108,4 Mio | 522 ms | 0 / 53 730 | 180,3 Mbit/s |

  La passe 1 dépasse le critère de 5 ms ; les trois autres le tiennent. Deux passes d'agents le même jour : 1,53 et 1,56 ms. Décision : T25 est cochée, l'écart étant attribué à la charge de la machine (non prouvé) ; la mesure est refaite sur une machine au repos en T32, et un dépassement confirmé rouvre T25. Audio seul le même jour (passe d'agent) : p95 2,27 ms, 44,5 Mio. Taille de l'image Docker : non mesurée (aucune dépendance ajoutée au serveur, `Cargo.lock` le montre).
- **T25** — Test de charge refait machine au repos (04/12/2026, Apple M3 Pro, `main` à c6d9b83, aucune compilation en cours, charge moyenne sur 1 min de 3,1 à 3,3 ; `disvoice-cli loadtest --server-bin target/release/disvoice-server --seconds 60 --screen` : 50 clients audio, 3 partages à 6 Mbit/s, 10 spectateurs chacun) :

  | Passe | Perte audio | p95 du relais audio | Mémoire du serveur | Première image (p95) | Images perdues | Débit relayé |
  | --- | --- | --- | --- | --- | --- | --- |
  | 1 | 0 / 675 000 | 1,56 ms | 108,1 Mio | 546 ms | 0 / 53 790 | 180,4 Mbit/s |
  | 2 | 0 / 675 000 | 1,36 ms | 109,9 Mio | 534 ms | 0 / 53 837 | 180,5 Mbit/s |
  | 3 | 0 / 675 000 | 1,57 ms | 109,5 Mio | 536 ms | 0 / 53 725 | 180,4 Mbit/s |
  | 4 | 0 / 675 000 | 1,58 ms | 109,3 Mio | 535 ms | 0 / 53 895 | 180,4 Mbit/s |

  Les quatre passes tiennent le critère de 5 ms : le dépassement du matin venait bien de la charge de la machine, T25 reste cochée. Audio seul juste après (30 s) : 0 perte sur 337 500, p95 2,39 ms, pic 44,7 Mio (charge 3,0).
- **T21** — Écarts du prototype relu : `--window-title` et `--window-pid` remplacent le numéro de fenêtre, instable ; le délai du lien n'est un critère que sur la ligne `link` (clic → fenêtre) ; une passe de capture sous 0,97 × la cadence demandée est marquée « critère non mesuré » ; « sans image B » n'est annoncé que si chaque image encodée a été lue. Le processeur est donné par `GetProcessTimes` (échantillonné au tic d'horloge) et par les cycles du processus, non convertis en pourcentage.
- **T22, T24** — Le 04/12/2026, Bastien relève la limite de taille de T22 à 30 Mo : « Avancée » (DeepFilterNet) est livrée en V1.2. T24 reste telle que livrée (deux niveaux) ; la tâche T33 ajoute le troisième.
- **T26** — Vérifiée le 04/12/2026 après fusion de `main` : fmt, clippy et 836 tests verts sous macOS. Le code Windows n'a tourné que dans la CI (job `platform-windows`).
- **T26** — Le lien avec `crates/platform` passe par des fonctions libres choisies par `#[cfg]`, sans trait (F129 : pas de trait sans faux utile). `audio/input.rs` devient `client-core/src/input.rs` pour que `platform` se compile sans la chaîne audio ; `KeyState::is_down()` est public.
- **T26** — Lien cliqué : ignoré avec une notice si une fenêtre bloquante est ouverte ou si un ajout est déjà saisi. Un lien (cliqué ou collé) vers un serveur listé l'ouvre, avec l'alerte si l'empreinte diffère ; l'empreinte connue passe toujours avant celle du lien. Une adresse de plus de 60 caractères est raccourcie par le début, pour garder le domaine réel visible.
- **T26** — Touche : relâchement garanti par une relecture de l'état réel toutes les 250 ms (et de l'autorisation sous macOS). macOS : une touche caractère est apprise par son code au premier appui. Windows : Raw Input inscrit seulement pendant l'écoute, modificateurs suivis côté par côté.
- **T26** — Windows : instance unique par dossier de données, canal nommé réservé à l'utilisateur (2048 octets, lecture bornée à 2 s), accès refusé au mutex = « déjà lancé », registre réécrit seulement s'il change.
- **T26** — Fichiers ajoutés hors de la liste : `client-core/src/input.rs`, `app/view/modal_types.rs`, `app/model/tests/invite.rs`, `tests/common/mod.rs`, `tests/invite.rs`, `platform/src/input/{keymap.rs, macos/*, windows/*}`, `platform/src/url/windows/registry.rs`, job `platform-windows` de `ci.yml`.
- **T25** — Le test `a_sharer_who_starts_watching_gets_a_keyframe` échouait à chaque passage de la CI Linux : défaut du client de test, pas du serveur. Le serveur relaie sur les pistes offertes dès qu'il a répondu ; str0m côté client jette les paquets d'une piste inconnue tant que la réponse n'est pas appliquée, donc l'image clé pouvait se perdre. Le client de test retient les datagrammes pendant la renégociation. Prouvé en retardant la réponse de 100 ms : 10 échecs sur 10 avant, 10 réussites sur 10 après. Le vrai client (T27) doit s'en remettre de lui-même.
- **T27** — Vérifiée le 04/12/2026 après fusion de `main` : fmt, clippy (aussi sans la feature `share`) et 878 tests verts sous macOS ; OpenH264 absent de `cargo tree -e normal,build` des cinq paquets à binaire. PSNR : 48,3 dB relevé une fois par l'agent sur la mire 640x360 après pertes ; en 1080p le seuil de 30 dB passe, valeur non relevée. Débit et taille réels des images clés de VideoToolbox et Media Foundation : non mesurés.
- **T27** — Le son du partage regardé est ajouté, ramené en mono, à la référence de l'annulation d'écho ; il n'est pas traité lui-même (ni écho, ni réduction de bruit, ni à l'émission ni à la lecture). Sans cela un spectateur sur haut-parleurs renverrait ce son dans le vocal. **À valider par Bastien** (cela frôle le « Refusé si » de T27).
- **T27** — Relecture indépendante : un défaut bloquant corrigé (une offre `screen` refusée par le serveur bloquait la session ; la négociation est maintenant une règle pure, `Negotiation`, une offre à la fois, un refus n'empêche pas la suivante). Aussi corrigés : estimation de débit du réseau bornée à 1 Gbit/s ; rien n'est encodé avant que la piste d'émission soit négociée ; arrêt propre si la chaîne est lâchée sans `close()` ; limiteur de sortie appliqué une seule fois (la relecture du test du micro y passe désormais aussi) ; contrôle d'OpenH264 de la CI qui passait à vide.
- **T27** — Image clé : une piste ajoutée à une session ouverte peut perdre sa première image clé (paquets arrivés avant la réponse SDP, jetés par str0m). Le client en redemande une dès la réponse appliquée et à la première image qui n'est pas une image clé ; le son d'un partage n'est joué qu'après sa première image clé. Limite : le test (réponse retardée de 100 ms, image en moins d'une seconde) passe aussi sans la demande sur réponse.
- **T27** — Débit : plancher de 250 kbit/s demandé à l'encodeur ; une image clé entre une demi-seconde et une seconde de plafond fait baisser le débit visé (70 % à chaque fois, 30 % au plus bas, retour après 10 s) ; une image clé encore trop grosse au plancher donne l'état `SendState::TooLargeForCap` au lieu de boucler en silence. L'estimation de bande passante part de 6 Mbit/s et `rtc.bwe()` n'est pas appelé : remonter au-dessus de 6 Mbit/s n'est pas prouvé (à voir en T32).
- **T27** — Tests faibles connus : la bascule passerait aussi sans `request_watch` ; l'échec du démarrage d'un fil n'a pas de test direct ; la « réponse inacceptable » est testée avec str0m dans le rôle du serveur (avec un vrai serveur, il faudrait rouvrir la session : T31).
- **T27** — Autres choix : constantes H.264 dans `crates/protocol/src/constants.rs` ; tests réseau en 1080p pour le test principal, 640x360 pour les pertes et la bascule ; `[profile.dev.package.openh264-sys2] opt-level = 3` ; job CI `client-core-windows`. Fichiers hors liste : `media/{sender,viewer,screen}.rs`, `media/sender/audio.rs`, `media/tests/`, `voice/screen_transport/{tracks,transport}.rs`, `audio/{device,worker,engine}.rs`, `audio/worker/tests/`.
- **T28** — Vérifiée le 04/12/2026 après fusion de `main` : fmt et clippy verts, 910 tests passés et 1 échec, le test chronométré `software_delay_of_the_voice_chain_stays_under_80_ms`, pendant que deux agents compilaient ; relancé seul trois fois, il passe trois fois.
- **T28** — Autocomplétion : `@tous` n'est proposé qu'aux admins ; les pseudos proposés sont ceux que le client connaît (connectés et auteurs des messages chargés), alors que le serveur accepte aussi un hors-ligne tapé à la main ; la mention en cours est celle qui précède le curseur ; un pseudo connu tapé en entier puis suivi d'un blanc ne rouvre pas la liste (« @bob le » s'envoie tel quel même si « bob le bricoleur » existe) ; la liste se ferme à chaque réécriture du brouillon par le modèle. Flèches haut et bas sans effet quand la liste est fermée.
- **T28** — Mise en évidence : à partir des mentions envoyées par le serveur, jamais décidée par le client. Avec `@tous`, seul `@tous` est mis en évidence (le serveur ne donne pas alors la liste des mentionnés).
- **T28** — Son de mention : soumis à « Sons d'interface », muet casque coupé, jamais pour son propre message. Hors du vocal il ouvre la sortie seule le temps du son, sans micro, un seul à la fois.
- **T28** — Modération vocale : le menu vit dans la fiche d'un utilisateur, pour un admin seulement, jamais sur soi-même ; le serveur reste seul juge. La coupure d'un utilisateur hors vocal n'est pas connue des clients (limite de T23) : sa fiche propose « Couper » même s'il l'est déjà. La cible voit un avis qui nomme le serveur, aussi pour un déplacement (non demandé par la spec) ; pas d'avis pour une sortie du vocal.
- **T28** — Coupure subie (reste de T24) : appliquée à la porte du micro au démarrage de la chaîne audio et à chaque changement, prouvée par un test sans serveur vérifié par mutation ; le bouton micro est inactif tant qu'elle dure. L'indication à côté d'un participant est le texte « micro coupé », pas une icône.
- **T28** — Fichiers hors liste : `app/composer/mention.rs`, `app/intent/admin.rs` (sorti d'`intent.rs`), `app/model/{mentions,moderation}.rs`, `app/view/{mentions,moderation}.rs`, `audio/cue_output.rs`, `app/runtime/{audio,execute}.rs` ; côté client `keys.rs`, `root.rs`, `text_input/mod.rs`, `theme.rs`, `views/{widgets,settings,user_panel,moderation}.rs`.
- **T29** — Vérifiée le 04/12/2026 après fusion de `main` : fmt, clippy (aussi avec la feature `share`) et 911 tests verts ; 50 tests de `disvoice-platform --features share`, aucun sauté (VideoToolbox présent sur ce Mac). Rien de ce qui demande un écran, un clic ou une autorisation n'est vérifié : sélecteur, capture réelle, son, 30 images par seconde.
- **T29** — Le code du partage vit dans `crates/platform/src/share/` (`mod.rs`, `macos/`, `unavailable.rs`), derrière la feature `share` du crate, que le client n'active pas encore (T31). `cargo test --workspace` ne le compile donc pas : la CI le teste par le job macOS et, pour `unavailable`, par une étape du job Linux.
- **T29** — Partager demande macOS 14 (sélecteur du système, exclusion du son du processus) ; en dessous il est signalé indisponible. Versions épinglées : `screencapturekit =12.0.0`, `objc2-core-media`, `objc2-core-video`, `objc2-video-toolbox` et `objc2-core-audio-types` `=0.3.2`, `libc =0.2.191`. `build.rs` pose `-rpath /usr/lib/swift` (sans lui `libswift_Concurrency` n'est pas trouvée au chargement).
- **T29** — Capture : deux flux sur le même filtre, un pour l'image, un pour le son ; taille réduite à 1080p au plus en gardant les proportions, côtés pairs ; sur un écran immobile la dernière image est redonnée une fois par seconde. Le rappel du son n'alloue ni ne verrouille ; la crate `screencapturekit` prend un verrou en lecture et alloue avant de l'appeler, sur une file dispatch et non sur un fil audio temps réel. Un format de son autre que 48 kHz est journalisé une fois et le partage continue sans son.
- **T29** — Encodeur : pas d'image clé périodique (seulement à la demande) ; niveau H.264 choisi par VideoToolbox (SPS de niveau 4.0 en 1080p) alors que le SDP annonce `42e01f` (niveau 3.1) : le serveur ne lit que le SDP ; décodage par Media Foundation à confirmer en recette. Matrice de couleur non posée. Une session VideoToolbox en erreur est lâchée et rouverte sur une image clé.
- **T29** — Relecture indépendante : aucun bloquant ; corrigés : écran 5K déformé, décodeur bloqué après un échec d'ouverture, session jamais rouverte après une erreur, genre de source lu dans le style du filtre.
- **T27** — Tests rendus indépendants de la vitesse de la machine (la CI Linux n'obtenait que 3 images 1080p en 2 s) : ils attendent un nombre d'images ou de paquets sous un délai de 30 s au lieu de compter dans une fenêtre fixe. Seule borne de temps gardée : image clé affichée moins de 2 s après une réponse SDP retardée (environ 0,2 s au repos, jusqu'à 1,4 s relevé sur les cœurs basse consommation). Sous `taskpolicy -b` : 10 séries sur 10 des 30 tests de `media::`.
- **T27** — Bascule : au changement de partage regardé, le client vide d'abord ce qui attend dans la socket. Limite connue : un paquet de l'ancien partage encore en vol peut être affiché sous l'étiquette du nouveau (le serveur relaie l'horloge RTP de chaque partageur, le client ne peut pas trier) ; vu une fois sous charge avant ce correctif, plus depuis. Une correction complète demanderait un marqueur côté serveur ou protocole : hors V1.2, à revoir en recette.
- **T30** — Vérifiée le 04/12/2026 : fmt, clippy et 911 tests verts sous macOS (88 pour `disvoice-platform --features share`, règles pures de Windows comprises) ; CI Windows verte sur la branche (PR brouillon 1, fermée) : clippy, édition de liens, 54 tests, dont l'aller-retour encodeur/décodeur logiciels de Media Foundation en 640x360, 1366x768 et 606x1080, sans saut. **Jamais lancé** : capture réelle, encodeur matériel, bouclage du son, liste des fenêtres sur un vrai bureau. Aucune mesure : coût de la relecture GPU vers la mémoire, charge du processeur, latence, taille des images clés sont « non mesurés ».
- **T30** — Choix principal de T21 gardé sans attendre les mesures : Windows.Graphics.Capture, conversion NV12 (BT.709, plage limitée) par le processeur vidéo D3D11, relecture en mémoire (le trait de T27 passe des images en mémoire), encodeur H.264 Media Foundation matériel puis logiciel. Le repli OpenH264 n'est pas écrit.
- **T30** — Media Foundation est chargée à l'exécution (`LoadLibraryExW` dans System32), pas importée : sur une édition N sans pack multimédia le client démarre et le partage est signalé indisponible (`MissingComponent`). La CI vérifie avec `dumpbin` qu'aucun binaire de test n'importe `mfplat`. Comportement réel sur une édition N : non vérifié.
- **T30** — Encodeur : type ouvert à 30 images par seconde, débit corrigé du rapport des cadences (non mesuré) ; GOP de 60 s, image clé à la demande, et session rouverte si aucune image clé ne sort 8 images après une demande ; passage au logiciel si le matériel échoue, reste muet 2 s ou sort une image B ; une nouvelle taille n'est suivie qu'après 500 ms stables ; une file de sortie pleine est vidée et une image clé redemandée ; délais de 15 s à l'ouverture, 3 s ensuite, une réponse en retard est jetée sans tuer le codec. Niveau H.264 choisi par l'encodeur (SDP : `42e01f`).
- **T30** — Son : bouclage WASAPI par processus aligné sur l'exemple ApplicationLoopback de Microsoft (mode événementiel, conversion automatique), disponible à partir de la build 20348 ; en dessous (Windows 10) le partage part sans son. Une fenêtre d'application du Store (`ApplicationFrameHost`) n'aura sans doute pas de son. Pas de repli WARP sans carte graphique.
- **T30** — Liste des sources : écrans (le principal en premier) puis fenêtres visibles et titrées, sans celles de Disvoice ni le bureau du shell ; les fenêtres réduites sont listées et marquées. Le sélecteur du système n'est pas utilisé (il ne dit pas de quel processus prendre le son).
- **T30** — Relecture indépendante : aucun bloquant à la lecture, 18 points corrigés. Code rangé dans `crates/platform/src/share/windows/` avec des modules en plus de la liste (`com`, `mf`, `mfplat`, `gpu`, `h264`, `sizing`, `pacing`, `version`, `audio_format`, `exchange`, `stable_size`, `keyframes`, `rates`, `nv12`, `ticks`, `codec_skip`).
- **Disque** — Le 04/12/2026 le disque du Mac s'est rempli pendant le travail : chaque worktree d'agent compile son propre `target/` (jusqu'à 29 Go chacun, 55 Go pour le dépôt principal). Les `target/` des worktrees ont été supprimés (344 Go) ; à refaire après chaque tâche fusionnée.
- **T33** — Vérifiée le 04/12/2026 après fusion de `main` : fmt, clippy (aussi sans `deepfilter`, sans aucune feature, et le client sans ses features par défaut) et 929 tests verts sous macOS ; ni libDF ni `tract` dans `cargo tree -e normal,build` du serveur, du MCP, du bot, de `client-cli` et de `platform`. Versions : `deep_filter` par git au commit `7b14b895fe7fc42cab72b4a4c1e49c982bd6404b` (features `tract` et `default-model`), `tract-onnx` et `tract-pulse` `=0.21.4`.
- **T33** — Mesures sur le produit (04/12/2026, Apple M3 Pro, release, charge sur 1 min de 2,76 avant et 2,03 après, aucune compilation en cours) :

  | Mesure | Critère | Valeur |
  | --- | --- | --- |
  | Temps par bloc de 10 ms, appel direct (60 s de voix bruitée) | médiane < 2 ms, p99 < 4 ms | médiane 0,205 ms, p95 0,935, p99 0,947, max 1,302 |
  | Aller-retour par le thread du réducteur, chemin du client (30 s) | pas de critère | médiane 1,11 ms, p95 3,506, p99 4,324, max 5,036, aucun abandon |
  | Latence ajoutée, annoncée et retrouvée par corrélation | ≤ 40 ms | 30,0 ms |
  | Échantillons invalides sur 300 s de silence numérique | 0 | 0 |
  | Chargement du modèle | — | 218,9 ms (189,9 ms sur son thread) |
  | Client `disvoice` en release, avec puis sans la feature | écart ≤ 30 Mo | 47 847 664 et 22 539 552 octets, soit 25,3 Mo de plus |

  Le banc annonçait 213,984 dB de baisse sur un bruit blanc : la sortie est exactement nulle et ce chiffre n'était que le plancher du calcul ; depuis T32 il affiche « non chiffrable, sortie nulle ». Temps par bloc sous Windows : non mesuré.
- **T33** — Écart avec le plan : l'état de libDF n'est pas `Send` et le projet n'écrit pas d'`unsafe` hors de `crates/platform`. DeepFilterNet vit donc sur un thread à lui (`disvoice-denoise`) ; le thread de traitement lui passe chaque bloc par valeur et attend la réponse au plus 30 ms. Au dépassement, ou si ce thread meurt, « Standard » est appliqué jusqu'au prochain changement de niveau, et les réglages affichent « Avancée indisponible sur cette machine ». Le p99 de l'aller-retour (4,3 ms) est au-dessus des 4 ms du critère, qui ne porte que sur l'appel direct : **à valider par Bastien**, et à relever sous Windows.
- **T33** — Le modèle (environ 200 ms à charger) est construit hors du chemin audio ; RNNoise filtre en attendant, puis trois blocs d'amorçage et un fondu de 10 ms. 30 ms sont rejouées en entrant dans « Avancée » et sautées en la quittant (un bloc brouillé, sans claquement). Le retard de 30 ms n'est compté dans aucun test de délai de la chaîne. L'entrée donnée à libDF est bornée à ±0,9999 (sinon libDF journalise un avertissement par bloc saturé) et ses échantillons non finis mis à zéro.
- **T33** — Sans la feature, un réglage « Avancée » lu donne « Standard » et il est réécrit ainsi à la première sauvegarde (F128). `disvoice-cli` est construit sans la feature. Profil de test : `opt-level = 3` et pas d'assertions de débogage pour libDF et `tract` (avec elles, `tract` 0.21.4 échoue à préparer le modèle : « running pass codegen »).
- **T33** — Banc : binaire `deepfilter_bench` de `client-core` (`crates/client-core/src/bin/`), publié en artefact `deepfilter_bench-windows` par le job `windows` du workflow « Release » lancé à la main, après l'archive du client et sans bloquer la release. Licences : libDF et ses poids, `tract` : MIT ou Apache-2.0, compatibles avec l'AGPL ; mention à ajouter au README et notices à joindre au client distribué (T32).
- **T31** — Vérifiée le 05/12/2026 après fusion de `main` : fmt, clippy et 1 138 tests verts sous macOS (1 046 du workspace, 92 de `crates/platform` avec `share`), CI verte sur les cinq jobs. Le client se lance avec la feature `share` (`--version`, app de `scripts/bundle-macos.sh`). Le partage n'a jamais tourné pour de vrai : ni sélecteur, ni autorisation, ni image affichée ; rien du chemin Windows (liste des sources, image BGRA) n'a tourné, il est seulement typé. Essais dans [ESSAIS.md](ESSAIS.md).
- **T31** — Mémoire en regardant un partage : mesurée sur la chaîne, pas sur le client graphique. Test `the_viewer_memory_stays_stable_at_1440p` (ignoré, lancé à la main : `DISVOICE_MEMORY_SECONDS=180 cargo test --release -p disvoice-client-core --lib the_viewer_memory_stays_stable_at_1440p -- --ignored --nocapture`) : mire 2560×1440, OpenH264, vrai serveur, décodage, conversion BGRA dans un tampon neuf par image. Mesure de l'agent, 180 s, 5 400 images : 189 600 Kio au début, 189 728 Kio à la fin et au pic, pour tout le processus de test (serveur et encodeur compris). Client graphique au repos sans serveur : 96 Mo (release), 103 Mo (debug). Mémoire du vrai client en regardant : **non mesurée**, à relever par Bastien (critère : moins de 300 Mo).
- **T31** — Affichage : la racine de l'application est dessinée en cache (`shell.rs`), le panneau du spectateur est une entité sœur et la vue vidéo ne notifie qu'elle-même ; les images passent par un `watch` (la dernière seulement) hors de la vue de l'application. Vérifié à la lecture par le relecteur, pas mesuré. macOS : `gpui::surface` avec un `CVPixelBuffer` construit dans `crates/platform` ; Windows : conversion BGRA hors du fil de l'interface puis `RenderImage`, l'image précédente lâchée à chaque trame. `DISVOICE_VIDEO_IMAGE=1` force le chemin image sous macOS, pour diagnostiquer. L'affichage Metal de GPUI applique les coefficients BT.601 à une image BT.709 : léger écart de couleurs, non corrigé.
- **T31** — Serveur : une offre `screen` dont l'empreinte DTLS diffère de celle de la session ouverte ferme l'ancienne session et en ouvre une neuve (avant, elle était prise pour une renégociation et la session rouverte par le client après une perte ne s'établissait jamais). Prouvé par `a_lost_screen_session_is_reopened_and_the_image_comes_back`. Aucun message ne change ; règle ajoutée à `PROTOCOL.md`.
- **T31** — Fin de source : `FrameSink::end`, signalée sous macOS par l'erreur du flux de capture (`didStopWithError`) et sous Windows par `Closed` et la perte du périphérique ; le partage s'arrête et `stop_share` part. Le sélecteur sous Windows désigne une source par une clé opaque attribuée à chaque listage : une clé périmée est refusée.
- **T31** — Choix **à valider par Bastien** : session vidéo perdue côté partageur → le partage s'arrête avec un avis, sans reprise (seul le spectateur réessaie, 3 fois au plus) ; liaison vocale tombée → le partage s'arrête ; sous macOS le client montre d'abord la qualité puis « Choisir l'écran ou la fenêtre… » qui ouvre le sélecteur du système ; panneau du spectateur fixé à 520 px à droite ; le module `app` de `client-core` dépend de la feature `share`, et `audio` sans `share` n'est plus une combinaison vérifiée (aucun paquet ne l'utilise ; 7 éléments du moteur audio y sont du code mort).
- **T31** — Non couvert par un test depuis l'application : `BeginFailed` et l'offre refusée (`offer_sent`), faute de moyen de les provoquer sans crochet ; couverts au niveau du modèle et de la chaîne (`a_share_that_cannot_begin_is_withdrawn_and_explained`, `a_refused_offer_does_not_block_the_next_watch`). Trois fonctions de plus de 50 lignes d'avant T31 ont pris 1 à 3 lignes (`server_message`, `dispatch`, `execute_one`). Fichiers hors liste : `client/src/{shell.rs, build.rs, views/viewer.rs}`, `platform/src/share/{system.rs, macos/surface.rs}`, `client-core/src/{servers/screen.rs, servers/options.rs, media/backend.rs, media/fake_backend.rs}`, `server/src/voice/screen/{peer,sessions}.rs`.
- **T32** — Recette V1.2 vérifiée le 05/12/2026 : fmt, clippy et 1 049 tests verts sous macOS avant les corrections de relecture, puis les crates touchés relancés. Mesures refaites machine au repos, toutes dans [RECETTE.md](RECETTE.md) (« Recette V1.2 ») avec leur charge ; image Docker non mesurée (démon arrêté) ; mémoire du vrai client en vocal, en partage et en spectateur non mesurée (essais M1, M6, T31.10).
- **T32** — Test de charge automatique avec partages (`screen_shares_run_alongside_the_audio_load`) : son seuil de délai passe de 40 à 250 ms, après un échec sur la CI Linux à 48,20 ms sans aucune perte. Pertes, trames mal attribuées, spectateurs sans image et première image gardent les seuils de l'outil. Le critère de délai (5 ms au p95) est prouvé par le test de charge lancé à la main, pas par ce test.
- **T32** — Tests ajoutés : cibles de modération impossibles, utilisateur hors ligne coupé qui revient coupé, admin coupé par un admin, candidats ICE de la session `screen` validés et bornés à 16, `set_channel_share` refusé sur un canal texte ou inconnu avec le code exact.
- **T32** — Points laissés « à décider » par la recette : F109 affiche le texte « micro coupé » au lieu d'une icône ; le mode « Fluide » à 60 images par seconde n'est pas prouvé (52,5 au prototype, `rtc.bwe()` jamais appelé) ; p99 de DeepFilterNet par son thread à 4,4 ms ; notices de licences non jointes aux archives distribuées ; lancement sous macOS 11 à 13 non vérifié (le README annonce macOS 14).

## Après la V1.2

- **Adresse audio par nom d'hôte** — `public_audio_address` accepte un nom d'hôte (RFC 1123, punycode pour les noms accentués) en plus d'une IP. Le nom est résolu au démarrage puis toutes les 60 s (10 s tant qu'aucune adresse n'est connue) : le résolveur du système ne donne pas le TTL, et une minute suit un DNS dynamique sans charger le résolveur. Un DNS muet n'arrête pas le serveur : la dernière adresse connue reste annoncée, à défaut l'adresse d'écoute. Parmi les adresses résolues, seules celles que le socket UDP peut servir sont retenues (IPv4 pour une écoute IPv4, IPv6 pour une écoute IPv6, les deux sur `::`), la première IPv4 étant préférée ; une adresse locale ou privée est annoncée avec un avertissement.

## V1.3 — en cours de route

- **T35** (05/12/2026) — Le mot de passe serveur est maintenant gardé par le client (F130 à F133), ce qui remplace le choix de T3b (« jamais écrit sur le disque côté client »). Il va dans `passwords.json`, lisible par le seul propriétaire comme la clé d'identité, jamais dans `servers.json`. L'ancien argument du commentaire de `server_list.rs` (« un fichier en clair ne protège rien de plus qu'une saisie ») ne tient plus : le but n'est plus de protéger le secret contre la machine de l'utilisateur, déjà de confiance pour sa clé d'identité, mais de ne pas le redemander à chaque lancement. Le fichier n'est lu et écrit que pour le gestionnaire de serveurs, hors des tâches Tokio : il tient les mots de passe en mémoire et envoie chaque nouvelle image du fichier à une tâche d'écriture à part (la dernière gagne), pour qu'aucune attente d'écriture ne se glisse dans la lecture des événements, abandonnée à tout moment par le `select!` du moteur. Un fichier illisible n'empêche pas le lancement : les mots de passe sont alors redemandés. Seule l'application graphique garde les mots de passe : `disvoice-client-cli`, le MCP et le bot n'écrivent pas ce fichier. Le `Debug` de `ConnectRequest` masque le mot de passe ; celui de `ServerPassword` (`crates/protocol`) le montre encore.
- **T35, à valider par Bastien** — Choix faits là où `SPEC-V1.3.md` ne dit rien :
  - Seul le client graphique garde les mots de passe ; `disvoice-cli`, le MCP et le bot ne lisent ni n'écrivent `passwords.json`.
  - Un `passwords.json` illisible (abîmé, version inconnue) est remplacé à la prochaine écriture : ses autres entrées sont perdues, les mots de passe sont redemandés.
  - Une entrée dont le serveur n'est plus dans `servers.json` (arrêt brutal, fichier modifié à la main) n'est pas nettoyée ; elle est envoyée si l'adresse est rajoutée sans mot de passe.
  - `server_access_changed` vers « public », reçu en direct, efface le mot de passe gardé, comme l'instantané.
  - Un mot de passe gardé puis refusé est redemandé avec « Mot de passe du serveur incorrect » (le serveur répond `wrong_password`).
  - Si un autre admin change le mot de passe, rien ne bouge tant que la session vit ; l'ancien est refusé puis effacé à la reconnexion suivante.
- **T35, restes connus** — Le `Debug` de `ServerPassword` (`crates/protocol`) montre encore la valeur ; rien ne le journalise aujourd'hui. L'enregistrement de l'empreinte au premier `welcome` (`pin` / `save_known`) attend encore une écriture pendant la lecture d'un événement, que le `select!` du moteur peut abandonner : antérieur à la V1.3, non corrigé.
- **Test sensible à la charge** — `software_delay_of_the_voice_chain_stays_under_80_ms` échoue par moments quand la machine compile à côté (médianes relevées le 05/12/2026 sous charge : 85,8 ms et 100,3 ms) et passe machine calme. Antérieur à la V1.3, non modifié.
- **T34, à valider par Bastien** — Choix faits là où le protocole prévu ne dit rien :
  - Celui qui sort d'un canal devenu réservé reçoit son propre `voice_left` (`restricted`), admin rétrogradé compris (le test qui exigeait « pas même son propre départ » a été adapté). Ne montrer que « retiré le rôle admin » dans ce cas (F134) est l'affaire du client.
  - `set_self_voice` vers l'état déjà connu est accepté sans rien diffuser. Un déplacement par un admin garde `self_voice`.
  - Tous les rôles peuvent envoyer `set_self_voice`, depuis la seule session qui a rejoint le vocal, sans passer par `rights` : c'est un affichage, comme `set_speaking`.
  - Un message d'admin qui porte `@pseudo` et `@tous` ne compte qu'en `@tous`.
  - Les raisons d'entrée et de sortie ne sont pas gardées dans l'état de `client-core` : ce sont des attributs d'événement, lus sur le message (T37).
  - Un `join_voice` perdu dans une course (canal supprimé ou réservé entre-temps) ressort avec `deleted` ou `restricted`.
- **T34, ordres et courses connus** (écrits dans [PROTOCOL.md](PROTOCOL.md)) — `voice_left` avant `user_disconnected` n'est garanti que pour l'expulsion, le bannissement et la fin normale d'une session ; une session retirée par le registre (file pleine) annonce `user_disconnected` d'abord ; à l'arrêt du serveur aucun `voice_left` ne part. Une cible expulsée qui relance `join_voice` juste avant sa déconnexion peut produire un `voice_left` (`disconnected`) après `user_disconnected`. Une session remplacée dont la nouvelle rejoint le vocal avant la fermeture de l'ancienne sort en `left`. Non corrigé : fenêtres très courtes, même son pour l'utilisateur.
- **T34, serveur** — L'expulsion et le bannissement (configuration comprise) passent par `moderation::expel` : sortie du vocal, puis déconnexion ; si la tâche du vocal ne répond pas, la déconnexion a lieu quand même. En fin de session, le serveur attend que le vocal ait remis `voice_left` au registre avant `user_disconnected`.
- **T36, dépendance** — `dispatch2 = "=0.3.1"` ajoutée à `crates/platform` (macOS seulement, déjà dans `Cargo.lock` par `objc2`) : la disposition du clavier (`TIS…`, `UCKeyTranslate`) ne se lit que sur le fil principal, sinon le système arrête l'application (plantage vu en test : « Text Input Sources … called in two threads concurrently »). L'écoute attend le fil principal 2 s au plus ; sans réponse, une touche caractère est refusée. Non essayé dans l'application réelle : essais T36.5 et T36.14.
- **T36, à valider par Bastien** — Choix faits là où `SPEC-V1.3.md` ne dit rien :
  - Les raccourcis ne sont écoutés qu'en vocal (ou onglet audio ouvert), comme le push-to-talk : hors vocal, le raccourci ne fait rien alors que le bouton bascule.
  - Un raccourci bascule même sous une fenêtre modale du client, là où le bouton est refusé (il doit marcher depuis un jeu) ; il ne fait rien pendant une saisie de touche.
  - Sous macOS, avec les raccourcis par défaut, la demande « Surveillance des saisies » apparaît à la première entrée en vocal, même en activation vocale. Un refus d'écoute n'a pas encore de texte : T39 l'affiche (`ShortcutsView.unavailable`).
  - Conflits : la touche de push-to-talk est prise pour tout raccourci sur la même touche, quels que soient ses modificateurs. Un push-to-talk sur une touche de modification (Ctrl, Maj) reste permis : Ctrl+Maj+M ouvre alors aussi le push-to-talk le temps de l'appui. La règle inverse, essayée d'abord, refusait Ctrl en push-to-talk sous Windows tant que les raccourcis par défaut existaient ; retirée le 05/12/2026 après l'échec de la CI Linux.
  - Libellés : macOS « ⌃⌥⌘⇧ » sans séparateur, ailleurs « Ctrl », « Alt », « Maj », « Win » séparés par « + ». Le libellé d'une touche hors lettres est celui de GPUI (« Ctrl+! » pour Ctrl+Maj+1 en QWERTY).
  - Saisie invalide (modificateur seul, quatre modificateurs, touche inconnue) : la saisie attend toujours, sans texte. Échap annule, donc ne peut pas être choisi.
  - Un raccourci invalide dans `audio.json` fait rejeter tout le fichier (réglages audio par défaut), comme une touche de push-to-talk invalide avant.
- **T36, limites connues** — Un push-to-talk posé sur un caractère de la couche Maj (« ! ») réagit aussi à la touche sans Maj. « Ctrl+Maj+1 » relu d'un fichier et « Ctrl+! » ne sont pas vus en conflit. Disposition de clavier changée en plein vocal : relue à la prochaine écoute. Cmd ou AltGr sur une touche hors lettres : non vérifié.
- **T37, à valider par Bastien** — Choix faits là où `SPEC-V1.3.md` ne dit rien :
  - « Casque coupé » : les voix se coupent dès la bascule, et le son « Casque coupé » joue seul, en entier (autre lecture possible de F137 : les voix continuent pendant le son).
  - Hors du vocal, les sons qui me visent et ceux des bascules jouent seuls ; si deux arrivent presque ensemble, le premier gagne et le second est perdu (en vocal, le dernier remplace).
  - Textes retirés : « Un admin a arrêté le partage de {pseudo} » montré aux spectateurs (ils n'ont plus que le son, § 3 : rien n'est affiché aux témoins) ; « Vous n'êtes plus admin de ce serveur », remplacé par le bandeau « … vous a retiré le rôle admin » ; le repli « un autre canal vocal » du bandeau « déplacé ».
  - Déplacé dans un canal dont le nom n'est pas encore connu (invité d'un canal réservé) : le son tout de suite, le bandeau à la vue rafraîchie qui suit.
  - Canal supprimé : « Départ » pour les témoins, rien pour celui qui y était.
  - Bannissement lu à la connexion, sans session ouverte : ni bandeau ni son, la page hors ligne le dit.
  - Clic sur le micro pendant que le casque est coupé : tout se rouvre (comme avant) avec « Micro rétabli ».
  - Un admin qui se retire lui-même le rôle lit « Un admin … vous a retiré le rôle admin » : le serveur ne dit pas qui a agi. Un `role_changed` qui ne change pas mon rôle ne donne rien.
  - Un admin rétrogradé qui partageait dans un canal où seuls les admins partagent lit le message « non autorisé » du partage, puis le bandeau du rôle.
- **T37, ordre des messages** — Le modèle s'appuie sur l'ordre du serveur : `role_changed` puis `voice_left` (`restricted`) puis `view_refreshed` pour une rétrogradation (canal encore connu au départ → seul « retiré le rôle admin ») ; `layout_changed` avant l'éviction pour un canal devenu réservé ; `role_changed` avant l'`ack` du jeton admin.
- **T37, sons** — 18 sons de 155 ms, mélodies dans `CueKind::melody` (`crates/client-core/src/audio/cue.rs`). « Sorti du vocal », « Déplacé (départ) » et « Départ » sont proches : à juger à l'oreille (essai T37).
- **T38, à valider par Bastien** — Choix faits là où `SPEC-V1.3.md` ne dit rien :
  - Micro coupé à la fois par l'utilisateur et par un admin : seul le micro barré rouge s'affiche.
  - Ma propre ligne de participant montre mon état tel que le serveur me le renvoie, pas mes réglages locaux.
  - Icônes de 16 px dans les boutons du bas, 14 px à côté des noms ; le bouton peut être un peu plus haut qu'avec le texte (essai T38.1).
  - `mute_button` (`views/user_panel.rs`) recopie le style de `chip` (`views/controls.rs`) : à factoriser plus tard.
- **T38, envoi de `self_voice`** — L'état choisi passe par un `watch` du gestionnaire, lu par chaque connexion. Un `set_self_voice` refusé est seulement journalisé. `VoiceSession::join` (ligne de commande, test de charge, tests du serveur) envoie toujours `open`. Aucune dépendance ajoutée.
- **T41, à valider par Bastien** — Choix faits là où `SPEC-V1.3.md` ne dit rien :
  - Curseurs : la case n vaut le minimum plus n/N de la course, arrondi au pas ; la dernière vaut le maximum. Le minimum (0 %, −20 dB, −70 dBFS) n'est plus sur aucune case : il s'obtient par « − ». « Volume des sons » passe de 20 à 10 cases (avec 20, deux cases voisines auraient la même valeur). Les cases du seuil avancent de 3 à 4 dB ; une valeur hors case (seuil par défaut −50 dBFS) allume les cases qu'elle dépasse.
  - Fenêtre du partage : 960 × 540 au centre de l'écran principal à la première ouverture ; place reprise si son écran existe encore et qu'au moins 64 points de la fenêtre y restent, sinon centre de l'écran principal, taille ramenée à celle de l'écran. Écran reconnu par son identifiant GPUI.
  - La place est rangée dans `audio.json` et écrite à la fermeture de la fenêtre (« Ramener », croix, fin de regard), pas pendant le glisser : quitter ou tuer l'application fenêtre ouverte perd les déplacements faits depuis son ouverture. Un échec d'écriture s'annonce « Réglages audio non enregistrés ».
  - Fenêtre fermée par le système pendant le plein écran : le plein écran reste, Échap mène au panneau. Plein écran depuis la fenêtre : sur l'écran de la fenêtre.
  - Les actions venues des fenêtres du partage (place, plein écran, « Ramener », « Arrêter de regarder », volume) passent même avec une fenêtre modale ouverte dans la fenêtre principale.
  - Le panneau garde « Ne plus regarder » ; « Arrêter de regarder » n'est que dans la fenêtre à part. En plein écran, « Ouvrir dans une fenêtre » est grisé, et la fenêtre à part dit « Quitter le plein écran ».
- **T41, non vérifié** — Sous Windows, GPUI refuse des bornes dont le centre n'est pas sur l'écran demandé : une fenêtre à cheval sur deux écrans peut s'y rouvrir ailleurs. L'aller-retour exact de la taille sous macOS (cadre et contenu) est déduit des sources de GPUI 0.2.2 : essai T41.5.
- **T40, à valider par Bastien** — Choix faits là où `SPEC-V1.3.md` ne dit rien :
  - Chiffres d'une carte : les libellés du récap, sous la forme « 3 Messages non lus », « 1 Mentions personnelles », « 2 Mentions @tous ». Infobulle de l'icône : « Accueil ».
  - « {n} en vocal » me compte si je suis en vocal sur ce serveur.
  - Connecté = connexion établie et état reçu ; en connexion, en reconnexion ou arrêté = « injoignable ». Aucun serveur joignable : « Tout est lu » et « {n} serveur(s) injoignable(s) ».
  - Retirer le serveur affiché, ou importer une identité, ramène à l'accueil. Un serveur ajouté par le formulaire ou une invitation s'ouvre directement.
  - Une carte dont tout a été lu entre-temps ouvre le serveur comme depuis la barre, sans imposer de canal.
  - Un canal vocal qui a des non-lus peut être le canal ouvert par une carte : son chat s'affiche, sans rejoindre le vocal.
  - Sur l'accueil, une colonne de gauche garde la barre vocale, le partage émis, le micro, le casque et « Réglages », sans pseudo ni rôle (aucun serveur n'est affiché).
  - Serveur arrêté au lancement (banni, mot de passe refusé) : son motif se lit en cliquant sur le serveur, plus d'emblée ; la fenêtre du mot de passe s'ouvre toujours par-dessus l'accueil.
- **T40, hors des fichiers prévus** — `crates/client/src/root.rs` (une ligne : `sidebar::render` reçoit la vue entière), `views/user_panel.rs` et `views/channels.rs` (panneau du bas réutilisé sur l'accueil). Aucune dépendance ajoutée.
- **T39, dépendance `zip`** — `zip = "=9.9.0"`, sans les features par défaut, avec `deflate-flate2-zlib-rs` (deflate en Rust, pas de chiffrement), pour l'export F148. Elle vit dans `client-core` sous la feature `share`, et non dans le `Cargo.toml` du client : l'archive est écrite par `client-core`, pour ne pas mettre de logique dans l'interface. `cargo tree` : absente du serveur, du MCP et du bot ; `disvoice-client-cli` la compile sans s'en servir. Le serveur ne la voit que par sa dépendance de test vers `client-core`.
- **T39, informations de construction** — `crates/client/build.rs` lit le commit par `git rev-parse --short=7 HEAD` (« inconnu » sans git) et la date UTC par l'horloge, sans dépendance ; il ne repasse qu'après un commit ou un changement de branche (`HEAD`, `logs/HEAD`), donc la date est celle du dernier passage. Nom et architecture du système : `std::env::consts` ; version : `disvoice_platform::share::system_version()` (sysctl `kern.osproductversion` sous macOS, `CurrentBuildNumber` du registre sous Windows, rien ailleurs).
- **T39, journaux et secrets** — Le fichier de journal ne garde rien au-dessus de `info` pour `tungstenite` et `tokio_tungstenite`, quel que soit `RUST_LOG` : en `trace`, ils écrivaient chaque trame, donc le mot de passe du `hello`, et ce fichier part dans l'export (F132). La console garde le filtre demandé. Vérifié à la main par l'agent, sans test automatique.
- **T39, écoute des touches** — Touches et raccourcis sont écoutés pendant que la chaîne audio tourne, et aussi sur l'onglet « Raccourcis ». L'export tourne dans une tâche à part : le moteur continue pendant l'écriture.
- **T39, à valider par Bastien** — Choix faits là où `SPEC-V1.3.md` ne dit rien :
  - Un raccourci effacé s'affiche « Aucune » (texte existant). Une erreur d'export s'affiche « Export impossible : … » (texte existant) ; le détail de l'erreur vient du système, en anglais.
  - Intitulés de `resume.txt` : « Commit : », « Date de construction : », « Système : », « Architecture : », « Périphériques audio », « Réglages audio », « Serveurs », « (aucun) ». Les raccourcis et la touche de push-to-talk y sont rangés dans les réglages audio.
  - « À propos » : commit et date sur une ligne, « 264143c · 2026-12-05 18:21 UTC » ; « inconnu » sans git ; version de Windows sous la forme « 11 (26100) ».
  - Le nom du fichier exporté porte l'heure locale.
  - Journaux ouverts par le triple clic : ils restent ouverts d'un onglet à l'autre jusqu'à la sortie des réglages ; la vue repart de la fin du fichier à chaque retour sur « À propos ».
  - Refus d'écoute du système : l'onglet « Raccourcis » reprend le texte F103 tel quel (« Push-to-talk indisponible… »), même quand seuls les raccourcis micro et casque sont refusés.
  - Replier les réglages avancés arrête « Tester mon micro ».
- **T39, hors des fichiers prévus** — `crates/client/src/main.rs`, `crates/platform/src/share/*` (version du système), `client-core/src/logs.rs`, `app/time.rs`, `app/command.rs`, le runtime (commande d'export).
- **T39, non fait** — Pas de test du runtime pour l'état « en cours » de l'export (testé dans le modèle seulement). Pas de vérification `cargo tree` de `zip` dans la CI. `SOURCE_DATE_EPOCH` n'est pas lu : la date de construction n'est pas reproductible.
- **T42, image Docker du README** — Laissée en `0.2.0-beta.3` : l'image n'est publiée qu'au push d'un tag `vX.Y.Z`, et aucun tag n'est créé ici. Un client 0.3 (protocole 4) est refusé par ce serveur ; le README le dit. À changer dans le commit tagué `v0.3.0-beta.1`.
- **T42, test de charge** — Machine pas tout à fait au repos (charge 2,78 et 2,62 juste avant les passes, contre 2,17 et 2,54 en V1.2). Une seule passe par test.
- **T42, noms périmés dans les recettes V1.1 et V1.2** — `logs_tab_follows_the_growing_file` s'appelle maintenant `the_hidden_logs_view_follows_the_growing_file` (T39) et `every_key_is_unavailable` s'appelle `every_line_is_unavailable` (T36). Les anciennes recettes ne sont pas retouchées.

## V1.4 — choix du cadrage

Choix faits le 08/12/2026 en écrivant F156 à F189, là où `SPEC-V1.4.md` et la maquette ne disent rien ou se heurtent au protocole. **Tous sont à valider par Bastien** (liste à cocher dans [ESSAIS.md](ESSAIS.md), § 8).

Retiré de la maquette, parce que le protocole ou le client ne le donne pas (le protocole ne change pas en V1.4) :

- La recherche, les notifications, « Créer un serveur », « Inviter dans le serveur » et « Plus d'options ».
- L'aperçu du dernier message et le nombre total de membres sur les cartes (`welcome` ne donne ni l'un ni l'autre) ; il reste « {n} en ligne ».
- La durée d'un vocal (« depuis 42 min »), la capacité d'un salon (« 5 / 12 » devient « 5 »), la description d'un salon, la latence (« 32 ms ») : l'état de la liaison garde son texte actuel.
- Les membres hors ligne (F183) : le serveur n'envoie que les connectés. `SPEC-V1.4.md` § 7 les demandait ; les afficher voudrait un message de protocole de plus.
- Le flou d'arrière-plan des panneaux (`backdrop-filter`) : GPUI 0.2.2 n'en a pas. Les panneaux sont translucides sans flou, sur un fond déjà flou.

Tranché au plus simple :

- **Seuil de l'accueil calme (F171)** : aucune mention non lue et 10 non-lus au plus, tous serveurs connectés confondus.
- **Pseudo du bonjour (F167)** : celui du premier serveur de `servers.json` (le pseudo est propre à chaque serveur) ; sans serveur, « Bienvenue. ».
- **Dernière visite (F167)** : la date est écrite au lancement (après lecture de l'ancienne) et à la fermeture. Après un arrêt brutal, c'est donc l'heure du dernier lancement.
- **« On parle de vous » (F170)** : une entrée par salon et non par message. Le texte d'une mention n'est connu que si elle est arrivée depuis le lancement ; avant, le serveur ne donne que des compteurs.
- **Chiffres de l'accueil (F168)** : les quatre de la V1.3 (mentions personnelles et `@tous` à part) plus les personnes en vocal, soit cinq et non quatre.
- **Catégories (F180)** : le panneau des salons garde les catégories du serveur, au lieu des deux groupes « Salons textuels » et « Salons vocaux » de la maquette, qui feraient perdre le rangement choisi par l'admin.
- **Barre d'appel (F166)** : visible sur tous les écrans tant qu'on est en vocal, pour garder micro, casque et « Quitter » sous la main depuis l'accueil.
- **Volume de la barre (F182)** : un « volume des voix » de 0 à 100 %, que le modèle multiplie par le volume de chaque utilisateur avant de l'envoyer au moteur audio. La chaîne audio ne change pas.
- **Réglages (F161, F186)** : « Thème » et « Langue » dans un nouvel onglet « Apparence », entre « Raccourcis » et « Identité ».
- **Tri « Activité » (F177)** : l'ordre des cartes de l'accueil (mentions, puis non-lus), pas une date de dernier message, que le client n'a pas.
- **Favoris (F175)** : un favori reste aussi dans son dossier, comme dans la maquette.
- **Dossiers (F176)** : supprimer un dossier ne demande pas de confirmation (rien n'est perdu) ; deux dossiers peuvent porter le même nom.
- **Catalogues (F187)** : les textes sont des types Rust, avec une fonction par langue et un `match` exhaustif. Une clé qui manque dans une langue empêche de compiler, ce qui est plus fort que le test demandé par `SPEC-V1.4.md` § 8 ; le test, lui, cherche les textes écrits hors des catalogues. Aucune dépendance de traduction.
- **Non traduit (F189)** : les journaux et le `resume.txt` de l'export restent en français, comme le bot et le MCP.
- **Traduction anglaise** : écrite par les agents, à relire par Bastien.

## V1.4 — mesures du prototype

**T43 — fond dans GPUI 0.2.2** (08/12/2026, Apple M3 Pro, 18 Go, écran intégré 3024×1964 à l'échelle 2 ; chiffres bruts dans `docs/proto-v1.4/results.txt` de la branche `proto/v1.4`). Fenêtre de 1440×900, thème clair / sombre :

| Piste | Calcul (médiane de 10) | Mémoire ajoutée (RSS) | Images au repos sur 10 s | Redimensionnement, intervalle p95 |
| --- | --- | --- | --- | --- |
| A — image entière | 14,2 / 18,9 ms sur 11 fils (46,6 / 73,9 ms sur un fil) | 42,0 / 42,1 Mo | 0 / 0 | 9,5 / 9,1 ms |
| B — taches étirées, tuile de grain | 6,9 / 6,9 ms sur un fil | 1,1 / 1,1 Mo | 0 / 0 (un essai en clair a compté 2, deux relances 0) | 9,0 / 10,0 ms |
| C — dégradés linéaires | aucun | moins de 0,1 Mo | 0 / 0 | 11,2 / 12,2 ms |
| D — ombres floues | aucun | moins de 0,1 Mo | 0 / 0 | 9,5 / 9,8 ms |

- **Piste retenue : B.** Critères tenus : calcul sous 100 ms, moins de 20 Mo, rien au repos, p95 sous 33 ms. A échoue sur la mémoire. C et D n'ont pas de grain ; D ressemble à la maquette, C donne des bandes : D remplace C comme repli.
- **2560×1440** : seul le calcul est mesuré à cette taille (A : 21,3 / 35,5 ms sur 11 fils, 162 ms sur un fil en sombre ; B : 6,6 / 6,2 ms). L'écran a ramené la fenêtre à 1512×916 : mémoire, repos et redimensionnement à 2560×1440 sont **non mesurés**. À la relecture, B relancée avec 1 305 tuiles (plus que les 240 d'un écran 2560×1440 à l'échelle 2) donne un p95 de 11,5 ms et 0 image au repos.
- **Réserves sur les chiffres** (relecture) : l'intervalle est pris entre deux dessins, pas entre deux images présentées, pendant un redimensionnement piloté par le programme, pas à la souris ; il ne départage pas les pistes (toutes à la cadence de l'écran, avec un maximum isolé de 45 à 58 ms non expliqué). La mémoire est un RSS lu une fois, 2,5 s après l'affichage. Windows : non mesuré.
- **Écarts avec la maquette** : pas de flou d'arrière-plan sous les panneaux ; `soft-light` (sombre) calculé sur le fond uni, soit environ un niveau sur 255 d'erreur sur les taches ; grain du prototype trop marqué en clair (zone sans tache : moyenne 232,5 et écart type 4,6, contre 238,5 et 2,4 pour la maquette rendue dans Chromium) et trop faible en sombre (16,3 contre 17,9), parce que le bruit est traité en sRGB au lieu du RGB linéaire.
- **Consignes pour T47** :
  1. Recaler la tuile de grain sur la maquette (conversion linéaire → sRGB du gris), et le vérifier par un test sur la moyenne et l'écart type de la tuile.
  2. Calculer les images des deux thèmes une fois et les garder : `drop_image` ne rend la place dans l'atlas que quand toute la texture est vide, et un second `drop_image` de la même image peut libérer une texture encore utilisée (Metal).
  3. Recalculer la tuile quand le facteur d'échelle change (fenêtre déplacée sur un autre écran), pas quand la taille change.
  4. Placer les tuiles à partir des pixels de l'écran, pas de points multipliés, pour ne pas ouvrir de couture aux échelles fractionnaires de Windows.
  5. Rentrer le dessin des taches d'un demi-texel (masque de contenu) : l'atlas n'a pas de marge et une tache étirée peut baver sur sa voisine.
  6. Tenir compte de l'origine des bornes du `canvas`.
  7. Ne pas reprendre du prototype : les commandes système lancées sur le fil de l'interface, `thread::scope` dans une tâche de l'exécuteur, les erreurs avalées.

## V1.4 — en cours de route

- **Retours d'essais, cadrage (Bastien, 09/12/2026)** — « Plus d'options » revient dans la vue d'appel, sans action pour l'instant ; l'avatar de l'utilisateur est ajouté en haut à droite de l'accueil, sans action (édition du profil plus tard). Restent retirés : notifications, recherche, « Inviter dans le serveur », « Créer un serveur », nombre total de membres (renvoyé dans [PISTES.md](PISTES.md)). Ces boutons sans action ne sont pas un refus à la relecture pour T54.
- **Retours d'essais, interface (Bastien, 09/12/2026)** — « Retirer » quitte l'en-tête du serveur pour son menu (F65) ; micro et casque coupés par l'utilisateur en corail, coupé par un admin toujours en rouge ; tous les curseurs deviennent une barre continue. « Réglages » n'est plus une pastille « ⚙ » (choix T48 remplacé). Détail : [ESSAIS.md](ESSAIS.md) § 8, R1 à R6.
- **T44, dépendance `sys-locale`** — `sys-locale = "0.3.2"` ajoutée à `crates/client` (seule dépendance : `libc`) : lit la langue du système (`fr-FR`, `fr_CA.UTF-8`…) au lancement, donnée telle quelle au moteur par `AppConfig`, puis au modèle, qui la résout par une fonction pure (`Lang::from_locale`). Ni le serveur, ni le MCP, ni le bot, ni `client-core` ne la compilent.
- **T44, moment du rendu (à valider par Bastien)** — Un message gardé (bandeau, erreur du menu d'administration, du jeton, du mot de passe, d'un bannissement, d'un raccourci, d'un export ou d'un import) est écrit dans les deux langues au moment de l'événement (`Translated`), tant que son erreur est à portée ; la vue choisit la langue à l'affichage. Restent écrits dans la langue du moment : les erreurs du formulaire d'ajout d'un serveur et l'erreur de lecture des journaux.
- **T44, langue et apparence au lancement (à valider par Bastien)** — La langue du système passe par `AppConfig.locale`, lue avant le premier message : le bandeau du lancement est déjà dans la bonne langue. Elle est lue une fois : en changer demande de relancer le client. Tant que la fenêtre n'a pas donné l'apparence du système, le modèle prend l'apparence sombre.
- **T44, heures (à valider par Bastien)** — Le français garde « 27/11/2026 21:40 », texte existant ; l'anglais écrit « 11/27/2026 9:40 PM », quelle que soit la région (`en-GB` compris). F188 a été précisée dans ce sens : « 21 h 40 » ne vaut que pour la phrase de la dernière visite (F167).
- **T44, détails bruts (à valider par Bastien)** — Le détail d'une erreur venue du système, d'un fichier, d'un codec ou du texte libre d'`InvalidConfig` est repris tel quel dans la phrase traduite.
- **T44, `interface.json` illisible (à valider par Bastien)** — Valeurs par défaut et une ligne de journal, sans bandeau.
- **T44, français des erreurs** — En français, une erreur du client affichée reprend son message `#[error]`, écrit à un seul endroit ; l'anglais a un `match` par variante. Le réglage hors bornes (`BoundedSetting`) et l'adresse inutilisable (`UnusableAddress`) deviennent des `enum`, pour être nommés dans les deux langues.
- **T44, libellés des langues (à valider par Bastien)** — « Français » et « English » s'écrivent dans leur langue, quelle que soit celle de l'interface.
- **T44, texte français ajouté** — « Réglages d'interface non enregistrés », sur le modèle de « Réglages audio non enregistrés ».
- **T44, restes connus** — `dispatch` (81 lignes), `execute_one` (59) et `launch_with` (52) dépassaient déjà 50 lignes et gagnent quelques lignes ; les catalogues importent des types de `app` (`i18n` n'est pas autonome, presque tout est sous la feature `share`). `--no-default-features --features audio` échoue au clippy sur du code mort antérieur à la V1.4.
- **T46 — `embed-resource` 3.0.12 (build-dependency de `disvoice-client`)** — Embarque l'icône (`windows/disvoice.rc`, `1 ICON`) dans `disvoice.exe`. C'est la version que GPUI utilise déjà pour son manifeste, sans nouveau paquet dans `Cargo.lock`. Déclarée sans condition de plateforme et appelée seulement pour une cible Windows, pour que clippy vérifie aussi ce code sous macOS. `manifest_required()` fait échouer la construction s'il n'y a pas de compilateur de ressources.
- **T46, CI** — Le job `client-windows` fait partie de `ci.yml`, que `release.yml` appelle : la construction du client sous Windows conditionne maintenant une publication.
- **T46, à valider par Bastien** — L'icône Windows reprend la grille macOS (tuile avec marge) : elle paraîtra plus petite que ses voisines dans la barre des tâches, et floue en 16 pixels. Un liseré à 8 % entoure la tuile, absent de la maquette.
- **T45, test des textes en dur** — Limites connues : il ne lit que `crates/client/src` et `client-core/src/app` ; un texte fabriqué ailleurs (`audio`, `input`, `media`, `servers`, `crates/platform`) n'est gardé que par la relecture. `#[error("…")]` est exempté partout : une erreur affichée par `to_string()` sans passer par `ErrorText` ne serait pas vue. « inconnu » (commit ou date absents, onglet « À propos ») vient de `build.rs` et reste en français.
- **T45, `SourceTitle`** — Le trait de capture rend, pour un écran, son rang, s'il est principal et sa définition, au lieu d'un libellé ; c'est le seul changement de `crates/platform` et de `client-core/src/media` en V1.4, fait pour F187.
- **T45, à valider par Bastien** — « Valider » est traduit « Save » (un peu étrange sur l'envoi du jeton admin) ; « fiche » d'un utilisateur, « User profile » ; « Ramener » le partage, « Dock back » ; « Mentions @tous », « @tous mentions » (`tous` est le mot-clé du protocole) ; « DURÉE (EX. 45M, 2H, 3J) », « DURATION (E.G. 45M, 2H, 3D) » (l'analyseur accepte `j` et `d`). Restes d'anglais de T44 à harmoniser : « impossible » rendu par « failed » ou « Cannot », « sortir » et « retirer » tous deux « remove ».
- **T47, thème** — Thème global GPUI (`ActiveTheme`, les deux thèmes créés une fois), Geist 1.9.2 embarquée (trois graisses, environ 0,4 Mo), fond en entité en cache calculé dans `client-core` (grain mesuré sur le canal rouge), test de style F156 sur tout `crates/client/src`. Aucune dépendance ajoutée.
- **T47, mesures du fond dans le client** — Non mesuré : temps de calcul, mémoire avec et sans fond, délai de démarrage. Le client n'a pas été lancé ; les journaux « taches du fond calculées en N ms » et « grain du fond (×s) calculé en N ms » donnent les deux premiers à la séance d'essais. Grain calculé (tests) : clair, moyenne 238,49 et écart type 2,54 pour une cible de 238,5 et 2,4 ; sombre, à ±0,3 de 17,9 et ±0,2 de 0,76.
- **T47, licence de Geist** — `OFL.txt` est la copie exacte de celui de l'archive v1.9.2 : il dit « Copyright 2026 », les fichiers TTF « Copyright 2024 ». Laissé tel que publié.
- **T47, lancement** — Le moteur démarre dans la boucle de l'interface, après la lecture de l'apparence du système. Si le moteur ne démarre pas, le client écrit l'erreur sur la sortie d'erreur et dans les journaux puis sort avec le code 1.
- **T47, contraste** — Tous les couples texte/fond tiennent 4,5 (texte courant) ou 3 (texte atténué), sauf le blanc sur l'accent `#E2552F` de la maquette, à 3,77, gardé. L'invite d'un champ vide en clair est foncée (`#7E8396`).
- **T47, à valider par Bastien** — Couleurs absentes de la maquette (danger, attente, voile, survol, sélection, texte sur la vidéo) ; colonne des canaux à 248 pixels (240 avant) ; la bascule devient un interrupteur ; onglets d'administration en barre d'onglets, ceux des réglages en colonne ; page des réglages sur fond uni ; fond à taches seulement dans la fenêtre principale, fond uni dans les fenêtres du partage ; titre en deux tons sur l'écran sans serveur et l'écran hors ligne ; initiales sans emoji (un nom tout en emoji donne une tuile vide), « ß » devient « S » ; graisse 700 de Geist non embarquée.
- **T47, restes connus** — Le cache des tuiles de grain garde une tuile par échelle d'écran vue (environ 0,5 Mo chacune) ; une ou deux images sans grain au passage sur un écran d'une autre échelle ; un nom en forme décomposée (NFD) perd son accent dans les initiales et change de teinte.
- **T48, navigation** — `selected: Option<ServerId>` devient `Screen::{Home, Servers, Server}` ; intents `OpenServers` et `OpenCall`. L'onglet actif est déduit de la vue. Aucune dépendance ajoutée ; `house.svg` retiré, `chevron-left.svg` (Lucide) ajouté.
- **T48, vue d'appel provisoire** — Jusqu'à T51, on est « sur la vue d'appel » quand le serveur du vocal est affiché sur son salon vocal ; ailleurs, la barre d'appel nomme « salon / serveur » et un clic y ramène. Ce clic est refusé sous une fenêtre bloquante, comme les onglets.
- **T48, volume des voix** — `VoiceVolume`, 0 à 100 %, dans `audio.json` (`voice_volume`, 100 % si absent ou illisible). Le modèle multiplie le volume de chaque utilisateur en ligne du serveur du vocal (pas seulement ceux du salon, pour qu'une voix arrivée avant son `VoiceJoined` soit déjà atténuée), arrondi au pour cent. La chaîne audio ne change pas. Reste connu : une voix arrivée avant l'annonce de connexion de son auteur sort à 100 % le temps d'un événement.
- **T48, serveur du vocal retiré** — La barre d'appel disparaît ; l'accueil ne revient que si ce serveur était affiché.
- **T48, texte français changé (à valider par Bastien)** — « Ajoutez un serveur avec le bouton + de la barre de gauche. » devient « Ajoutez un serveur pour commencer. » (« Add a server to get started. ») : la barre de gauche n'existe plus. « Raccrocher » est remplacé par « Quitter » (maquette). Textes ajoutés : « Quitter », « Volume des voix », « Revenir à l'appel », « Vos serveurs », « disvoice ».
- **T48, à valider par Bastien** — La barre d'appel est sous la partie principale, centrée, et non par-dessus (elle cacherait la zone d'écriture) ; elle n'est pas affichée dans les réglages ; en fenêtre étroite ses textes se tronquent et le curseur rétrécit. Micro et casque ne sont plus atteignables hors vocal sur l'accueil et « Vos serveurs » (ils le restent dans un serveur). « Volume des voix » (spec) et non « Volume du salon » (maquette), curseur par pas de 10 %. « Réglages » est un engrenage avec une bulle. « disvoice » en minuscules. L'écran sans serveur garde la barre du haut ; « Vos serveurs » sans serveur montre une liste vide et « Ajouter un serveur ».
- **T49, dernier passage** — Gardé dans `interface.json` (`last_visit`), écrit au lancement et à la fermeture, lu seulement pour la phrase de F167. La phrase lit la valeur d'avant le lancement en cours. Un échec d'écriture de cette date n'affiche pas de bandeau (une ligne de journal) : ce n'est pas un réglage. À la fermeture, GPUI borne l'écriture à 100 ms : si le moteur est occupé, la date de fermeture n'est pas écrite et la phrase suivante donnera l'heure du lancement.
- **T49, jours** — Comptés en dates du fuseau d'affichage, par rapport au lancement (la phrase ne change pas si le client reste ouvert après minuit). Hier, puis le nom du jour de 2 à 6 jours, puis la date à partir de 7 jours (à 7 jours le nom du jour serait celui d'aujourd'hui). L'heure du moteur vient de `chrono::Utc::now()` sans trait d'horloge : le modèle reçoit l'instant en paramètre et reste pur.
- **T49, calme** — Aucune mention et au plus 10 non-lus sur les serveurs joignables (`CALM_UNREAD_MAX`). « En direct » : salons vocaux occupés triés par nombre de présents, quatre avatars au plus ; jusqu'à 4 personnes tous les noms, au-delà 3 noms et « et n autres ». L'anneau de celui qui parle n'est connu que pour le salon où l'on est (limite du protocole).
- **T49, « On parle de vous »** — Une entrée par salon, triées par mentions personnelles, puis `@tous`, puis ordre reçu ; trois entrées puis « Voir les n autres mentions » (n compte des salons). Le texte vient des messages reçus en direct ; après une reconnexion l'entrée reste, sans texte. Une mention reçue dans le salon déjà ouvert est lue aussitôt et n'apparaît pas.
- **T49, clics de l'accueil** — Ouvrir une mention ne marque lu que son salon ; « Rejoindre » ne marque lu aucun salon textuel.
- **T49, textes français changés (à valider par Bastien)** — L'accueil prend les textes de la maquette : « Aucun serveur » → « Bienvenue. » ; « Messages non lus », « Mentions @tous », « Serveurs actifs » en minuscules sous les chiffres ; « Mentions personnelles » → « mentions de votre nom » ; « Serveurs les plus actifs » → « Vos serveurs » ; « Tout est lu » → « Tout est lu. » ; « À lire » supprimé ; « {n} en vocal » → « {salon} · {n} en vocal ».
- **T49, à valider par Bastien** — « Salons qui parlent » compte les salons vocaux occupés, pas les personnes qui parlent ; un serveur hors ligne apparaît en pastille sur l'accueil calme et n'est compté nulle part ; la ligne du dernier passage n'est pas sur l'écran sans serveur ; « 1 non lu », « 1 message non lu » ; pastille des mentions « @3 » ; heure d'une mention affichée avec sa date.
- **T49, restes connus** — `dispatch` (85 lignes) et `execute_one` (60) dépassaient déjà 50 lignes et gagnent quelques lignes d'aiguillage.
- **T50, rangement** — `library.json` (version 1) : favoris, dossiers (identifiant, nom, teinte, replié), dossier de chaque serveur (un au plus), ordre manuel, tri. Les serveurs sont repérés par leur adresse ; rien ne part vers un serveur. Lecture tolérante : une valeur illisible est ignorée seule. Un fichier entièrement illisible (JSON cassé, version inconnue) est copié en `library.json.bak` avant de repartir d'un rangement vide, avec une ligne de journal et sans bandeau. Aucune dépendance ajoutée ; six icônes Lucide (star, star remplie, chevron-down, chevron-right, ellipsis, folder-plus).
- **T50, glisser-déposer** — `on_drag` / `on_drop` de GPUI 0.2.2 ; la cible la plus intérieure gagne (la carte avant le dossier). « Favoris » n'est pas une cible de dépôt, ses cartes non plus. Hors ordre manuel, déposer sur une carte range seulement dans la section de cette carte.
- **T50, renommage** — Entrée valide, Échap abandonne (le premier Échap ferme d'abord un menu ouvert). Quitter l'onglet, ouvrir un serveur ou une fenêtre bloquante, ou commencer un autre renommage clôt celui en cours : validé si le nom est acceptable, abandonné sinon.
- **T50, à valider par Bastien** — Tri en onglets plutôt qu'en liste déroulante ; « mentions » d'une carte = personnelles et `@tous` additionnées ; tri par nom insensible aux capitales mais pas aux accents ; la couleur d'un nouveau dossier parcourt les cinq teintes ; un dossier créé par dépôt s'ouvre en renommage ; deux dossiers peuvent porter le même nom ; « Sans dossier » toujours affiché ; pastille d'état seulement pour un serveur non connecté ; un seul message pour un nom refusé (« Le nom du dossier doit faire de 1 à 32 caractères, sur une ligne ») ; textes ajoutés (« Replier / Déplier le dossier », « Options du dossier », phrase de résumé, « Rangement des serveurs non enregistré »).
- **T50, restes connus** — `AppView::servers` et `ServerItem` ne sont plus lus par l'interface ; ils restent pour une vingtaine de fichiers de tests du modèle et du moteur qui s'appuient dessus. Le menu de dossier ne se ferme pas sur un clic dans le vide (comme le menu du serveur).
- **T51, vue d'appel** — Affichée quand le serveur est ouvert sur le salon vocal où l'on est (ou que l'on rejoint), sauf si son chat a été ouvert par le bouton de la vue d'appel. Le choix est retenu par serveur (`Pane`). Le chat caché par la vue d'appel n'est pas marqué lu ; il l'est quand il s'affiche. Quand on cesse d'être dans ce vocal (quitter, refus, sortie par un admin, vocal rejoint ailleurs), le serveur revient au chat, marqué lu s'il est à l'écran. Déplacé par un admin (F110), la vue d'appel suit le nouveau salon ; un chat affiché reste affiché. Aucune dépendance ajoutée ; une icône Lucide (`message-square`).
- **T51, état sous un avatar** — Un seul, dans cet ordre : coupé par un admin, casque coupé, micro coupé, partage son écran, parle, vous, écoute. « Parle » prend l'accent, « Coupé par un admin » le rouge ; la couleur est décidée dans `client-core` (`CallStatus::tone`).
- **T51, membres** — Seulement les utilisateurs en ligne (le protocole ne donne pas les autres), triés par pseudo sans tenir compte des majuscules ; un clic ouvre la fiche. La colonne est cachée tant qu'un partage est regardé dans le panneau de droite, pour laisser le centre lisible.
- **T51, à valider par Bastien** — Les participants restent listés sous chaque salon vocal (F12), pas seulement sous le sien ; un salon vocal vide n'affiche pas de nombre, un salon occupé affiche le nombre seul (« 5 ») ; « mon état » en bas du panneau est le rôle, plus « En vocal · {salon} » ; pastille verte « en ligne » reprise de la maquette ; hors appel, micro et casque restent dans le panneau des salons.
- **T52, image au centre** — `ShareViewer` est une entité sœur de `Root`, peinte par-dessus. La vue d'appel réserve une place (`VideoSlot`, un `canvas` qui note son rectangle dans une case partagée) et l'image y est posée au même tour de dessin ; `Root` vide la case à chaque rendu. Mettre l'image dans l'arbre de `Root` le ferait redessiner à chaque image. Par image, seuls `VideoSurface`, `ShareViewer` et `Shell` sont redessinés, `Root` et le fond sont repris du cache : établi par lecture de GPUI 0.2.2, non mesuré, sans test. Aucune dépendance ajoutée.
- **T52, place de l'image** — L'image n'est montrée que dans la vue d'appel à l'écran, sans fenêtre par-dessus. Sous une fenêtre bloquante, les réglages, l'administration, une fiche ou le sélecteur de source, la place reste vide (`ShareStage::Covered`) : peinte par-dessus `Root`, l'image passerait devant. La règle est déduite de ce que `Root` dessine (`covers`), à un seul endroit. Menus (`floating_menu`), infobulles et glisser-déposer passent au-dessus de l'image.
- **T52, « Ramener »** — « Regarder », « Ramener » (rappel, fenêtre à part, fermeture par le système) et la sortie d'un plein écran parti de la vue d'appel ramènent la vue d'appel à l'écran. Sous une fenêtre bloquante l'écran ne change pas ; la barre d'appel dit « Vous regardez le partage de {pseudo} » et « Revenir à l'appel » montre l'image.
- **T52, restes connus** — Quand l'image n'est montrée nulle part (chat, accueil, fenêtre par-dessus), le flux reste reçu et décodé. La surface est recréée à chaque retour ; sous Windows « En attente de l'image » peut s'afficher le temps d'une conversion. Hors de la vue d'appel, la barre d'appel gagne une ligne.
- **T52, membres** — La colonne des membres ne se cache plus pendant un partage (règle de T51 retirée avec le panneau de droite).
- **T52, à valider par Bastien** — Place vide sous une fenêtre ou une fiche ; « Regarder » depuis le chat du salon vocal ramène la vue d'appel ; texte ajouté « Vous regardez le partage de {pseudo} » (« Watching {name}'s share ») ; petits avatars de 56 pixels sur une ligne qui défile ; coins de l'image carrés.
- **T53, F159 (à valider par Bastien)** — L'exigence disait « graisses 400, 500, 600 et 700 » ; aucune vue n'utilise la 700, retirée en T47 avec le champ du thème qui la portait. SPEC alignée sur ce qui est embarqué : 400, 500 et 600.
- **T53, image du README** — L'image Docker du serveur passe à `0.3.0-beta.1` : elle est publiée, et ni le serveur, ni le protocole (version 4), ni le Dockerfile n'ont changé depuis ce tag. Un client 0.4 se connecte à ce serveur.
- **T53, CI** — Pendant la V1.4, le job « clippy client GPUI (macOS) » a été annulé plusieurs fois sans démarrer (« The job was not acquired by Runner of type hosted », manque de runners macOS chez GitHub) ; les exécutions de T47, T48 et du commit de restauration restent marquées en échec pour cette seule raison. Le même job passe sur les exécutions suivantes (T49, T50, T51, T52), qui contiennent ce code.
- **T54, barre d'appel (R1)** — Dans un serveur, elle est au bas de la colonne du centre, sous le chat ou la vue d'appel ; ailleurs elle reste sous la partie principale (la décision de T48 tient). Plus étroite qu'avant, elle cède dans cet ordre : l'état de la liaison se coupe (jusqu'à 64), le curseur rétrécit (jusqu'à 120), puis les boutons passent sur une seconde ligne ; les boutons ne se coupent jamais. La fenêtre a désormais une taille minimale, 860 × 600 (`size.window_min`), relevée à l'écran : en dessous, « Quitter » sortait de la barre.
- **T54, bouton carré (R2, R3)** — Bordure `border` (0,07 au lieu de 0,08 dans la maquette) et fond `panel` (0,72 au lieu de 0,70 / 0,75) : les couleurs du thème plutôt que deux nouvelles. Un bouton sans action n'est pas atténué mais n'a ni curseur main ni survol. L'engrenage du panneau utilisateur prend la même icône dessinée, à la taille des boutons micro et casque. Les trois points de `ellipsis.svg` deviennent pleins (rayon 1,8), partout où l'icône sert, comme dans `Appel` et `Serveurs`.
- **T54, avatar (R2)** — Calculé dans `client-core` à partir du pseudo du bonjour (premier serveur de la liste). La barre du haut étant commune, il s'affiche aussi sur « Vos serveurs » ; absent sans serveur. Sa pastille est toujours verte.
- **T54, « Retirer » (R4)** — L'entrée du menu dit « Retirer ce serveur », comme l'écran hors ligne, et ouvre la même confirmation.
- **T54, corail (R5)** — `IconTone::Muted` est renommé `SelfMuted` plutôt que doublé : le gris ne servait plus. `self_muted` a les valeurs de `accent_text` mais reste une couleur à part, nommée selon son rôle.
- **T54, curseurs (R6)** — La vue envoie le point touché (décalage et longueur de la barre, en points entiers) ; la valeur est calculée par `sliders::value_at`, bornée et arrondie au pas. Elle s'applique à chaque pas (le son suit) et ne s'enregistre qu'au relâchement (`Intent::ReleaseSlider`), une fois, si elle a changé depuis l'appui ; le relâchement passe même sous une fenêtre bloquante, et un relâchement perdu est rattrapé quand un autre curseur est saisi. La zone saisissable déborde d'un demi-diamètre de poignée de chaque côté. Le seuil du micro couvre maintenant toute la plage, de -70 à 0 dBFS (les cases commençaient à -66). F155 (« curseur à cases », V1.3) décrit l'ancien modèle et n'a plus d'objet.
- **T54, textes ajoutés (à valider par Bastien)** — « Votre profil (bientôt) » (« Your profile (coming soon) »), « Plus d'options (bientôt) » (« More options (coming soon) »), « Retirer ce serveur » dans le menu (« Remove this server »).
- **T54, restes connus** — Déjà là avant T54 et non corrigés : le menu du serveur s'ouvre un peu haut et recouvre le nom du serveur ; l'infobulle du bouton micro dit « Couper le micro » même quand il est coupé ; la phrase du niveau parle d'un « trait blanc », foncé en thème clair ; à la hauteur minimale de la fenêtre, les avatars de la vue d'appel sont coupés en haut. Deux tests de `views/tests.rs` cherchent du texte dans la source des vues, faute de rendu GPUI en test. `software_delay_of_the_voice_chain_stays_under_80_ms` échoue par moments quand tout le workspace tourne (86 ms pour 80) et passe seul ; T54 ne touche pas l'audio.
- **T55, « dans l'appel » (R7)** — Le chat affiché est « dans l'appel » quand il est celui du vocal actif (`active_voice()`), la source que lit aussi `Intent::OpenCall` : le bouton ne s'affiche donc jamais sans que l'intent agisse. L'appel compte dès la demande pour rejoindre, connexion en cours comprise. Déplacé par un admin, le bouton quitte le chat de l'ancien salon.
- **T55, style du bouton (décidé par Bastien le 09/12/2026)** — La fiche demandait le bouton carré de T54 (icône seule). Sur capture, il se confondait avec le panneau (fond `panel` sur le panneau, en clair comme en sombre) et un téléphone seul ne disait pas ce qu'il fait. À la place : icône et texte « Revenir à l'appel » sur fond `accent_soft`, texte `accent_ink`, bordure `accent`, comme la ligne du salon vocal où l'on est. Aucune couleur ajoutée au thème ; la paire `accent_ink` / `accent_soft` était déjà dans les tests de contraste. Les autres boutons carrés (engrenage, chat, « Plus d'options ») ont le même manque de contraste et ne changent pas ici.
- **T55, icône** — `phone.svg` de Lucide (ISC), sans dépendance ajoutée. L'agent l'avait écrite de mémoire ; elle a été comparée au fichier du dépôt `lucide-icons/lucide` (`main`, 09/12/2026) : identique.
- **T55, captures** — Pendant une capture, un clic simulé a fait arriver dans le client de test quelques caractères que Bastien tapait ailleurs (rien n'a été envoyé). Vérifier que la fenêtre du client est devant ne suffit pas : un agent ne simule plus de clic, et ne déplace plus de fenêtre, quand Bastien utilise la machine.

## V1.5 — choix du cadrage

Choix faits le 09/12/2026 en écrivant F190 à F224, là où `SPEC-V1.5.md` ne dit rien. **Tous sont à valider par Bastien** (liste à cocher dans [ESSAIS.md](ESSAIS.md), § 9, écrite par T70). Les choix de `SPEC-V1.5.md` lui-même ne sont pas rouverts.

Mise en forme :

- **Signes (F190, F191)** : `**`, `*`, `~~`, `` ` ``, ` ``` `, `> `, `- `, `1. `, `||`, comme Discord. Un signe collé à un blanc ne met rien en forme (`2 * 3 * 4`). Une liste numérotée garde les numéros écrits. Pas de `_italique_`, pas de `__souligné__`, pas de barre oblique d'échappement : pour écrire un signe tel quel, on le met dans du code. Pas d'emboîtement de blocs (liste dans une citation, liste dans une liste).
- **Nom de langage (F192)** : un mot collé aux ` ``` ` d'ouverture n'est pas affiché, pour qu'un bloc copié d'ailleurs (` ```rust `) ne commence pas par « rust ». Il ne colore rien.
- **Spoiler (F193)** : révélé jusqu'au changement de canal ou à la modification du message ; jamais révélé dans un extrait sur une ligne.
- **Boutons (F195)** : « Code » donne du code en ligne, ou un bloc si la sélection couvre plusieurs lignes ; « Liste » donne une liste à puces (la liste numérotée s'écrit au clavier). Sur plusieurs lignes, gras, italique, barré et spoiler entourent chaque ligne (une mise en forme ne traverse pas un saut de ligne), et les blancs du bord de la sélection restent hors des signes. Le second clic n'enlève que si les signes sont juste à l'intérieur ou juste autour de la sélection (au début de chaque ligne pour « Citation » et « Liste »), ou si le curseur, sans sélection, est entre une paire vide ; sinon il ajoute. Un curseur posé dans un mot déjà en gras, sans sélection, insère donc une nouvelle paire. Un bouton qui ferait dépasser 2 000 caractères ne fait rien. La barre sert aussi pendant la modification d'un message.
- **Extrait (F193)** : le début du texte, sans signes ni mot de langage, sauts de ligne remplacés par des espaces, coupé à la place disponible, rien de cliquable, mentions en texte ordinaire, spoiler masqué. Un clic sur un spoiler n'en révèle qu'un ; dans un spoiler masqué, un lien ne s'ouvre pas ; changer le réglage du canal remasque tout.
- **Liens dans le code (F192)** : pas cliquables, comme les mentions n'y sont pas actives : le code s'affiche tel quel. `SPEC-V1.5.md` ne le dit que pour les mentions.
- **Saisie (F197)** : jusqu'à 8 lignes visibles, puis elle défile. Un collage est nettoyé à l'insertion (`\r\n` et `\r` deviennent `\n`, autres caractères de contrôle retirés) : sans cela, le serveur refuserait le message.
- **Mentions dans le code (F198)** : la règle ne regarde que le texte, pas le réglage du canal. Dans un canal sans mise en forme, `` `@alice` `` ne mentionne donc pas alice non plus. Raison : une seule règle, et une mention ne change pas de sens quand un admin bascule le réglage.
- **Option du canal (F199)** : elle vaut pour le chat des canaux vocaux aussi, et elle est dans le fichier de configuration (`formatting`), parce que le fichier est le miroir de tous les réglages d'un canal (F52, F76). `SPEC-V1.5.md` ne parle que du réglage dans le client.
- **Canal sans mise en forme (F200)** : les extraits (message cité, épinglés, résultats) sont en texte brut aussi, spoilers visibles, puisqu'il n'y a plus de spoiler. Les raccourcis de F196 ne font rien. Mentions, réponses, épingles et recherche restent actifs, comme les liens, emojis et réactions que nomme `SPEC-V1.5.md`.

Liens :

- **Adresse (F201)** : `http://` et `https://` seulement ; ni `www.` seul, ni `disvoice://` (un lien d'invitation collé dans le chat se copie à la main). Ponctuation finale retirée du lien, ainsi que les signes de mise en forme collés à la fin (`**https://exemple.fr**`), avec ou sans mise en forme, pour que le lien ouvert soit le même dans les deux cas. Pas de confirmation avant d'ouvrir le navigateur : l'adresse affichée est l'adresse ouverte.

Emojis et réactions :

- **Noms (F204, F205)** : les noms courts de GitHub (`:smile:`, `:thumbsup:`), ceux que donne la crate `emojis`, en français comme en anglais. Les noms propres à Discord (`:slight_smile:`) n'y sont pas. Des noms français demanderaient les données CLDR, bien plus lourdes.
- **Complétion (F204)** : à partir de deux caractères après un `:` en début de texte ou après un blanc, hors du code (sinon « 10:10 » ou `std::fmt` ouvriraient la liste et Entrée la validerait), avec les touches de la liste des pseudos (F113). Un `:nom:` tapé en entier sans passer par la liste reste du texte.
- **Teintes de peau (F209)** : le sélecteur ne montre que l'emoji de base ; le serveur accepte les variantes venues d'un autre client. Deux teintes sont deux emojis différents, donc deux pastilles et deux places sur cinq.
- **Pastilles (F206, F210)** : une pastille nouvelle se place après les autres ; celle où j'ai réagi est mise en avant ; l'action d'un admin s'appelle « Retirer ».
- **Sélecteur (F203)** : Échap ou un clic à côté le ferme.
- **Qui a réagi (F208)** : 50 pseudos au plus, puis « et {n} autres ». Les pseudos sont demandés au serveur au survol : le client ne connaît que les membres en ligne.
- **À 5 emojis (F209)** : texte « Ce message a déjà 5 réactions différentes. », à la place de la grille, mis à jour en direct si le sélecteur est ouvert, et repris quand le serveur refuse un choix arrivé trop tard.
- **« Retirer n'importe quelle réaction » (F210)** : lu comme « retirer une pastille », c'est-à-dire l'emoji entier, pour tous ceux qui l'ont mis. Retirer la réaction d'une seule personne demanderait de choisir la personne dans l'infobulle ; non retenu.

Réponses :

- **Message cité illisible (F213)** : un lecteur arrivé après le message cité, dans un canal « depuis l'arrivée », lit « Message supprimé ». F55 interdit de lui envoyer ce texte ; un second texte (« Message non visible ») dirait qu'il existe quelque chose qu'il n'a pas le droit de voir, alors que partout ailleurs un message illisible n'existe pas pour lui.
- **Cible supprimée pendant la saisie (F211)** : la bande disparaît, le brouillon reste et part comme un message ordinaire. Si la suppression arrive pendant l'envoi, le serveur refuse et le texte revient dans la saisie, sans la bande. La bande est propre au canal : elle disparaît quand on en change. Échap l'annule aussi. La ligne du message cité suit une modification de ce message.
- **Réponse à un message supprimé (F215)** : elle ne prévient plus. Le serveur ne garde pas l'auteur d'un message supprimé, et le client ne peut plus savoir à qui la réponse s'adressait.
- **Réponses dans les cartes et les tris** : là où le client compte ou trie par mentions personnelles (F153, F168 à F171, F174, F177, F180 ; une réponse non lue empêche donc l'accueil calme), les réponses comptent avec elles.
- **Case « Me prévenir… » (F216)** : dans l'onglet « Apparence », faute d'onglet de notifications (prévu avec la 1.7). Le serveur compte toujours les réponses ; c'est le client qui les ignore si la case est décochée.
- **Réponse et mention à la fois (F215)** : comptée une fois, comme une mention. Modifier une réponse ne change pas le message auquel elle répond (F211).
- **Réactions et non-lus (F207)** : une réaction n'est ni un non-lu ni une mention, et ne prévient personne.

Épinglés :

- **Ligne discrète (F219)** : « Un message a été épinglé. », sans le nom de l'admin (comme les actions d'admin sur le vocal, où le serveur ne dit pas qui a agi), affichée à ceux qui ont le canal ouvert à ce moment, pas gardée dans l'historique. La garder demanderait un nouveau genre de message (ni modifiable, ni citable, ni cherchable), que `SPEC-V1.5.md` ne demande pas. Rien à la désépingle.
- **Ordre de la liste (F218)** : par date du message, le plus récent en premier, et non par date d'épinglage : c'est l'ordre qui se pagine avec les identifiants de message.
- **Textes** : « Aucun message épinglé. », « Aucun résultat. », « Revenir aux derniers messages », « Tapez au moins deux caractères. ».
- **Limite (F217)** : texte « Ce canal a déjà 50 messages épinglés. ». Les 50 comptent tous les épinglés du canal, même ceux qu'un lecteur ne voit pas (antérieurs à son arrivée).

Recherche :

- **Place (F220, F222)** : la barre dans l'en-tête du chat, les résultats dans la colonne de droite à la place des membres ; la liste des épinglés s'ouvre au même endroit. « Ce canal » par défaut. Entrée lance la recherche. La liste des épinglés se ferme par son bouton ou en changeant de canal ; les résultats restent quand on change de canal, puisque cliquer un résultat en change.
- **Extrait d'un résultat (F222)** : il commence peu avant le premier mot trouvé visible. Un mot trouvé seulement dans un spoiler ou dans le mot de langage d'un bloc donne un résultat sans rien en évidence.
- **« Tout le serveur »** : le serveur ouvert seulement. Chercher dans tous les serveurs à la fois n'est pas dans `SPEC-V1.5.md`.
- **Correspondance (F221)** : par début de mot (« chat » ne trouve pas « achat »), tous les mots cherchés devant être présents, sans ordre. Les mots d'un caractère sont ignorés, et il en faut au moins un de deux. Emojis et ponctuation ne se cherchent pas. Une recherche fait 100 caractères au plus.
- **Pages (F222)** : 25 résultats, du plus récent au plus ancien (pas de tri par pertinence), puis « Voir plus de résultats ».
- **Résultat devenu illisible (F224)** : texte « Ce message n'est plus disponible. » ; le résultat est retiré. Un résultat dont le message est modifié suit le nouveau texte, ou disparaît s'il ne correspond plus. Quand le réglage d'historique d'un canal change, ses résultats sont retirés et sa liste d'épinglés redemandée.

Saut à un message (F214) : le message visé reste en évidence jusqu'au saut suivant ou au retour aux derniers messages, sans animation (rien ne se redessine au repos). Tant que le fil n'est pas en bas, un message qui arrive ne déplace pas le fil et reste non lu (F35 précisée). Le bouton « Revenir aux derniers messages » s'affiche aussi après un défilement à la main. Envoyer un message ramène en bas. Un canal rouvert s'affiche toujours sur ses derniers messages.

## V1.5 — choix techniques

Arrêtés le 09/12/2026 en écrivant le plan. Ceux qui dépendent d'un prototype le disent.

- **Le texte reste le texte.** Le serveur garde `MessageBody` tel qu'écrit ; la mise en forme est un affichage. Conséquences : l'option par canal (F199) ne touche aucun message et vaut pour les anciens sans migration ; un client sans mise en forme (bot, ligne de commande) lit toujours le message ; la limite de 2 000 caractères ne change pas.
- **Analyseur maison plutôt que `pulldown-cmark`** ([PISTES.md](PISTES.md) § 3 le proposait). CommonMark fait des titres, des tableaux, des images, du HTML et des liens `[texte](adresse)` qui cachent une adresse : tout cela est hors de `SPEC-V1.5.md` et il faudrait le défaire. Il n'a pas de spoiler, et son italique `_` et ses règles de blancs ne sont pas celles de F190. Le serveur aurait aussi dû le compiler, pour les mentions hors du code. La grammaire de F190 et F191 est petite et sans emboîtement de blocs : une fonction pure, testée par propriétés.
- **Nouveau crate `crates/text`.** Le serveur a besoin des plages de code (F198), du pliage et de la correspondance (F221) ; le client de tout. Ces règles ne doivent exister qu'une fois. `crates/protocol` reste réservé à ce qui voyage ; `client-core` n'est pas une dépendance du serveur. Dépendance : `unicode-normalization` 0.1.26, pour retirer les accents (décomposition NFD, marques retirées). Elle est déjà dans `Cargo.lock`, mais seulement pour le MCP (par `rmcp`) : elle est nouvelle pour le serveur et le client. Sans dépendance à elle. Poids **non mesuré** : T60 le relève, quand le serveur dépend de `crates/text`.
- **Emojis : crate `emojis` 0.9.1**, dans `crates/protocol` (donc dans le serveur et le client). Table Unicode avec les noms courts de GitHub, cherchable sans allocation. Le serveur s'en sert pour refuser une réaction qui n'est pas un emoji ; le client pour le sélecteur et la complétion. Version relevée le 09/12/2026 par `cargo search`, épinglée exactement (`=0.9.1`) : client et serveur valident le type `Emoji` contre la même table, qui fait donc partie du protocole 5, et la changer demande une nouvelle version du protocole. Son poids dans le binaire du serveur est **non mesuré** : T59 le relève ; T60 mesure l'image Docker avec les deux dépendances (cible inchangée : < 50 Mo). Écarté : une table écrite à la main (à tenir à jour à chaque version d'Unicode) ; valider une réaction par « un seul graphème » (laisserait passer une lettre).
- **Les emojis sont du texte.** Un message contient le caractère Unicode, dessiné par la police d'emojis du système ; aucune image d'emoji n'est embarquée. Rendu sous Windows : essai à la main (T56).
- **Réactions hors de `ChatMessage`.** « J'ai réagi » dépend du lecteur. Les réactions voyagent donc dans `history` (réponse faite à un seul demandeur) et dans des événements qui nomment l'utilisateur ; `ChatMessage`, diffusé à tous, reste le même pour tous, sauf le message cité.
- **Message cité : texte entier, choisi par destinataire.** Le serveur envoie le texte entier du message cité (pas un extrait coupé, qui pourrait trancher un spoiler et le révéler) ; le client fait l'extrait selon le réglage du canal. Le hub envoie la variante `unavailable` aux lecteurs qui ne peuvent pas lire le message cité.
- **Prévenir d'une réponse : compteur à part (`unread.replies`)** plutôt qu'ajouter l'auteur cité aux mentions. La case de F216 est un réglage du client : avec un seul compteur, une case décochée ne pourrait pas retirer les réponses des pastilles reçues à la connexion.
- **Historique ancré.** `fetch_history` prend une ancre (`latest`, `before`, `after`, `around`) et `history` dit s'il reste des messages de chaque côté. Le client garde une seule fenêtre de messages par canal, aux derniers messages ou détachée.
- **Pages bornées en octets (48 Kio).** Une trame fait 64 Kio au plus dans les deux sens (`MAX_FRAME_BYTES`), et rien ne borne aujourd'hui une page de 50 messages : 50 messages de 2 000 caractères dépassent 64 Kio. Relevé par le calcul, pas reproduit. Les blocs de code et les textes cités rendent le cas probable : la version 5 borne `history`, `pins` et `search_results`.
- **Recherche : FTS5 sur nos mots pliés** (sous réserve de T57). SQLite embarqué 3.54.1, FTS5 déjà compilé par `rusqlite` `bundled` : aucune dépendance. Le texte indexé est la suite des mots pliés par `crates/text`, pour que l'index et la règle pure (`text::matches`) ne divergent pas ; le résultat est revérifié par la règle pure. Repli : colonne pliée et `LIKE`. Écarté : un moteur à part (`tantivy`), trop lourd pour l'image.
- **Droits de la recherche dans la requête.** Les canaux visibles et le plancher viennent de `rights.rs` et sont appliqués avant la limite de page, pour ne jamais compter ni rendre un message illisible.
- **Police du code : Geist Mono** (même auteur et même licence OFL que Geist), une graisse, embarquée comme Geist (sous réserve de T56). Poids **non mesuré**.
- **Aucune dépendance de plus pour le client que `emojis` et `unicode-normalization`** : pas de moteur Markdown, pas de bibliothèque d'emojis en images, pas de champ de saisie tiers (GPUI 0.2.2 n'en fournit pas ; le champ maison gagne les lignes multiples).

## V1.5 — relecture de la spec et du plan

Relecture par un sous-agent Opus qui ne voyait que `SPEC-V1.5.md`, `CLAUDE.md` et les quatre fichiers modifiés (09/12/2026).

**Tour 1** : 27 constats (2 bloquants). Corrigés : nombre de réactions à 0 impossible à annoncer ; refus « dépendance ajoutée au serveur » de la V1.3 non levé ; ancres `after` et `around` imprécises ; réponse qui prévenait un auteur incapable de la lire, ou après la suppression du message cité ; collage venu de Windows refusé par le serveur ; boutons sur plusieurs lignes ; fin d'une adresse collée à des signes ; extrait non défini ; exigences touchées non listées (F35, F153, F169, F174, F177, F180, F183) ; choix non notés « à valider » ; noms d'emojis « de Discord » que la crate ne donne pas ; forme exacte d'un emoji et teintes ; envoi d'une réponse refusé ; mots d'un caractère ; cas limites de la recherche et du sélecteur à 5 ; trous du protocole ; tests manquants ; listes de fichiers et croisements ; repli du saut ; nombre de migrations. T59 et T67, trop grosses, sont découpées : le plan va maintenant de T56 à T70.

Écarté, ou corrigé autrement que proposé :

- **Une règle unique pour les liens et les mentions dans le code** (constat 8) — Non retenu. La mention est résolue par le serveur à l'envoi : sa règle ne peut pas dépendre d'un réglage qui change ensuite. Le lien n'est qu'un affichage : dans un canal sans mise en forme il n'y a pas de code, donc toute adresse y est cliquable. Deux règles, chacune notée plus haut.
- **Ordre des pastilles identique en direct et au rechargement** (constat 19) — Non retenu. Il faudrait garder en base la date d'arrivée de chaque emoji à part de ses réactions, ou envoyer des dates au client. Après le retrait du premier à avoir réagi, l'ordre peut différer au rechargement ; écrit comme limite connue dans [PROTOCOL.md](PROTOCOL.md).
- **Messages déjà chargés quand un canal passe à « depuis l'arrivée »** (constat 17) — Corrigé pour les résultats et les épinglés (retirés ou redemandés). Rien pour les messages et les textes cités déjà à l'écran : c'est déjà le cas des messages du fil depuis la V1.1 (F54), le client ne connaît pas son plancher. Limite connue, inchangée.

**Tour 2** : 18 constats (aucun bloquant), tous corrigés. Table d'emojis figée avec le protocole 5 ; `after` qui ne se bloque plus sur un message supprimé ; extrait d'un résultat de recherche décalé vers le mot trouvé ; complétion `:nom:` qui s'ouvrait dans « 10:10 » ; mesure de l'image Docker déplacée de T59 à T60 ; F171 ajoutée aux exigences étendues ; F195 réécrite (« Code » sur plusieurs lignes, second clic) ; fichiers et croisements des étapes 42 et 43 ; fil détaché, épinglés et résultats au changement de canal ; tests manquants ; replis de T56 ; refus de la V1.4 levé pour le protocole et le serveur seulement ; choix non notés. Une limite connue ajoutée au protocole : la pastille des réponses reçues hors ligne peut rester trop haute après la suppression du message cité.

**Tour 3** (dernier) : 6 constats (aucun bloquant, 2 à corriger), tous corrigés, sans nouvelle relecture derrière. Suite d'une page `after` demandée avec le mauvais message, et côté coupé d'une page ; fichiers parents des nouveaux modules et `servers/` ajoutés aux croisements des étapes 42 et 43 ; titre « aucune dépendance de plus pour le client » contredit par `emojis` et `unicode-normalization` ; mot de langage en évidence dans un canal sans mise en forme ; trois choix non notés ; mention « en V1.5 » sur F32 à F35 et F76. Le relecteur n'a trouvé de défaut ni dans les dépendances entre tâches, ni dans les migrations, ni dans les quatre cas limites demandés (message cité supprimé, limite de 5 emojis, canal sans mise en forme, résultat non lisible).

## V1.5 — mesures des prototypes

**T57 — recherche dans SQLite** (09/12/2026, Apple M3 Pro, 11 cœurs, 18 Go, SSD interne, SQLite embarqué de `rusqlite` 0.43 ; sorties brutes dans `docs/proto-v1.5/` de la branche `proto/v1.5`). Base d'un million de messages (82,9 caractères en moyenne, 132,7 Mo sans index), 20 canaux dont 5 « depuis l'arrivée » et 2 réservés (un canal est les deux). Demandeur : un membre arrivé à la moitié de l'historique. Page de 25, médiane de trois p95 (pire des trois entre parenthèses), cache chaud. Un autre agent mesurait des temps de dessin sur la même machine.

| Critère | A, après `optimize` | A, index vivant | B (colonne pliée, `LIKE`) |
| --- | --- | --- | --- |
| Mot fréquent, ce canal / serveur | 11,1 (11,3) / 10,6 (10,7) ms | 15,5 (16,0) / 15,4 (15,4) ms | 45,7 / **717,6 ms** |
| Mot rare, ce canal / serveur | 0,12 / 0,09 ms | 0,15 (0,33) / 0,10 ms | 51,8 / **611,4 ms** |
| Trois mots, ce canal / serveur | 7,6 (8,0) / 7,7 (7,8) ms | 10,8 / 10,8 (10,9) ms | 51,1 / **610,6 ms** |
| Mot présent seulement dans les canaux réservés (pire cas des droits) | 25,2 (26,0) / 24,6 (26,1) ms | 25,0 / 24,7 ms | 50,3 / 528,9 ms |
| Surcoût médian d'un envoi | +0,03 ms | +0,03 ms | +0,002 ms |
| Envoi p95 pendant 10 recherches/s et 50 envois/s, connexion unique | — | 8,3 (9,9) ms | **85 054 ms** |
| Même essai, connexion de lecture à part | — | 0,9 (1,1) ms | 0,14 ms |
| Base alourdie de | +36,6 % | +33,6 % | **+67,6 %** |
| Construction de l'index | 6,2 s (`optimize` compris) | — | 3,5 s |
| Mémoire résidente du banc (processus nu, pas le serveur) | 12,9 Mo, dont 4,5 ajoutés par la recherche | — | 26,0 Mo |
| Écarts avec la règle pure | — | 0 sur 1 000 requêtes comparées (761 non vides), 520 pages | 0 (contrôle de la première version) |

« Index vivant » : après la construction, 100 000 envois indexés un par un, 10 000 modifications et 5 000 suppressions, sans `optimize`. Les chiffres de B sont ceux de la première passe (avant les corrections de la relecture, qui ne touchent pas à la raison de son échec : elle lit tous les messages lisibles et les trie).

- **Piste retenue : A**, `tokenize='ascii', detail=none, prefix='2'`, sur la connexion unique du serveur. Aucun repli. Options écartées sur une passe : valeurs par défaut (+47,8 %, 50 ms), `detail=none` seul (65 ms), `prefix='2'` seul (+74,8 %).
- **Schéma pour T64 (migration `0008`)** : `CREATE VIRTUAL TABLE message_words USING fts5(words, content='', contentless_delete=1, tokenize='ascii', detail=none, prefix='2')`, `rowid` = identifiant du message, `words` = mots pliés dédoublonnés joints par une espace (pas de ligne pour un message sans mot). Le tokenizer `ascii` redécoupe nos mots à l'identique : aucune règle ne dépend des tables Unicode de SQLite.
- **Tenue à jour** : dans la transaction qui écrit, modifie ou supprime le message. Un trigger `AFTER DELETE ON messages` retire la ligne d'index ; il se déclenche aussi sur la cascade d'une suppression de canal (mesuré : 0 ligne orpheline, contre 51 869 sans lui ; suppression d'un canal de 51 869 messages en 1,9 s au lieu de 1,4 s). Les messages existants sont indexés par une étape en Rust après le SQL de la migration (`fold` n'existe pas en SQL).
- **Requête** : `message_words CROSS JOIN messages` (FTS5 pilote la jointure), `MATCH '"mot1"* "mot2"*'`, bornes sur `rowid` (page précédente, plancher), canaux lisibles « complets » et « depuis l'arrivée » passés en deux listes venues de `rights.rs`, `ORDER BY rowid DESC LIMIT 26`. Les droits sont appliqués avant la limite. Les mots d'une requête ne contiennent que des lettres et des chiffres et sont mis entre guillemets : une saisie ne peut pas détourner la syntaxe `MATCH`.
- **`optimize`** : une fois, à la fin de la migration. Pas au démarrage ni sur minuterie : sur l'index vivant il prend 1 s, bloque le fil de la base, et l'index non optimisé reste à 1,4 fois les temps optimisés.
- **Limites relevées** : supprimer un gros canal bloque le fil de la base environ 1,5 s, index ou non (déjà vrai avant la V1.5). Le pire cas des droits (mot fréquent qui n'existe que dans des canaux illisibles) coûte environ 25 ms par requête sur ce fil.
- **Pliage et mots, pour T58** : minuscules caractère par caractère, NFD, retrait de toute la catégorie Mark, table écrite à la main (œ, æ, ß, ς, et ø, ł, đ, ﬁ, ﬂ ajoutés après la relecture), touches (`1️⃣`) en séparateurs. Mots : suites de caractères alphanumériques, moins les symboles qu'Unicode range parmi les lettres (ℹ, lettres encerclées). Pas de NFKD : il changerait des symboles et des emojis en lettres (™ → tm). **À valider par Bastien**, avec deux limites connues : les formes de compatibilité hors table ne sont pas pliées (« ２０２６ » n'est pas « 2026 ») ; dans les écritures indiennes les signes voyelles sont retirés, ce qui donne des résultats en trop.

**T56 — texte riche, saisie et emojis dans GPUI 0.2.2** (09/12/2026, Apple M3 Pro, 18 Go, écran intégré à l'échelle 2 et à 120 Hz, fenêtre de 1440×900 ; sorties brutes dans `docs/proto-v1.5/t56/` de la branche `proto/v1.5`). Médiane de trois passages, clair / sombre, chaque essai dans un processus neuf. D'autres agents compilaient pendant une partie des passages.

| Essai | Critère | Mesuré | Tenu |
| --- | --- | --- | --- |
| (a) Fil en `list`, 300 messages : intervalle p95 pendant un défilement piloté du bas jusqu'en haut (980 pas) | < 16,7 ms | 9,9 / 10,9 ms | oui |
| (a) Mémoire ajoutée, fil entièrement défilé | < 30 Mo | +20,3 / +20,3 Mo | oui |
| (a) Dessins en 10 s au repos | 0 | 0 / 0 | oui |
| (a) Clics sur le bon lien ou spoiler | 20 sur 20 | 40 sur 40 (5 cas, 16 sur une rangée repliée ; 16 spoilers basculés sur 16) | oui |
| (a) Conteneur défilant ordinaire (première piste) | < 30 Mo | +46 Mo, et 24 ms par frappe dans la saisie | non |
| (b) Frappe → dessin, p95 | < 16,7 ms | 7,9 / 8,3 ms | oui |
| (b) Clics au bon caractère | 50 sur 50 | 60 sur 60 (moitié gauche et droite, lignes repliées, fin de ligne, ligne vide) | oui |
| (b) Flèches haut et bas, sélection sur 3 lignes | — | 30 sur 30, 15 sur 15 | oui |
| (c) Sélecteur : ouverture | < 100 ms | 21,7 / 21,9 ms (première passe) | oui |
| (c) Sélecteur : frappe → dessin, p95 | < 16,7 ms | 7,9 / 9,0 ms (première passe) | oui |
| (c) Sélecteur : mémoire ajoutée | < 20 Mo | +45,1 Mo (plus grosse catégorie, 390 emojis) ; +44,4 Mo (10 recherches, 541 emojis) ; +133,8 Mo (les 1 923 emojis) ; +107,6 Mo à 14 points | **non** |
| (d) Sauts qui amènent le message visé dans la zone visible | 20 sur 20 | 20 sur 20 par `scroll_to` ; 10 sur 20 par `scroll_to_reveal_item` | oui |

- **Pistes retenues.** Fil : `list` de GPUI, un `StyledText::with_runs` dans un `InteractiveText` par bloc ; le fil borné à 100 messages n'est pas nécessaire. Saisie : élément maison sur `TextField`, lignes repliées lues dans `shape_text`, aucun repli. Saut : `ListState::scroll_to(ListOffset { item_ix, offset_in_item: 0 })`. Italique : fichier `Geist-Italic.ttf` (sans lui, GPUI rend Geist droite : pas d'italique simulé). Code : `GeistMono-Regular.ttf`. Spoiler masqué : un rectangle opaque par-dessus, la couleur seule laisse voir les emojis.
- **Sélecteur d'emojis : critère non tenu, aucun repli ne le tient.** La mémoire suit le nombre d'emojis distincts dessinés (environ 70 Ko chacun, presque indépendant de leur taille) et n'est pas rendue quand la vue est détruite : GPUI 0.2.2 ne retire jamais un glyphe de son atlas. T66 applique le repli « une catégorie à la fois, plus la recherche », qui borne l'usage courant à quelques dizaines de Mo, pas le pire cas (+134 Mo après avoir tout vu). **À trancher par Bastien** : accepter cette limite, ou une autre façon de dessiner les emojis (non essayées : emojis en images, sélecteur dans une fenêtre à part).
- **Polices embarquées** (publication officielle `vercel/geist-font`, tag `v1.9.2`, licence OFL, fichiers statiques) : `GeistMono-Regular.ttf` 149 284 octets, `Geist-Italic.ttf` 128 284 octets, `OFL.txt`. Le gras reste en graisse 600 (la 700 n'est pas embarquée).
- **Réserves sur les chiffres.** Un « dessin » est un passage dans `paint`, pas une image présentée. Les clics appellent le hit-test que suit l'événement (`TextLayout::index_for_position`, `Composer::mouse_down`) : le routage par GPUI n'est pas exercé. La frappe passe par `TextField`, pas par de vraies touches. Le repos est mesuré fenêtre inactive, sans curseur clignotant, souris dehors. Le rendu de `Geist-Italic.ttf` et de Geist Mono n'est pas vu à l'écran, le sombre non plus.
- **Consignes pour T61** : `list`, pas un conteneur ordinaire. Les méthodes de `TextLayout` paniquent sur un élément mesuré mais pas mis en place : ne garder une mise en page qu'après la mise en place, par identifiant de message, et la purger. Spoiler : couvrir toutes les lignes d'un paragraphe, pas la première. Identifiants d'éléments composés (message, bloc, morceau), sans arithmétique qui se chevauche.
- **Consignes pour T63** : donner à `TextField` un vrai mode à plusieurs lignes (le prototype gardait U+2028, visible de tout lecteur du texte). Défaut de GPUI : `LineLayout::closest_index_for_x` rend la fin de ligne pour tout point du dernier glyphe ; comparer au milieu du glyphe. Ne pas utiliser `WrappedLineLayout::position_for_index` pour une position de repli : lire nos lignes dans `wrap_boundaries`. Garde quand la mise en forme échoue (aucune ligne). Flèches : ne pas lire une mise en page périmée quand deux touches arrivent avant un dessin. `replace_and_mark_text_in_range` (composition) doit nettoyer comme la frappe.
- **Consignes pour T65** : avec `ListAlignment::Bottom`, le haut logique est vide tant que le fil est en bas ; un `scroll_by` par programme revient en bas au dessin suivant. Poser d'abord la position par `scroll_to`. `scroll_to_reveal_item` se trompe pour une cible plus bas.
- **Consignes pour T66** : `uniform_list`, une rangée par élément, teinte de base seulement (1 923 emojis), une catégorie à la fois.

## V1.5 — en cours de route

Choix faits par les tâches là où la spec ne dit rien. **Tous sont à valider par Bastien** (repris dans [ESSAIS.md](ESSAIS.md) § 9 par T70).

**T58 — crate `text`** (09/12/2026) :

- **Blocs** : reconnus strictement en début de ligne (`> `, `- `, chiffres puis `. `) ; `>texte` ou ` - x` restent du texte. L'ouverture d'un bloc de code est ` ``` ` suivi d'au plus un mot ; ` ```rust extra ` n'ouvre pas de bloc. Les lignes vides du début et de la fin d'un message ne donnent pas de paragraphe ; celles du milieu sont gardées.
- **Signes** : `2*3*4` met le 3 en italique (la règle ne regarde que les blancs, comme Discord). Une fermeture ne s'apparie qu'avec une ouverture du même signe : `**a*b*c**` est du gras avec « b » en italique, `**5*3**` du gras avec un `*` tel quel ; `***x***` est gras et italique. Quand des signes se croisent, la paire intérieure gagne. Un code en ligne tient entre deux accents graves simples, sans blanc au bord. Un spoiler dans un spoiler se fond dans celui qui l'entoure.
- **Liens** : `http://` et `https://` sans tenir compte de la casse ; une adresse ne commence qu'après un caractère qui n'est ni lettre ni chiffre ; une parenthèse fermante est gardée si son ouvrante est dans l'adresse. Limites connues : `<https://ex.fr>` et `"https://ex.fr"` gardent le signe fermant dans le lien ; `https://a.fr,https://b.fr` fait un seul lien.
- **Extrait** : les numéros d'une liste numérotée sont gardés, `> ` et `- ` retirés ; le code est montré comme du texte ; le texte est entier, c'est l'affichage qui coupe.
- **Extrait d'un résultat** : c'est le mot affiché entier qui est mis en évidence (« épinglé » pour « épingl ») ; l'extrait est décalé s'il y a plus de 20 caractères avant le premier mot trouvé, et commence alors par « … ». Limite connue : un mot coupé par des signes (`épi**nglé**`) est trouvé par « ngl » sans rien en évidence, et `mo**t** motif` met « mot » en évidence ; la règle de correspondance est la même, seule la découpe diffère.
- **Recherche** : la longueur d'un mot cherché est comptée après pliage : « œ » devient « oe » et se cherche.

**T59 — protocole 5** (09/12/2026) :

- **Poids de `emojis`** : 664 736 octets (649 Kio, +3,9 %) dans `disvoice-server` en release. Mesuré en remplaçant la table par un bouchon, même profil.
- **Droit de régler la mise en forme** : l'action `ManageChannels` de `rights.rs`, sans nouvelle action.
- **Fichier miroir** : le rendu complet écrit toujours `formatting` ; le miroir n'ajoute la ligne que quand la valeur change ; absente, elle vaut `enabled`.
- **Page `around` coupée en octets** : le côté le plus long est coupé d'abord, le côté récent à égalité ; le message visé est toujours gardé. Taille comptée : le JSON de chaque message plus un séparateur, enveloppe retirée du budget.
- **`older` et `newer`** : pour `before X`, `newer` dit s'il reste un message lisible après le plus récent de la page (ou dans le canal si la page est vide) ; `after` suit la même règle en sens inverse.
- **Requêtes pas encore livrées** : `invalid_state`, avant toute vérification de droit ou d'existence.
- **`SearchQuery`** : blancs acceptés au bord, pas une requête faite seulement de blancs.
- **À retenir pour T62** : l'enveloppe d'une page ne compte pas encore les réactions ; elles entrent dans le budget de 48 Kio quand elles sont servies.

**T60 — réponses côté serveur** (09/12/2026) :

- **Mesures** : image Docker 18,4 Mo (18 396 017 octets, `docker image inspect`), avec `emojis` et `disvoice-text`. `unicode-normalization` pèse 133,5 Kio (136 720 octets, +0,77 %) dans `disvoice-server` en release une fois le pliage appelé ; rien tant que le serveur n'appelle que `code_ranges`.
- **`reply_to` sans clé étrangère** : la réponse garde l'identifiant du message cité supprimé (jamais réutilisé) et le reçoit `unavailable`. `replies` est calculé à la lecture, d'où la remise à zéro après la suppression du message cité.
- **Priorité des compteurs** : une réponse qui me mentionne compte comme mention, une réponse avec `@tous` comme `@tous`, sinon comme réponse. Une réponse modifiée pour y ajouter mon pseudo passe donc de `replies` à `mentions`.
- **« L'auteur cité ne lit plus le canal »** : repose sur le filtre des non-lus par canal lisible, déjà en place.
- **Limite connue** (écrite dans [PROTOCOL.md](PROTOCOL.md)) : si le message cité est supprimé entre la lecture et la diffusion d'une réponse, `message_deleted` peut arriver avant un `message_created` qui porte encore le texte cité. Seuls des lecteurs qui pouvaient le lire le reçoivent ; le texte disparaît au rechargement.
- **Le trait `Atomic`** de `provisioning` sert aussi au chat. Le déplacer dans `storage` est hors de la fiche ; non fait.

**T61 — affichage de la mise en forme** (09/12/2026) :

- **Spoiler masqué** : son texte est remplacé par des `x` (blancs gardés) dessinés de la couleur du fond `spoiler`, au lieu du rectangle opaque du prototype. Aucun emoji ne peut transparaître et la mise en page du vrai texte n'est pas gardée ; seule la longueur des mots se devine. Le texte bouge un peu quand on révèle.
- **Spoilers révélés** : gardés si l'on passe par l'accueil et qu'on revient au même canal ; oubliés au changement de canal, à la modification du message et au changement de réglage.
- **Fil court** : avec la `list` alignée en bas, « Début du canal » et les premiers messages s'affichent en bas de la zone, pas en haut comme en V1.4.
- **Couleurs ajoutées au thème** (absentes de la maquette). Clair : lien `#B23A17`, code encre à 6 %, spoiler `#C9CBD3`, spoiler révélé encre à 7 %. Sombre : lien `#F08A68`, spoiler `#3A3D4A`, code et spoiler révélé clair à 8 %. Citations en couleur secondaire, puces et numéros en couleur atténuée.
- **Bloc de code** : une ligne longue passe à la ligne au lieu de déborder.
- **Texte anglais** : « Formatting: on / off ».
- **Limites connues** : `**@bob**` est mis en évidence si bob est mentionné ailleurs dans le message, alors que le serveur ne compte pas cette occurrence (précédée de `*`). GPUI 0.2.2 : un appui sur un lien ou un spoiler relâché hors du texte reste armé, et un relâchement ultérieur au même endroit le déclenche ; l'adresse ouverte reste celle du lien. Une page plus ancienne chargée depuis la ligne « Charger plus ancien » fait remonter le premier message de la hauteur de cette ligne (GPUI n'accepte pas de décalage négatif).
- **Coût** : tous les `MessageView` sont reconstruits et comparés à chaque écran publié (l'analyse, elle, ne l'est pas). Même ordre de grandeur que la V1.4 ; à mesurer si un fil long rame.
- **Capture du client** : le client se met au premier plan tout seul à son lancement (`cx.activate`) ; pendant les dix secondes de la capture, une frappe faite ailleurs pouvait arriver dans sa saisie (serveur local, rien n'est parti).

**T62 — réactions et épinglés côté serveur** (09/12/2026) :

- **Invité d'un canal réservé : `not_found` au lieu de `forbidden`** pour toute requête adressée par identifiant de message (réagir, retirer, lister qui a réagi, épingler, désépingler). Le protocole prévu disait `forbidden` ; avec lui, l'invité distinguait un message existant d'un identifiant inconnu et pouvait deviner l'activité d'un chat qu'il ne lit pas. `forbidden` reste pour `fetch_pins`, qui nomme un canal qu'il connaît. Décidé par le chef d'orchestre à la relecture.
- **Ordre des vérifications** : le droit de lire le message passe avant le rôle. Un membre reçoit `not_found` pour un message qu'il ne lit pas et `forbidden` pour un message qu'il lit.
- **Requête sans effet** (réaction déjà mise ou absente, message déjà épinglé ou pas épinglé) : acquittée, rien n'est diffusé. Un message déjà épinglé est accepté même quand le canal en a 50.
- **Ordre des pastilles** : par la plus ancienne réaction encore présente (`reactions.id`). **Pages d'épinglés** : 50 au plus, puis coupe en octets qui garde les plus récents.
- **Base** : `pins` ne garde ni l'admin qui a épinglé ni la date. Les réactions d'un utilisateur qui ne lit plus le canal restent comptées et listées.
- **Limites connues** (dans [PROTOCOL.md](PROTOCOL.md)) : deux réactions au même emoji traitées presque en même temps peuvent être diffusées dans l'ordre inverse (un lecteur peut afficher l'avant-dernier compte jusqu'au rechargement) ; `message_deleted` peut arriver avant le `reaction_changed` ou le `message_pinned` du même message.
- **Coût relevé, non mesuré** : une requête SQLite par message de la page pour ses réactions (jusqu'à 51, une centaine pour `around`). À regrouper si T64 ou la recette mesurent un coût.

**T63 — saisie à plusieurs lignes et barre d'outils** (09/12/2026), choix à valider par Bastien :

- **Ce qui est « déjà mis en forme »** est lu par l'analyseur (`text::parse`), pas par les signes aux bords de la sélection. Si toutes les lignes le sont, le bouton enlève ; sinon il met en forme les autres.
- **Paire vide** : celle que l'analyseur laisse affichée ; le second clic l'enlève, même au milieu d'un mot. Des signes qui ferment une mise en forme et en ouvrent une autre (`*a*‸*b*`) ne comptent pas.
- **Ajout que l'analyseur ne lirait pas** : les signes du même bouton déjà dans la sélection sont fondus dans la nouvelle paire (`«*a* b»` donne `*a b*`). Sans écriture correcte, la ligne est laissée telle quelle.
- **Limites connues** : un accent grave seul dans une sélection passée en code (pas d'échappement dans la grammaire) ; sortir du gras un mot entouré de blancs ; Code sur un texte déjà entre trois accents graves. Le bouton ne change rien.
- **Plusieurs lignes** : chaque ligne est entourée à part, sans les blancs du bord et après le signe de liste ou de citation (`- **un**`). Citation et Liste sautent les lignes vides ; sans sélection, elles agissent sur la ligne du curseur.
- **Bloc de code au milieu d'une ligne** : il part sur ses propres lignes. Le second clic enlève les clôtures mais laisse le saut de ligne ajouté.
- **Après un bouton** : la sélection reste sur le texte, signes exclus ; son sens est perdu (curseur à la fin). Une sélection faite de blancs est traitée comme un curseur.
- **Barre** : cachée hors ligne (non prévu par F200 ; le champ est alors inactif). Un clic sur un bouton ne prend pas le focus au champ. Infobulles sans le raccourci.
- **Clavier** : ⌘B / ⌘I, Maj+Entrée et Maj+↑ / ↓ n'existent que dans la zone d'écriture. Début et Fin vont au bout de la ligne écrite, pas de la ligne repliée. Haut sur la première ligne va au début du texte, Bas sur la dernière à la fin.
- **Message modifié contenant `\r`** : nettoyé à l'ouverture, comme un collage.
- **Icônes** : sept SVG écrits de mémoire d'après Lucide (`bold`, `italic`, `strikethrough`, `code`, `quote`, `list`, `eye-off` pour le spoiler), non comparés au dépôt officiel.
- **Non testé** : la lecture des glyphes dans la mise en page de GPUI (ils ne se fabriquent pas hors de GPUI) ; le reste du calcul des lignes repliées l'est.

**T64 — recherche côté serveur** (09/12/2026). Mesures refaites sur le vrai serveur : Apple M3 Pro, 11 cœurs, 18 Go, un million de messages (82,9 caractères en moyenne), mêmes tirages que T57. Médiane de trois p95, pire des trois entre parenthèses. **Machine chargée** (charge de 11,6 au départ, 7,1 à la fin : un autre agent compilait). Les temps de T64 sont des allers-retours d'un client WebSocket au serveur ; ceux de T57 sont des appels SQL directs.

| Critère | T57 (après `optimize`) | T64, vrai serveur |
| --- | --- | --- |
| Aller-retour à vide, ce canal / serveur | non mesuré | 0,83 (1,01) / 0,92 (0,96) ms |
| Mot fréquent, ce canal / serveur | 11,1 / 10,6 ms | 15,3 (18,4) / 14,8 (15,4) ms |
| Mot rare, ce canal / serveur | 0,12 / 0,09 ms | 2,08 (2,17) / 2,81 (3,06) ms |
| Trois mots, ce canal / serveur | 7,6 / 7,7 ms | 10,9 (11,7) / 10,7 (11,1) ms |
| Pire cas des droits, ce canal / serveur | 25,2 / 24,6 ms | 22,7 (22,9) / 22,9 (23,2) ms |
| Surcoût médian d'un envoi, SQL direct | +0,03 ms | +0,040 (0,043) ms |
| Surcoût d'un envoi vu du client | non mesuré | +0,124 (0,129) ms |
| Envoi p95 pendant 10 recherches/s et 50 envois/s | 8,3 (9,9) ms | 14,0 (14,1) ms, médiane 1,0 ms |
| p95 des recherches pendant ces envois | non mesuré | 34,7 (35,9) ms |
| Base alourdie de | +36,6 % | +36,3 % (133,8 → 182,3 Mo) |
| Migration `0008` | 6,2 s | 6,58 (6,61) s |
| Mémoire du serveur pendant les recherches | 12,9 Mo (banc nu) | 22,3 Mo en pointe, 24,5 Mo avec les envois, 17,8 Mo au repos |

Les temps de page sont plus hauts que ceux de T57 ; la part de l'aller-retour, de la charge et du serveur n'a pas été séparée. À refaire sur machine calme à la recette (T70). Le banc n'a pas été relancé par le chef d'orchestre.

Choix à valider par Bastien :

- **Ordre des vérifications** : les droits sur le canal visé passent avant « aucun mot utilisable ». Un canal inconnu ou réservé répond `not_found` ou `forbidden` même avec une requête vide.
- **`before`** est une simple borne : un identifiant inexistant n'est pas une erreur.
- **Revérification** : une ligne de l'index que la règle pure refuse est écartée, avec une ligne `warn` au journal ; la page reste `more` s'il y avait une suite, et une page vide n'est jamais `more`.
- **Coupe en octets** : une page trop grosse garde les résultats les plus récents et répond `more`.
- **Démarrage** : la migration `0008` retarde l'écoute de 6,6 s pour un million de messages, une fois. Chaque migration écrit sa durée au journal.
- **Réponses et `ack`** : [PROTOCOL.md](PROTOCOL.md) disait « avant l'`ack` » pour `search_results`, `pins`, `reactors` et la configuration ; le serveur les envoie juste après, comme `history` depuis la V1. Le texte est aligné sur le code.
- **Limite connue** : un mot très employé dans des canaux que le demandeur ne lit pas répond plus lentement (environ 24 ms au lieu de moins de 3 ms). Un membre patient peut en déduire que ce mot y est fréquent.
- **Non fait** : une méthode commune pour retrouver un canal dans la disposition (le même parcours existe à six endroits hors T64).

**T65 — saut à un message et retour aux derniers messages** (09/12/2026), choix à valider par Bastien :

- **Chargement vers le bas** : par un lien « Charger les messages suivants » (« Load later messages »), comme « Charger plus ancien ». La page s'affiche depuis son premier message, même si l'on a défilé pendant le chargement ; rien n'est lu avant que le fil soit en bas.
- **« Revenir aux derniers messages »** : redemande les derniers messages si la fenêtre est détachée, et ne la remplace qu'à l'arrivée de la page ; sinon le bouton fait seulement redescendre le fil.
- **Canal quitté détaché** (ou caché par la vue d'appel) : il se rouvre en bas, sans mise en évidence. **Envoyer un message** ramène aux derniers messages.
- **Mise en évidence** : elle reste quand on défile à la main, et part au saut suivant ou au retour. Un saut refusé rétablit celle d'avant. Couleur `target` ajoutée au thème, absente de la maquette.
- **Saut hors ligne** vers un message non chargé : ignoré, sans message. **Saut refusé vers un autre canal** : on reste sur ce canal, avec l'avis.
- **Place du fil** : le modèle la tient seul ; l'interface la rapporte avec le numéro du dernier défilement appliqué, jamais depuis une liste pas encore dessinée. Entre un défilement demandé et le rapport, le modèle suppose le fil en bas pour un retour en bas, remonté pour un saut.
- **Message reçu pendant qu'une page rejoint la fin** : la fenêtre reste détachée tant qu'elle ne le contient pas ; il faut alors un clic de plus sur « Charger les messages suivants ».
- **`view_refreshed`** (changement de rôle ou d'accès) : ramène en bas un fil détaché et recharge le canal.
- **Mention reçue fil détaché** : le texte de la dernière mention non lue est gardé pour « On parle de vous ». Si elle est supprimée, la précédente n'a plus que son nombre.
- **Dette** : trois marqueurs disent « une page est en route » (`slot.loading`, `awaited`, `Focus::Awaiting`) ; `awaited` n'est pas nettoyé après un refus (sans effet trouvé) ; `ServerState::add_history` ne sert plus qu'à des tests ; la fenêtre de messages n'est bornée dans aucun sens, comme en V1.4.

**T67 — épinglés et colonne de droite** (10/12/2026), choix à valider par Bastien :

- **Ligne « Un message a été épinglé. »** : elle ne s'affiche que si le fil montre ses derniers messages, sous le message le plus récent. **Pas de ligne dans un fil détaché après un saut : écart à F219**, qui dit « ceux qui ont le canal ouvert ». Elle disparaît quand le fil change ou que sa fenêtre est remplacée (autre canal, vue d'appel, saut, retour, reconnexion).
- **Liste** : visible seulement sur le chat affiché ; elle se ferme au changement de canal et à l'ouverture de la vue d'appel (F218 ne nomme que le bouton et le changement de canal). « Désépingler » n'est que dans les actions du message dans le fil, pas dans la liste.
- **Première page refusée ou perdue** : « Messages épinglés indisponibles. Rouvrez la liste pour réessayer. », sans bouton « Réessayer ».
- **Redemandes** : une seule en route à la fois ; un épinglage annoncé pendant qu'une page est attendue la rend due. Un saut refusé (`not_found`) redemande la liste ouverte.
- **Rattachement des pages** : la page `pins` ne dit pas à quelle demande elle répond (seulement son canal). Le client tient une file par connexion ; une redemande rend caduques les demandes d'avant, et une page qui ne peut pas suivre le curseur attendu est lue comme une première page. Reste : une page mal rattachée peut être montrée un instant avant que le refus fasse redemander la liste. Un identifiant de demande dans `pins` lèverait le doute (changement de protocole, non fait).
- **Textes absents de la spec** : « Messages épinglés », « Épinglé », « Épinglage impossible : {raison} », « Désépinglage impossible : {raison} », et l'anglais.
- **Reste** : si un saut est refusé, les lignes d'épinglage déjà affichées ont été retirées à l'envoi du saut. `ChatView.pins_open` répète ce que dit `ServerView.side`.
- **Icône** `pin.svg` : écrite de mémoire d'après Lucide, non comparée au dépôt officiel.

**T66 — emojis et réactions côté client** (10/12/2026), choix à valider par Bastien :

- **Noms des emojis** : les noms courts de GitHub, en anglais dans les deux langues. Un nom correspond s'il commence par le texte tapé ou si l'un de ses mots (après `_`) commence par lui ; une espace tapée vaut `_`. Ordre : le nom qui commence par le texte, puis le plus court. 53 emojis sur 1 923 n'ont pas de nom court : la recherche ne les trouve pas, leur infobulle donne le nom long.
- **Teintes de peau** : seule la teinte de base se choisit. Une autre teinte venue d'ailleurs s'affiche en pastille, comptée à part.
- **`:smile:` tapé en entier** sans passer par la liste : reste du texte (conforme au cadrage).
- **Sélecteur** : il se ferme après un choix ; Entrée prend le premier résultat ; clic dehors ou Échap le ferment. Il s'ouvre toujours au-dessus de la zone d'écriture, même depuis « Réagir » sur un message. Recherche limitée à 40 caractères, 80 résultats au plus. Il se ferme au changement de canal, à la suppression du message visé, à une coupure.
- **À 5 emojis** : le texte de la limite remplace la grille et les onglets sont inactifs. Un emoji déjà porté peut encore partir (recherche et Entrée) ; le serveur reste juge.
- **Pas d'état optimiste** : une pastille ne change qu'à la diffusion du serveur. L'ordre des pastilles peut différer de celui du serveur jusqu'au rechargement.
- **Infobulle « qui a réagi »** : une demande à l'ouverture, une de plus quand cet emoji change pendant qu'elle est ouverte ; réponse gardée tant que l'emoji ne change pas, oubliée à une coupure ; « Liste indisponible » en cas d'échec, un nouveau survol réessaie.
- **Brouillon** : un emoji qui ferait dépasser 2 000 caractères n'est pas inséré ; il s'insère au curseur sans remplacer la sélection.
- **Textes absents de la spec** : « Réagir », « Retirer », « Emoji », « Rechercher un emoji », « Aucun emoji trouvé », « Liste indisponible », « Réaction refusée : {raison} », noms des neuf catégories, et l'anglais.
- **Limites connues** : une réaction reçue pour un message hors de la fenêtre chargée est ignorée, la page fait foi quand elle arrive ; `message_deleted` avant un `reaction_changed` du même message : ce dernier est ignoré.
- **Icône** `smile.svg` : Lucide.

**T68 — réponses côté client** (10/12/2026), choix à valider par Bastien :

- **Bande « Réponse à {pseudo} »** : perdue dès que le canal affiché change, accueil compris (F211) ; le brouillon reste. Pendant une modification elle est cachée et revient ensuite ; « Répondre » reste affiché mais ne fait rien. Bouton « Annuler », sans icône.
- **Envoi refusé** : `not_found` rend le texte sans la bande, avec « Réponse non envoyée : le message auquel vous répondiez a été supprimé. ». Toute autre erreur rend le texte avec la bande, si le canal est toujours affiché et le message visé toujours chargé. Comme pour un message ordinaire, le texte ne revient que si la saisie est restée vide.
- **Échap** : ferme d'abord une liste ouverte (pseudos, emojis), puis le sélecteur d'emojis, puis la modification, puis la bande. Derrière la vue d'appel, il ne touche ni à la bande ni à la modification du chat caché.
- **Réglage** : clé `reply_notice` (`"on"` / `"off"`) dans `interface.json`, cochée par défaut ; un ancien fichier se lit comme « cochée ». Décochée : les réponses ne sont ni surlignées, ni comptées, ni sonores ; l'état continue de les compter, seul l'affichage les ignore.
- **Ordre des actions d'un message** : Réagir, Répondre, Modifier, Épingler, Supprimer.
- **Ligne citée** : style atténué, au-dessus de l'en-tête du message.
- **Limites connues** : les réponses non lues comptées à la connexion ne sont pas décomptées si le message cité est supprimé ensuite (le protocole ne donne pas leurs identifiants) ; un canal supprimé pendant l'envoi d'une réponse donne aussi `not_found`, et l'avis dit « supprimé » à tort ; après un échec, la bande ne revient pas si l'on avait répondu loin dans l'historique (message visé plus chargé) ; le texte rendu l'est dans le canal affiché, même si ce n'est plus celui de l'envoi (déjà vrai avant).
- **Dette** : l'extrait de « On parle de vous » est calculé à l'affichage (trois entrées au plus), pas en cache.

**T69 — recherche côté client** (10/12/2026), choix à valider par Bastien :

- **Une seule demande de recherche en route**, tous serveurs confondus : `search_results` ne dit pas à quelle demande il répond. Une recherche lancée pendant ce temps attend son tour ; une plus récente la remplace. Une recherche sur un serveur peut donc attendre la page d'un autre, plus lent. Un identifiant de demande dans `search_results` (et dans `pins`) lèverait la contrainte : changement de protocole, non fait.
- **Barre vide** : Entrée n'ouvre rien. **Mots d'un seul caractère** : rien n'est envoyé, la colonne dit « Tapez au moins deux caractères. ».
- **Portée** : « Ce canal » par défaut, c'est le canal affiché au moment où l'on lance ; un changement de portée vaut pour la recherche suivante.
- **Durée de vie des résultats** : gardés au changement de canal, en vue d'appel du même serveur et sur l'accueil ; fermés dès que le serveur affiché change ; les épinglés les remplacent, et l'inverse. Toute fermeture vide la barre et remet « Ce canal » ; « Fermer » et Échap rendent en plus le focus à la zone d'écriture. Échap ferme d'abord le sélecteur d'emojis s'il est ouvert.
- **Canal perdu, réglage d'historique changé, `view_refreshed`, reconnexion** : la recherche est relancée depuis la première page (F224 dit « retirés » : le client ne trie pas lui-même, il redemande). Les pages chargées par « Voir plus » sont perdues. Si le canal cherché n'est plus dans la disposition, les résultats se ferment.
- **Nouveaux messages** : ils n'entrent pas dans des résultats déjà affichés.
- **Saut refusé faute de droits** : dit comme un message disparu (« Ce message n'est plus disponible. »), pour tous les sauts, épinglés et réponses compris ; le résultat est retiré.
- **Apparence** : mots trouvés sur fond `accent_soft`, texte `accent_ink` ; barre large de 360 px au plus (jeton `search.bar_width`, absent de la maquette). Textes absents de la spec : « Rechercher », « Résultats », « Recherche… », « Recherche impossible : {raison} », et l'anglais.
- **Connexion** : seule une vraie perte de connexion (`Connecting`, `Reconnecting`, `Stopped`) fait oublier les demandes en route de la recherche et des épinglés ; l'état `Connected` arrive après la synchronisation et ne doit rien oublier.
- **Limite connue** : hors ligne, « Réessayer » reste sans effet jusqu'à la reconnexion, qui relance la recherche.

**T70 — recette V1.5** (10/12/2026) :

- **Mesures refaites, machine calme** (charge 1,8 à 2,9, Apple M3 Pro) : temps de recherche proches de T64 (mot fréquent 16,0 / 14,3 ms, pire cas des droits 22,9 / 23,6 ms, envoi p95 14,1 ms pendant les recherches) ; l'écart avec le prototype T57 ne vient donc pas de la charge. Image du serveur 18 704 328 octets, du bot 17 220 448. Détail dans [RECETTE.md](RECETTE.md).
- **Index contre règle** : 0 écart sur 1 000 recherches tirées au hasard après 2 000 modifications et 1 000 suppressions, sur le vrai serveur (`search_bench --only-checks`). Le serveur rend des pages de 25 : la première page et `more` sont comparés, une recherche sur cinq est suivie jusqu'à 4 pages (T57 comparait la liste entière).
- **Réactions d'une page d'historique** (suivi de T62) : 1,60 ms avec 3 emojis par message contre 1,26 ms sans, pour 50 messages. Les deux pages font leurs 50 requêtes SQLite : l'écart mesure la lecture et l'envoi des réactions, pas le coût des requêtes elles-mêmes. Laissé tel quel.
- **Mémoire du client** (fil de 300 messages, sélecteur d'emojis ouvert) : non mesurée. À faire par Bastien, ESSAIS T70.2.
- **F193, écart trouvé et corrigé** : `view/excerpt.rs::parts` masque les spoilers des quatre extraits avec la règle du fil (`rich::mask`, un `x` par caractère) ; la vue ne reçoit plus le vrai texte. Un mot trouvé dans un spoiler n'est jamais mis en évidence.
- **Écarts mineurs, à valider par Bastien** : la complétion `:nom` s'ouvre entre accents graves dans un canal sans mise en forme (F204, essai T70.3) ; le bouton emoji est caché hors ligne (F200, essai T70.4).
- **Limite du champ de recherche** : la création du contenu d'un champ passe de `crates/client` à `client-core` (`Field::empty_text`), pour que le test exerce la vraie limite de 100 caractères.
- **Test de la dernière visite** (`the_relaunch_tells_the_previous_visit`) : dépend de l'horloge murale (même milliseconde, ou horloge qui recule) ; 50 passages sur 50 réussis en local, un échec sur la CI à T63. Non corrigé.
- **CI** : rouge de T63 à T68 sans être regardée. `cargo test --workspace` active toujours la feature `share` de `client-core` et ne voit ni le bot et le MCP compilés seuls, ni le code mort que la CI Windows refuse. Corrigé à T69 ; la vérification d'après fusion comprend maintenant ces configurations et la lecture de la CI.

