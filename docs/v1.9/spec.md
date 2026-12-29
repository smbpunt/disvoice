# Disvoice V1.9 — Spec fonctionnelle (choix arrêtés)

Ce fichier rassemble les choix fonctionnels de la V1.9, arrêtés avec Bastien le 21/12/2026. Les exigences numérotées restent à écrire dans `docs/v1.9/requirements.md`, les tâches dans `docs/PLAN.md`.

La V1.9 porte sur les **aperçus de liens** : sous un message, titre, description et miniature du lien, comme sur Discord ou Slack. Elle ne touche ni au vocal, ni à la vidéo, ni au partage d'écran. Elle révise le principe « aucun service tiers contacté » de `docs/SPEC.md` et l'exigence F202 (« aucun aperçu n'est chargé »).

## Consigne pour les agents

Lis d'abord `CLAUDE.md` et ce fichier. Ce qui n'est pas écrit ici n'est pas dans la V1.9. Aucune compatibilité ascendante à prévoir (protocole, base, configuration). L'ordre de livraison des tâches est laissé à l'agent de planification. Principe général voulu par Bastien : **comportement normal et logique, comme Discord ou Slack, avec la main laissée à l'admin et à chaque membre** ; et **l'adresse IP d'un membre ne fuit jamais vers un site cité dans un message**.

## 1. Principe et portée

- **Le serveur charge la page**, jamais un client. Le client ne contacte jamais l'adresse d'un lien (F202 reste vraie pour lui). Le site ne voit que l'adresse du serveur.
- Les aperçus valent pour les **canaux et pour les messages privés** (MP et groupes). Le serveur lit déjà le texte d'un MP pour le stocker ; il contacte le site comme pour un canal.
- **Un seul aperçu par message** : celui du **premier lien** `http` ou `https` du texte. Un lien dans du code (F192) ne compte pas.
- Un canal dont la mise en forme est désactivée (F199) garde ses aperçus : les liens y restent actifs.
- **Aucun aperçu** dans les extraits (message cité, épinglés, résultats de recherche, « On parle de vous », notifications).

## 2. Ce que montre un aperçu

- **Page web** : nom du site, titre, description (3 lignes au plus) et miniature, lus dans les balises standard de la page (Open Graph, puis titre et description de la page). Sans titre, pas d'aperçu.
- **YouTube** : titre, chaîne et miniature, par l'oEmbed de YouTube. Un clic ouvre le navigateur, avec l'avertissement habituel avant d'ouvrir un lien. **Aucune lecture de la vidéo dans le chat** (voir « Hors V1.9 »).
- **Lien direct vers une image** (PNG, JPEG, WebP, ou GIF dont on garde la première image) : l'image s'affiche dans le chat, avec la visionneuse existante, à la place de la carte. Le lien reste dans le texte du message.
- Un clic sur le titre ou sur la carte ouvre le lien dans le navigateur, avec l'avertissement habituel.

## 3. Miniature et images

- Le serveur **télécharge l'image, la réduit, retire ses métadonnées et la sert lui-même**. Les clients ne chargent jamais d'image chez le site.
- Elle est comptée dans le stockage, sur une ligne « Aperçus de liens » de la vue du stockage, et **pas dans le quota d'un membre**. Elle disparaît avec le message (suppression, rétention d'un MP, purge).
- Limites : page lue sur 1 Mo au plus, 10 secondes au plus par chargement, 3 redirections au plus. Une image (miniature ou lien direct) ne dépasse pas la **taille maximale d'un fichier du serveur** (`max_file_bytes`, réglage de stockage existant), aucun nouveau réglage. Au-delà, pas d'aperçu.

## 4. Quand et comment l'aperçu apparaît

- Le message part tout de suite. L'aperçu s'ajoute **en direct chez tous** quand le serveur l'a obtenu, au bout de quelques secondes. S'il échoue (site lent ou en erreur, page trop lourde, sans titre, adresse refusée), **il n'apparaît jamais, sans message d'erreur**.
- Un même lien cité dans plusieurs messages réutilise le même aperçu pendant **24 heures** ; passé ce délai, il est rechargé au message suivant. L'aperçu d'un message déjà envoyé ne change plus.
- **Garde-fous du serveur** : voir le § 8 (Sécurité).

## 5. Lien dans un spoiler

- Un lien dans un spoiler `||…||` (F190) donne son aperçu, **masqué jusqu'au clic** sur ce spoiler : le même clic révèle le texte et l'aperçu (règle de F193). Titre et miniature ne fuient pas avant.

## 6. Retirer ou masquer un aperçu

