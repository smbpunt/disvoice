//! Initials and tint of a server or a person without an image (F160):
//! two letters and one tint among five, always the same for the same
//! name. The interface theme makes the tint a background and an ink.

/// Tint of an initials tile or an avatar (F160), and color of a
/// folder of "Your servers" (F176), kept by its name in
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
    /// The five tints, in draw order.
    pub const ALL: [Tint; 5] = [
        Tint::Coral,
        Tint::Periwinkle,
        Tint::Green,
        Tint::Sand,
        Tint::Violet,
    ];

    /// Tint of a name: FNV-1a fingerprint of its bytes, modulo five.
    /// Stable from one launch to the next and from one machine to another (no
    /// `DefaultHasher`, whose algorithm may change).
    pub fn of(name: &str) -> Tint {
        let hash = name.trim().bytes().fold(FNV_OFFSET, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(FNV_PRIME)
        });
        // The remainder of a division by five fits in a `usize`.
        Tint::ALL[(hash % 5) as usize]
    }
}

const FNV_OFFSET: u32 = 0x811c_9dc5;
const FNV_PRIME: u32 = 0x0100_0193;

/// Initials and tint of a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monogram {
    /// Two letters in capitals (only one if the name has only one, none
    /// for an empty name).
    pub initials: String,
    /// Tint, the same for the same name.
    pub tint: Tint,
}

impl Monogram {
    /// Initials and tint of `name`.
    pub fn of(name: &str) -> Monogram {
        Monogram {
            initials: initials(name),
            tint: Tint::of(name),
        }
    }
}

/// Two letters: the first of each of the first two words, or the
/// first two of a one-word name ("Famille" gives "FA", as
/// in the mockup). Only alphanumeric characters count: an
/// emoji or punctuation gives no initial.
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
    // A letter whose capital makes several ("ß") keeps only
    // the first: always two letters at most.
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
        // The spaces around the name do not change the tint.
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
        // "ß" in capitals gives "SS": only one letter is kept.
        assert_eq!(initials("ßa"), "SA");
        assert_eq!(initials("😀 fête"), "FÊ");
        assert_eq!(initials("😀"), "");
        assert_eq!(initials("  Club   ciné  "), "CC");
        assert_eq!(initials("127.0.0.1:7443"), "12");
        assert_eq!(initials("#général 2"), "G2");
    }
}
