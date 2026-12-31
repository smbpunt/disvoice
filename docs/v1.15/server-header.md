# V1.15 — L'en-tête du serveur et le retour à l'accueil

Choix fonctionnel arrêté avec Bastien le 30/12/2026, prévu pour la `0.15` avec l'[écran d'administration](spec.md). Codé par T254 : voir la [recette](acceptance.md).

Retour de Bastien le 29/12/2026 : sous Windows, la photo du serveur touche presque la ligne du dessous, et « ← Accueil » est serré au-dessus. [Maquette retenue, la A](https://claude.ai/code/artifact/10f78303-9cad-42a7-953b-b7e3008ffb10#artboard-Entete-A-loupe).

- **« ← Accueil » quitte le haut du panneau des canaux** (F165). Une **maison** le remplace dans la barre du haut, juste à gauche de la loupe, à la hauteur du champ de recherche, avec « Accueil » au survol. La recherche reste centrée.
- **Serveur hors ligne** : la maison est à la même place, même sans recherche.
- **L'en-tête respire** : 12 px autour de la photo du serveur. Le bandeau du serveur et celui du canal font 68 px, donc leurs lignes s'alignent.

Côté client seulement : ni le protocole ni le serveur ne changent.
