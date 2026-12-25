//! A table of the file read against its keys: what is unknown is reported
//! when it is opened, what is missing or wrong when it is asked for.

use std::ops::Range;

use toml_edit::{Item, TableLike, Value};

use crate::bounded::Bounded;
use crate::color::{Color, Percent, Rgb};
use crate::problem::{Log, ProblemKind, ValueType, shown_key};
use crate::schema::{KeySpec, Kind};
use crate::theme::Named;

/// A table and what is expected in it.
pub(super) struct Section<'a> {
    table: &'a dyn TableLike,
    specs: &'a [KeySpec],
    /// Path of the table, with its final dot; empty at the root.
    path: String,
    /// Line of the table; none at the root.
    line: Option<u32>,
    /// Format the file was made for.
    format: u32,
    /// Read in place of a later key, and read for itself too: its problems
    /// are reported there.
    silent: bool,
}

/// What is written for a key.
struct Found<'a> {
    item: &'a Item,
    /// Key it is written under, not the one asked for in an older file.
    name: &'a str,
    line: Option<u32>,
    silent: bool,
}

/// Table of a list, and its place.
type Listed<'a> = (&'a dyn TableLike, Option<Range<usize>>);

impl<'a> Section<'a> {
    /// The whole file, made for `format`.
    pub(super) fn root(
        table: &'a dyn TableLike,
        specs: &'a [KeySpec],
        format: u32,
        log: &mut Log,
    ) -> Self {
        let root = Self {
            table,
            specs,
            path: String::new(),
            line: None,
            format,
            silent: false,
        };
        root.report_unknown(log);
        root
    }

    /// Reports the keys the format of the file does not have.
    fn report_unknown(&self, log: &mut Log) {
        if self.silent {
            return;
        }
        for (name, item) in self.table.iter() {
            let known = |spec: &KeySpec| spec.name == name && spec.is_in(self.format);
            if !item.is_none() && !self.specs.iter().any(known) {
                let line = self.line_of(name, item, log);
                let key = format!("{}{}", self.path, shown_key(name));
                log.add(line, key, ProblemKind::UnknownKey);
            }
        }
    }

    fn report(&self, found: &Found, kind: ProblemKind, log: &mut Log) {
        if !found.silent {
            log.add(found.line, format!("{}{}", self.path, found.name), kind);
        }
    }

    fn line_of(&self, name: &str, item: &Item, log: &Log) -> Option<u32> {
        let key = self.table.key(name).and_then(|key| key.span());
        let span = key.or_else(|| item.span());
        span.map(|span| log.line(span.start)).or(self.line)
    }

