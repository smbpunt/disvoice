# Disvoice V1.9 — Exigences numérotées

Écrites le 21/12/2026 à partir de `docs/v1.9/spec.md`, qui fait foi (le § cité entre parenthèses). Une exigence modifiée par une version suivante l'est dans le fichier de cette version (« Exigences modifiées »).

## Spécifications fonctionnelles V1.9

La V1.9 s'ajoute à la V1.8 et porte sur les **aperçus de liens** : sous un message, une carte (nom du site, titre, description, miniature) ou une image, obtenue par le serveur. Les choix techniques, le prototype et le découpage en tâches sont dans [PLAN.md](../PLAN.md) ; le protocole 10 y est décrit et entrera dans [PROTOCOL.md](../PROTOCOL.md) avec la tâche qui le code ; les choix de cadrage à valider sont dans [decisions.md](decisions.md). Le vocal, la vidéo et le partage d'écran ne changent pas. Les textes entre guillemets sont les textes français ; leur traduction anglaise est dans les catalogues (F187). « Lieu » désigne un canal ou une conversation ; « chargement » désigne une requête du serveur vers un site, redirections comprises.

Les exigences du § 8 (F402 à F428) sont **exigées, pas indicatives** : chacune porte la liste de ses tests, qui font partie de l'exigence.

### Exigences modifiées

- **F33 (étendue)** — Modifier un message dont le premier lien change remplace son aperçu ; sinon l'aperçu ne bouge pas (F397).
- **F34 (étendue)** — Supprimer un message supprime son aperçu et ses images (F389).
- **F61 (étendue)** — L'onglet « Apparence » gagne « Masquer les aperçus de liens », sous « Masquer les photos » (F396).
- **F76 (étendue)** — Le fichier de configuration décrit aussi les aperçus de liens (F398, F399).
- **F90, F262 (étendues)** — Le MCP lit et règle les aperçus de liens par la configuration, et lit leur poids ; il ne lit aucun contenu d'aperçu (F401).
- **F134, F135 (étendues)** — Le bandeau annonce aussi le retrait d'un aperçu par un admin (F395).
- **F202 (modifiée)** — « Aucun aperçu n'est chargé » ne vaut plus pour le serveur : il charge l'aperçu du premier lien (F381). Le reste est inchangé et renforcé : le client ne contacte jamais l'adresse d'un lien, ni aucune adresse lue dans un aperçu (F427).
- **F255, F256 (étendues)** — La vue du stockage a une ligne « Aperçus de liens » (F389).
- **F258, F368 (étendues)** — Une rétention, de canal ou de messages privés, retire aussi les aperçus des messages qu'elle supprime (F389).
- **F259, F260 (étendues)** — Les images d'aperçu comptent dans le quota total et dans l'alerte de stockage, jamais dans le quota d'un membre (F389).
- **F316 (modifiée)** — Dans une conversation dont il est participant, un admin retire l'aperçu du message d'un autre (F395) : c'est le seul droit qu'il y a en plus.
- **F330 (étendue)** — Le journal du serveur n'écrit rien du lien d'un message privé : ni adresse, ni domaine (F425). Aucun outil ne montre un aperçu d'une conversation.
- **F340, F367 (étendues)** — Les fonctionnalités annoncées par le serveur comptent les aperçus de liens ; désactivés, ils sont cachés, refusés et gardés (F399).
- Le principe « aucun service tiers contacté » de `docs/SPEC.md` devient : aucun, sauf les sites cités dans les messages, quand les aperçus sont activés (F400).

### Principe et portée (§ 1)

- **F381** — C'est le serveur qui charge la page d'un lien, jamais un client. Le site ne voit que l'adresse du serveur. Les aperçus valent dans les canaux et dans les conversations (messages privés et groupes), avec les mêmes règles.
- **F382** — Un message a au plus un aperçu : celui du premier lien `http` ou `https` de son texte, au sens de F201, hors code (F192). Dans un canal dont la mise en forme est désactivée, il n'y a plus de code (F200) : c'est le premier lien du texte, et les aperçus y restent actifs. Un message qui porte aussi des fichiers a son aperçu comme un autre. Le serveur décide du premier lien par une fonction de `crates/text`, la même que celle du client.
- **F383** — Aucun aperçu dans un extrait : message cité, liste des épinglés, résultats de recherche, « On parle de vous », notifications, dernier message d'une conversation. La recherche ne porte pas sur le texte d'un aperçu. La ligne de commande n'affiche pas les aperçus ; le bot ne donne jamais le texte d'un aperçu à son modèle de langage.

### Ce que montre un aperçu (§ 2)

