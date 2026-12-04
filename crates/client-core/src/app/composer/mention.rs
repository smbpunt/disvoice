//! Autocomplétion des mentions (F113), en logique pure : taper `@` propose
//! les pseudos, filtrés à la frappe ; les flèches choisissent, Entrée ou
//! Tab valide, Échap ferme la liste.
//!
//! La mention en cours de frappe est le dernier `@` avant le curseur, en
//! début de texte ou après un blanc, et tout ce qui le sépare du curseur :
//! un pseudo peut contenir des espaces. Le client ne fait que proposer du
//! texte : c'est le serveur qui décide qui est mentionné (F112).

use disvoice_protocol::MAX_NICKNAME_CHARS;

/// Nombre maximal de pseudos proposés à la fois.
pub(crate) const MAX_SUGGESTIONS: usize = 8;

/// Mention en cours de frappe : place du `@` dans le brouillon (en octets)
/// et texte tapé entre lui et le curseur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Typed<'a> {
    pub(crate) at: usize,
    pub(crate) text: &'a str,
}

impl Typed<'_> {
    /// Fin de la mention tapée : la place du curseur, en octets.
    fn end(self) -> usize {
        self.at + 1 + self.text.len()
    }
}

/// Mention en cours de frappe juste avant le curseur `caret` (en octets),
/// s'il y en a une.
pub(crate) fn typed(draft: &str, caret: usize) -> Option<Typed<'_>> {
    let draft = draft.get(..caret)?;
    let at = draft.rfind('@')?;
    let before = draft[..at].chars().next_back();
    if before.is_some_and(|character| !character.is_whitespace()) {
        return None;
    }
    let text = &draft[at + 1..];
    let fits = text.chars().count() <= MAX_NICKNAME_CHARS;
    let starts = text
        .chars()
        .next()
        .is_none_or(|first| !first.is_whitespace());
    (fits && starts).then_some(Typed { at, text })
}

/// Pseudos qui commencent par `typed`, sans tenir compte de la casse, triés
/// sur leurs minuscules, sans doublon, [`MAX_SUGGESTIONS`] au plus.
pub(crate) fn filter<'a>(candidates: &'a [String], typed: &str) -> Vec<&'a str> {
    let wanted = typed.to_lowercase();
    let mut found: Vec<(String, &str)> = candidates
        .iter()
        .map(|name| (name.to_lowercase(), name.as_str()))
        .filter(|(lower, _)| lower.starts_with(&wanted))
        .collect();
    found.sort();
    found.dedup_by(|a, b| a.0 == b.0);
    found
        .into_iter()
        .take(MAX_SUGGESTIONS)
        .map(|(_, name)| name)
        .collect()
}

/// Règle : une mention déjà tapée en entier, c'est-à-dire un pseudo connu
/// suivi d'un blanc (« @bob le » quand « bob » est connu), ne rouvre pas
/// la liste d'elle-même, même si un pseudo plus long commence pareil
/// (« bob le bricoleur ») : Entrée envoie alors le message tel quel au
/// lieu de compléter par surprise. Pour le pseudo plus long, on le choisit
/// dans la liste ouverte par « @bob ».
pub(crate) fn settled(candidates: &[String], typed: &str) -> bool {
    let typed = typed.to_lowercase();
    candidates.iter().any(|name| {
        typed
            .strip_prefix(&name.to_lowercase())
            .is_some_and(|rest| rest.starts_with(char::is_whitespace))
    })
}

/// Brouillon une fois le pseudo choisi, et la nouvelle place du curseur :
/// la mention tapée devant le curseur est remplacée par `@pseudo` suivi
/// d'une espace (celle qui suit déjà, s'il y en a une), le reste du texte
/// est gardé et le curseur passe après l'espace.
pub(crate) fn complete(draft: &str, typed: Typed<'_>, nickname: &str) -> (String, usize) {
    let rest = &draft[typed.end()..];
    let blank = rest.chars().next().filter(|next| next.is_whitespace());
    let space = if blank.is_some() { "" } else { " " };
    let completed = format!("{}@{nickname}{space}{rest}", &draft[..typed.at]);
    let caret = typed.at + 1 + nickname.len() + blank.map_or(1, char::len_utf8);
    (completed, caret)
}

/// État de la liste proposée : pseudo choisi, liste fermée par Échap.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Suggestions {
    selected: usize,
    dismissed: bool,
}

impl Suggestions {
    /// Nouvelle frappe : la liste se rouvre sur le premier pseudo.
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    /// Échap : la liste se ferme jusqu'à la prochaine frappe.
    pub(crate) fn dismiss(&mut self) {
        self.dismissed = true;
    }

    /// La liste a-t-elle été fermée par Échap ?
    pub(crate) fn dismissed(self) -> bool {
        self.dismissed
    }

    /// Place du pseudo choisi parmi `count` proposés.
    pub(crate) fn selected(self, count: usize) -> usize {
        self.selected.min(count.saturating_sub(1))
    }

