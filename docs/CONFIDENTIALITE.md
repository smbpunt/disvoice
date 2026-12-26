# Confidentialité : les vidéos YouTube dans Disvoice

Cette page dit ce que YouTube apprend quand on regarde une vidéo à plusieurs dans un canal vocal, et ce que Disvoice garde. Elle vaut à partir de la 0.14.

Disvoice n'a pas de service central : chaque serveur est hébergé par la personne qui l'a installé.

## Avant votre accord

Rien ne contacte YouTube depuis votre poste : ni lecteur, ni miniature.

Au premier « Regarder », Disvoice demande votre accord. Sans accord, rien n'est chargé. L'accord est gardé sur votre poste et se retire dans les réglages.

## Quand vous regardez une vidéo

Disvoice affiche le lecteur officiel de YouTube, qui utilise les services API de YouTube. Il contacte YouTube directement depuis votre poste. YouTube (Google) voit alors :

- votre adresse IP ;
- la vidéo regardée et ce que vous faites dans le lecteur ;
- que le lecteur est affiché par Disvoice, et les informations techniques habituelles d'un navigateur.

YouTube peut déposer des cookies et afficher ses publicités, qui passent aussi par les services de Google. Les cookies restent en mémoire et sont effacés à la fermeture du lecteur : rien n'est gardé sur le disque. Disvoice ne bloque ni ne modifie les publicités.

Aucun compte YouTube n'est utilisé. Un lien cliqué dans le lecteur s'ouvre dans votre navigateur, avec ses propres cookies.

Le lecteur est soumis aux [conditions d'utilisation de YouTube](https://www.youtube.com/t/terms) et aux [règles de confidentialité de Google](https://policies.google.com/privacy).

## Ce que le serveur demande à YouTube

Quand une vidéo est lancée, le serveur demande son titre à YouTube. Il n'envoie que l'identifiant de la vidéo : ni pseudo, ni message, ni cookie. YouTube voit l'adresse du serveur et la version de Disvoice.

Cette demande part même si les aperçus de liens sont désactivés, ou si YouTube est dans leurs domaines bloqués. Elle ne part pas si un admin a coupé la fonction.

À part cela, quand les aperçus de liens sont activés, le serveur contacte les sites cités dans les messages, YouTube compris, et garde l'aperçu (titre, texte, miniature).

## Ce qui est gardé

- **Dans le chat** : une note avec le titre, le lien de la vidéo et la personne qui l'a demandée, quand la vidéo est jouée ou refusée. Elle est gardée comme un message : elle suit la durée de garde du canal et peut être supprimée.
- **La file en cours** : en mémoire sur le serveur, perdue à son redémarrage.
- **Rien d'autre pour une vidéo lancée.** La vidéo ne passe pas par le serveur et n'est pas enregistrée.

La note fait partie de la base du serveur, donc de ses sauvegardes.

## Ce que Disvoice ne vérifie pas

YouTube marque certaines vidéos comme destinées aux enfants (« Made for Kids »). Disvoice ne lit pas cette marque, faute de clé Google.
