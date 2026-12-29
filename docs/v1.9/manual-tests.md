# Disvoice V1.9 — Essais à la main

Partie V1.9 de [MANUAL-TESTS.md](../MANUAL-TESTS.md). Les essais ont été ajoutés tâche par tâche (T145 à T151), puis complétés par la recette T152 ([acceptance.md](acceptance.md)) ; aucun n'est fait.

## 14. V1.9

À prévoir pour la séance, dès la préparation :

- Un serveur joignable depuis Internet et un autre derrière un pare-feu, pour voir de vrais sites (article, YouTube, image directe, site lent).
- L'image Docker : accès sortant depuis le conteneur (la résolution de noms est vérifiée par T152).
- La carte à l'écran : arrivée d'un aperçu sans saut de lecture, spoiler, croix, boîte d'avertissement, onglet d'admin.

Essais (rien n'a été vu à l'écran) :

- **T145.1** — Envoyer un lien de page avec des balises Open Graph : la carte apparaît sous le message au bout de quelques secondes ; la lecture ne bouge pas si l'on est remonté dans le fil.
- **T145.2** — La carte montre le nom du site, le titre en gras, 3 lignes de description au plus et l'hôte en petit, entre les fichiers et les réactions.
- **T145.3** — Un lien YouTube donne une carte « YouTube », avec le titre et la chaîne.
- **T145.4** — Cliquer sur la carte ou sur son titre ouvre « Ouvrir ce lien dans votre navigateur ? » avec l'adresse entière. « Annuler », Échap et un clic dehors ferment sans rien ouvrir ; « Ouvrir » lance le navigateur.
- **T145.5** — Un lien de profil dans la fiche de membre ouvre toujours sa boîte, inchangée.
- **T145.6** — Avec `||lien||`, aucun aperçu ; un clic sur le spoiler révèle à la fois le texte et l'aperçu.
- **T145.7** — Cocher « Masquer les aperçus de liens » (Apparence) fait disparaître tous les aperçus ; la case reste cochée après redémarrage ; décochée, ils reviennent.
- **T145.8** — Un admin désactive les aperçus : ils disparaissent chez tous ; réactivés, ils reviennent sans rechargement.
- **T145.9** — Un titre contenant `**gras** @tous :smile: <b>` s'affiche tel quel, sans gras, sans mention et sans notification.
- **T145.10** — Dans un canal sans mise en forme, `||lien||` affiche l'aperçu.
- **T146.1** — Poster un lien réel (page avec image, YouTube, image directe) dans un canal puis dans un message privé : la carte arrive chez deux clients ; la ligne « Aperçus de liens » du stockage grossit.
- **T147.1** — Une page avec `og:image` montre sa miniature à droite de la carte, sans saut de lecture à son arrivée.
- **T147.2** — Une page dont l'image échoue montre la carte sans miniature et sans message.
- **T147.3** — Un lien direct vers un PNG s'affiche sous le message, à la taille d'une pièce jointe ; le lien reste dans le texte.
- **T147.4** — Un clic sur cette image ouvre la visionneuse : domaine en titre, ni flèches, ni « Enregistrer sous… » ; Échap ferme.
- **T147.5** — Un message avec images jointes et un lien direct : les flèches de la visionneuse ne passent que par les pièces jointes.
- **T147.6** — Lien dans un spoiler : aucun `GET /previews` dans le journal du serveur avant le clic ; l'image arrive après.
- **T147.7** — « Masquer les aperçus de liens » coché pendant que la visionneuse montre une image directe : elle se ferme ; décoché, l'image revient.
- **T147.8** — Un même lien posté deux fois : les deux images s'affichent et s'ouvrent chacune.
- **T147.9** — En thème clair et sombre, la miniature de la carte reste sobre.
- **T149.1** — Sur mon message, survoler la carte montre la croix en haut à droite, avec l'infobulle « Retirer l'aperçu » ; elle disparaît quand la souris sort.
- **T149.2** — Un clic sur la croix retire l'aperçu chez tous, sans confirmation, et n'ouvre pas « Ouvrir ce lien ».
- **T149.3** — Sur l'image d'un lien direct, la croix se pose au coin de l'image ; un clic hors croix ouvre toujours la visionneuse.
- **T149.4** — Membre : aucune croix sur le message d'un autre ; admin : croix dans un canal et dans une conversation dont il est participant.
- **T149.5** — Un admin retire l'aperçu d'un message de bob : bob voit le bandeau et entend le son ; bob retire le sien : ni bandeau ni son.
- **T149.6** — Un refus du serveur affiche « Retrait de l'aperçu impossible : … » et l'aperçu reste.
- **T149.7** — La croix au survol ne fait bouger ni la lecture ni le défilement du fil.
- **T150.1** — En admin, l'onglet « Aperçus de liens » s'affiche à côté des autres et la mise en page tient.
- **T150.2** — L'interrupteur bascule et son libellé suit.
- **T150.3** — Ajouter « Café.FR » donne `xn--caf-dma.fr`, puis le champ se vide.
- **T150.4** — Saisir « https://x.fr/ » affiche « Domaine invalide. ».
- **T150.5** — « Retirer » enlève le bon domaine.
- **T150.6** — Avec beaucoup de domaines, la liste défile et les noms longs sont tronqués.
- **T150.7** — La ligne « Aperçus de liens » apparaît dans l'onglet Stockage.
- **T150.8** — Deux fenêtres admin : un changement fait dans l'une apparaît dans l'autre.
- **T151.1** — Avec le MCP branché sur un vrai serveur et un vrai LLM : lire, désactiver et réactiver `[link_previews]`, lire le stockage.
- **T152.1** — Serveur lancé par l'image Docker `0.9.0-beta.1`, derrière le pare-feu habituel : un lien de page réel, un lien YouTube et une image directe postés dans un canal ont leur aperçu en moins de 3 s (accès sortant en 80 et 443) ; le journal du conteneur ne donne que la cause et l'hôte d'un échec.