    /// Flèche haut : pseudo précédent, le dernier après le premier.
    pub(crate) fn previous(&mut self, count: usize) {
        let current = self.selected(count);
        self.selected = if current == 0 {
            count.saturating_sub(1)
        } else {
            current - 1
        };
    }

    /// Flèche bas : pseudo suivant, le premier après le dernier.
    pub(crate) fn next(&mut self, count: usize) {
        let current = self.selected(count);
        self.selected = if current + 1 >= count { 0 } else { current + 1 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    /// F113 : `@` en début de texte ou après un blanc ouvre la recherche,
    /// pas au milieu d'un mot (une adresse électronique).
    #[test]
    fn a_mention_starts_after_a_blank() {
        fn at_end(draft: &str) -> Option<(usize, &str)> {
            typed(draft, draft.len()).map(|typed| (typed.at, typed.text))
        }
        assert_eq!(at_end("@"), Some((0, "")));
        assert_eq!(at_end("salut @Je"), Some((6, "Je")));
        assert_eq!(at_end("moi@exemple.org"), None);
        assert_eq!(at_end("sans arobase"), None);
        assert_eq!(at_end("@ blanc"), None);
        // Un pseudo avec espaces reste en cours de frappe.
        assert_eq!(at_end("@jean pi"), Some((0, "jean pi")));
        let long = format!("@{}", "a".repeat(MAX_NICKNAME_CHARS + 1));
        assert_eq!(at_end(&long), None);
    }

    /// F113 : la mention en cours est celle devant le curseur, pas celle de
    /// la fin du brouillon.
    #[test]
    fn the_mention_in_progress_is_the_one_at_the_caret() {
        let draft = "@bo et la suite @carol";
        assert_eq!(typed(draft, 0), None);
        assert_eq!(typed(draft, 3).map(|typed| typed.text), Some("bo"));
        assert_eq!(typed(draft, 9).map(|typed| typed.text), Some("bo et la"));
        assert_eq!(
            typed(draft, draft.len()).map(|typed| typed.text),
            Some("carol")
        );
        // Curseur hors du texte ou au milieu d'un caractère : rien.
        assert_eq!(typed("é", 1), None);
        assert_eq!(typed("@a", 9), None);
    }

    /// F113 : un pseudo connu tapé en entier puis un blanc clôt la mention,
    /// même si un pseudo plus long commence pareil.
    #[test]
    fn a_known_nickname_followed_by_a_blank_is_settled() {
        let candidates = names(&["bob", "bob le bricoleur"]);
        assert!(settled(&candidates, "bob le"));
        assert!(settled(&candidates, "BOB "));
        assert!(!settled(&candidates, "bob"));
        assert!(!settled(&candidates, "bobby le"));
        assert!(!settled(&names(&["bob le bricoleur"]), "bob le"));
    }

    /// F113 : filtre à la frappe, sans casse, pseudo avec espaces compris.
    #[test]
    fn candidates_are_filtered_as_you_type() {
        let candidates = names(&["bob", "Jean Pierre", "jean", "Béa", "bob", "carol"]);
        assert_eq!(
            filter(&candidates, ""),
            ["bob", "Béa", "carol", "jean", "Jean Pierre"]
        );
        assert_eq!(filter(&candidates, "JE"), ["jean", "Jean Pierre"]);
        assert_eq!(filter(&candidates, "jean p"), ["Jean Pierre"]);
        assert_eq!(filter(&candidates, "bé"), ["Béa"]);
        assert!(filter(&candidates, "jean pierre ").is_empty());
        let many: Vec<String> = (0..20).map(|index| format!("u{index:02}")).collect();
        assert_eq!(filter(&many, "u").len(), MAX_SUGGESTIONS);
    }

    #[test]
    fn completing_replaces_the_typed_mention() {
        let draft = "salut @jean p";
        let typed_at_end = typed(draft, draft.len()).unwrap();
        assert_eq!(
            complete(draft, typed_at_end, "Jean Pierre"),
            ("salut @Jean Pierre ".to_owned(), 19)
        );
        // Au milieu du texte : la suite est gardée, sans double espace.
        let draft = "@bo et toi";
        let (completed, caret) = complete(draft, typed(draft, 3).unwrap(), "bob");
        assert_eq!(completed, "@bob et toi");
        assert_eq!(&completed[caret..], "et toi");
        let draft = "@bo,";
        let (completed, caret) = complete(draft, typed(draft, 3).unwrap(), "bob");
        assert_eq!((completed.as_str(), caret), ("@bob ,", 5));
    }

    /// F113 : les flèches font le tour de la liste.
    #[test]
    fn arrows_wrap_around_the_list() {
        let mut list = Suggestions::default();
        assert_eq!(list.selected(3), 0);
        list.previous(3);
        assert_eq!(list.selected(3), 2);
        list.next(3);
        assert_eq!(list.selected(3), 0);
        list.next(3);
        assert_eq!(list.selected(3), 1);
        // La liste raccourcit : le choix reste dedans.
        assert_eq!(list.selected(1), 0);
        list.dismiss();
        assert!(list.dismissed());
        list.reset();
        assert_eq!((list.selected(3), list.dismissed()), (0, false));
    }
}
