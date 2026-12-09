//! Édition d'un champ de texte, sur une ligne ou sur plusieurs (zone
//! d'écriture du chat, F197) : contenu, curseur, sélection et texte en
//! cours de composition (méthodes de saisie), en logique pure. L'interface
//! ne fait que traduire touches et clics en appels à ce type, puis dessiner
//! le résultat.
//!
//! Les positions sont des index d'octets UTF-8 sur des frontières de
//! graphèmes ; les méthodes `*_utf16` servent aux méthodes de saisie du
//! système, qui comptent en unités UTF-16.

use std::borrow::Cow;
use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// Lignes qu'un champ accepte.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Lines {
    /// Une seule : un saut de ligne inséré devient une espace.
    #[default]
    Single,
    /// Plusieurs (F197) : les sauts de ligne sont gardés, ceux de Windows
    /// ramenés à `\n`, les autres caractères de contrôle retirés.
    Multiple,
}

/// Champ de texte éditable, sur une ligne ou sur plusieurs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextField {
    text: String,
    selection: Range<usize>,
    /// Le curseur est au début de la sélection (sélection vers la gauche).
    reversed: bool,
    /// Texte en cours de composition (accents, méthodes de saisie).
    marked: Option<Range<usize>>,
    /// Nombre maximal de caractères ; la saisie au-delà est tronquée.
    max_chars: Option<usize>,
    lines: Lines,
}

impl TextField {
    /// Champ vide, limité à `max_chars` caractères si donné.
    pub fn new(max_chars: Option<usize>) -> Self {
        Self {
            max_chars,
            ..Self::default()
        }
    }

    /// Champ vide à plusieurs lignes (F197), limité à `max_chars`
    /// caractères si donné.
    pub fn multiline(max_chars: Option<usize>) -> Self {
        Self {
            max_chars,
            lines: Lines::Multiple,
            ..Self::default()
        }
    }

    /// Le champ accepte-t-il plusieurs lignes ?
    pub fn is_multiline(&self) -> bool {
        self.lines == Lines::Multiple
    }

    /// Contenu.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Remplace tout le contenu ; le curseur passe à la fin.
    pub fn set_text(&mut self, text: &str) {
        let current = self.text.chars().count();
        self.text = self.fit(&self.clean(text), current).to_owned();
        self.selection = self.text.len()..self.text.len();
        self.reversed = false;
        self.marked = None;
    }

    /// Sélection (vide : simple curseur).
    pub fn selection(&self) -> Range<usize> {
        self.selection.clone()
    }

