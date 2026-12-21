# Disvoice V1.9 — Essais à la main

Partie V1.9 de [ESSAIS.md](../ESSAIS.md). Les essais s'ajoutent ici tâche par tâche ; aucun n'existe encore, rien n'étant codé.

## 14. V1.9

À prévoir pour la séance, dès la préparation :

- Un serveur joignable depuis Internet et un autre derrière un pare-feu, pour voir de vrais sites (article, YouTube, image directe, site lent).
- L'image Docker : résolution de noms et accès sortant depuis le conteneur.
- La carte à l'écran : arrivée d'un aperçu sans saut de lecture, spoiler, croix, boîte d'avertissement, onglet d'admin.

## Choix à valider (V1.9)

34 choix de cadrage, détaillés dans [decisions.md](decisions.md#v19--choix-du-cadrage). À regarder en premier : R1 (le seul qui départage la spec et une exigence existante), puis S4, A1, S1, A3.

- **Affichage** : A1 avertissement de la carte seulement ; A2 domaine du lien écrit, en `xn--` pour un nom accentué ; A3 image directe réduite à 1 600 px ; A4 première image d'une image animée ; A5 YouTube sans repli sur la page ; A6 pas d'aperçu sans titre ; A7 croix sans confirmation ; A8 lien entre accents graves compté quand la mise en forme est désactivée ; A9 pas d'aperçu non plus dans le dernier message d'une conversation, la recherche, la ligne de commande, le bot ; A10 adresse normalisée dans la boîte ; A11 aperçu masqué si son lien est introuvable et qu'un spoiler reste fermé.
- **Retrait et modération** : R1 un admin retire un aperçu dans une conversation s'il en est participant, jamais sinon ; R2 son du bandeau repris du profil ; R3 rien de gardé pour un auteur hors ligne ; R4 aperçu échoué non retenté à la modification.
- **Serveur** : S1 désactivés = cachés et gardés ; S2 changement de liste sans effet sur l'existant ; S3 liste autorisée sur le lien, liste interdite sur chaque requête ; S4 quota total, que les aperçus peuvent remplir ; S5 pas de purge dédiée ; S6 adresses du serveur lui-même refusées ; S7 10 s pour la page et 10 s pour l'image ; S8 `http` sur 80 et `https` sur 443 ; S9 hôte d'un lien de canal dans le journal ; S10 réutilisation entre lieux ; S11 autorités embarquées ; S12 `security-review` sur les six tâches sensibles.
- **Limites chiffrées** : L1 miniature ; L2 décodage ; L3 textes ; L4 débit par membre ; L5 chargements simultanés ; L6 mémoire des échecs ; L7 domaines par liste.
- **Pris après le prototype T140** ([decisions.md](decisions.md#v19--mesures-du-prototype-t140)) : P1 page de plus de 1 Mo sans aperçu (3 pages de presse sur 20) ; P2 plafond de décodage à 8 millions de pixels ; P4 fichiers tronqués refusés, lot par mutation sans panique ; P6 pas d'aperçu pour un site qui répond `403` au serveur.
- **Pris en route** ([decisions.md](decisions.md#v19--choix-pris-en-route)) : X1 emoji composé d'un titre affiché en ses parties ; X2 blancs particuliers remplacés par une espace.
- **T142 et T143** : X3 `Content-Length` court respecté ; X4 `identity` refusé ; X5 repli sur `<title>` ; X6 seule `og:image` ; X7 `<meta>` hors en-tête.
