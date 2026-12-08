//! Position d'un littéral dans le code : l'appel dont il est un argument
//! entier, pour juger les positions d'affichage et les exemptions par
//! position plutôt que par texte.

use super::lexer::Token;

/// Appel qui reçoit un argument entier.
#[derive(Debug, PartialEq, Eq)]
pub struct Call {
    /// Nom de la fonction ou de la méthode appelée.
    pub name: String,
    /// Type devant `::` (`Tooltip::text`), s'il y en a un.
    pub path: Option<String>,
    /// Appel de méthode (`.child(…)`).
    pub method: bool,
    /// Parenthèse ouvrante de l'appel.
    pub open: usize,
    /// Rang de l'argument, à partir de 0.
    pub arg: usize,
}

impl Call {
    /// Méthode `name` (`.name(…)`).
    pub fn is_method(&self, name: &str) -> bool {
        self.method && self.name == name
    }

    /// Fonction libre `name`, ni méthode ni chemin (`caption(…)`).
    pub fn is_function(&self, name: &str) -> bool {
        !self.method && self.path.is_none() && self.name == name
    }

    /// Fonction associée `path::name` (`Tooltip::text(…)`).
    pub fn is_associated(&self, path: &str, name: &str) -> bool {
        self.path.as_deref() == Some(path) && self.name == name
    }
}

/// Appel dont les jetons `start..end` forment un argument entier : précédés
/// de `(` ou `,`, suivis de `)` ou `,`, dans des parenthèses ouvertes juste
/// après un nom. Un élément de tableau, un champ ou un argument de macro
/// n'est l'argument d'aucun appel.
pub fn call_of(tokens: &[Token], start: usize, end: usize) -> Option<Call> {
    let before = start.checked_sub(1).and_then(|index| tokens.get(index))?;
    let after = tokens.get(end)?;
    if !matches!(before, Token::Punct('(' | ',')) || !matches!(after, Token::Punct(')' | ',')) {
        return None;
    }
    let (open, arg) = opening(tokens, start)?;
    let name = ident(tokens, open.checked_sub(1)?)?;
    let punct = |back: usize| {
        open.checked_sub(back)
            .and_then(|index| tokens.get(index))
            .and_then(|token| match token {
                Token::Punct(c) => Some(*c),
                Token::Ident(_) | Token::Str { .. } | Token::Other => None,
            })
    };
    let method = punct(2) == Some('.');
    let path = if punct(2) == Some(':') && punct(3) == Some(':') {
        open.checked_sub(4).and_then(|index| ident(tokens, index))
    } else {
        None
    };
    Some(Call {
        name: name.to_owned(),
        path: path.map(str::to_owned),
        method,
        open,
        arg,
    })
}

/// Parenthèse ouvrante qui contient l'indice `start` au premier niveau, et
/// le nombre de virgules de ce niveau qui la séparent de `start`.
fn opening(tokens: &[Token], start: usize) -> Option<(usize, usize)> {
    let mut depth = 0usize;
    let mut commas = 0;
    for index in (0..start).rev() {
        match tokens.get(index)? {
            Token::Punct(')' | ']' | '}') => depth += 1,
            Token::Punct('(') if depth == 0 => return Some((index, commas)),
            Token::Punct('[' | '{') if depth == 0 => return None,
            Token::Punct('(' | '[' | '{') => depth -= 1,
            Token::Punct(',') if depth == 0 => commas += 1,
            Token::Punct(';') if depth == 0 => return None,
            Token::Ident(_) | Token::Str { .. } | Token::Punct(_) | Token::Other => {}
        }
    }
    None
}

fn ident(tokens: &[Token], index: usize) -> Option<&str> {
    match tokens.get(index)? {
        Token::Ident(name) => Some(name),
        Token::Str { .. } | Token::Punct(_) | Token::Other => None,
    }
}
