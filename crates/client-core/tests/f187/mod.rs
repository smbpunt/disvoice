//! Recherche des textes d'interface écrits hors des catalogues (F187) :
//! un littéral de chaîne affichable ([`rules::is_display_text`]) hors des
//! tests, des journaux et des positions exemptées de [`rules`].

pub mod lexer;
pub mod position;
pub mod rules;

use std::path::{Path, PathBuf};

use lexer::Token;
use rules::Place;

/// Littéral affichable trouvé, avec sa ligne.
#[derive(Debug, PartialEq, Eq)]
pub struct Finding {
    pub line: usize,
    pub text: String,
}

/// Littéraux affichables de `source`, lu dans `file`, hors positions
/// exemptées.
pub fn findings(source: &str, file: &Path) -> Vec<Finding> {
    let tokens = lexer::tokens(source);
    let mut scan = Scan {
        tokens: &tokens,
        file,
        at: 0,
        found: Vec::new(),
    };
    scan.run();
    scan.found
}

/// Fichiers `.rs` sous `dir`, sauf les fichiers de tests (`tests.rs`,
/// dossiers `tests/`) et l'export de débogage, qui n'est pas traduit
/// (F189).
pub fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "tests" && name != "debug_export" {
                files.extend(rust_files(&path));
            }
        } else if name.ends_with(".rs") && name != "tests.rs" && name != "debug_export.rs" {
            files.push(path);
        }
    }
    files.sort();
    files
}

/// Mots qui ouvrent un élément (fonction, module, type…), après sa
/// visibilité : il finit à son `;` ou à la fin de son bloc `{…}`. Tout
/// autre élément marqué (champ, variante, instruction) finit à sa virgule.
const ITEMS: [&str; 13] = [
    "fn", "mod", "impl", "struct", "enum", "const", "static", "use", "type", "trait", "async",
    "unsafe", "extern",
];

struct Scan<'a> {
    tokens: &'a [Token],
    file: &'a Path,
    at: usize,
    found: Vec<Finding>,
}

