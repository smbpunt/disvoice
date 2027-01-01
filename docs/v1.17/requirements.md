# Disvoice V1.17 — Exigences numérotées

Écrites le 01/01/2027 à partir de [spec.md](spec.md), qui fait foi. Tâches : [PLAN.md](../PLAN.md).

F622 (lecture tolérante), F625 (signature), F627 (fichier complété) et F630 (base plus récente) sont **exigées avec leurs tests**.

## Versions et publication (§ 1)

- **F619** — **Tags mobiles** : après chaque version publiée, un seul travail déplace ensemble les images du serveur et de la musique et les téléchargements du client. `stable` et `latest` désignent la plus haute version sans suffixe, `beta` la plus haute de toutes, selon l'ordre SemVer. Il attend les deux images, le `.zip` et le `.dmg`. Il ne recule jamais, même si un vieux travail est relancé, et deux publications ne se croisent pas. *Test* : table de versions, avec `0.17.1` après `0.18.0-beta.1`, `beta.10` après `beta.2`, une relance.
- **F620** — **Origine** : un tag sans suffixe hors de la branche `stable` est refusé avant toute publication, une bêta hors de `main` aussi. La CI tourne sur les deux branches ; seule `main` écrit les caches.
- **F621** — **Liens fixes** : `Disvoice-windows-x86_64.zip` et `Disvoice-macos-universal.dmg`, sans version dans le nom. Stable par `releases/latest/download/…`, bêta par `releases/download/beta/…`. Une stable ne devient « dernière version » qu'une fois ses deux fichiers présents.

## Protocole (§ 2 et 5)

- **F622** — **Lecture tolérante** de ce qu'envoie le serveur. Un message de type inconnu est ignoré et noté au journal, à un seul endroit de `crates/protocol`. Une valeur inconnue devient une variante `Unknown`, que chaque `match` traite sans `_ =>` ; dans une liste, l'élément inconnu est retiré. Un message de type connu mais mal formé coupe toujours la connexion. Ce qu'envoie un client reste lu strictement : `Unknown` y est refusé, comme toute valeur invalide. *Test* : champ, type, valeur et élément de liste inconnus ; état complet avec un droit inconnu ; un client qui envoie une valeur inconnue est refusé sans rien changer.
- **F623** — **Versions acceptées** : `PROTOCOL_VERSION` augmente à chaque changement ; `OLDEST_PROTOCOL_VERSION` est la plus ancienne acceptée. Chaque côté refuse seulement ce qui est sous son minimum, jamais une version plus récente. Le refus dit quel côté mettre à jour, au bot et au MCP aussi. *Test* : une version de moins que le minimum, le minimum, la courante, une de plus, dans les deux sens, programme de musique compris.
- **F624** — **Requêtes entre versions** : une requête inconnue du serveur reçoit une erreur avec son `request_id`, sans couper la session ni laisser le client attendre. Dans une requête qui remplace des réglages, un champ absent veut dire « inchangé ». Le client masque ce que la version du serveur ne connaît pas, par une seule fonction. *Test* : requête inconnue suivie d'une requête normale ; réglages envoyés sans un champ.
- **F625** — **Signature liée au serveur** : un membre signe le défi et l'empreinte du certificat présenté par la connexion TLS, sous un nouveau préfixe. Le serveur vérifie avec la sienne. *Test* : un défi relayé par un serveur qui a un autre certificat est refusé.
- **F626** — **Messages figés** : pour chaque stable, des exemples JSON de tous les messages, dans les deux sens, relus par les versions suivantes. Après la `0.17.0`, la CI lance aussi le client en ligne de commande de la dernière stable contre le serveur courant.

## Fichier de configuration (§ 3)

- **F627** — **Options ajoutées** : au démarrage, une option absente du fichier **et** de la dernière version synchronisée y est écrite, avec son commentaire et la valeur de la base. Valable pour toutes les options, `[defaults]` comprise. Le reste du fichier est identique à l'octet près. On n'écrit que si le fichier complété se relit avec le même sens ; un second démarrage n'écrit rien. `config_version` ne change pas. *Test* : retirer chaque option une à une des deux fichiers, avec des commentaires personnels et une valeur en base différente de celle de départ.
- **F628** — **Option retirée par l'admin** (absente du fichier seul) : comme aujourd'hui. Une ligne de `[defaults]` reste exigée, rien ne s'ouvre par supposition.
- **F629** — **Fichier qu'on ne peut pas écrire** : le serveur démarre, avertit une fois, et aucun canal ni catégorie n'est créé en double aux démarrages suivants. *Test* : dossier en lecture seule et bloc sans `id`, trois démarrages, un seul canal.
- **F630** — **Trop récent** : un `config_version` ou une base plus récents que le serveur sont refusés avant toute écriture. Le message nomme la version et, pour la base, la copie à remettre.
- **F631** — **Copie avant migration** : toute migration SQL d'une base existante est précédée d'une copie complète et cohérente, hors de la rotation des sauvegardes actuelles ; les trois dernières sont gardées. Si la copie échoue, rien n'est migré. Une base neuve n'en fait pas.
- **F632** — **Fichiers figés** : un fichier par version publiée dont le modèle change, plus un annoté à la main. Chacun démarre sur la version courante sans perdre un réglage ni un commentaire. Toute option lue par le serveur est dans le modèle.

## Exigences non fonctionnelles

Celles de la V1.16 ne changent pas. Compléter le fichier : moins de 50 ms au démarrage.
