//! Initiales et teinte d'un serveur ou d'une personne sans image (F160) :
//! deux lettres et une teinte parmi cinq, toujours les mêmes pour un même
//! nom. Le thème de l'interface fait de la teinte un fond et une encre.

/// Teinte d'une tuile d'initiales ou d'un avatar (F160), et couleur d'un
/// dossier de « Vos serveurs » (F176), gardée par son nom dans
/// `library.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tint {
    /// Corail.
    Coral,
    /// Pervenche.
    Periwinkle,
    /// Vert.
    Green,
    /// Sable.
    Sand,
    /// Violet.
    Violet,
}

impl Tint {
    /// Les cinq teintes, dans l'ordre du tirage.
    pub const ALL: [Tint; 5] = [
        Tint::Coral,
        Tint::Periwinkle,
        Tint::Green,
        Tint::Sand,
        Tint::Violet,
    ];

    /// Teinte d'un nom : empreinte FNV-1a de ses octets, modulo cinq.
    /// Stable d'un lancement et d'une machine à l'autre (pas de
    /// `DefaultHasher`, dont l'algorithme peut changer).
    pub fn of(name: &str) -> Tint {
        let hash = name.trim().bytes().fold(FNV_OFFSET, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(FNV_PRIME)
        });
        // Le reste d'une division par cinq tient dans un `usize`.
        Tint::ALL[(hash % 5) as usize]
    }
}

const FNV_OFFSET: u32 = 0x811c_9dc5;
const FNV_PRIME: u32 = 0x0100_0193;

/// Initiales et teinte d'un nom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monogram {
    /// Deux lettres en capitales (une seule si le nom n'en a qu'une, aucune
    /// pour un nom vide).
    pub initials: String,
    /// Teinte, la même pour un même nom.
    pub tint: Tint,
}

impl Monogram {
    /// Initiales et teinte de `name`.
    pub fn of(name: &str) -> Monogram {
        Monogram {
            initials: initials(name),
            tint: Tint::of(name),
        }
    }
}

/// Deux lettres : la première de chacun des deux premiers mots, ou les
/// deux premières d'un nom d'un seul mot (« Famille » donne « FA », comme
/// dans la maquette). Seuls les caractères alphanumériques comptent : un
/// emoji ou une ponctuation ne donne pas d'initiale.
fn initials(name: &str) -> String {
    let words: Vec<Vec<char>> = name
        .split_whitespace()
        .map(|word| word.chars().filter(|c| c.is_alphanumeric()).collect())
        .filter(|letters: &Vec<char>| !letters.is_empty())
        .collect();
    let letters: Vec<char> = match words.as_slice() {
        [] => Vec::new(),
        [only] => only.iter().take(2).copied().collect(),
        [first, second, ..] => vec![first[0], second[0]],
    };
    // Une lettre dont la capitale en fait plusieurs (« ß ») n'en garde
    // que la première : toujours deux lettres au plus.
    letters
        .into_iter()
        .filter_map(|letter| letter.to_uppercase().next())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_always_gets_the_same_tint() {
        for name in ["Les Veilleurs", "Atelier Rust", "", "Camille", "😀 fête"] {
            assert_eq!(Tint::of(name), Tint::of(name), "{name}");
            assert_eq!(Monogram::of(name), Monogram::of(name), "{name}");
        }
        // Les blancs autour du nom ne changent pas la teinte.
        assert_eq!(Tint::of(" Famille "), Tint::of("Famille"));
    }

    #[test]
    fn tints_are_spread_over_the_five() {
        let names = (0..200).map(|index| format!("serveur {index}"));
        let mut seen: Vec<Tint> = names.map(|name| Tint::of(&name)).collect();
        seen.sort_by_key(|tint| Tint::ALL.iter().position(|t| t == tint));
        seen.dedup();
        assert_eq!(seen, Tint::ALL);
    }

    #[test]
    fn initials_of_one_and_two_words() {
        assert_eq!(initials("Famille"), "FA");
        assert_eq!(initials("Les Veilleurs"), "LV");
        assert_eq!(initials("chez nous les amis"), "CN");
        assert_eq!(initials("A"), "A");
    }

    #[test]
    fn initials_of_empty_accented_emoji_and_spaced_names() {
        assert_eq!(initials(""), "");
        assert_eq!(initials("   "), "");
        assert_eq!(initials("éclair"), "ÉC");
        assert_eq!(initials("élise ëlo"), "ÉË");
        assert_eq!(initials("straße"), "ST");
        // « ß » en capitales donne « SS » : une seule lettre est gardée.
        assert_eq!(initials("ßa"), "SA");
        assert_eq!(initials("😀 fête"), "FÊ");
        assert_eq!(initials("😀"), "");
        assert_eq!(initials("  Club   ciné  "), "CC");
        assert_eq!(initials("127.0.0.1:7443"), "12");
        assert_eq!(initials("#général 2"), "G2");
    }
}
