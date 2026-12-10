//! Actions sur la recherche (F220, F222). Entrée dans la barre la lance
//! (`Intent::Submit(Field::Search)`) ; le clic sur un résultat est un saut
//! ordinaire (`Intent::JumpToMessage`, F214).

/// Portée choisie dans la barre de recherche (F220).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SearchScopeChoice {
    /// « Ce canal » (par défaut) : le canal affiché au lancement.
    #[default]
    Channel,
    /// « Tout le serveur » : le serveur ouvert, pas les autres.
    Server,
}

impl SearchScopeChoice {
    /// Les deux choix, dans l'ordre de la barre.
    pub const ALL: [Self; 2] = [Self::Channel, Self::Server];
}

/// Action de l'utilisateur sur la recherche.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SearchIntent {
    /// Choix de la portée, pour la recherche suivante.
    Scope(SearchScopeChoice),
    /// Entrée dans la barre : lance la recherche saisie.
    Launch,
    /// « Voir plus de résultats ».
    More,
    /// « Réessayer » après un échec.
    Retry,
    /// Ferme la recherche (bouton ou Échap dans la barre) : la colonne
    /// revient aux membres.
    Close,
}
