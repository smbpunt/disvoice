# Confidentialité : la musique et les vidéos YouTube dans Disvoice

Cette page dit ce que YouTube apprend quand on écoute une musique ou regarde une vidéo à plusieurs dans un canal vocal, et ce que Disvoice garde. Elle vaut à partir de la 0.14.

Disvoice n'a pas de service central : chaque serveur est hébergé par la personne qui l'a installé.

## Avant votre accord

Rien ne contacte YouTube depuis votre poste : ni lecteur, ni miniature.

Au premier « Regarder », Disvoice demande votre accord. Sans accord, rien n'est chargé. L'accord est gardé sur votre poste et se retire dans les réglages.

## Quand vous regardez une vidéo

Disvoice affiche le lecteur officiel de YouTube, qui utilise les services API de YouTube. Il contacte YouTube directement depuis votre poste. YouTube (Google) voit alors :

- votre adresse IP ;
- la vidéo regardée et ce que vous faites dans le lecteur ;
- que le lecteur est affiché par Disvoice, et les informations techniques habituelles d'un navigateur.

YouTube peut déposer des cookies et afficher ses publicités, qui passent aussi par les services de Google. Les cookies restent en mémoire et sont effacés à la fermeture du lecteur. Sous Windows, le lecteur crée aussi un dossier technique temporaire, supprimé à sa fermeture, ou au lancement suivant si Disvoice s'est arrêté avant. Disvoice ne bloque ni ne modifie les publicités.

Ouvrir la vidéo à part, la mettre en plein écran ou la ramener dans l'appel ferme le lecteur et en ouvre un autre : YouTube est alors contacté de nouveau, dans les mêmes conditions.

Aucun compte YouTube n'est utilisé. Un lien cliqué dans le lecteur s'ouvre dans votre navigateur, avec ses propres cookies.

Le lecteur est soumis aux [conditions d'utilisation de YouTube](https://www.youtube.com/t/terms) et aux [règles de confidentialité de Google](https://policies.google.com/privacy).

## Quand vous écoutez une musique

Votre poste ne contacte pas YouTube : ni pour chercher un titre, ni pour écouter. Tout passe par le serveur, et aucun accord n'est demandé.

## Ce que le serveur demande à YouTube

Quand une vidéo est lancée, le serveur demande son titre à YouTube. Il n'envoie que l'identifiant de la vidéo. YouTube voit l'adresse du serveur et la version de Disvoice.

La musique, la recherche par titre et les playlists passent par le programme de musique, si la personne qui héberge le serveur l'a installé. Il contacte YouTube depuis la machine où il tourne, et YouTube voit l'adresse de cette machine. De vos demandes, il n'envoie que :

- le titre écrit après `!play` ou `!watch`, pour une recherche ;
- l'identifiant de la vidéo ou de la playlist lancée.

Dans les deux cas, ni pseudo, ni message, ni cookie ne part.

Ces demandes partent même si les aperçus de liens sont désactivés, ou si YouTube est dans leurs domaines bloqués. Elles ne partent pas si un admin a coupé la fonction.

Le programme de musique contacte aussi GitHub chaque jour, pour tenir `yt-dlp` à jour, et essaie chaque nouvelle version sur une vidéo publique de YouTube, toujours la même. Cela continue même si la fonction est coupée, tant que le programme tourne. Rien de ce que vous cherchez ou écoutez n'y est envoyé.

À part cela, quand les aperçus de liens sont activés, le serveur contacte les sites cités dans les messages, YouTube compris, et garde l'aperçu (titre, texte, miniature).

## Ce qui est gardé

- **Dans le chat** : une note avec le titre, le lien et la personne qui l'a demandée, quand vient le tour de la musique ou de la vidéo, jouée ou refusée. Une playlist n'en laisse qu'une, dès son ajout, avec son lien et le nombre d'éléments ajoutés. Elle est gardée comme un message : elle suit la durée de garde du canal et peut être supprimée.
- **La file en cours** : en mémoire sur le serveur, perdue à son redémarrage.
- **Le son d'une musique** : dans un fichier temporaire du programme de musique, effacé 10 minutes après que le dernier canal a fini de l'écouter, ou plus tôt si la place manque. Si le programme s'arrête avant, le fichier est effacé à son prochain démarrage.
- **Rien d'autre.** Une vidéo ne passe pas par le serveur et n'est pas enregistrée. Une recherche n'est ni publiée ni gardée : seule la personne qui cherche voit ses résultats.

La note fait partie de la base du serveur, donc de ses sauvegardes.

## Ce que Disvoice ne vérifie pas

YouTube marque certaines vidéos comme destinées aux enfants (« Made for Kids »). Disvoice ne lit pas cette marque, faute de clé Google.
