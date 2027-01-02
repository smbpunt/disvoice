# Disvoice V1.17 — Décisions

## Analyse du 01/01/2027

Trois sous-agents, en lecture seule ; essais sur de vrais serveurs 0.14, 0.15 et 0.16 en local.

- **Releases** : 24 publiées, toutes en préversion ; ni `latest` ni `stable` sur Docker Hub ; `releases/latest` ne mène à rien. Le `.dmg` manque à deux versions.
- **Protocole** : 16 mises à jour sur 24 ont bloqué les anciens clients ; 10 de ces 16 changements auraient pu être compatibles (jugement d'après les diffs).
- **Fichier** : option facultative absente, le serveur démarre et ne l'écrit pas ; ligne de `[defaults]` absente aussi de la version synchronisée, il ne démarre pas ; passage de 2 à 3, fichier copié en `.v2` puis régénéré, commentaires perdus.
- **Base** : aucune copie avant migration ; une base plus récente est ouverte sans un mot.
- **Défaut** : dossier de configuration en lecture seule et bloc sans `id`, un canal de plus à chaque démarrage.
- **Signature** : un membre ne signe que le défi ; un serveur malveillant pourrait relayer celui d'un autre (lu dans le code, attaque non essayée).

## Choix de Bastien, le 01/01/2027

- **D84** — `main` reste la branche de développement, `stable` s'ajoute. Écarté : `main` stable et `develop`, qui demandait de changer tout l'outillage.
- **D85** — Versions de développement en `-beta.N`, tags mobiles `beta` et `stable` (plus `latest`).
- **D86** — Lien « dernière version » de GitHub pour la stable, préversion mobile `beta` pour le développement. Les tags mobiles attendent le `.dmg`.
- **D87** — La `0.17.0` ne contient que ce chantier ; les invitations passent en 1.18, les versions suivantes se décalent d'un numéro.
- **D88** — Compatibilité garantie avec la stable précédente ; rupture annoncée une stable à l'avance. Écarté : capacités négociées, versions majeure et mineure.
- **D89** — Signature corrigée dans le protocole 18, pour ne pas faire une rupture de plus.
- **D90** — Le serveur complète le fichier TOML tout seul. Écarté : valeurs en mémoire seulement, régénération depuis le modèle. Trois copies de la base gardées.
- **D91** — Passage en stable après les essais essentiels et quelques jours d'usage sans défaut bloquant.
- **D92** — Rien à préserver des bêtas d'avant la `0.17.0` : la garantie commence avec elle.

## Choix pris pendant le développement

À valider par Bastien ; aucun ne bloque.

- **X258** (T287) — Si la plus haute version est retirée de GitHub, les tags mobiles restent où ils sont au lieu de reculer.
- **X259** (T287) — Un fichier déjà publié dans une version numérotée n'est jamais remplacé ; une relance ajoute seulement ce qui manque.
- **X260** (T287) — Les notes générées partent de la version précédente du même genre. La `0.17.0` n'en a pas : son texte s'écrit à la main (T294).
- **X261** (T285) — Une liste de `[defaults]` ajoutée ne cite que les rôles présents dans le fichier, sous leur nom du fichier. Un rôle absent n'est pas cité : la liste se ferme plutôt que d'ouvrir un droit à un autre.
- **X262** (T285) — Une option sans valeur de départ (quota, clé du programme de musique, adresse annoncée) n'est jamais ajoutée seule : le commentaire de sa section la cite.
- **X263** (T283) — Un proxy qui déchiffre le TLS avec un autre certificat que celui du serveur empêche toute connexion (F625). Il doit laisser passer le TCP tel quel, ou porter le certificat et la clé du serveur.
- **X264** (T283) — Une valeur à deux états (activé ou non, coupé ou non…) n'en reçoit jamais une troisième : on ajoute un champ à côté. Liste dans `PROTOCOL.md`.
- **X265** (T283) — Conséquences d'un changement inconnues du client : il ne propose pas de confirmer.
- **X266** (T284) — Le refus d'une base trop récente propose la copie la plus récente que ce serveur sait ouvrir, jamais une sauvegarde `disvoice-*`.
- **X267** (T284) — Remettre une copie efface du disque, au premier démarrage, les fichiers envoyés depuis : le message et le README demandent de copier d'abord tout le dossier de données.
- **X268** (T286) — Un fichier sans droit d'écriture est respecté, même si son dossier permettrait de le remplacer ; un fichier monté seul n'est pas réécrit sur place, une coupure le laisserait tronqué.
- **X269** (T286) — Un bloc retiré dont l'`id` n'a jamais pu être écrit garde son canal, avec un avertissement : ce peut être un renommage.
- **X270** (T288) — Une requête sans aucun champ, ou avec les valeurs déjà réglées, répond `ack` après le contrôle du droit, sans rien écrire ni annoncer.
- **X271** (T288) — Une liste (domaines, liens du profil, rôles d'une action) est un seul réglage, remplacé en entier ; le serveur qui ajoute un genre d'élément garde ceux que l'ancien client ne connaît pas.
- **X272** (T289) — Un rôle d'un genre inconnu garde ses droits quand l'admin coche un autre rôle dans la même liste.
- **X273** (T289) — Un message d'un type inconnu affiche « Message non pris en charge : mettez l'application à jour pour le lire », sans copie ni modification ; un statut inconnu s'affiche « En ligne ».
- **X274** (T289) — Une fonction absente d'un serveur plus ancien se décidera dans `ServerState` ; aucune n'existe encore, seule la règle est écrite (`PROTOCOL.md`).
- **X275** (T290) — Le programme répond `internal` à une demande inconnue plutôt qu'une raison nouvelle : le serveur connaît déjà sa version par `auth`.
- **X276** (T290) — Seuls les cas de version sont dits une fois au journal ; une clé non déclarée l'est à chaque essai, l'admin étant en train d'installer.
- **X277** (T291) — Une option facultative retirée par l'admin est retenue, et jamais remise, même par une version suivante.
- **X278** (T291) — Sans version synchronisée lisible, la base complète aussi les lignes absentes de `[defaults]` ; avant, le serveur refusait de démarrer.
- **X279** (T291) — L'adresse d'écoute et les deux ports absents restent refusés ; une option sans valeur (quotas, clé de la musique, adresse annoncée) n'est pas écrite.
- **X280** (T291) — Un champ inconnu reste refusé, même laissé par un serveur plus récent : la lecture stricte attrape les fautes de frappe. Le message dit quoi faire.
- **X281** (T292) — L'ordre des droits d'un rôle ne dit rien : le serveur garde celui de l'admin.
- **X282** (T292) — Les fichiers figés d'une stable ne changent plus après son tag ; jusque-là, on relance `scripts/freeze.sh` autant qu'il faut.
- **X283** (hors plan) — Un `disvoice.toml` réservé le reste, même si son propriétaire ne peut plus le lire parce que le serveur n'a pas pu le lui laisser : un avertissement dit quoi faire.
- **X284** (hors plan) — La dernière milliseconde entre la relecture de `disvoice.toml` et son remplacement reste ouverte : trop rare pour un échange de fichiers propre à chaque système.
