//! What an import or a removal of a theme says in the "Appearance" tab, ready
//! to draw (F500, F501, F503, F504): a sentence, the lines that go with it,
//! and what can be answered.

use disvoice_theme::Rejected;

use super::super::intent::{Intent, ThemeIntent};
use super::super::themes::import::ImportRefusal;
use super::themes::{ThemeWarningView, ThemeWorkView, short_name};
use crate::i18n::{CommonLabel, Lang, ThemeLabel, ThemeText};

/// How serious a notice is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeNoticeTone {
    /// Something asked, in progress, or done.
    Plain,
    /// Something failed.
    Failure,
}

/// What the themes have to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeNoticeView {
    /// How serious it is.
    pub tone: ThemeNoticeTone,
    /// The sentence, or the question.
    pub text: String,
    /// The problems of the file (F500), or its texts that are hard to read
    /// (F501).
    pub lines: Vec<ThemeNoticeLine>,
    /// How many problems are not in `lines`.
    pub more: Option<String>,
    /// "Yes" to the question asked.
    pub accept: Option<ThemeNoticeAccept>,
    /// Label of the button that sends [`ThemeIntent::Dismiss`]; `None` while
    /// there is nothing to answer or close.
    pub dismiss: Option<String>,
}

/// A problem, or a text that is hard to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeNoticeLine {
    /// Where: line of the file, key.
    pub place: String,
    /// What, and what to do.
    pub text: String,
}

/// Button that does what the question asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeNoticeAccept {
    /// Its label.
    pub label: String,
    /// Click action.
    pub intent: Intent,
    /// It erases a theme without another taking its place.
    pub removes: bool,
}

impl ThemeNoticeView {
    fn new(tone: ThemeNoticeTone, text: String) -> Self {
        Self {
            tone,
            text,
            lines: Vec::new(),
            more: None,
            accept: None,
            dismiss: None,
        }
    }

    /// A report, that one closes.
    fn report(tone: ThemeNoticeTone, text: String, lang: Lang) -> Self {
        Self {
            dismiss: Some(CommonLabel::Close.text(lang).to_owned()),
            ..Self::new(tone, text)
        }
    }

    /// A question, that one accepts or gives up.
    fn question(text: String, accept: ThemeNoticeAccept, lang: Lang) -> Self {
        Self {
            accept: Some(accept),
            dismiss: Some(CommonLabel::Cancel.text(lang).to_owned()),
            ..Self::new(ThemeNoticeTone::Plain, text)
        }
    }
}

impl ThemeWorkView {
    /// What to show of it, if anything.
    pub fn notice(&self, lang: Lang) -> Option<ThemeNoticeView> {
        let failed = |text: ThemeText<'_>| {
            ThemeNoticeView::report(ThemeNoticeTone::Failure, text.text(lang), lang)
        };
        Some(match self {
            Self::Idle => return None,
            Self::Importing => ThemeNoticeView::new(
                ThemeNoticeTone::Plain,
                ThemeLabel::Importing.text(lang).to_owned(),
            ),
            Self::AskReplace { name } => ThemeNoticeView::question(
                ThemeText::AskReplace(&short_name(name)).text(lang),
                ThemeNoticeAccept {
                    label: ThemeLabel::Replace.text(lang).to_owned(),
                    intent: Intent::Theme(ThemeIntent::ConfirmReplace),
                    removes: false,
                },
                lang,
            ),
            Self::AskRemove { name } => ThemeNoticeView::question(
                ThemeText::AskRemove(name.as_deref().map(short_name).as_deref()).text(lang),
                ThemeNoticeAccept {
                    label: CommonLabel::Remove.text(lang).to_owned(),
                    intent: Intent::Theme(ThemeIntent::ConfirmRemove),
                    removes: true,
                },
                lang,
            ),
            Self::Refused(refusal) => {
                let notice = failed(ThemeText::Refused(refusal));
                match refusal {
                    ImportRefusal::Invalid(rejected) => with_problems(notice, rejected, lang),
                    ImportRefusal::Unreadable(_)
                    | ImportRefusal::NotAFile
                    | ImportRefusal::Full
                    | ImportRefusal::NotPrepared
                    | ImportRefusal::NotKept(_) => notice,
                }
            }
            Self::NotRemoved(why) => failed(ThemeText::NotRemoved(why)),
            Self::Imported { name, warnings } => imported(name.as_deref(), warnings, lang),
        })
    }
}

fn with_problems(notice: ThemeNoticeView, rejected: &Rejected, lang: Lang) -> ThemeNoticeView {
    let lines = rejected.problems().iter().map(|problem| ThemeNoticeLine {
        place: ThemeText::Place(problem).text(lang),
        text: ThemeText::Problem(&problem.kind).text(lang),
    });
    let more = rejected.more();
    ThemeNoticeView {
        lines: lines.collect(),
        more: (more > 0).then(|| ThemeText::MoreProblems(more).text(lang)),
        ..notice
    }
}

fn imported(name: Option<&str>, warnings: &[ThemeWarningView], lang: Lang) -> ThemeNoticeView {
    let mut text = ThemeText::Imported(name.map(short_name).as_deref()).text(lang);
    if !warnings.is_empty() {
        text.push(' ');
        text.push_str(&ThemeText::HardToRead(warnings.len()).text(lang));
    }
    let lines = warnings.iter().map(|warning| ThemeNoticeLine {
        place: warning.text.clone(),
        text: ThemeText::Warning(warning).text(lang),
    });
    ThemeNoticeView {
        lines: lines.collect(),
        ..ThemeNoticeView::report(ThemeNoticeTone::Plain, text, lang)
    }
}
