# Disvoice V1.15 — Tâches terminées

Partie V1.15 de [HISTORY.md](../HISTORY.md).

## Étape 144

- [x] **T252** — Serveur : voix perdue (dev senior, sensible).
  - **Fait le 30/12/2026** : lignes de l'offre réutilisées (`voice/tracks.rs`), repos d'une seconde, plafond de 50, avertissement au journal, abandon d'une offre défait aussi dans str0m (`voice/peer.rs`, `abandon_offer`). L'heure est passée en paramètre. `PROTOCOL.md` dit qu'un `mid` est réutilisé.
  - **La panne d'abord** : les deux tests, écrits avant la correction, échouaient à la 61e arrivée.
  - **F591** : `a_hundred_arrivals_are_all_heard`, `a_full_channel_changes_entirely_while_the_answers_are_late`, `a_line_reopened_by_an_abandoned_offer_is_reopened_again`, `a_line_put_to_rest_by_an_abandoned_offer_is_put_to_rest_again`, `rollback_puts_the_lines_back_in_the_session`, `a_line_rests_before_it_carries_another_voice`, `a_full_channel_of_large_identifiers_fits_in_an_offer`, `at_the_limit_the_oldest_free_line_serves_without_rest`, `beyond_the_limit_an_arrival_waits_for_a_free_line` ; vrai serveur : `seventy_arrivals_are_all_heard`. Mesure, ignorée par défaut : `a_thousand_arrivals_leave_a_small_offer`.
  - **Mesures** : [decisions.md](decisions.md#mesures-de-t252-30122026).
  - **Limites** : au plafond, un paquet très en retard peut sortir sous un autre nom ; la règle de repos est prouvée avec une horloge fausse, pas avec un paquet retardé sur un réseau.
  - **Revue** : `code-review medium`, aucune remarque ; lignes, abandon d'offre et protocole lus par l'orchestrateur.
- [x] **T254** — Client : en-tête et maison (dev junior, simple).
  - **Fait le 30/12/2026** : maison dans la barre du haut (`views/home_button.rs`), posée à part de la recherche ; « ← Accueil » supprimé du panneau des canaux et de l'écran hors ligne ; bandeaux du serveur, du canal, d'un message privé et de la vue d'appel à 68 pixels (mesure `banner`).
  - **Exigences** : F165 : `the_house_replaces_the_back_link`, `the_keyboard_reaches_the_house_of_a_server` ; F589 : `the_house_is_left_of_the_centred_search`, `the_house_keeps_its_place_offline`, `the_house_leads_home_by_click_and_keyboard` ; F590 : `the_banners_have_one_height`, `the_call_banner_cuts_nothing`.
  - **Limites** : rien vu à l'écran ; les tests de hauteur lisent les mesures et le texte des vues, pas un rendu ; la maison ne déplace pas la fenêtre d'après le code seulement (T254.2).
  - **Revue** : `code-review medium` par un agent Opus, deux remarques, corrigées : Tab faisait sortir de la saisie vers la maison (`tab_stays_in_the_composer_of_a_channel_alone`).