impl Scan<'_> {
    fn token(&self, offset: usize) -> Option<&Token> {
        self.tokens.get(self.at + offset)
    }

    fn punct(&self, offset: usize, c: char) -> bool {
        self.token(offset) == Some(&Token::Punct(c))
    }

    fn ident(&self, offset: usize) -> Option<&str> {
        match self.token(offset) {
            Some(Token::Ident(name)) => Some(name),
            _ => None,
        }
    }

    fn run(&mut self) {
        while let Some(token) = self.token(0) {
            match token {
                Token::Punct('#') => self.attribute(),
                Token::Ident(name)
                    if rules::MACROS.contains(&name.as_str())
                        && self.punct(1, '!')
                        && self.opens(2) =>
                {
                    self.at = self.group_end(self.at + 2);
                }
                Token::Str { text, line } => {
                    if self
                        .place(text)
                        .is_some_and(|place| rules::is_display_text(text, place))
                    {
                        self.found.push(Finding {
                            line: *line,
                            text: text.clone(),
                        });
                    }
                    self.at += 1;
                }
                Token::Ident(_) | Token::Punct(_) | Token::Other => self.at += 1,
            }
        }
    }

    /// Position du littéral courant ; `None` s'il est exempté.
    fn place(&self, text: &str) -> Option<Place> {
        let Some(call) = position::call_of(self.tokens, self.at, self.at + 1) else {
            return Some(Place::Other);
        };
        if rules::is_exempt(&call, text, self.file) {
            None
        } else if rules::is_date_format(&call) {
            Some(Place::DateFormat)
        } else if rules::is_shown(&call) || self.shown_shared_string(&call) {
            Some(Place::Shown)
        } else {
            Some(Place::Other)
        }
    }

    /// `SharedString::from(…)` à une position qui l'affiche.
    fn shown_shared_string(&self, call: &position::Call) -> bool {
        if !call.is_associated("SharedString", "from") {
            return false;
        }
        let start = call.open.saturating_sub(4);
        let outer = position::call_of(self.tokens, start, self.group_end(call.open));
        rules::shared_string_is_shown(outer.as_ref())
    }

    /// `#[…]` ou `#![…]` : un attribut exempté est sauté, `#[cfg(test)]`
    /// fait sauter l'élément qu'il porte (`#![cfg(test)]`, tout le
    /// fichier) ; les autres sont lus comme du code.
    fn attribute(&mut self) {
        let inner = self.punct(1, '!');
        let open = if inner { 2 } else { 1 };
        if !self.punct(open, '[') {
            self.at += 1;
            return;
        }
        let end = self.group_end(self.at + open);
        let body = &self.tokens[self.at + open + 1..end - 1];
        let test_only = body
            == [
                Token::Ident("cfg".to_owned()),
                Token::Punct('('),
                Token::Ident("test".to_owned()),
                Token::Punct(')'),
            ];
        let exempt = matches!(body.first(), Some(Token::Ident(name)) if rules::ATTRIBUTES.contains(&name.as_str()));
        match (test_only, inner) {
            (true, true) => self.at = self.tokens.len(),
            (true, false) => {
                self.at = end;
                self.skip_marked();
            }
            (false, _) if exempt => self.at = end,
            (false, _) => self.at += 1,
        }
    }

    /// Saute ce que porte `#[cfg(test)]`, ses autres attributs compris :
    /// un élément ([`ITEMS`]) ou, sinon, un champ, une variante, un bras
    /// de `match` ou une instruction.
    fn skip_marked(&mut self) {
        while self.punct(0, '#') && self.punct(1, '[') {
            self.at = self.group_end(self.at + 1);
        }
        let mut word = 0;
        if self.ident(0) == Some("pub") {
            word = if self.punct(1, '(') {
                self.group_end(self.at + 1) - self.at
            } else {
                1
            };
        }
        if self.ident(word).is_some_and(|name| ITEMS.contains(&name)) {
            self.skip_item();
        } else {
            self.skip_element();
        }
    }

    /// Élément : jusqu'au `;` final ou jusqu'à la fin de son bloc `{…}`.
    fn skip_item(&mut self) {
        while let Some(token) = self.token(0) {
            match token {
                Token::Punct(';') => {
                    self.at += 1;
                    return;
                }
                Token::Punct('{') => {
                    self.at = self.group_end(self.at);
                    return;
                }
                _ if self.opens(0) => self.at = self.group_end(self.at),
                _ => self.at += 1,
            }
        }
    }

    /// Champ, variante, champ d'un littéral, bras de `match` ou
    /// instruction : jusqu'à la `,` ou au `;` de son niveau (compris),
    /// jusqu'au délimiteur fermant qui l'entoure (non compris), ou jusqu'à
    /// la fin du bloc d'un bras (`=> {…}`).
    fn skip_element(&mut self) {
        while let Some(token) = self.token(0) {
            match token {
                Token::Punct(',' | ';') => {
                    self.at += 1;
                    return;
                }
                Token::Punct(')' | ']' | '}') => return,
                Token::Punct('{') if self.after_arrow() => {
                    self.at = self.group_end(self.at);
                    return;
                }
                _ if self.opens(0) => self.at = self.group_end(self.at),
                _ => self.at += 1,
            }
        }
    }

    /// Le jeton courant suit-il `=>` ?
    fn after_arrow(&self) -> bool {
        let before = |back: usize| self.at.checked_sub(back).and_then(|i| self.tokens.get(i));
        before(2) == Some(&Token::Punct('=')) && before(1) == Some(&Token::Punct('>'))
    }

    fn opens(&self, offset: usize) -> bool {
        self.punct(offset, '(') || self.punct(offset, '[') || self.punct(offset, '{')
    }

    /// Indice qui suit le délimiteur fermant du groupe ouvert à `start`.
    fn group_end(&self, start: usize) -> usize {
        let mut depth = 0usize;
        for (index, token) in self.tokens.iter().enumerate().skip(start) {
            match token {
                Token::Punct('(' | '[' | '{') => depth += 1,
                Token::Punct(')' | ']' | '}') => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return index + 1;
                    }
                }
                _ => {}
            }
        }
        self.tokens.len()
    }
}
