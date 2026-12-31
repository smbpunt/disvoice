//! Names of the nine colours of a role (F592).

use super::{Lang, en, fr};
use crate::app::NamedColor;

impl NamedColor {
    /// Its name in the requested language.
    pub fn name(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::palette::name(self),
            Lang::En => en::palette::name(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    /// F592: nine colours, each with its own name in both languages.
    #[test]
    fn every_colour_has_its_own_name() {
        for lang in [Lang::Fr, Lang::En] {
            let names = NamedColor::ALL.map(|color| color.name(lang));
            assert_eq!(HashSet::from(names).len(), 9, "{names:?}");
        }
    }
}
