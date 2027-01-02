# Disvoice 0.17.0-beta.1 — Notes de version

À coller en haut de la page de la version, avant la liste écrite par GitHub.

## Nouveautés

Rien de nouveau à l'écran : cette version prépare la première version stable, la 0.17.0.

- **Deux canaux** : `beta` pour essayer les nouveautés, `stable` pour être tranquille, à partir de la 0.17.0. Pour les images Docker comme pour l'application.
- **Versions compatibles** : à partir de la 0.17.0, l'application et le serveur peuvent avoir une version stable d'écart, dans un sens comme dans l'autre. De même pour le programme de musique, le bot et le MCP.
- **Messages plus clairs** : si l'écart est trop grand, l'application dit quel côté mettre à jour.
- **Fichier de configuration complété tout seul** : le serveur y ajoute ses nouvelles options, avec leur commentaire. Vos réglages et vos commentaires ne bougent pas.
- **Base copiée avant d'être transformée** : quand une mise à jour change le format de la base, le serveur la copie d'abord. Il garde les trois dernières copies.
- **Connexion plus sûre** : un serveur malveillant ne peut plus réutiliser votre réponse pour se connecter ailleurs à votre place.

## Corrections

- Avec un fichier de configuration impossible à écrire, le serveur pouvait créer un canal de plus à chaque démarrage.
- Une modification du fichier de configuration enregistrée pendant que le serveur l'écrivait pouvait disparaître.
- Un fichier de configuration réservé à un compte le reste quand le serveur le réécrit.
- Deux admins qui changent en même temps deux limites différentes ne s'effacent plus l'une l'autre.

## Ce qui casse

- **Les versions d'avant ne se connectent plus.** Mettez à jour ensemble le serveur, l'application de chacun, le programme de musique, le bot et le MCP.
- **Un proxy devant le serveur** doit laisser passer la connexion telle quelle (TCP), ou utiliser le certificat et la clé du serveur. Sinon, plus personne ne se connecte.

## Ce que l'admin doit faire

1. Si vous venez de la 0.15 ou d'avant, lisez d'abord les [notes de la 0.16](https://github.com/smbpunt/disvoice/releases/tag/v0.16.0-beta.1) : les membres perdent leurs accès jusqu'à ce que vous leur donniez un rôle.
2. Arrêtez le serveur et copiez tout le dossier `data/`.
3. Mettez à jour le serveur, et le programme de musique si vous l'avez installé. Recompilez le bot et le MCP depuis les sources de cette version.
4. Demandez à chacun de télécharger la nouvelle application.

Les comptes, les rôles, les messages et les fichiers sont gardés. Depuis la 0.16, la base ne change pas de format : le serveur n'en fait donc pas de copie cette fois-ci. Revenir en arrière : [mode d'emploi](https://github.com/smbpunt/disvoice#mettre-à-jour-et-revenir-en-arrière).
