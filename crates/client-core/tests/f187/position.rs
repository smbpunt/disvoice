//! Position of a literal in the code: the call of which it is an entire
//! argument, to judge display positions and exemptions by
//! position rather than by text.

use super::lexer::Token;

/// Call that receives an entire argument.
#[derive(Debug, PartialEq, Eq)]
pub struct Call {
    /// Name of the function or method called.
    pub name: String,
    /// Type devant `::` (`Tooltip::text`), s'il y en a un.
    pub path: Option<String>,
    /// Method call (`.child(…)`).
    pub method: bool,
    /// Opening parenthesis of the call.
    pub open: usize,
    /// Rank of the argument, from 0.
    pub arg: usize,
}

impl Call {
    /// Method `name` (`.name(…)`).
    pub fn is_method(&self, name: &str) -> bool {
        self.method && self.name == name
    }

    /// Free function `name`, neither method nor path (`caption(…)`).
    pub fn is_function(&self, name: &str) -> bool {
        !self.method && self.path.is_none() && self.name == name
    }

    /// Associated function `path::name` (`Tooltip::text(…)`).
    pub fn is_associated(&self, path: &str, name: &str) -> bool {
        self.path.as_deref() == Some(path) && self.name == name
    }
}

/// Call whose tokens `start..end` form an entire argument: preceded
/// by `(` or `,`, followed by `)` or `,`, within parentheses opened right
/// after a name. An array element, a field or a macro argument
/// is the argument of no call.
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

/// Opening parenthesis that contains index `start` at the first level, and
/// the number of commas of that level that separate it from `start`.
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
