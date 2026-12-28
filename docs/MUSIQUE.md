# Installer la musique

> [!WARNING]
> **La musique récupère le son de YouTube avec `yt-dlp`, ce qui est contraire aux [conditions d'utilisation de YouTube](https://www.youtube.com/t/terms).** YouTube peut bloquer l'adresse IP de la machine où vous l'installez, donc celle de votre maison. Installer ce programme est votre décision, et vous en portez la responsabilité.

À partir de la 0.14.0-beta.2. La 0.14.0-beta.1 ne joue que des vidéos : elle ne joue aucune musique, même avec ce programme, qui n'est pas encore publié. N'installez rien avant.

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
| Version | La même que celle du serveur : mettez les deux à jour ensemble |

## À côté du serveur

1. Dans le `compose.yaml` du serveur, ajoutez le service sous `services:`, avec la version de votre serveur, et le volume à la fin :

   ```yaml
   services:
     # … le service disvoice, inchangé …

     music:
       image: smbpunt/disvoice-music:0.14.0-beta.2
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

Avec le dépôt et son [`docker-compose.yml`](../docker-compose.yml), le service existe déjà : `docker compose --profile music up -d --build`, puis `docker compose logs music`. Le fichier du serveur est alors dans le volume `disvoice-data`.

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

Si rien ne s'affiche, cherchez d'abord du côté du pare-feu du NAS. En dernier recours, donnez au service `music` le réseau de la machine, et l'adresse du serveur vue de là :

```yaml
    network_mode: host
    environment:
      DISVOICE_MUSIC_SERVER: 127.0.0.1:7443
```

Puis `docker compose up -d`. Le programme est alors moins isolé : il voit tout le réseau de la machine. Ne le faites que dans ce cas.

## Quand YouTube refuse

YouTube peut refuser l'adresse de la machine pendant un moment. Le programme arrête alors de le solliciter :

- 10 minutes la première fois, puis 30 minutes à chaque nouveau refus ; une demande qui aboutit remet à 10 ;
- cela vaut pour la musique, la recherche, les playlists et l'essai d'une nouvelle version de `yt-dlp`, reporté d'au moins une heure ;
- les morceaux déjà récupérés continuent, et les vidéos lancées avec un lien marchent toujours ;
- redémarrer le programme ne raccourcit pas l'attente.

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

Il passe directement, sans proxy. À chaque nouvelle version de `yt-dlp`, il l'essaie sur une vidéo publique de 19 secondes. Ce que YouTube apprend : [Confidentialité](CONFIDENTIALITE.md).

## Dépannage

L'état est dans Administration › Serveur, « Programme de musique ». Le détail est dans `docker compose logs music`.

| Ce que vous voyez | Que faire |
| --- | --- |
| « Non installé » | Le serveur n'a pas de `companion_key` : refaites l'étape 3. Si la ligne est là, les logs du serveur disent pourquoi le fichier est refusé |
| « Déclaré, mais pas connecté » | Lisez le journal : voir le tableau suivant |
| « yt-dlp n'est pas là » | Normal pendant le premier téléchargement. Si cela dure : GitHub injoignable (voir « NAS dont les conteneurs n'ont pas Internet »), disque plein, ou volume sur un disque monté en `noexec` |
| « yt-dlp n'arrive plus à lire YouTube » | YouTube a changé. Le programme cherche une nouvelle version après une heure, puis de moins en moins souvent ; il n'y a souvent qu'à attendre |
| « YouTube refuse les demandes de la machine » | Il attend de lui-même 10 à 30 minutes : voir « Quand YouTube refuse ». Si cela revient sans cesse, installez le programme sur une autre connexion. Une mise à jour n'y change rien |
| « La dernière mise à jour de yt-dlp a échoué » | La musique marche encore. Le programme réessaie seul |
| « Plus de place pour les sons » | Libérez de la place sur le disque du volume |

Au démarrage, Docker peut dire que le noyau ne connaît pas la limite de processus (« pids limit ») et l'ignore, comme sur certains NAS. Rien à faire : le programme pose aussi la sienne.

| Dans le journal | Que faire |
| --- | --- |
| `key not declared` | La clé du fichier du serveur n'est pas celle affichée au démarrage : recopiez-la |
| `not the version of the server` | Mettez les deux images à la même version |
| `server not reached` | Vérifiez `DISVOICE_MUSIC_SERVER`, le port TCP et le pare-feu |
| `YouTube refuses the address of this machine` | Rien : voir « Quand YouTube refuse » |
| `data folder /data: it belongs to account …` | Le volume vient d'une ancienne image ou d'un autre compte. Le plus simple est de repartir d'un volume neuf : « Retirer la musique », puis refaites l'installation, avec la nouvelle clé. Pour un dossier de la machine, donnez-le au compte du programme : `chown -R 10002:10002 <dossier>` |
| `yt-dlp does not run`, ou des échecs sans raison claire quand plusieurs personnes s'en servent | Peut-être trop de processus. Ajoutez `DISVOICE_MUSIC_MAX_PROCESSES: 512` sous `environment:` et mettez `pids_limit: 512` |
| `wrong signature` | Un proxy s'intercale dans la connexion chiffrée entre le programme et le serveur : retirez-le |
| `replaced by another program with the same key` | Deux programmes ont la même clé : gardez-en un, puis redémarrez-le |

## Retirer la musique

Retirez la ligne `companion_key` du fichier du serveur : le programme est déconnecté aussitôt. Puis `docker compose rm -sf music`, et retirez le service du `compose.yaml`. Le volume `disvoice-music` contient sa clé, `yt-dlp` et les sons temporaires : supprimez-le avec `docker volume rm` (son nom exact est dans `docker volume ls`).