    /// Position du curseur.
    pub fn cursor(&self) -> usize {
        if self.reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    /// Texte en cours de composition, à souligner.
    pub fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    /// Texte sélectionné.
    pub fn selected_text(&self) -> &str {
        &self.text[self.selection.clone()]
    }

    /// Flèche gauche : début de la sélection, ou graphème précédent.
    pub fn move_left(&mut self) {
        let target = if self.selection.is_empty() {
            self.previous_boundary(self.cursor())
        } else {
            self.selection.start
        };
        self.move_to(target);
    }

    /// Flèche droite : fin de la sélection, ou graphème suivant.
    pub fn move_right(&mut self) {
        let target = if self.selection.is_empty() {
            self.next_boundary(self.cursor())
        } else {
            self.selection.end
        };
        self.move_to(target);
    }

    /// Maj + flèche gauche.
    pub fn select_left(&mut self) {
        self.select_to(self.previous_boundary(self.cursor()));
    }

    /// Maj + flèche droite.
    pub fn select_right(&mut self) {
        self.select_to(self.next_boundary(self.cursor()));
    }

    /// Tout sélectionner.
    pub fn select_all(&mut self) {
        self.move_to(0);
        self.select_to(self.text.len());
    }

    /// Début de ligne : du champ, ou de la ligne du curseur dans un champ
    /// à plusieurs lignes.
    pub fn home(&mut self) {
        let start = match self.lines {
            Lines::Single => 0,
            Lines::Multiple => self.text[..self.cursor()]
                .rfind('\n')
                .map_or(0, |at| at + 1),
        };
        self.move_to(start);
    }

    /// Fin de ligne : du champ, ou de la ligne du curseur dans un champ à
    /// plusieurs lignes.
    pub fn end(&mut self) {
        let cursor = self.cursor();
        let end = match self.lines {
            Lines::Single => self.text.len(),
            Lines::Multiple => self.text[cursor..]
                .find('\n')
                .map_or(self.text.len(), |at| cursor + at),
        };
        self.move_to(end);
    }

    /// Efface la sélection, ou le graphème avant le curseur.
    pub fn backspace(&mut self) {
        if self.selection.is_empty() {
            self.select_to(self.previous_boundary(self.cursor()));
        }
        self.replace(None, "");
    }

    /// Efface la sélection, ou le graphème après le curseur.
    pub fn delete(&mut self) {
        if self.selection.is_empty() {
            self.select_to(self.next_boundary(self.cursor()));
        }
        self.replace(None, "");
    }

    /// Place le curseur (ramené sur une frontière valide).
    pub fn move_to(&mut self, offset: usize) {
        let offset = self.clamp(offset);
        self.selection = offset..offset;
        self.reversed = false;
    }

    /// Étend la sélection jusqu'à `offset`.
    pub fn select_to(&mut self, offset: usize) {
        let offset = self.clamp(offset);
        if self.reversed {
            self.selection.start = offset;
        } else {
            self.selection.end = offset;
        }
        if self.selection.end < self.selection.start {
            self.reversed = !self.reversed;
            self.selection = self.selection.end..self.selection.start;
        }
    }

    /// Remplace une plage UTF-16 (à défaut le texte composé, à défaut la
    /// sélection) par `new_text` ; le curseur suit le texte inséré.
    pub fn replace(&mut self, range_utf16: Option<Range<usize>>, new_text: &str) {
        let range = self.target_range(range_utf16);
        let inserted = self.splice(range.clone(), new_text);
        let end = range.start + inserted;
        self.selection = end..end;
        self.reversed = false;
        self.marked = None;
    }

    /// Comme [`Self::replace`], mais le texte inséré reste en composition ;
    /// `selected_utf16` est la sélection relative au texte inséré.
    pub fn replace_and_mark(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        selected_utf16: Option<Range<usize>>,
    ) {
        let range = self.target_range(range_utf16);
        let inserted = self.splice(range.clone(), new_text);
        let start = range.start;
        self.marked = (inserted > 0).then(|| start..start + inserted);
        let inserted_text = &self.text[start..start + inserted];
        self.selection = match selected_utf16 {
            Some(relative) => {
                start + utf8_offset(inserted_text, relative.start)
                    ..start + utf8_offset(inserted_text, relative.end)
            }
            None => start + inserted..start + inserted,
        };
        self.reversed = false;
    }

    /// Fin de la composition : le texte composé devient du texte normal.
    pub fn unmark(&mut self) {
        self.marked = None;
    }

    /// Plage UTF-8 vers UTF-16.
    pub fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        utf16_offset(&self.text, range.start)..utf16_offset(&self.text, range.end)
    }

