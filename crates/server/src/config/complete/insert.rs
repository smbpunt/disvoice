//! Where the options added to a file go, and the lines that write them.

use std::collections::BTreeMap;

use toml_edit::{DocumentMut, Item, Key, RawString, Table, Value};

use super::super::parse::{Location, ParseError, PartialFile};
use super::ConfigOption;

/// Lines to insert in a text, in the order of the completed one.
pub(super) struct Insertions<'a> {
    text: &'a str,
    blocks: BTreeMap<Place, String>,
}

/// Where lines go. Those of the tables that the file has come before the new
/// sections, even at the same offset: a header takes all that follows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    /// At this offset, the start of a line or the end of the text.
    Inside(usize),
    /// At the end of the text, as new sections.
    End,
}

impl<'a> Insertions<'a> {
    /// Those that write `options`, none of which is in the file, as `rendered`
    /// does; and the options that `rendered` has, which are the ones written.
    ///
    /// An option goes after the last one of its section or, at the root, before
    /// the first section; a section that the file does not have goes to the end.
    pub(super) fn of(
        file: &PartialFile<'a>,
        options: &[ConfigOption],
        rendered: &DocumentMut,
    ) -> Result<(Self, Vec<ConfigOption>), ParseError> {
        let text = file.text();
        let mut blocks: BTreeMap<Place, String> = BTreeMap::new();
        let mut added = Vec::new();
        let mut opened = None;
        for option in options {
            let Some((key, value)) = written(rendered, *option) else {
                continue;
            };
            added.push(*option);
            let line = format!("{} = {}\n", option.key, value.to_string().trim());
            let comment = comment(key.leaf_decor().prefix());
            let (place, lines) = match option.section {
                None => {
                    let place = after(text, file.root());
                    (place, format!("\n{comment}{line}"))
                }
                Some(section) => match file.section(section)? {
                    // `section.key = …` lines, which no header may follow.
                    Some(table) if table.is_dotted() => {
                        let lines = format!("\n{comment}{section}.{line}");
                        (after(text, table), lines)
                    }
                    Some(table) => (after(text, table), format!("\n{comment}{line}")),
                    None if opened == Some(section) => (Place::End, format!("{comment}{line}")),
                    None => {
                        opened = Some(section);
                        let header = header(rendered, section);
                        (Place::End, format!("{header}{comment}{line}"))
                    }
                },
            };
            blocks.entry(place).or_default().push_str(&lines);
        }
        Ok((Self { text, blocks }, added))
    }

    /// The text with these lines, which end as its first one does.
    pub(super) fn apply(&self) -> String {
        let first = self.text.split_once('\n').map(|(first, _)| first);
        let newline = match first {
            Some(first) if first.ends_with('\r') => "\r\n",
            _ => "\n",
        };
        let mut completed = String::with_capacity(self.text.len());
        let mut copied = 0;
        for (place, block) in &self.blocks {
            let offset = self.offset(*place);
            completed.push_str(&self.text[copied..offset]);
            copied = offset;
            let block = block.replace('\n', newline);
            if self.unterminated(offset) {
                // The last line stays without an end.
                completed.push_str(newline);
                completed.push_str(block.trim_end_matches(newline));
            } else {
                completed.push_str(&block);
            }
        }
        completed.push_str(&self.text[copied..]);
        completed
    }

    /// An error of the completed text, located in the text without these lines:
    /// the only one that its admin can read.
    pub(super) fn located_before(&self, error: ParseError) -> ParseError {
        let mut inserted = 0;
        for (place, block) in &self.blocks {
            let offset = self.offset(*place);
            let location = Location::of(self.text, offset);
            let first = location.line + inserted + usize::from(self.unterminated(offset));
            let lines = block.matches('\n').count();
            if error.location.line < first {
                break;
            }
            if error.location.line < first + lines {
                return ParseError { location, ..error };
            }
            inserted += lines;
        }
        let location = Location {
            line: error.location.line - inserted,
            ..error.location
        };
        ParseError { location, ..error }
    }

    fn offset(&self, place: Place) -> usize {
        match place {
            Place::Inside(offset) => offset,
            Place::End => self.text.len(),
        }
    }

    /// Is it the end of a text whose last line has none?
    fn unterminated(&self, offset: usize) -> bool {
        offset == self.text.len() && !self.text.ends_with('\n')
    }
}

/// Does a rendered file have this option?
pub(super) fn has_value(rendered: &DocumentMut, option: ConfigOption) -> bool {
    written(rendered, option).is_some()
}

/// An option of a rendered file, if it has it.
fn written(rendered: &DocumentMut, option: ConfigOption) -> Option<(&Key, &Value)> {
    let root = rendered.as_table();
    let table = match option.section {
        Some(section) => root.get(section)?.as_table()?,
        None => root,
    };
    let (key, item) = table.get_key_value(option.key)?;
    Some((key, item.as_value()?))
}

/// Comment and header of a section, as a rendered file has them.
fn header(rendered: &DocumentMut, section: &str) -> String {
    let table = rendered.get(section).and_then(Item::as_table);
    let prefix = comment(table.and_then(|table| table.decor().prefix()));
    format!("{prefix}[{section}]\n")
}

fn comment(prefix: Option<&RawString>) -> &str {
    prefix.and_then(RawString::as_str).unwrap_or_default()
}

/// Start of the line that follows the last option of a table, or its header if
/// it has none.
fn after(text: &str, table: &Table) -> Place {
    let header = table.span().map_or(0, |span| span.end);
    let last = end_of_options(table).unwrap_or(0).max(header);
    let rest = text.get(last..).unwrap_or_default();
    Place::Inside(rest.find('\n').map_or(text.len(), |end| last + end + 1))
}

/// End of the last value of a table, those of its `section.key` lines included.
fn end_of_options(table: &Table) -> Option<usize> {
    let end = |(_, item): (&str, &Item)| match item {
        Item::Value(value) => value.span().map(|span| span.end),
        Item::Table(inside) if inside.is_dotted() => end_of_options(inside),
        Item::None | Item::Table(_) | Item::ArrayOfTables(_) => None,
    };
    table.iter().filter_map(end).max()
}
