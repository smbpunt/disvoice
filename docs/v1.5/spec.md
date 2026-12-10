# Disvoice V1.5 — Spec fonctionnelle (choix arrêtés)

Ce fichier rassemble les choix fonctionnels de la V1.5, arrêtés avec Bastien le 09/12/2026. Les exigences numérotées restent à écrire dans `docs/SPEC.md`, les tâches dans `docs/PLAN.md`.

La V1.5 porte sur le chat texte : mise en forme, liens, emojis et réactions, réponses, messages épinglés, recherche. Elle ne touche ni à l'audio, ni à la vidéo, ni au partage d'écran.

## Consigne pour les agents

Lis d'abord `CLAUDE.md` et ce fichier. Ce qui n'est pas écrit ici n'est pas dans la V1.5 : en cas de doute, ne pas l'ajouter. Le style visuel est celui de la V1.4. Tous les textes existent en français et en anglais. Les choix faits là où ce fichier ne dit rien sont notés « à valider par Bastien » dans `docs/DECISIONS.md`.

## 1. Mise en forme

- Un message peut contenir : **gras**, *italique*, ~~barré~~, `code` en ligne, bloc de code, citation, liste (à puces ou numérotée) et spoiler (texte caché, révélé d'un clic).
- Les blocs de code n'ont pas de couleurs.
- La mise en forme s'écrit au clavier (`**gras**`, `*italique*`, etc.).
- **Barre d'outils** : au-dessus de la saisie, des boutons Gras, Italique, Barré, Code, Citation, Liste et Spoiler. Avec un texte sélectionné, le bouton met la sélection en forme ; sans sélection, il insère la mise en forme et place le curseur dedans. Un second clic sur un texte déjà mis en forme l'enlève. Raccourcis : Ctrl/Cmd+B (gras) et Ctrl/Cmd+I (italique).
- La saisie accepte plusieurs lignes (Maj+Entrée pour un retour à la ligne, Entrée envoie).
- Les mentions (`@pseudo`, `@tous`) ne sont pas actives dans le code.
- **Option par canal** : un admin peut désactiver la mise en forme d'un canal (réglage du canal, « Mise en forme : activée / désactivée », activée par défaut). Désactivée, la barre d'outils disparaît et tous les messages du canal, anciens compris, s'affichent en texte brut. Les liens, les emojis et les réactions restent actifs.

## 2. Liens

- Une adresse `http` ou `https` collée dans un message est cliquable et s'ouvre dans le navigateur du système.
- On ne peut pas cacher une adresse derrière un texte. Pas d'aperçu automatique.

## 3. Emojis et réactions

- Un bouton emoji dans la saisie ouvre un sélecteur avec recherche. Taper `:nom:` propose une complétion.
- Un jeu d'emojis standard, pas d'emojis personnalisés.
- Sur un message, une action « Réagir » ouvre le même sélecteur.
- Les réactions s'affichent en pastilles avec un compteur. Un clic sur une pastille ajoute ou retire la sienne. Survoler une pastille montre qui a réagi.
- **5 emojis différents au maximum par message.** Au-delà, le sélecteur dit que la limite est atteinte ; on peut toujours cliquer une pastille existante.
- Un admin peut retirer n'importe quelle réaction.

## 4. Répondre à un message

- « Répondre » sur un message affiche au-dessus de la saisie une bande « Réponse à Alice », qu'on peut annuler.
- Dans le fil, la réponse montre le message cité sur une ligne, au-dessus d'elle.
- Cliquer sur le message cité saute à ce message, même ancien. Un bouton ramène aux derniers messages.
- Si le message d'origine est supprimé, on lit « Message supprimé ».
- La personne à qui on répond est prévenue comme pour une mention (surlignage, pastille, son). Dans les réglages, « Me prévenir quand on répond à mes messages » est coché par défaut. On ne se prévient pas soi-même.

## 5. Messages épinglés

- Les admins épinglent et désépinglent. Maximum 50 par canal.
- Un bouton dans l'en-tête du canal ouvre la liste des épinglés ; cliquer sur l'un saute à son message.
- Un message épinglé est marqué dans le fil. Quand un admin épingle, une ligne discrète le dit dans le canal.

## 6. Recherche

- Une barre de recherche avec le choix « Ce canal » ou « Tout le serveur ».
- Insensible à la casse et aux accents. Les résultats donnent l'auteur, la date et le canal, avec le mot cherché en évidence. Cliquer saute au message.
- On ne trouve jamais un message qu'on ne peut pas lire (canal réservé aux admins, historique « depuis l'arrivée »).
- Un message supprimé disparaît des résultats ; un message modifié se trouve par son nouveau texte.

## 7. Droits

- Un membre : écrit, met en forme, réagit, répond, cherche.
- Un admin : tout cela, plus épingler, retirer une réaction et régler la mise en forme d'un canal.

## Hors V1.5

Fichiers, images, avatars, messages privés, notifications système, couleurs dans les blocs de code, aperçu des liens, emojis personnalisés, texte cliquable qui cache une adresse, et tout ce que la feuille de route place après la 1.5.
