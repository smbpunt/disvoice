//! Résolution des mentions d'un message (F112, F114, F116), en logique
//! pure : à partir du texte, des pseudos connus, du droit de l'auteur à
//! mentionner tout le monde et de qui peut lire le message, dit qui est
//! mentionné.
//!
//! Un `@` en début de texte ou après un blanc, suivi d'un pseudo connu,
//! mentionne cet utilisateur. La comparaison ignore la casse et retient le
//! plus long pseudo qui correspond (un pseudo peut contenir des espaces) ;
//! le pseudo doit être suivi de la fin du texte ou d'un caractère qui n'est
//! ni une lettre ni un chiffre. `@tous` passe avant un utilisateur nommé
//! « tous ». Un `@` écrit dans du code, en ligne ou en bloc, ne mentionne
//! personne (F198) : les plages de code viennent de `disvoice_text`.

use disvoice_protocol::{
    EVERYONE_MENTION, MAX_MENTIONS, MentionSet, MentionedUsers, Nickname, UserId,
};

/// Utilisateur connu du serveur, candidat à une mention.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Mentionable<'a> {
    /// Utilisateur.
    pub(crate) user_id: UserId,
    /// Son pseudo.
    pub(crate) nickname: &'a Nickname,
    /// Peut-il lire le message (canal réservé, historique « depuis
    /// l'arrivée ») ? Sinon, il n'est pas mentionné.
    pub(crate) can_read: bool,
}

/// Ce que désigne un `@`.
#[derive(Debug, Clone, Copy)]
enum Target<'a> {
    Everyone,
    User(Mentionable<'a>),
}

/// Nombre maximal de `@` examinés par message : le travail reste borné
/// quel que soit le texte (un message de 2000 caractères peut en compter
/// 1000), sur le thread unique de la base.
pub(crate) const MAX_MENTION_STARTS: usize = 2 * MAX_MENTIONS;

/// Pseudo en minuscules, calculé une fois par message.
struct Folded<'a> {
    target: Target<'a>,
    word: Vec<char>,
}

impl<'a> Folded<'a> {
    fn new(target: Target<'a>, word: &str) -> Self {
        Self {
            target,
            word: word.chars().flat_map(char::to_lowercase).collect(),
        }
    }
}

/// Mentions du message `body` écrit par `author`. `may_mention_everyone` :
/// l'auteur a le droit d'écrire `@tous` (admin) ; pour un membre, c'est du
/// texte ordinaire. L'auteur n'est jamais mentionné, ni un utilisateur qui
/// ne peut pas lire le message ; au-delà de `MAX_MENTIONS` utilisateurs,
/// ou de `MAX_MENTION_STARTS` `@`, la suite reste du texte.
pub(crate) fn resolve(
    body: &str,
    author: UserId,
    may_mention_everyone: bool,
    known: &[Mentionable<'_>],
) -> MentionSet {
    let mut candidates = vec![Folded::new(Target::Everyone, EVERYONE_MENTION)];
    candidates.extend(
        known
            .iter()
            .map(|user| Folded::new(Target::User(*user), user.nickname.as_str())),
    );
    let mut users: Vec<UserId> = Vec::new();
    for rest in mention_starts(body).take(MAX_MENTION_STARTS) {
        match longest_target(rest, &candidates) {
            Some(Target::Everyone) if may_mention_everyone => return MentionSet::Everyone,
            Some(Target::User(user))
                if user.can_read && user.user_id != author && !users.contains(&user.user_id) =>
            {
                users.push(user.user_id);
                if users.len() == MAX_MENTIONS {
                    break;
                }
            }
            Some(Target::Everyone | Target::User(_)) | None => {}
        }
    }
    // Sans doublon et bornée par construction.
    MentionedUsers::new(users)
        .map_or_else(|_| MentionSet::none(), |users| MentionSet::Users { users })
}

/// Texte qui suit chaque `@` placé en début de texte ou après un blanc, et
/// suivi d'autre chose qu'un blanc (aucun pseudo ne commence par un blanc).
/// Un `@` qui tombe dans une plage de code (`text::code_ranges`) ne
/// mentionne personne (F198), quel que soit le réglage du canal.
fn mention_starts(body: &str) -> impl Iterator<Item = &str> {
    let code = disvoice_text::code_ranges(body);
    let mut previous: Option<char> = None;
    body.char_indices().filter_map(move |(index, character)| {
        let starts = character == '@'
            && previous.is_none_or(char::is_whitespace)
            && !code.iter().any(|range| range.contains(&index));
        previous = Some(character);
        let rest = &body[index + character.len_utf8()..];
        let worth = rest
            .chars()
            .next()
            .is_some_and(|next| !next.is_whitespace());
        (starts && worth).then_some(rest)
    })
}

/// Plus long pseudo (ou `tous`, premier candidat) au début de `rest` ; à
/// longueur égale, le premier candidat l'emporte.
fn longest_target<'a>(rest: &str, candidates: &[Folded<'a>]) -> Option<Target<'a>> {
    let mut best: Option<(usize, Target<'a>)> = None;
    for candidate in candidates {
        if let Some(length) = starts_with_folded(rest, &candidate.word)
            && best.is_none_or(|(longest, _)| length > longest)
        {
            best = Some((length, candidate.target));
        }
    }
    best.map(|(_, target)| target)
}

