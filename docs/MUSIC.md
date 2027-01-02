# Installer la musique

> [!WARNING]
> **La musique récupère le son de YouTube avec `yt-dlp`, ce qui est contraire aux [conditions d'utilisation de YouTube](https://www.youtube.com/t/terms).** YouTube peut bloquer l'adresse IP de la machine où vous l'installez, donc celle de votre maison. Installer ce programme est votre décision, et vous en portez la responsabilité.

À partir de la 0.14.0-beta.2 : la 0.14.0-beta.1 ne joue aucune musique, même avec ce programme.

Le programme de musique (`disvoice-music`) est facultatif et à part du serveur. Il ajoute `!play`, la recherche par titre et les playlists. Sans lui, les vidéos se lancent quand même avec leur lien.

- Un seul programme suffit pour tous les canaux.
- Il n'ouvre aucun port et ne lit aucune conversation : il ne reçoit que le titre cherché, l'identifiant de la vidéo ou celui de la playlist.
- Il n'utilise aucun compte YouTube : les vidéos réservées aux adultes sont refusées.
- `yt-dlp` n'est pas dans l'image. Le programme le télécharge au premier démarrage, vérifie sa signature, puis cherche une nouvelle version chaque jour.

## Ce qu'il faut

| | |
| --- | --- |
| Machine | Linux avec Docker, x86_64 ou arm64 ; de préférence chez vous. YouTube refuse souvent les serveurs loués |
| Disque | 2 Go pour les sons et 500 Mo pour `yt-dlp` |
| Mémoire | 768 Mo au plus (limite du conteneur) ; 458 Mo mesurés avec 5 téléchargements et 3 recherches en même temps |
| Version | De préférence la même que celle du serveur, en mettant les deux à jour ensemble. Ce n'est pas obligatoire : à partir de la 0.17.0, une version stable d'écart marche, dans un sens comme dans l'autre |

## À côté du serveur

1. Dans le `compose.yaml` du serveur, ajoutez le service sous `services:`, de préférence avec la version de votre serveur, et le volume à la fin :

   ```yaml
   services:
     # … le service disvoice, inchangé …

     music:
       image: smbpunt/disvoice-music:0.17.0-beta.1
       restart: unless-stopped
       environment:
         DISVOICE_MUSIC_SERVER: disvoice:7443
       volumes:
         - disvoice-music:/data
       read_only: true
       tmpfs:
         - /tmp:size=16m
       cap_drop: [ALL]
       security_opt: ["no-new-privileges:true"]
       pids_limit: 256
       mem_limit: 768m

   volumes:
     disvoice-music:
   ```

   Gardez toutes ces lignes : elles enferment `yt-dlp`. N'ajoutez pas de ligne `user:` : le programme a son propre compte, 10002, pour limiter lui-même le nombre de processus.

2. Démarrez-le et lisez sa clé :

   ```bash
   docker compose up -d
   docker compose logs music
   ```

   Le journal donne la ligne à recopier : `companion_key = "…"`, avec 64 caractères.

3. Collez cette ligne dans le fichier du serveur, `data/disvoice.toml`, sous la section `[playback]` qui existe déjà, à la place de l'exemple en commentaire :

   ```toml
   [playback]
   enabled = true
   companion_key = "…"
   ```

   Le serveur la prend en compte sans redémarrer. Le programme réessaie seul en 30 secondes à 5 minutes ; pour ne pas attendre : `docker compose restart music`.

4. Le journal dit `accepted by the server` et donne la version de `yt-dlp`, dans un ordre ou dans l'autre. Dans le client, Administration › Serveur affiche « Connecté ».

Avec le dépôt et son [`docker-compose.yml`](../docker-compose.yml), le service existe déjà : `docker compose --profile music up -d --build`, puis `docker compose --profile music logs music`. Le fichier du serveur est alors dans le volume `disvoice-data`. Ajoutez `--profile music` après `docker compose` dans toutes les commandes de ce guide, `up -d` compris : sinon le service `music` peut être ignoré.

## Sur une autre machine

Utile si le serveur est loué et que la musique doit passer par votre connexion. Dans un dossier à part, créez un `compose.yaml` avec le même service `music` et le même volume, sans le service `disvoice`, et mettez l'adresse du serveur :

```yaml
      DISVOICE_MUSIC_SERVER: exemple.fr:7443
```

La suite est la même. Il n'y a aucun port à ouvrir sur cette machine ; elle doit seulement joindre le port TCP du serveur (7443).

## NAS dont les conteneurs n'ont pas Internet

Sur certains NAS, un conteneur joint le serveur Disvoice, mais pas Internet. `yt-dlp` n'est alors jamais téléchargé. Pour le vérifier :

```bash
docker compose exec music wget -q -T 10 --spider https://github.com && echo "Internet : oui"
```

Si rien ne s'affiche, cherchez d'abord du côté du pare-feu du NAS. En dernier recours, donnez au service `music` le réseau de la machine : suivez [Passer au réseau de la machine](#passer-au-réseau-de-la-machine). Faites-le seulement dans ce cas, ou si YouTube refuse presque tout.

## Quand YouTube refuse

YouTube peut refuser l'adresse de la machine pendant un moment. Le programme arrête alors de le solliciter :

- 10 minutes la première fois, puis 30 minutes à chaque nouveau refus ; une demande qui aboutit remet à 10 ;
- cela vaut pour la musique, la recherche, les playlists et l'essai d'une nouvelle version de `yt-dlp`, reporté d'au moins une heure ;
- les morceaux déjà récupérés continuent, et les vidéos lancées avec un lien marchent toujours ;
- redémarrer le programme ne raccourcit pas l'attente.

Le journal (`docker compose logs music`) donne la raison du refus. La phrase entre guillemets et la durée (10 ou 30 minutes) changent :

```text
YouTube refuses the address of this machine ("Sign in to confirm you're not a bot"): nothing asked for 10 min
```

Un refus de temps en temps est normal : attendez. Si les refus continuent, le journal ajoute ce conseil :

```text
YouTube keeps refusing: if this program is on a Docker network, using the network of the machine could help (see "Quand YouTube refuse" in docs/MUSIC.md)
```

Après un redémarrage pendant une attente, il dit ceci. Ce n'est pas un nouveau refus, et le nombre de minutes change :

```text
YouTube refused this machine before the restart: nothing asked for 4 min more
```

### Passer au réseau de la machine

Si YouTube refuse presque tout, donnez au programme le réseau de la machine au lieu du réseau de Docker. Cela aide, mais n'empêche pas tout refus, et on ne sait pas pourquoi cela change quelque chose.

Le programme est alors moins isolé : il voit tout le réseau de la machine, y compris les services qu'elle seule peut joindre.

1. Ouvrez le fichier Compose et changez le service `music`. Choisissez votre cas. Avec `network_mode: host`, le service ne doit avoir ni `networks:` ni `ports:` : retirez ces lignes s'il en a.

   **À côté du serveur** (votre `compose.yaml`). Ajoutez la ligne `network_mode` et changez l'adresse :

   ```yaml
     music:
       # … les autres lignes ne changent pas …
       network_mode: host
       environment:
         DISVOICE_MUSIC_SERVER: 127.0.0.1:7443
   ```

   **Avec le dépôt** (`docker-compose.yml`). La ligne `network_mode` existe déjà : retirez le `#` et l'espace qui le suit, puis changez l'adresse. Vous obtenez :

   ```yaml
     music:
       # … les autres lignes ne changent pas …
       network_mode: host
       environment:
         DISVOICE_MUSIC_SERVER: 127.0.0.1:7443
         RUST_LOG: ${RUST_LOG:-info}
   ```

   `7443` est le port publié par le serveur : le nombre de gauche sous `ports:` dans le service `disvoice`. Avec `8443:7443/tcp`, écrivez `127.0.0.1:8443`. Si une adresse IP précède le port (`192.168.1.10:7443:7443/tcp`), mettez-la à la place de `127.0.0.1`.

   **Sur une autre machine**. Ajoutez seulement `network_mode: host`. L'adresse ne change pas :

   ```yaml
     music:
       # … les autres lignes ne changent pas …
       network_mode: host
       environment:
         DISVOICE_MUSIC_SERVER: exemple.fr:7443
   ```

2. Appliquez le changement.
   - Avec Docker Compose : `docker compose up -d` (avec le dépôt : `docker compose --profile music up -d`).
   - Avec Portainer : **Stacks**, puis votre pile, onglet **Editor**, faites le changement de l'étape 1, puis **Update the stack**. Si la pile vient de Git, changez le fichier dans Git, puis redéployez-la.

3. Vérifiez. Le journal doit dire `accepted by the server` (dans Portainer : le conteneur `music`, puis **Logs**). Une attente en cours reste après le changement : laissez-la finir ou [effacez-la](#effacer-une-attente-en-cours). Lancez ensuite plusieurs morceaux différents : aucun nouveau refus ne doit apparaître. Un seul morceau qui passe ne prouve rien.

Pour revenir en arrière, retirez la ligne `network_mode: host` (avec le dépôt, remettez `# ` devant), remettez l'ancienne adresse (`disvoice:7443` à côté du serveur ou avec le dépôt), puis refaites l'étape 2. Remettez aussi les lignes `networks:` ou `ports:` retirées à l'étape 1, s'il y en avait.

### Effacer une attente en cours

Vous n'êtes pas obligé : attendre 30 minutes au plus suffit. Ne le faites qu'après avoir changé de réseau, sinon YouTube risque de refuser encore.

Avec Docker Compose :

```bash
docker compose exec music rm /data/youtube-refused
docker compose restart music
```

Avec le dépôt :

```bash
docker compose --profile music exec music rm /data/youtube-refused
docker compose --profile music restart music
```

Avec Portainer :

1. Ouvrez le conteneur `music`, puis **Console**. Choisissez `/bin/ash` et connectez-vous.
2. Tapez `rm /data/youtube-refused`.
3. Revenez au conteneur et cliquez sur **Restart**.

Si la réponse est « No such file », aucune attente n'est en cours. Le redémarrage est nécessaire : sans lui, le programme continue d'attendre.

## Débit

Le son mesuré sur 100 vidéos fait environ 133 kbit/s, en-têtes réseau non compris.

| Trajet | Débit |
| --- | --- |
| Serveur vers chaque auditeur | environ 133 kbit/s |
| Serveur, pour un canal de 10 personnes | environ 1,3 Mbit/s |
| Serveur, pour 5 canaux de 10 personnes | environ 6,7 Mbit/s |
| Programme vers le serveur, par canal qui écoute | environ 133 kbit/s |
| YouTube vers le programme | environ 1 Mo par minute de musique, téléchargé d'avance |

Une mise à jour de `yt-dlp` télécharge 40 à 56 Mo.

## Adresses contactées

Le programme ne fait que des connexions sortantes, en TCP :

- votre serveur Disvoice, sur son port (7443) ;
- YouTube, port 443 : `www.youtube.com` et `*.googlevideo.com` ;
- GitHub, port 443, pour `yt-dlp` : `github.com`, `release-assets.githubusercontent.com` et `objects.githubusercontent.com`.

Il passe directement, sans proxy. À chaque nouvelle version de `yt-dlp`, il l'essaie sur une vidéo publique de 19 secondes. Ce que YouTube apprend : [Confidentialité](PRIVACY.md).

## Dépannage

L'état est dans Administration › Serveur, « Programme de musique ». Le détail est dans `docker compose logs music`.

| Ce que vous voyez | Que faire |
| --- | --- |
| « Non installé » | Le serveur n'a pas de `companion_key` : refaites l'étape 3. Si la ligne est là, les logs du serveur disent pourquoi le fichier est refusé |
| « Déclaré, mais pas connecté » | Lisez le journal : voir le tableau suivant |
| « yt-dlp n'est pas là » | Normal pendant le premier téléchargement. Si cela dure : GitHub injoignable (voir « NAS dont les conteneurs n'ont pas Internet »), disque plein, ou volume sur un disque monté en `noexec` |
| « yt-dlp n'arrive plus à lire YouTube » | YouTube a changé. Le programme cherche une nouvelle version après une heure, puis de moins en moins souvent ; il n'y a souvent qu'à attendre |
| « YouTube refuse les demandes de la machine » | Il attend de lui-même 10 à 30 minutes : voir [Quand YouTube refuse](#quand-youtube-refuse). Si presque tout est refusé, [passez au réseau de la machine](#passer-au-réseau-de-la-machine) ; si cela ne suffit pas, essayez une autre connexion. Une mise à jour n'y change rien |
| « La dernière mise à jour de yt-dlp a échoué » | La musique marche encore. Le programme réessaie seul |
| « Plus de place pour les sons » | Libérez de la place sur le disque du volume |

Au démarrage, Docker peut dire que le noyau ne connaît pas la limite de processus (« pids limit ») et l'ignore, comme sur certains NAS. Rien à faire : le programme pose aussi la sienne.

| Dans le journal | Que faire |
| --- | --- |
| `key not declared` | La clé du fichier du serveur n'est pas celle affichée au démarrage : recopiez-la |
| `too old for the server, update this program` | Mettez à jour l'image de musique. Écrit une seule fois ; le programme réessaie seul, toutes les 5 minutes au plus |
| `for a reason of a newer version, update this program` | De même : le serveur est plus récent et donne une raison que ce programme ne connaît pas |
| `server too old for this program, update the server` | Mettez à jour l'image du serveur. Écrit une seule fois ; le programme revient seul, en 5 minutes au plus |
| `the server is newer, message ignored` | Rien : la musique marche. Le serveur a une nouveauté que ce programme ne connaît pas |
| `server not reached` | Vérifiez `DISVOICE_MUSIC_SERVER`, le port TCP et le pare-feu |
| `YouTube refuses the address of this machine` | Si c'est rare, rien : le programme attend seul. Sinon, voir [Quand YouTube refuse](#quand-youtube-refuse) |
| `YouTube keeps refusing` | [Passez au réseau de la machine](#passer-au-réseau-de-la-machine). S'il est déjà en place, essayez une autre connexion |
| `YouTube refused this machine before the restart` | Ce n'est pas un nouveau refus : l'attente commencée avant continue. Voir [Quand YouTube refuse](#quand-youtube-refuse) |
| `data folder /data: it belongs to account …` | Le volume vient d'une ancienne image ou d'un autre compte. Le plus simple est de repartir d'un volume neuf : « Retirer la musique », puis refaites l'installation, avec la nouvelle clé. Pour un dossier de la machine, donnez-le au compte du programme : `chown -R 10002:10002 <dossier>` |
| `yt-dlp does not run`, ou des échecs sans raison claire quand plusieurs personnes s'en servent | Peut-être trop de processus. Ajoutez `DISVOICE_MUSIC_MAX_PROCESSES: 512` sous `environment:` et mettez `pids_limit: 512` |
| `wrong signature` | Un proxy s'intercale dans la connexion chiffrée entre le programme et le serveur : retirez-le |
| `replaced by another program with the same key` | Deux programmes ont la même clé : gardez-en un, puis redémarrez-le |

## Retirer la musique

Retirez la ligne `companion_key` du fichier du serveur : le programme est déconnecté aussitôt. Puis `docker compose rm -sf music`, et retirez le service du `compose.yaml`. Le volume `disvoice-music` contient sa clé, `yt-dlp` et les sons temporaires : supprimez-le avec `docker volume rm` (son nom exact est dans `docker volume ls`).