- **F384** — Page web : une carte avec le nom du site (`og:site_name`), le titre (`og:title`, sinon `<title>`), la description (`og:description`, sinon `<meta name="description">`), trois lignes au plus, et la miniature (`og:image`). Seule une réponse `200` est analysée : une page d'erreur n'a pas d'aperçu, même avec ses balises. Sans titre, pas d'aperçu. Nom du site, description et miniature sont facultatifs ; une miniature qui échoue donne la carte sans miniature, sauf si elle dépasse une limite de F390 (alors pas d'aperçu). Une adresse de miniature relative se lit depuis l'adresse finale de la page. Les textes sont nettoyés et plafonnés (F416).
- **F385** — YouTube (liens de `youtube.com`, `www.youtube.com`, `m.youtube.com` et `youtu.be`) : la carte montre « YouTube », le titre, la chaîne et la miniature, obtenus par l'oEmbed de YouTube (F410). Si l'oEmbed échoue, pas d'aperçu : la page n'est pas lue à la place. Aucune lecture de la vidéo dans le chat.
- **F386** — Lien direct vers une image PNG, JPEG, WebP ou GIF (première image) : l'image s'affiche sous le message à la place de la carte, dans la boîte des images du fil (F240), et un clic l'ouvre dans la visionneuse existante, sans les actions propres à un fichier joint. Le lien reste dans le texte. Une image animée (GIF, WebP, PNG) donne sa première image. Ce sont les premiers octets de la réponse qui décident, pas son type annoncé : une signature d'image mène au traitement d'une image, tout le reste à celui d'une page.
- **F387** — Un clic sur la carte ou sur son titre ouvre une boîte « Ouvrir ce lien dans votre navigateur ? », qui montre l'adresse entière sous sa forme normalisée (F417), avec « Annuler » et « Ouvrir » ; Échap annule. C'est l'avertissement des liens de profil (F295). Les liens du texte d'un message s'ouvrent comme avant.

### Miniature et images (§ 3)

- **F388** — Le serveur télécharge l'image, la réduit, la réencode et la sert lui-même (F413). Une miniature tient dans 400 × 400 pixels et pèse 256 Kio au plus. Un lien direct vers une image garde en plus une version d'affichage, de 1 600 pixels de côté et 1 Mio au plus. Une image d'aperçu se télécharge par `GET /previews/<identifiant>` avec le jeton de session ; le serveur vérifie à chaque requête que le demandeur peut lire le message (F428). L'identifiant est tiré au hasard et ne dit rien du contenu.
- **F389** — Les images d'aperçu apparaissent sur une ligne « Aperçus de liens » de la vue du stockage. Elles ne comptent dans le quota d'aucun membre ; elles comptent dans le quota total et dans l'alerte de stockage. Quand le quota total est atteint, aucune image d'aperçu n'est enregistrée : une carte vient sans miniature, un lien direct vers une image n'a pas d'aperçu. Un aperçu et ses images disparaissent avec le message : suppression, rétention d'un canal, rétention ou purge des messages privés, canal supprimé, groupe supprimé. Aucun fichier ne reste sur le disque après coup, que le message ait ou non des pièces jointes.
- **F390** — Limites d'un chargement : page de 1 Mo au plus, 10 secondes au plus, 3 redirections au plus. Une image, miniature ou lien direct, ne dépasse pas `max_file_bytes`. Au-delà de l'une de ces limites, pas d'aperçu du tout : ni carte, ni image. Aucun nouveau réglage.

### Quand l'aperçu apparaît (§ 4)

- **F391** — Le message part et s'affiche tout de suite, sans attendre l'aperçu. Quand le serveur l'a obtenu, l'aperçu s'ajoute en direct chez tous ceux qui lisent le message, sans déplacer la lecture ; il voyage ensuite avec le message (historique, épinglés, saut à un message). En cas d'échec, rien n'arrive, à personne, auteur compris : ni message d'erreur, ni indication (F424).
- **F392** — Un lien déjà chargé avec succès depuis moins de 24 heures réutilise cet aperçu, sans nouveau chargement (jamais un aperçu retiré) ; passé ce délai, le message suivant le recharge. L'aperçu d'un message déjà envoyé ne change plus, sauf retrait (F394, F395) ou modification du premier lien (F397).

### Lien dans un spoiler (§ 5)

- **F393** — Quand le premier lien est dans un spoiler (F190), son aperçu est masqué jusqu'au clic sur ce spoiler : le même clic révèle le texte et l'aperçu, selon la règle de F193 (chez moi seulement, jusqu'au changement de lieu). Masqué, l'aperçu ne montre ni titre, ni miniature, ni domaine, et le client ne télécharge pas son image. Le client décide du masquage sur son propre document : il y cherche le premier lien dont l'adresse est celle de l'aperçu. S'il ne l'y trouve pas, l'aperçu est masqué tant que le message a un spoiler non révélé.

### Retirer ou masquer un aperçu (§ 6)

- **F394** — L'auteur d'un message retire son aperçu par une croix affichée au survol de l'aperçu : il disparaît pour tous, tout de suite ; le message ne change pas et ne passe pas « modifié ». Rien n'est annoncé. Le serveur efface alors les textes et les images de l'aperçu et ne garde que la marque du retrait.
- **F395** — Un admin retire l'aperçu de n'importe quel message qu'il peut lire, par la même croix : dans un canal, et dans une conversation dont il est participant (seule exception à F316). Une conversation dont il n'est pas participant n'existe pas pour lui (F330). L'auteur voit dans le bandeau de F134 « Un admin a retiré l'aperçu d'un de vos messages. », avec le son « Profil modifié par un admin ». Rien n'est gardé pour un auteur hors ligne. Un membre qui tente de retirer l'aperçu d'un autre est refusé. *Modifiée en V1.16.*
- **F396** — Réglage du client « Masquer les aperçus de liens », dans l'onglet « Apparence », décoché par défaut, pour moi seul et pour tous mes serveurs. Coché, aucun aperçu n'est affiché ni aucune de ses images téléchargée ; les liens restent dans le texte. Le serveur n'en sait rien.
- **F397** — Un aperçu retiré le reste. Quand un message est modifié (F33) sans que son premier lien change, rien ne bouge : l'aperçu reste, l'aperçu retiré ne revient pas, l'aperçu échoué n'est pas retenté (aucune connexion). Quand le premier lien change, l'ancien aperçu disparaît chez tous et le nouveau se charge comme pour un message neuf ; quand il n'y a plus de lien, l'aperçu disparaît.

### Serveur, administration, MCP (§ 7)

- **F398** — Trois réglages du serveur : « Aperçus de liens » (activés par défaut), « Domaines autorisés » et « Domaines interdits », vides par défaut. Un domaine vaut pour lui-même et pour ses sous-domaines. Liste autorisée non vide : seuls les liens de ses domaines ont un aperçu. Un domaine interdit l'emporte toujours, et s'applique à chaque requête du chargement (page, redirections, image). Une adresse refusée par F405 le reste quelles que soient les listes. Un domaine s'écrit sans schéma, sans chemin et sans port, en au moins deux parties ; il est gardé en minuscules et en ASCII (un nom accentué est converti). Le point final d'un nom d'hôte est retiré avant toute comparaison (`evil.example.` vaut `evil.example`). 100 domaines au plus par liste ; une entrée invalide est refusée avec « Domaine invalide. ». Un lien écrit avec une adresse IP n'appartient à aucun domaine.
- **F399** — Les trois réglages se changent dans le fichier de configuration (section `[link_previews]`) et dans le client, par un admin, dans un onglet « Aperçus de liens » du menu d'administration ; les deux s'appliquent à chaud et se tiennent à jour l'un l'autre, comme la banque de GIF. Un membre est refusé. Désactivés, les aperçus sont cachés chez tous, plus aucun n'est chargé, écrit, envoyé dans un message ni servi, et rien n'est effacé : réactivés, ceux qui existaient reviennent. Un changement de liste ne vaut que pour les chargements suivants ; les aperçus déjà affichés ne changent pas.
- **F400** — L'onglet « Aperçus de liens », le commentaire de la section dans le fichier de configuration et le `README.md` disent : « Quand les aperçus sont activés, le serveur contacte les sites cités dans les messages, messages privés compris. Ces sites voient l'adresse du serveur, jamais celle des membres. ».
- **F401** — Le MCP lit et règle les trois réglages par la configuration (`read_config`, `plan_config`, `apply_config`) et lit le poids de la ligne « Aperçus de liens » (`read_storage`). Aucun outil ne donne un titre, une description, une image ou un lien d'aperçu.

### Sécurité : connexions sortantes (§ 8)

- **F402** — Seuls les liens `http` et `https` sont chargés, sur le port 80 pour `http` et 443 pour `https` (absent ou écrit) ; un lien qui porte un identifiant (`utilisateur@` ou `utilisateur:mot-de-passe@`) est refusé. La règle vaut pour le lien, pour chaque redirection et pour l'adresse d'une image.
  - *Tests* : table de liens refusés (`ftp:`, `file:`, `gopher:`, `data:`, `javascript:`, `http://hôte:8080`, `https://hôte:80`, `http://hôte:443`, `http://a:b@hôte`, `http://a@hôte`) et acceptés (`http://hôte`, `http://hôte:80`, `https://hôte:443`) ; une redirection et un `og:image` vers chacun des refusés ne déclenchent aucune connexion (compteur du connecteur de test).
- **F403** — Le nom d'hôte est résolu une seule fois par requête. Toutes les adresses obtenues sont vérifiées par F405, et une seule adresse refusée refuse le nom entier. La connexion s'ouvre sur une adresse vérifiée, jamais sur une seconde résolution ; le nom ne sert plus qu'à l'en-tête `Host` et au certificat.
  - *Tests* : un résolveur de test qui répond une adresse publique puis une adresse privée (DNS rebinding) est appelé une fois, et le connecteur reçoit l'adresse publique ; un nom qui donne une adresse publique et une privée n'ouvre aucune connexion ; le connecteur de test ne reçoit jamais un nom, seulement une adresse (garanti par son type) ; le résolveur réel, appelé avec une échéance dépassée, rend la main à l'échéance.
- **F404** — Une redirection n'est jamais suivie automatiquement : le serveur lit `Location`, recommence toute la vérification (F402, F403, F405, liste interdite de F398) et compte. À la quatrième redirection, le chargement échoue. Le corps d'une réponse de redirection n'est jamais lu.
  - *Tests* : trois redirections aboutissent, quatre échouent ; une redirection d'un site public vers `127.0.0.1`, `169.254.169.254`, un nom qui résout en privé, un autre port ou `file:` n'ouvre aucune connexion vers la cible ; une boucle de redirections s'arrête à quatre ; une redirection vers un domaine interdit échoue.
- **F405** — Sont refusées, avant toute connexion : la boucle locale, les réseaux privés, le lien local (dont `169.254.169.254`, l'adresse des métadonnées des hébergeurs), le partage d'opérateur (`100.64.0.0/10`), le multicast, la diffusion, l'adresse non spécifiée, les plages réservées et de documentation, l'adresse de service d'Azure (`168.63.129.16`) ; les adresses du serveur lui-même (celle qu'il annonce et celles où il écoute), pour qu'il ne se contacte pas par son adresse publique ; en IPv6, tout ce qui n'est pas une adresse globale (`::1`, `::`, `fc00::/7`, `fe80::/10`, `ff00::/8`…) et toute adresse qui inscrit une IPv4 (`::ffff:0:0/96`, `64:ff9b::/96`, `2002::/16`, `2001::/23`). Un hôte numérique écrit autrement qu'en quatre nombres décimaux (entier seul, octal, hexadécimal, formes courtes) est ramené à son adresse puis vérifié, ou refusé. Aucune liste d'admin ne rattrape une adresse refusée. La liste complète des plages est dans [PLAN.md](../PLAN.md).
  - *Tests* : une table d'au moins 60 adresses, une ou plus par plage, toutes refusées ; les écritures déguisées de `127.0.0.1` (`2130706433`, `0x7f000001`, `0177.0.0.1`, `127.1`, `0x7f.0.0.1`, `[::ffff:127.0.0.1]`, `[::ffff:7f00:1]`, `[::1]`, `[0:0:0:0:0:0:0:1]`) et de `169.254.169.254` refusées ; au moins 20 adresses publiques acceptées ; test par propriété : toute adresse acceptée par la règle est hors de chaque plage de la table ; une adresse refusée le reste avec son domaine dans la liste autorisée ; un lien vers l'adresse annoncée par le serveur n'ouvre aucune connexion.
- **F406** — Une requête sortante ne porte que `Host`, `User-Agent` (`Disvoice/<version>`), `Accept` et `Accept-Encoding`. Aucun cookie n'est envoyé ni gardé, d'une requête à l'autre comme d'une redirection à l'autre ; ni `Authorization`, ni `Referer`, ni aucune donnée du membre (pseudo, identifiant, adresse, lieu).
  - *Tests* : le faux site enregistre les en-têtes reçus et les compare à la liste exacte ; un `Set-Cookie` posé avant une redirection n'est pas renvoyé à l'étape suivante ni au chargement suivant ; la requête est identique quels que soient l'auteur et le lieu.
- **F407** — Le serveur n'utilise aucun proxy : ni celui du système, ni les variables `HTTP_PROXY`, `HTTPS_PROXY` et `ALL_PROXY`. La V1.9 n'a pas de réglage de proxy.
  - *Tests* : test de structure sur le code du serveur (aucune lecture de variable d'environnement dans `outbound/`, ni `reqwest` ni client à réserve de `hyper-util` dans le serveur) ; le connecteur réel, appelé avec ces variables pointées sur un port local qui compte ses connexions, se connecte à l'adresse demandée (un second port local) et le premier port n'en reçoit aucune.
- **F408** — Un chargement dure 10 secondes au plus, au total : résolution, connexion, TLS, envoi, en-têtes, corps et redirections partagent la même échéance. Un aperçu compte deux chargements au plus (la page ou l'oEmbed, puis la miniature). Une échéance dépassée coupe la connexion.
  - *Tests* (horloge de test) : un site qui envoie un octet par seconde, dans les en-têtes puis dans le corps, est coupé à 10 secondes ; un site qui accepte la connexion et ne répond pas aussi ; trois redirections de 4 secondes chacune échouent ; une résolution qui ne répond pas échoue à l'échéance.
- **F409** — Les tailles se comptent sur les octets reçus, jamais sur `Content-Length`. Une réponse compressée (`gzip`, seule compression demandée et acceptée) est limitée après décompression ; un `Content-Encoding` non demandé fait échouer le chargement. Les en-têtes d'une réponse sont bornés à 16 Kio. La lecture s'arrête dès la limite atteinte, sans garder le surplus en mémoire.
  - *Tests* : un `Content-Length: 100` suivi de 10 Mo est coupé à la limite ; un corps sans fin aussi ; une bombe `gzip` (1 Go de zéros) s'arrête à 1 Mo décompressé, mémoire bornée ; des en-têtes de 1 Mo échouent ; une réponse `br`, `deflate` ou `gzip, gzip` échoue ; des réponses `1xx` sans fin, une extension de bloc ou des en-têtes de fin de 1 Mo en transfert par blocs échouent, mémoire bornée ; une page de 1 Mo + 1 octet et une image de `max_file_bytes` + 1 octet ne donnent aucun aperçu.
- **F410** — L'oEmbed de YouTube se demande à `https://www.youtube.com/oembed`, adresse écrite dans le code, avec le lien du message en paramètre encodé. Aucune adresse d'oEmbed n'est lue dans une page. La réponse est lue sur 64 Kio au plus ; sa miniature n'est chargée que depuis l'hôte `ytimg.com` ou un hôte qui finit par `.ytimg.com`, en `https`, sinon la carte vient sans miniature.
  - *Tests* : la requête émise a l'hôte et le chemin fixes, quel que soit le lien ; un lien YouTube qui contient `&url=` ou `#` reste un seul paramètre ; une page qui annonce un oEmbed (`<link rel="alternate" type="application/json+oembed">`) ne déclenche aucune requête vers lui ; une miniature annoncée ailleurs (`evilytimg.com`, `ytimg.com.evil.example`) n'est pas chargée.
- **F426** — Une connexion `https` vérifie le certificat du site, contre des autorités embarquées dans le serveur ; un certificat invalide, expiré ou d'un autre nom fait échouer le chargement. Le certificat de Disvoice et son épinglage ne servent pas ici.
  - *Tests* (autorités injectées dans les options du serveur, celles de `webpki-roots` en production) : un faux site TLS dont le certificat est valide pour l'autorité de test réussit ; un certificat auto-signé, un certificat d'un autre nom et un certificat expiré échouent.

### Sécurité : images (§ 8)

- **F411** — Le type d'une image se décide sur ses premiers octets, jamais sur `Content-Type` ni sur l'extension. Seuls PNG, JPEG, WebP et GIF sont acceptés ; tout le reste est refusé, SVG compris.
  - *Tests* : un PNG servi en `text/plain` sous un nom `.txt` est accepté ; un SVG, un HTML, un PDF, un BMP, un ICO, un TIFF et un AVIF servis en `image/png` sous un nom `.png` sont refusés ; un fichier de moins de 12 octets est refusé.
- **F412** — Les dimensions sont lues dans l'en-tête de l'image avant tout décodage. Une image de plus de 8 192 pixels de côté, de plus de 8 millions de pixels (16 millions avant le prototype T140, repli appliqué), ou de plus de 64 Mio une fois décodée (profondeur comprise) n'est pas décodée ; le décodeur a en plus un plafond d'allocation. Un seul décodage tourne à la fois sur le serveur.
  - *Tests* : un PNG de 30 000 × 30 000 pixels de quelques kilo-octets est refusé sans décodage (mémoire mesurée) ; même test en JPEG, WebP et GIF ; un JPEG de 2 828 × 2 828 passe, un de 2 829 × 2 828 non ; un PNG de 2 828 × 2 828 en 16 bits par couche est refusé ; un en-tête qui annonce 100 × 100 pour des données plus grandes ne dépasse pas le plafond de mémoire ; deux décodages demandés ensemble se suivent.
- **F413** — Une image est toujours décodée puis réencodée par le serveur, en JPEG, ou en PNG si elle a de la transparence ; une sortie trop lourde est réduite jusqu'à tenir dans les tailles de F388. Les octets d'origine ne sont jamais servis ni gardés : le fichier temporaire du téléchargement est effacé à la fin, échec compris, et au démarrage. Les métadonnées (EXIF, position, profil, commentaires, miniature embarquée) disparaissent ; l'orientation EXIF est appliquée avant.
  - *Tests* : un JPEG avec EXIF, position GPS et commentaire ressort sans aucun de ces octets ; un PNG avec des blocs `tEXt` et `eXIf` aussi ; l'empreinte du fichier servi diffère de celle du fichier reçu, même pour une image déjà petite (source faite par un autre encodeur, choix P5) ; un fichier « polyglotte » (image valide suivie d'un script ou d'une archive) ressort sans sa queue ; aucun fichier temporaire ne reste après un succès, un échec, une coupure et un redémarrage.
- **F414** — Le décodage et le réencodage tournent hors des tâches Tokio. Une image corrompue, tronquée ou piégée donne un échec ordinaire (F424) : jamais un plantage, et le serveur continue de répondre.
  - *Tests* : un lot d'au moins 40 images corrompues ou tronquées (dix par format) donne 40 erreurs ; un lot généré par mutation d'octets ne provoque aucune panique, et chaque fichier donne une erreur ou une sortie dans les tailles de F388 (choix P4) ; un décodeur de test qui panique donne un échec et le serveur répond à la requête suivante ; pendant un décodage long, une requête du WebSocket est servie en moins de 50 ms.

### Sécurité : texte d'une page (§ 8)

- **F415** — Titre, description, nom du site et nom de chaîne sont du texte brut de bout en bout. Dans la carte : aucune mise en forme, aucun lien cliquable, aucune mention, aucun emoji par code (`:nom:`), aucun spoiler. Ils ne déclenchent ni mention, ni notification, ni son.
  - *Tests* : un titre `**gras** @tous @alice :smile: ||x|| https://evil.example <b>` s'affiche caractère pour caractère, sans élément cliquable ni mention (vue du modèle) ; aucune mention ni non-lu n'est créé par un aperçu.
- **F416** — Le serveur nettoie ces textes avant de les garder : entités HTML décodées, balises jamais interprétées, caractères de contrôle et tous les caractères de format d'Unicode (catégorie Cf : sens d'écriture U+202A à U+202E, U+2066 à U+2069, U+200E, U+200F, U+061C ; invisibles U+200B à U+200D, U+2060, U+FEFF ; étiquettes U+E0000 à U+E007F) retirés, séparateurs de ligne (U+2028, U+2029), sauts de ligne et suites de blancs réduits à une espace, pas plus de 4 marques combinantes de suite, bords rognés. Longueurs : nom du site et chaîne 64 caractères, titre 150, description 300 ; au-delà, le texte est coupé et finit par « … ». Un titre vide après nettoyage vaut « sans titre ». Les types du protocole refusent un texte hors de ces règles : le client ne dépend pas du nettoyage du serveur.
  - *Tests* : table de textes piégés (RLO qui inverse une extension, contrôles, étiquettes, 50 marques combinantes empilées, blancs, 10 000 caractères, entités imbriquées `&amp;lt;`) ; test par propriété : aucune sortie ne contient un caractère interdit ni ne dépasse sa longueur ; un `LinkPreview` hors règles est refusé à la désérialisation.
- **F417** — La carte n'ouvre que l'adresse écrite dans le message. Le serveur en donne la forme normalisée (hôte en ASCII, caractères spéciaux encodés en `%`) : c'est elle que la boîte de F387 montre et ouvre, pour qu'aucun caractère invisible ou de sens d'écriture du lien ne trompe sur la cible. Aucune adresse lue dans la page n'est ouverte ni gardée : `og:url`, lien canonique, cible d'une redirection.
  - *Tests* : une page avec `og:url` et `<link rel="canonical">` vers un autre site, atteinte après une redirection, donne un aperçu dont le lien est celui du message, à l'octet près, et dont l'adresse normalisée en dérive seule ; la base ne garde aucune autre adresse ; un lien qui contient U+202E donne une adresse normalisée sans ce caractère ; une adresse normalisée qui contient un caractère hors ASCII imprimable est refusée par le type du protocole.
- **F418** — La carte affiche le domaine réel du lien : l'hôte de l'adresse écrite dans le message, donné par le serveur, en minuscules et en ASCII (un nom accentué s'affiche sous sa forme `xn--`). Il est distinct du nom du site, qui vient de la page.
  - *Tests* : une page de `evil.example` qui se dit « PayPal » affiche `evil.example` ; un nom à caractères ressemblants (`pаypal.com` avec un « а » cyrillique) s'affiche en `xn--` ; l'hôte ne peut pas être absent d'un `LinkPreview`.
- **F419** — La page n'est ni exécutée ni rendue. Le serveur n'y cherche que les balises de F384, dans l'en-tête du document, par une analyse en temps linéaire et bornée (taille de F390, nombre de balises, longueur d'une valeur). Aucune ressource de la page n'est chargée, sauf la miniature : ni script, ni style, ni cadre, ni actualisation (`<meta http-equiv="refresh">`), ni icône.
  - *Tests* : une page avec scripts, cadres, `meta refresh`, feuilles de style et icône ne provoque qu'une requête de plus, celle de `og:image` (compteur du faux site) ; l'analyse de 1 Mo de `<`, de 100 000 balises `meta`, d'un attribut jamais fermé et de balises imbriquées sur 10 000 niveaux reste sous le plafond de temps du plan ; test par propriété : l'analyse d'octets quelconques se termine sans paniquer.

### Sécurité : abus (§ 8)

- **F420** — Un membre déclenche 5 chargements d'aperçu par minute au plus, toutes ses sessions et tous ses lieux confondus, envois et modifications comptés ensemble. Au-delà, ses messages partent normalement, sans aperçu, et sans que rien ne le lui dise. Un aperçu réutilisé (F392) ne compte pas.
  - *Tests* (horloge de test) : six messages à lien en une minute donnent cinq chargements ; la limite suit le membre d'une session à l'autre et d'un canal à un message privé ; elle ne retarde ni ne refuse aucun message ; un autre membre n'est pas touché.
- **F421** — Le serveur mène 4 chargements à la fois au plus, dont 2 au plus vers un même domaine et 2 au plus vers une même adresse, et garde 32 demandes en attente au plus. Le domaine d'un hôte est fait de ses deux dernières parties (`a.b.example.com` → `example.com`) ; pour une adresse IP, c'est l'adresse. Une demande en trop, ou qui attend plus de 30 secondes, est abandonnée sans aperçu. Les aperçus ne retardent jamais le chat.
  - *Tests* : 200 demandes d'un coup vers un faux site lent : jamais plus de 4 connexions ouvertes, ni plus de 2 par domaine (compteur du connecteur), 32 en attente, le reste abandonné sans connexion ; 10 sous-domaines d'un même domaine lent : 2 connexions au plus ; 10 noms de domaines différents qui donnent la même adresse : 2 connexions au plus ; pendant ce temps, un message s'envoie et s'affiche chez un autre client dans le délai habituel ; à l'arrêt du serveur, les chargements en cours sont coupés et l'arrêt n'attend pas.
- **F422** — Un lien dont le chargement a échoué n'est pas rechargé pendant 5 minutes. Un domaine (au sens de F421) qui a échoué 3 fois en 5 minutes (connexion, durée, TLS) n'est plus contacté pendant 5 minutes. Cette mémoire est bornée et vit en mémoire seulement ; les domaines fermés ont leur propre place, que des liens en échec ne peuvent pas chasser.
  - *Tests* (horloge de test) : un second message vers un lien en échec ne provoque aucune connexion avant 5 minutes, une après ; trois échecs sur trois sous-domaines d'un même domaine ferment un quatrième sous-domaine ; 100 000 liens distincts en échec ne font pas grossir la mémoire au-delà de sa borne et ne rouvrent pas un domaine fermé.
- **F423** — Le stockage des aperçus est borné par construction : un aperçu par message, deux images au plus par aperçu, aux tailles de F388, quota total de F389, et disparition avec le message.
  - *Tests* : aucun aperçu n'occupe plus de 256 Kio + 1 Mio ; un message supprimé, purgé ou tombé sous une rétention, un canal supprimé et un groupe supprimé ne laissent ni ligne ni fichier, avec et sans pièce jointe ; un aperçu retiré ne laisse aucun fichier ; « supprimer les fichiers d'un canal » (F256) ne touche pas aux aperçus ; quota total atteint : aucune image d'aperçu écrite.

### Sécurité : ce qu'un membre apprend (§ 8)

- **F424** — Un échec ne dit jamais pourquoi, et ne se distingue pas d'un autre : adresse refusée, domaine interdit, nom inconnu, port fermé, site lent, site en erreur (toute réponse autre que `200`), certificat invalide, page trop lourde ou sans titre, image refusée, limite de débit et file pleine donnent tous la même chose, l'absence d'aperçu, sans aucun message du serveur vers aucun client. Une adresse refusée par F402 ou F405 ne provoque aucune connexion.
  - *Tests* : pour chacune de ces causes, un client qui enregistre tout ce qu'il reçoit obtient la même suite de messages qu'un message sans lien ; aucune requête du protocole ne renvoie l'état d'un chargement.
- **F425** — Le détail d'un échec n'existe que dans le journal du serveur : la cause, prise dans une liste fermée (jamais le texte d'erreur d'une bibliothèque, qui peut contenir un nom d'hôte), l'identifiant du message et, pour un canal seulement, l'hôte du lien. Le journal n'écrit jamais le chemin ni les paramètres d'un lien, ni un octet de la page ou de l'image, ni un titre ou une description. Pour une conversation, il n'écrit ni l'adresse ni l'hôte (F330).
  - *Tests* : un journal de test capture les lignes d'un succès et d'un échec, dans un canal puis dans un message privé : on n'y trouve ni le chemin, ni les paramètres, ni le titre, ni, pour le message privé, l'hôte, y compris pour un échec de certificat « autre nom ».

### Sécurité : accès et client

- **F427** — Le client ne contacte que son serveur : jamais l'adresse d'un lien, jamais une adresse lue dans un aperçu. Une image d'aperçu ne vient que de `GET /previews/…` du serveur, par le transport des fichiers (certificat épinglé, jeton), et passe par les mêmes plafonds de décodage que les miniatures et la visionneuse.
  - *Tests* : test de structure sur le code des vues (aucune source d'image par adresse, aucune ouverture de lien hors de la boîte de F387 et des liens du texte) ; dans un test d'intégration, le faux site ne reçoit aucune connexion d'un client ; une image d'aperçu hors plafond est refusée par le client.
- **F428** — Les droits sur un aperçu sont décidés au même endroit que les autres (`rights`) : lit un aperçu et ses images qui peut lire le message ; le retire son auteur, ou un admin qui peut lire le message ; règle les trois réglages un admin. Un aperçu n'est diffusé qu'à ceux qui lisent le message : canal réservé, historique « depuis l'arrivée » (F53), conversation et plancher d'arrivée d'un groupe (F320) s'appliquent.
  - *Tests* : `GET /previews/…` répond 404 sans jeton, pour un non-participant, pour un membre arrivé après le message dans un canal « depuis l'arrivée », après suppression du message, après retrait de l'aperçu et quand les aperçus sont désactivés ; un membre ne retire pas l'aperçu d'un autre, dans un canal comme dans une conversation ; un admin non participant ne retire ni ne voit l'aperçu d'un message privé, et sa requête répond comme pour un identifiant inconnu ; un admin participant retire celui d'un autre participant ; un aperçu obtenu après la désactivation n'est pas écrit ; l'événement d'ajout n'arrive qu'aux lecteurs du message.

### Rôles (ajouts V1.9)

| Action | Membre | Admin |
| --- | --- | --- |
| Voir l'aperçu d'un message que je peux lire | Oui | Oui |
| Retirer l'aperçu de mon message | Oui | Oui |
| Retirer l'aperçu du message d'un autre, dans un canal | Non | Oui |
| Retirer l'aperçu du message d'un autre, dans une conversation dont on est participant | Non | Oui |
| Voir ou retirer un aperçu d'une conversation dont on n'est pas participant | Non | Non |
| Masquer les aperçus chez moi | Oui | Oui |
| Activer ou désactiver les aperçus, régler les domaines | Non | Oui |
| Voir le poids des aperçus | Non | Oui |

### Choix techniques V1.9

| Brique | Choix V1.9 |
| --- | --- |
| Chargement sortant | Client HTTP/1.1 écrit sur `hyper`, une connexion par requête ouverte sur une adresse déjà vérifiée, sans proxy, sans redirection automatique, sans réserve de connexions ; TLS par `rustls` avec les autorités de `webpki-roots` (prototype) |
| Adresses | Analyse du lien par `url` (règles du Web), règle des adresses refusées écrite en fonction pure sur les types de la bibliothèque standard |
| Page | Analyseur maison des seules balises utiles, borné et linéaire ; jeu de caractères par `encoding_rs` ; pas de moteur HTML (prototype) |
| Images | `image` (JPEG, PNG, WebP) et `gif`, déjà utilisés pour le dossier de dépôt des GIF ; dimensions lues avant décodage ; un décodage à la fois, hors Tokio |
| Aperçu dans le protocole | Un champ du message et des événements à part (ajout, retrait), comme les épinglés |
| Stockage | Une ligne par message dans une table à part, images dans les blobs existants, comptées par déclencheurs |
| Réglages | Section `[link_previews]` du fichier et requêtes d'admin dédiées, comme la banque de GIF |

### Exigences non fonctionnelles V1.9

Celles de la V1.8 ne changent pas, sauf la dernière ligne de son tableau : le serveur décode désormais les images d'aperçu et contacte les sites cités. Les cibles marquées « prototype » sont à vérifier par T140 de [PLAN.md](../PLAN.md) avant les tâches qui en dépendent.

| Exigence | Cible V1.9 |
| --- | --- |
| Ports ouverts en entrée | inchangé : 1 TCP + 1 UDP |
| Connexions sortantes | ports 80 et 443 seulement, vers des adresses publiques seulement |
| Aperçu d'une page ordinaire | affiché moins de 3 s après le message, au p95 sur le lot de pages du prototype (prototype) |
| Envoi d'un message pendant 200 demandes d'aperçu | inchangé : affiché chez les autres en moins de 500 ms |
| Mémoire du serveur pendant un décodage au plafond (8 millions de pixels, 64 Mio décodés) | moins de 128 Mio de plus (mesuré par T140 : 106 Mio) ; moins de 256 Mo au total à 50 utilisateurs |
| Analyse d'une page de 1 Mo, la pire trouvée | moins de 20 ms (prototype) |
| Refus d'une image trop grande | avant décodage, en moins de 5 ms (prototype) |
| Image Docker du serveur | inchangée : < 50 Mo |
| Mémoire du client | inchangée : < 150 Mo |
| Le serveur | n'écrit dans ses journaux ni contenu de page, ni lien d'un message privé ; ne décode que le dossier de dépôt des GIF et les images d'aperçu |
