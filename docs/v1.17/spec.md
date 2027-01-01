# V1.17 — Versions stables et compatibilité

Arrêté avec Bastien le 01/01/2027, après l'analyse de l'existant ([decisions.md](decisions.md)). Aucune fonction nouvelle à l'écran : la `0.17.0` est la première version stable. Exigences : [requirements.md](requirements.md).

## 1. Deux branches, deux canaux

| | Stable | Développement |
| --- | --- | --- |
| Branche | `stable` | `main` |
| Versions | `0.17.0`, `0.17.1`, `0.18.0` | `0.17.0-beta.1`, `0.17.0-beta.2` |
| Tag mobile Docker | `stable`, et `latest`, identique | `beta` |
| Téléchargement du client | lien « dernière version » de GitHub | préversion `beta`, toujours à jour |

- Les tags mobiles avancent seuls à chaque version publiée, pour le serveur, la musique et le client en même temps. Ils ne reculent jamais.
- `beta` suit la version la plus haute, stable comprise : qui suit `beta` ne reste pas derrière.
- Ils attendent le `.zip` Windows **et** le `.dmg` macOS, pour ne jamais mélanger deux versions. La version numérotée, elle, sort sans attendre.
- Une bêta devient stable quand les essais essentiels de Bastien sont faits, après quelques jours d'usage sans défaut bloquant.

## 2. Compatibilité entre client et serveur

- Un client de la stable précédente marche avec un serveur plus récent. Ce qu'il ne connaît pas n'apparaît pas, ou s'affiche « Message non pris en charge ».
- Un client plus récent que le serveur marche aussi : il masque ce que le serveur ne sait pas faire.
- Même règle pour le programme de musique, le bot et le MCP.
- Quand ce n'est plus possible, le message dit quel côté mettre à jour.
- Une rupture demande l'accord de Bastien, et s'annonce dans les notes de la stable d'avant.
- La `0.17.0` est la dernière rupture : les bêtas d'avant n'acceptent que leur propre version.

## 3. Fichier de configuration du serveur

- À la mise à jour, le serveur **ajoute lui-même les options nouvelles**, avec leur commentaire et la valeur qui ne change rien à l'installation. Il ne touche à rien d'autre : valeurs, commentaires et ordre restent.
- Quand une option change de nom, disparaît ou change de sens, le fichier est d'abord copié, puis converti.
- Un fichier que le serveur ne peut pas modifier ne l'empêche pas de démarrer : il l'écrit dans le journal.

## 4. Base de données

- Copie de la base avant toute migration ; les trois dernières sont gardées.
- Un serveur refuse une base plus récente que lui, sans y toucher, et dit quelle copie remettre.

## 5. Connexion plus sûre

La réponse d'un membre au défi d'un serveur ne vaut plus que pour ce serveur : un serveur malveillant ne peut plus s'en servir pour se connecter ailleurs à sa place.

## 6. Hors de cette livraison

Mise à jour automatique du client, annonce d'une nouvelle version dans le client, client Linux, retour à une version plus ancienne sans remettre une copie.