    /// What the format of today says of a key.
    fn spec(&self, name: &str) -> Option<&'a KeySpec> {
        let mut specs = self.specs.iter();
        specs.find(|spec| spec.name == name && spec.removed_in.is_none())
    }

    /// Key to read for `name` in this file: itself, or the one it takes its
    /// value from in a file older than it (F513). That one may have left the
    /// format since: the file still has it.
    fn source(&self, name: &str) -> Option<&'a KeySpec> {
        let mut spec = self.spec(name)?;
        // A step for each key at most: a loop in the keys stops here.
        for _ in self.specs {
            if spec.is_in(self.format) {
                return Some(spec);
            }
            let takes = spec.takes?;
            let mut specs = self.specs.iter();
            spec = specs.find(|spec| spec.name == takes)?;
        }
        None
    }

    /// What the file writes for a key; reports a missing one.
    fn find(&self, name: &str, log: &mut Log) -> Option<Found<'a>> {
        let source = self.source(name)?;
        let elsewhere = source.name != name && source.removed_in.is_none();
        let silent = self.silent || elsewhere;
        let Some(item) = self.table.get(source.name).filter(|item| !item.is_none()) else {
            if !source.optional && !silent {
                let key = format!("{}{}", self.path, source.name);
                log.add(self.line, key, ProblemKind::MissingKey);
            }
            return None;
        };
        Some(Found {
            item,
            name: source.name,
            line: self.line_of(source.name, item, log),
            silent,
        })
    }

    /// Line where a key is written.
    pub(super) fn line_where(&self, name: &str, log: &Log) -> Option<u32> {
        let item = self.table.get(name)?;
        self.line_of(name, item, log)
    }

    /// Reports a problem of a key that has been read without any.
    pub(super) fn refuse(&self, name: &str, kind: ProblemKind, log: &mut Log) {
        if let Some(found) = self.find(name, log) {
            self.report(&found, kind, log);
        }
    }

    /// Value of a key, converted, or the problem of the conversion.
    fn value<T>(
        &self,
        name: &str,
        log: &mut Log,
        convert: impl FnOnce(&Item) -> Result<T, ProblemKind>,
    ) -> Option<T> {
        let found = self.find(name, log)?;
        convert(found.item)
            .map_err(|kind| self.report(&found, kind, log))
            .ok()
    }

    pub(super) fn text<T>(
        &self,
        name: &str,
        log: &mut Log,
        convert: impl FnOnce(&str) -> Result<T, ProblemKind>,
    ) -> Option<T> {
        self.value(name, log, |item| match item.as_str() {
            Some(text) => convert(text),
            None => Err(ProblemKind::WrongType {
                expected: ValueType::Text,
            }),
        })
    }

    fn number<T>(
        &self,
        name: &str,
        log: &mut Log,
        convert: impl FnOnce(i64) -> Result<T, ProblemKind>,
    ) -> Option<T> {
        self.value(name, log, |item| match item.as_integer() {
            Some(number) => convert(number),
            None => Err(ProblemKind::WrongType {
                expected: ValueType::Integer,
            }),
        })
    }

    pub(super) fn color(&self, name: &str, log: &mut Log) -> Option<Color> {
        self.text(name, log, |text| {
            Color::parse(text).ok_or(ProblemKind::BadColor)
        })
    }

    pub(super) fn opaque(&self, name: &str, log: &mut Log) -> Option<Rgb> {
        self.text(name, log, |text| {
            let color = Color::parse(text).ok_or(ProblemKind::BadColor)?;
            let opaque = color.is_opaque().then_some(color.rgb);
            opaque.ok_or(ProblemKind::NotOpaque)
        })
    }

    pub(super) fn integer<const MIN: i32, const MAX: i32>(
        &self,
        name: &str,
        log: &mut Log,
    ) -> Option<Bounded<MIN, MAX>> {
        let outside = ProblemKind::OutOfRange { min: MIN, max: MAX };
        self.number(name, log, |number| Bounded::new(number).ok_or(outside))
    }

    pub(super) fn percent(&self, name: &str, log: &mut Log) -> Option<Percent> {
        let outside = ProblemKind::OutOfRange { min: 0, max: 100 };
        self.number(name, log, |number| Percent::new(number).ok_or(outside))
    }

    pub(super) fn choice<T: Named>(&self, name: &str, log: &mut Log) -> Option<T> {
        self.text(name, log, |text| {
            let mut choices = T::CHOICES.iter();
            let choice = choices.find(|(name, _)| *name == text);
            let unknown = ProblemKind::UnknownChoice { choices: T::NAMES };
            choice.map(|(_, choice)| *choice).ok_or(unknown)
        })
    }

    /// Table under a key.
    pub(super) fn section(&self, name: &str, log: &mut Log) -> Option<Section<'a>> {
        let Kind::Table(specs) = self.spec(name)?.kind else {
            return None;
        };
        let found = self.find(name, log)?;
        let Some(table) = found.item.as_table_like() else {
            let expected = ValueType::Table;
            self.report(&found, ProblemKind::WrongType { expected }, log);
            return None;
        };
        let listed = (table, found.item.span());
        Some(self.open(listed, specs, found.name, &found, log))
    }

    /// Tables of the list under a key. A list of the wrong length gives a
    /// single problem, whatever is in it.
    pub(super) fn sections(&self, name: &str, log: &mut Log) -> Option<Vec<Section<'a>>> {
        let Kind::Tables(specs, (min, max)) = self.spec(name)?.kind else {
            return None;
        };
        let found = self.find(name, log)?;
        let Some(tables) = tables(found.item) else {
            let expected = ValueType::Tables;
            self.report(&found, ProblemKind::WrongType { expected }, log);
            return None;
        };
        let count = i32::try_from(tables.len()).unwrap_or(i32::MAX);
        if !(min..=max).contains(&count) {
            self.report(&found, ProblemKind::WrongCount { min, max }, log);
            return None;
        }
        let open = |(rank, table): (usize, Listed<'a>)| {
            let name = format!("{}[{}]", found.name, rank + 1);
            self.open(table, specs, &name, &found, log)
        };
        Some(tables.into_iter().enumerate().map(open).collect())
    }

    fn open(
        &self,
        (table, span): Listed<'a>,
        specs: &'static [KeySpec],
        name: &str,
        found: &Found,
        log: &mut Log,
    ) -> Section<'a> {
        let section = Section {
            table,
            specs,
            path: format!("{}{name}.", self.path),
            line: span.map(|span| log.line(span.start)).or(found.line),
            format: self.format,
            silent: found.silent,
        };
        section.report_unknown(log);
        section
    }
}

/// Tables of a list, written `[[…]]` or `[{ … }]`.
fn tables(item: &Item) -> Option<Vec<Listed<'_>>> {
    match item {
        Item::ArrayOfTables(tables) => Some(
            tables
                .iter()
                .map(|table| (table as &dyn TableLike, table.span()))
                .collect(),
        ),
        Item::Value(Value::Array(values)) => values
            .iter()
            .map(|value| {
                let table = value.as_inline_table()?;
                Some((table as &dyn TableLike, table.span()))
            })
            .collect(),
        Item::None | Item::Table(_) | Item::Value(_) => None,
    }
}
