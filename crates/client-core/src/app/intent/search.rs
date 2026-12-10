//! Actions on the search (F220, F222). Enter in the bar launches it
//! (`Intent::Submit(Field::Search)`); a click on a result is an ordinary jump
//! (`Intent::JumpToMessage`, F214).

/// Scope chosen in the search bar (F220).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SearchScopeChoice {
    /// "This channel" (default): the channel displayed at launch.
    #[default]
    Channel,
    /// "The whole server": the open server, not the others.
    Server,
}

impl SearchScopeChoice {
    /// The two choices, in bar order.
    pub const ALL: [Self; 2] = [Self::Channel, Self::Server];
}

/// User action on the search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SearchIntent {
    /// Choice of the scope, for the next search.
    Scope(SearchScopeChoice),
    /// Enter in the bar: launches the typed search.
    Launch,
    /// "See more results".
    More,
    /// "Retry" after a failure.
    Retry,
    /// Closes the search (button or Escape in the bar): the column
    /// returns to the members.
    Close,
}