## Choix à valider (V1.9)

34 choix de cadrage, détaillés dans [decisions.md](decisions.md#v19--choix-du-cadrage). À regarder en premier : R1 (le seul qui départage la spec et une exigence existante), puis S4, A1, S1, A3.

- **Affichage** : A1 avertissement de la carte seulement ; A2 domaine du lien écrit, en `xn--` pour un nom accentué ; A3 image directe réduite à 1 600 px ; A4 première image d'une image animée ; A5 YouTube sans repli sur la page ; A6 pas d'aperçu sans titre ; A7 croix sans confirmation ; A8 lien entre accents graves compté quand la mise en forme est désactivée ; A9 pas d'aperçu non plus dans le dernier message d'une conversation, la recherche, la ligne de commande, le bot ; A10 adresse normalisée dans la boîte ; A11 aperçu masqué si son lien est introuvable et qu'un spoiler reste fermé.
- **Retrait et modération** : R1 un admin retire un aperçu dans une conversation s'il en est participant, jamais sinon ; R2 son du bandeau repris du profil ; R3 rien de gardé pour un auteur hors ligne ; R4 aperçu échoué non retenté à la modification.
- **Serveur** : S1 désactivés = cachés et gardés ; S2 changement de liste sans effet sur l'existant ; S3 liste autorisée sur le lien, liste interdite sur chaque requête ; S4 quota total, que les aperçus peuvent remplir ; S5 pas de purge dédiée ; S6 adresses du serveur lui-même refusées ; S7 10 s pour la page et 10 s pour l'image ; S8 `http` sur 80 et `https` sur 443 ; S9 hôte d'un lien de canal dans le journal ; S10 réutilisation entre lieux ; S11 autorités embarquées ; S12 `security-review` sur les six tâches sensibles.
- **Limites chiffrées** : L1 miniature ; L2 décodage ; L3 textes ; L4 débit par membre ; L5 chargements simultanés ; L6 mémoire des échecs ; L7 domaines par liste.
- **Pris après le prototype T140** ([decisions.md](decisions.md#v19--mesures-du-prototype-t140)) : P1 page de plus de 1 Mo sans aperçu (3 pages de presse sur 20) ; P2 plafond de décodage à 8 millions de pixels ; P4 fichiers tronqués refusés, lot par mutation sans panique ; P6 pas d'aperçu pour un site qui répond `403` au serveur.
- **Pris en route** ([decisions.md](decisions.md#v19--choix-pris-en-route)) : X1 emoji composé d'un titre affiché en ses parties ; X2 blancs particuliers remplacés par une espace.
- **T142 et T143** : X3 `Content-Length` court respecté ; X4 `identity` refusé ; X5 repli sur `<title>` ; X6 seule `og:image` ; X7 `<meta>` hors en-tête.
- **T144** : X8 calcul des 64 Mio (PNG 16 bits refusé dès 5,6 millions de pixels) ; X9 plafonds en plus pour le JPEG et le WebP.
- **T146 et T147** : X10 `404` sans jeton ; X11 débit pris à l'entrée en file ; X12 miniature à droite, 80 pt ; X13 image directe nommée par son domaine.
- **T148** : X14 retrait sans rien à retirer = `ack` sans effet ; X15 lien modifié pendant la désactivation = ancien aperçu effacé sans annonce.
- **T150 et T151** : X16 domaine déjà listé refusé ; X17 compteur « n sur 100 » ; X18 réglages redemandés à l'ouverture ; X19 la ligne de commande n'affiche aucun événement d'aperçu.
- **T152** : X20 mémoire résidente de +145,2 Mio pour un JPEG progressif CMYK au plafond (tas : +97,9 Mio, cible 128).
