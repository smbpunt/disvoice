//! Splitting a Rust source into tokens, just enough to find its
//! string literals: comments (line, block, nested)
//! ignored, normal and raw strings decoded, characters and
//! lifetimes told apart, byte strings set aside (never displayed).

/// Token of the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    /// Identifier or keyword.
    Ident(String),
    /// String of characters, decoded, and the line where it starts.
    Str { text: String, line: usize },
    /// Punctuation, one character at a time.
    Punct(char),
    /// Number, character, byte string: nothing to check.
    Other,
}

/// Tokens of `source`, in order.
pub fn tokens(source: &str) -> Vec<Token> {
    let mut lexer = Lexer {
        chars: source.chars().collect(),
        at: 0,
        line: 1,
        out: Vec::new(),
    };
    lexer.run();
    lexer.out
}

struct Lexer {
    chars: Vec<char>,
    at: usize,
    line: usize,
    out: Vec<Token>,
}

impl Lexer {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    /// Next character, counting lines.
    fn bump(&mut self) -> Option<char> {
        let c = self.peek(0)?;
        self.at += 1;
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }

    fn run(&mut self) {
        while let Some(c) = self.peek(0) {
            match c {
                c if c.is_whitespace() => {
                    self.bump();
                }
                '/' if self.peek(1) == Some('/') => self.line_comment(),
                '/' if self.peek(1) == Some('*') => self.block_comment(),
                '"' => {
                    let line = self.line;
                    self.bump();
                    let text = self.string();
                    self.out.push(Token::Str { text, line });
                }
                '\'' => self.quote(),
                c if c.is_alphabetic() || c == '_' => self.word(),
                c if c.is_ascii_digit() => {
                    while self
                        .peek(0)
                        .is_some_and(|c| c.is_alphanumeric() || c == '_')
                    {
                        self.bump();
                    }
                    self.out.push(Token::Other);
                }
                c => {
                    self.bump();
                    self.out.push(Token::Punct(c));
                }
            }
        }
    }

    fn line_comment(&mut self) {
        while self.peek(0).is_some_and(|c| c != '\n') {
            self.bump();
        }
    }

    /// Block comment, nested as in Rust.
    fn block_comment(&mut self) {
        let mut depth = 0;
        while let Some(c) = self.bump() {
            if c == '/' && self.peek(0) == Some('*') {
                self.bump();
                depth += 1;
            } else if c == '*' && self.peek(0) == Some('/') {
                self.bump();
                depth -= 1;
                if depth == 0 {
                    return;
                }
            }
        }
    }

    /// Content of a normal string, opening quote already read.
    fn string(&mut self) -> String {
        let mut text = String::new();
        while let Some(c) = self.bump() {
            match c {
                '"' => break,
                '\\' => self.escape(&mut text),
                c => text.push(c),
            }
        }
        text
    }

    /// Escape sequence, backslash already read. An escaped line
    /// end skips the line end and the whitespace that follows.
    fn escape(&mut self, text: &mut String) {
        match self.bump() {
            Some('n') => text.push('\n'),
            Some('t') => text.push('\t'),
            Some('r') => text.push('\r'),
            Some('0') => text.push('\0'),
            Some('u') => {
                let mut hex = String::new();
                while let Some(c) = self.bump() {
                    match c {
                        '{' => {}
                        '}' => break,
                        c => hex.push(c),
                    }
                }
                let code = u32::from_str_radix(&hex, 16).ok();
                text.extend(code.and_then(char::from_u32));
            }
            Some('x') => {
                let hex: String = [self.bump(), self.bump()].into_iter().flatten().collect();
                let code = u32::from_str_radix(&hex, 16).ok();
                text.extend(code.and_then(char::from_u32));
            }
            Some('\n') => {
                while self.peek(0).is_some_and(char::is_whitespace) {
                    self.bump();
                }
            }
            Some(c) => text.push(c),
            None => {}
        }
    }

    /// Raw string (`r"…"`, `r#"…"#`), prefix already read.
    fn raw_string(&mut self) -> String {
        let mut hashes = 0;
        while self.peek(0) == Some('#') {
            self.bump();
            hashes += 1;
        }
        self.bump();
        let mut text = String::new();
        while let Some(c) = self.bump() {
            if c == '"' && (0..hashes).all(|index| self.peek(index) == Some('#')) {
                for _ in 0..hashes {
                    self.bump();
                }
                break;
            }
            text.push(c);
        }
        text
    }

    /// Identifier, or string prefix: `r`, `b`, `br`, `c`, `cr`.
    fn word(&mut self) {
        let line = self.line;
        let mut word = String::new();
        while let Some(c) = self.peek(0).filter(|c| c.is_alphanumeric() || *c == '_') {
            word.push(c);
            self.bump();
        }
        let raw_start =
            self.peek(0) == Some('"') || (self.peek(0) == Some('#') && self.raw_quote_follows());
        let token = match (word.as_str(), self.peek(0)) {
            ("r" | "cr", _) if raw_start => Token::Str {
                text: self.raw_string(),
                line,
            },
            ("br", _) if raw_start => {
                self.raw_string();
                Token::Other
            }
            ("b", Some('"')) => {
                self.bump();
                self.string();
                Token::Other
            }
            ("c", Some('"')) => {
                self.bump();
                Token::Str {
                    text: self.string(),
                    line,
                }
            }
            _ => Token::Ident(word),
        };
        self.out.push(token);
    }

    /// `#` followed by a quote: start of a raw string, and not a
    /// raw identifier (`r#type`).
    fn raw_quote_follows(&self) -> bool {
        let mut ahead = 0;
        while self.peek(ahead) == Some('#') {
            ahead += 1;
        }
        self.peek(ahead) == Some('"')
    }

    /// Apostrophe: character (`'a'`, `'\n'`, `'\u{1F600}'`) or
    /// lifetime (`'a`, `'static`).
    fn quote(&mut self) {
        self.bump();
        let char_literal = self.peek(0) == Some('\\') || self.peek(1) == Some('\'');
        if !char_literal {
            self.out.push(Token::Punct('\''));
            return;
        }
        if self.bump() == Some('\\') {
            self.bump();
        }
        while self.peek(0).is_some_and(|c| c != '\'') {
            self.bump();
        }
        self.bump();
        self.out.push(Token::Other);
    }
}