    /// Plage UTF-16 vers UTF-8.
    pub fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        utf8_offset(&self.text, range.start)..utf8_offset(&self.text, range.end)
    }

    /// Texte à dessiner : chaque caractère d'un champ masqué (mot de passe)
    /// devient un point.
    pub fn display_text(&self, masked: bool) -> String {
        if masked {
            MASK.to_string().repeat(self.text.chars().count())
        } else {
            self.text.clone()
        }
    }

    /// Position dans le texte dessiné d'une position du contenu.
    pub fn to_display(&self, offset: usize, masked: bool) -> usize {
        if masked {
            self.text[..offset.min(self.text.len())].chars().count() * MASK.len_utf8()
        } else {
            offset
        }
    }

    /// Position du contenu d'une position dans le texte dessiné.
    pub fn from_display(&self, offset: usize, masked: bool) -> usize {
        if !masked {
            return self.clamp(offset);
        }
        let chars = offset / MASK.len_utf8();
        self.text
            .char_indices()
            .nth(chars)
            .map_or(self.text.len(), |(index, _)| index)
    }

    fn target_range(&self, range_utf16: Option<Range<usize>>) -> Range<usize> {
        range_utf16
            .map(|range| self.range_from_utf16(&range))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection.clone())
    }

    /// Remplace `range` par ce qui tient de `new_text` ; rend la longueur
    /// insérée.
    fn splice(&mut self, range: Range<usize>, new_text: &str) -> usize {
        let removed = self.text[range.clone()].chars().count();
        let new_text = self.clean(new_text);
        let fitted = self.fit(&new_text, removed).to_owned();
        self.text.replace_range(range, &fitted);
        fitted.len()
    }

    /// Texte tel que le champ l'accepte, à l'insertion comme à la
    /// composition.
    fn clean<'a>(&self, text: &'a str) -> Cow<'a, str> {
        match self.lines {
            Lines::Single => Cow::Owned(single_line(text)),
            Lines::Multiple => multiline(text),
        }
    }

    /// Préfixe de `text` qui tient dans la limite, `removed` caractères
    /// devant disparaître du contenu actuel.
    fn fit<'a>(&self, text: &'a str, removed: usize) -> &'a str {
        let Some(max) = self.max_chars else {
            return text;
        };
        let room = (max + removed).saturating_sub(self.text.chars().count());
        let (mut end, mut used) = (0, 0);
        for grapheme in text.graphemes(true) {
            let chars = grapheme.chars().count();
            if used + chars > room {
                break;
            }
            used += chars;
            end += grapheme.len();
        }
        &text[..end]
    }

    fn clamp(&self, offset: usize) -> usize {
        let offset = offset.min(self.text.len());
        if self.text.is_char_boundary(offset) {
            offset
        } else {
            self.previous_boundary(offset)
        }
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.text
            .grapheme_indices(true)
            .rev()
            .find_map(|(index, _)| (index < offset).then_some(index))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.text
            .grapheme_indices(true)
            .find_map(|(index, _)| (index > offset).then_some(index))
            .unwrap_or(self.text.len())
    }
}

/// Caractère affiché à la place de chaque caractère d'un champ masqué.
const MASK: char = '\u{2022}';

/// Le champ tient sur une ligne : les sauts de ligne collés deviennent des
/// espaces.
fn single_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

/// Le champ tient sur plusieurs lignes (F197) : `\r\n` et `\r` deviennent
/// `\n`, et les autres caractères de contrôle, tabulation exceptée, sont
/// retirés (le serveur refuserait le message).
pub(crate) fn multiline(text: &str) -> Cow<'_, str> {
    let kept = |c: char| !c.is_control() || matches!(c, '\n' | '\t');
    if text.chars().all(kept) {
        return Cow::Borrowed(text);
    }
    Cow::Owned(
        text.replace("\r\n", "\n")
            .replace('\r', "\n")
            .chars()
            .filter(|c| kept(*c))
            .collect(),
    )
}

/// Index UTF-8 correspondant à `offset` unités UTF-16.
fn utf8_offset(text: &str, offset: usize) -> usize {
    let mut utf16 = 0;
    for (index, ch) in text.char_indices() {
        if utf16 >= offset {
            return index;
        }
        utf16 += ch.len_utf16();
    }
    text.len()
}

/// Nombre d'unités UTF-16 avant l'index UTF-8 `offset`.
fn utf16_offset(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())]
        .chars()
        .map(char::len_utf16)
        .sum()
}

#[cfg(test)]
mod tests;