/// `rest` commence-t-il par `word` (déjà en minuscules), sans tenir compte
/// de la casse, suivi de la fin du texte ou d'un caractère qui n'est ni
/// lettre ni chiffre ? Rend la longueur de `word`. Sans allocation.
fn starts_with_folded(rest: &str, word: &[char]) -> Option<usize> {
    let mut text = rest.chars();
    let mut wanted = word.iter();
    while !wanted.as_slice().is_empty() {
        let character = text.next()?;
        for lower in character.to_lowercase() {
            if wanted.next() != Some(&lower) {
                return None;
            }
        }
    }
    let bounded = text.next().is_none_or(|next| !next.is_alphanumeric());
    bounded.then_some(word.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    fn nick(text: &str) -> Nickname {
        Nickname::new(text).unwrap()
    }

    fn users(ids: &[u64]) -> MentionSet {
        let ids = ids.iter().map(|id| user(*id)).collect();
        MentionSet::Users {
            users: MentionedUsers::new(ids).unwrap(),
        }
    }

    /// alice (1), bob (2), « Jean Paul » (3), « jean » (4), « tous » (5) ;
    /// carol (6) ne peut pas lire le message.
    fn directory(names: &[Nickname]) -> Vec<Mentionable<'_>> {
        names
            .iter()
            .enumerate()
            .map(|(index, nickname)| Mentionable {
                user_id: user(index as u64 + 1),
                nickname,
                can_read: index != 5,
            })
            .collect()
    }

    fn names() -> Vec<Nickname> {
        ["alice", "bob", "Jean Paul", "jean", "tous", "carol"]
            .map(nick)
            .to_vec()
    }

    #[test]
    fn nicknames_are_found_ignoring_case_and_after_a_blank() {
        let names = names();
        let known = directory(&names);
        let author = user(9);
        assert_eq!(resolve("@ALICE salut", author, false, &known), users(&[1]));
        assert_eq!(
            resolve("salut @bob, ça va ?", author, false, &known),
            users(&[2])
        );
        assert_eq!(resolve("courriel@alice", author, false, &known), users(&[]));
        assert_eq!(resolve("@alicex", author, false, &known), users(&[]));
        assert_eq!(
            resolve("@alice @alice @bob", author, false, &known),
            users(&[1, 2])
        );
        assert_eq!(resolve("rien à voir", author, false, &known), users(&[]));
    }

    /// Un pseudo avec des espaces, et le plus long pseudo qui correspond.
    #[test]
    fn longest_nickname_wins_and_may_contain_spaces() {
        let names = names();
        let known = directory(&names);
        let author = user(9);
        assert_eq!(
            resolve("@jean paul viens", author, false, &known),
            users(&[3])
        );
        assert_eq!(resolve("@jean pierre", author, false, &known), users(&[4]));
    }

    /// F114 : `@tous` d'un admin mentionne tout le monde ; d'un membre, il
    /// ne mentionne personne, pas même l'utilisateur « tous ».
    #[test]
    fn everyone_is_reserved_to_admins_and_beats_a_user_named_tous() {
        let names = names();
        let known = directory(&names);
        let author = user(9);
        assert_eq!(
            resolve("@tous réunion", author, true, &known),
            MentionSet::Everyone
        );
        assert_eq!(
            resolve("@Tous et @bob", author, true, &known),
            MentionSet::Everyone
        );
        assert_eq!(resolve("@tous réunion", author, false, &known), users(&[]));
        assert_eq!(resolve("@tous et @bob", author, false, &known), users(&[2]));
    }

    /// F116 : ni l'auteur, ni un utilisateur qui ne peut pas lire.
    #[test]
    fn author_and_unreadable_users_are_excluded() {
        let names = names();
        let known = directory(&names);
        assert_eq!(
            resolve("@alice moi-même", user(1), false, &known),
            users(&[])
        );
        assert_eq!(
            resolve("@carol tu lis ?", user(9), false, &known),
            users(&[])
        );
    }

    /// F198 : un `@pseudo` ou un `@tous` dans du code, en ligne ou en
    /// bloc, ne mentionne personne ; le reste du message, si.
    #[test]
    fn mentions_in_code_are_inactive() {
        let names = names();
        let known = directory(&names);
        let author = user(9);
        assert_eq!(resolve("`@alice`", author, false, &known), users(&[]));
        assert_eq!(
            resolve("voir `x @alice` et @bob", author, false, &known),
            users(&[2])
        );
        assert_eq!(
            resolve("```\n@alice @tous\n```\n@bob", author, true, &known),
            users(&[2])
        );
        assert_eq!(resolve("`ping @tous`", author, true, &known), users(&[]));
        // Accent grave sans fermeture : pas de code, la mention compte.
        assert_eq!(resolve("` @alice", author, false, &known), users(&[1]));
    }

    #[test]
    fn mentions_are_bounded() {
        let names: Vec<Nickname> = (0..=MAX_MENTIONS)
            .map(|i| nick(&format!("u{i:02}")))
            .collect();
        let known: Vec<Mentionable<'_>> = names
            .iter()
            .enumerate()
            .map(|(index, nickname)| Mentionable {
                user_id: user(index as u64 + 1),
                nickname,
                can_read: true,
            })
            .collect();
        let body: String = names.iter().map(|name| format!("@{name} ")).collect();
        let MentionSet::Users { users } = resolve(&body, user(999), false, &known) else {
            panic!("pas de @tous");
        };
        assert_eq!(users.as_slice().len(), MAX_MENTIONS);
    }

    /// Pire cas : un message de 2000 caractères fait de `@a ` face à 5000
    /// pseudos qui commencent tous par « a » ; le travail est borné par
    /// `MAX_MENTION_STARTS`, sans allocation par comparaison.
    #[test]
    fn worst_case_work_is_bounded() {
        let names: Vec<Nickname> = (0..5000).map(|i| nick(&format!("a{i:04}"))).collect();
        let known: Vec<Mentionable<'_>> = names
            .iter()
            .enumerate()
            .map(|(index, nickname)| Mentionable {
                user_id: user(index as u64 + 1),
                nickname,
                can_read: true,
            })
            .collect();
        let body = "@a ".repeat(666);
        assert_eq!(mention_starts(&body).count(), 666);
        let started = std::time::Instant::now();
        assert_eq!(
            resolve(&body, user(9999), false, &known),
            MentionSet::none()
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
        // Au-delà de `MAX_MENTION_STARTS` `@`, la suite reste du texte.
        let late = format!("{}@a0001", "@x ".repeat(MAX_MENTION_STARTS));
        assert_eq!(
            resolve(&late, user(9999), false, &known),
            MentionSet::none()
        );
    }
}
