//! Shared test tools.

#![allow(dead_code)]

use disvoice_theme::{BuiltIn, Problem, ProblemKind, Theme};

/// File of a theme of Disvoice under a name one can import, with an image.
pub fn imported(built_in: BuiltIn) -> String {
    let source = built_in.source();
    let name = source.lines().find(|line| line.starts_with("name = "));
    source
        .replacen(name.unwrap(), "name = \"Test\"", 1)
        .replacen(
            "\n[[backdrop.blobs]]",
            "\n[backdrop.image]\nfile = \"fond.png\"\nveil = \"#101010 30%\"\n\n[[backdrop.blobs]]",
            1,
        )
}

/// Problems of a file, without their lines.
pub fn problems(file: &str) -> Vec<(String, ProblemKind)> {
    let rejected = match Theme::parse(file.as_bytes()) {
        Ok(_) => return Vec::new(),
        Err(rejected) => rejected,
    };
    assert_eq!(rejected.more(), 0);
    let problems = rejected.problems().iter();
    problems
        .map(|Problem { key, kind, .. }| (key.clone(), kind.clone()))
        .collect()
}

/// Deterministic pseudo-random generator (xorshift).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    /// Number from 0 to `limit` excluded.
    pub fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}
