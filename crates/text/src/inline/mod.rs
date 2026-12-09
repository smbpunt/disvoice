//! Mise en forme dans une ligne (F190, F192) : styles, code en ligne, liens et
//! spoilers.

mod pairs;
mod tokens;

pub(crate) use tokens::code_spans;

use crate::document::{Line, Piece, Span, Style};
use pairs::pair_runs;
use tokens::{Mark, Token, tokenize};

/// Analyse une ligne (sans saut de ligne) d'un canal avec mise en forme.
pub(crate) fn parse_line(line: &str) -> Line {
    let mut tokens = tokenize(line);
    pair_runs(&mut tokens);
    let mut out = LineBuilder::default();
    for token in &tokens {
        match token {
            Token::Text(text) => out.push_text(text),
            Token::Code(code) => out.push(Span::Code((*code).to_owned())),
            Token::Link(url) => {
                let style = out.style();
                out.push(Span::Link {
                    url: (*url).to_owned(),
                    style,
                });
            }
            Token::Run(run) => {
                run.closes.iter().for_each(|&mark| out.close(mark));
                let literal = run.sign.char().to_string().repeat(run.literal_len());
                out.push_text(&literal);
                run.opens.iter().rev().for_each(|&mark| out.open(mark));
            }
        }
    }
    out.finish()
}

/// Construit les morceaux d'une ligne en suivant les mises en forme ouvertes.
#[derive(Default)]
struct LineBuilder {
    /// Morceaux dans l'ordre, chacun avec le numéro du spoiler qui le cache.
    spans: Vec<(Span, Option<usize>)>,
    bold: usize,
    italic: usize,
    strike: usize,
    spoilers: usize,
    /// Nombre de spoilers ouverts depuis le début de la ligne.
    spoiler_count: usize,
}

impl LineBuilder {
    fn style(&self) -> Style {
        Style {
            bold: self.bold > 0,
            italic: self.italic > 0,
            strike: self.strike > 0,
        }
    }

    fn open(&mut self, mark: Mark) {
        if mark == Mark::Spoiler && self.spoilers == 0 {
            self.spoiler_count += 1;
        }
        *self.counter(mark) += 1;
    }

    fn close(&mut self, mark: Mark) {
        let counter = self.counter(mark);
        *counter = counter.saturating_sub(1);
    }

    fn counter(&mut self, mark: Mark) -> &mut usize {
        match mark {
            Mark::Bold => &mut self.bold,
            Mark::Italic => &mut self.italic,
            Mark::Strike => &mut self.strike,
            Mark::Spoiler => &mut self.spoilers,
        }
    }

    fn push_text(&mut self, text: &str) {
        if !text.is_empty() {
            let style = self.style();
            self.push(Span::Text {
                text: text.to_owned(),
                style,
            });
        }
    }

    /// Ajoute un morceau, fusionné avec le précédent s'il s'agit de texte de
    /// même style, dans le même spoiler ou hors spoiler.
    fn push(&mut self, span: Span) {
        let spoiler = (self.spoilers > 0).then_some(self.spoiler_count);
        if let Span::Text { text, style } = &span
            && let Some((
                Span::Text {
                    text: last,
                    style: last_style,
                },
                last_spoiler,
            )) = self.spans.last_mut()
            && *last_spoiler == spoiler
            && last_style == style
        {
            last.push_str(text);
            return;
        }
        self.spans.push((span, spoiler));
    }

    /// Regroupe les morceaux consécutifs d'un même spoiler.
    fn finish(self) -> Line {
        let mut pieces: Vec<Piece> = Vec::new();
        let mut current = None;
        for (span, spoiler) in self.spans {
            match (spoiler, pieces.last_mut()) {
                (Some(id), Some(Piece::Spoiler(spans))) if current == Some(id) => spans.push(span),
                (Some(id), _) => {
                    current = Some(id);
                    pieces.push(Piece::Spoiler(vec![span]));
                }
                (None, _) => pieces.push(Piece::Span(span)),
            }
        }
        Line { pieces }
    }
}