- **L'auteur** du message peut retirer l'aperçu (croix sur l'aperçu) : il disparaît pour tous, le message ne change pas.
- **Un admin** peut retirer n'importe quel aperçu ; l'action s'affiche dans le bandeau de F134, comme les autres actions d'admin. Un retrait par l'auteur n'affiche rien.
- **Chaque membre**, pour lui seul : réglage client **« Masquer les aperçus de liens »**, sur le modèle de « Masquer les photos ». Les aperçus sont alors remplacés par rien (le lien reste dans le texte).
- **Un aperçu retiré le reste** : si l'auteur modifie son message (F33) sans changer le premier lien, l'aperçu ne revient pas. Si le **premier lien change**, l'ancien aperçu disparaît et le nouveau se charge comme pour un message neuf.

## 7. Serveur, administration, MCP

- **Réglages** : un interrupteur général (**activé par défaut**), une liste de **domaines autorisés** et une liste de **domaines interdits** (sous-domaines compris).
  - Liste autorisée non vide : seuls ses domaines ont un aperçu. Un domaine interdit l'emporte toujours. Une adresse du réseau local reste refusée quoi qu'on y mette.
  - Réglables **dans le fichier de configuration du serveur** et **dans le client** par un admin, appliqués à chaud ; même mécanisme que les autres réglages d'admin.
- **Vue du stockage** : une ligne « Aperçus de liens ».
- **Confidentialité** : les réglages et la documentation disent clairement que, quand les aperçus sont activés, le serveur contacte les sites cités dans les messages, et que l'adresse du serveur leur est visible.
- Le MCP lit et règle la configuration comme le reste ; il ne lit **aucun contenu d'aperçu**.

## 8. Sécurité

Le serveur ouvre des connexions vers des adresses choisies par n'importe quel membre, lit des réponses venues d'un site qu'il ne contrôle pas et traite des images qu'il n'a pas fabriquées : c'est la partie la plus exposée de la version. Tout ce qui suit est exigé, pas indicatif.

**Connexions sortantes (anti-SSRF)**
- Seulement `http` et `https`, ports **80 et 443**, aucune adresse avec identifiant (`utilisateur:mot-de-passe@`).
- Le nom est résolu **une seule fois** ; toutes les adresses obtenues sont vérifiées, et la connexion se fait sur l'adresse vérifiée, jamais sur une seconde résolution (contre le DNS rebinding). Chaque redirection (3 au plus) recommence la vérification entière.
- Refusées : boucle locale, réseau privé, lien local (dont l'adresse des métadonnées des hébergeurs cloud), partage d'opérateur (CGNAT), multicast, adresse non spécifiée, adresses IPv6 locales, et leurs écritures déguisées (IPv4 inscrite dans de l'IPv6, formes décimale, octale ou hexadécimale). Une adresse refusée ne se rattrape par aucune liste d'admin.
- Aucun cookie, aucun identifiant, aucun en-tête du membre n'est envoyé ; le serveur se présente comme Disvoice. Le proxy du système n'est pas utilisé sans réglage explicite.
- Les durées sont **totales** (connexion, envoi, lecture), pas seulement par étape : une réponse qui goutte à goutte est coupée. Les tailles sont comptées sur les octets réellement reçus, jamais sur l'en-tête `Content-Length`, et une réponse compressée est limitée **après** décompression.
- L'oEmbed de YouTube se demande à une adresse fixe écrite dans le code, avec le lien comme paramètre ; jamais à une adresse lue dans une page.

**Images**
- Le type se décide sur le **contenu**, pas sur `Content-Type` ni sur l'extension. Seuls PNG, JPEG, WebP et GIF (première image) sont acceptés ; le SVG est refusé.
- Les dimensions sont lues **avant** le décodage et plafonnées (nombre de pixels et mémoire de décodage bornés par le plan) : une image de 30 000 × 30 000 pixels toute petite en fichier ne se décode pas.
- Une image est **toujours réencodée** par le serveur ; les octets d'origine ne sont jamais conservés ni servis. Les métadonnées disparaissent avec.
- Le décodage tourne hors des tâches Tokio (règle de `CLAUDE.md`) et un échec ne fait jamais tomber le serveur.

**Texte d'une page non fiable**
- Titre, description et nom du site sont du **texte brut** : aucune mise en forme, aucun lien cliquable, aucune mention ni emoji actif dans la carte. Caractères de contrôle et de changement de sens d'écriture (bidi) retirés, espaces réduits, longueurs plafonnées (titre et description tronqués).
- La carte **n'ouvre jamais que l'adresse écrite dans le message**, jamais une adresse lue dans la page (`og:url` et équivalents ignorés). Le **domaine réel** du lien est affiché sur la carte, pour qu'un titre trompeur ne fasse pas passer un site pour un autre.
- La page n'est jamais exécutée ni rendue : pas de script, aucune ressource de la page chargée sauf la miniature, analyse du HTML bornée.

**Abus**
- Limites de débit **par membre** (aperçus demandés par minute), plafond de chargements **simultanés** pour le serveur et par domaine, file d'attente bornée : au-delà, on n'ajoute simplement pas d'aperçu.
- Les échecs sont mémorisés quelques minutes (même lien, même domaine) pour qu'un site mort ou lent ne soit pas martelé.
- Un seul aperçu par message et une miniature plafonnée en taille bornent déjà le stockage ; la purge des MP et la suppression d'un message retirent leurs miniatures.

**Ce qu'un membre apprend**
- Un échec ne dit **jamais pourquoi** (adresse locale, site lent, port fermé : même absence d'aperçu), pour que l'aperçu ne serve pas à sonder le réseau du serveur. Le détail n'existe que dans le journal du serveur, sans le contenu de la page.

## À trancher

- Aucun point bloquant. Les agents de planification précisent les détails d'écran dans les tâches ; Bastien ne les voit qu'à la recette.

## Hors V1.9

Lecture d'une vidéo YouTube dans le chat (la diffusion en commun relève du bot de la 1.14, qui pourra ajouter un bouton « Regarder ensemble » à l'aperçu YouTube), plusieurs aperçus par message, GIF animé en aperçu, aperçu avant l'envoi dans le champ de saisie, spoiler sur une image (« Plus tard »), aperçu des liens du profil, intégrations de services (tweets, dépôts, etc. au-delà des balises standard et de YouTube).
