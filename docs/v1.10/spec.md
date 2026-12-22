# V1.10 — Vocal

Choix fonctionnels arrêtés avec Bastien le 22/12/2026.

La V1.10 apporte deux fonctionnalités : la parole prioritaire et l'alerte micro coupé.

## 1. Parole prioritaire

### Qui et comment

- Réservée aux **admins**. Le serveur vérifie le droit.
- Déclenchée par une **touche dédiée maintenue**. Parler normalement ne change rien.
- La touche **ouvre le micro** : ni seuil ni touche push-to-talk nécessaires. Mêmes 200 ms après le relâchement.
- Micro coupé, casque coupé ou coupure par un admin passent avant la touche : elle ne fait rien.
- La touche se règle dans l'onglet « Raccourcis », comme le push-to-talk : une touche ou un bouton de souris, sans combinaison, vide par défaut. La ligne n'apparaît que si l'on est admin d'au moins un serveur.

### Effet

- Elle ne porte que dans **le canal vocal de l'admin**.
- Chez les auditeurs, les **autres voix** et le **son des partages d'écran** sont baissés, y compris le partage de l'admin prioritaire. Les sons d'interface ne changent pas.
- Deux admins prioritaires en même temps s'entendent à plein. Un admin qui parle sans la touche est baissé comme les autres.
- L'admin qui tient la touche n'a rien de baissé chez lui.
- Le volume local réglé sur l'admin s'applique toujours.
- Fondu : baisse en 0,1 s à l'appui, remontée en 0,5 s après le relâchement.
- Un auditeur ne peut pas la refuser.

### Atténuation

- Réglée par l'admin, **une valeur pour tout le serveur** : 0 à 100 % par pas de 10, **70 %** par défaut.
- 0 % : aucun effet. 100 % : les autres sont coupés.
- Modifiable dans l'écran d'administration et dans le fichier de configuration (donc MCP et bot).

### Affichage

- Une icône et un anneau distinct sur l'admin, dans la liste des participants et la vue d'appel. Aucun son.
- Visible **dans le canal seulement**. Ailleurs, l'admin apparaît simplement comme en train de parler.

## 2. Alerte micro coupé

### Quand

On parle en vocal alors que personne ne reçoit la voix :

- micro coupé par soi-même ;
- micro coupé par un admin ;
- push-to-talk non enfoncé (réglage à part, **activé** par défaut).

Jamais d'alerte casque coupé, ni quand on est seul dans le canal.

### Détection

- Même détection de voix qu'en activation vocale, avec son seuil, après réduction de bruit et annulation d'écho.
- Il faut **1,5 s de voix cumulée sur les 3 dernières secondes**, pour ignorer une toux ou un rire.

### Répétition

- **Une seule alerte par coupure**. Elle se réarme quand le micro est rouvert puis recoupé.
- En push-to-talk : elle se réarme après un appui sur la touche.

### Forme

- Un son dédié et le bouton micro qui clignote avec « On ne vous entend pas ».
- Le même son et le même texte dans les trois cas.
- Le visuel reste **5 secondes**, ou disparaît dès que le micro est rétabli.

### Réglages

- Activée par défaut.
- Un interrupteur avec « Écouter » dans la catégorie de sons « Micro et casque ». Couper le son garde le visuel.
- « Ne pas déranger » ou sons d'interface coupés : visuel seulement.

## Hors de la V1.10

- Chuchotement : passé dans « Plus tard ».
- Canal AFK : plus tard.
