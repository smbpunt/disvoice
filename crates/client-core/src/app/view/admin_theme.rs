//! "Theme" tab of the admin menu (F506): the theme of the server and its
//! preview, or that of the one about to be given, and what the import, the
//! sending or the removal says.

use std::sync::Arc;

use disvoice_protocol::ThemeId;
use disvoice_theme::Theme;

use super::super::arming::ArmTarget;
use super::super::backdrop::BackdropPicture;
use super::super::intent::{Intent, ServerThemeIntent};
use super::super::interface_prefs::ServerThemes;
use super::super::model::AppModel;
use super::super::model::admin_theme::{Failure, Offer, Step, Work};
use super::super::states::ServerStates;
use super::theme_notice::{
    ThemeNoticeAccept, ThemeNoticeTone, ThemeNoticeView, refused, warning_lines,
};
use super::themes::{ThemeWarningView, short_name};
use super::{AppView, ConfirmView, ModalView};
use crate::i18n::{GestureLabel, Lang, ServerThemeLabel, ServerThemeText, ThemeLabel, ThemeText};
use crate::servers::ServerId;

/// The "Theme" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminThemeView {
    /// The server administered: the file picker answers for it.
    pub server: ServerId,
    /// The theme in place, or that there is none.
    pub current: String,
    /// This text is the name of the theme: cut rather than wrapped.
    pub named: bool,
    /// Preview of the theme about to be given, otherwise of the one in place.
    pub preview: Option<ThemePreviewView>,
    /// What is asked, in progress, refused or done.
    pub notice: Option<ThemeNoticeView>,
    /// Label of the button that opens the file picker.
    pub choose: String,
    /// Does this button respond? Not while something is in progress.
    pub choosable: bool,
    /// Trash of the theme in place, if there is one and if nothing is in
    /// progress.
    pub remove: Option<ConfirmView>,
}

/// A theme to preview without applying it.
#[derive(Debug, Clone)]
pub struct ThemePreviewView {
    /// Title of the preview.
    pub title: String,
    /// Its values.
    pub theme: Arc<Theme>,
    /// Its image, if it has one and once at hand.
    pub picture: Option<BackdropPicture>,
}

impl PartialEq for ThemePreviewView {
    /// The model gives the same values as long as they do not change: that is
    /// how two are compared.
    fn eq(&self, other: &Self) -> bool {
        self.title == other.title
            && Arc::ptr_eq(&self.theme, &other.theme)
            && self.picture == other.picture
    }
}

impl Eq for ThemePreviewView {}

impl AppView {
    /// The theme previewed that is not the applied one (F506).
    pub fn previewed(&self) -> Option<&ThemePreviewView> {
        match &self.modal {
            Some(ModalView::Admin(admin)) => admin.theme.as_ref()?.preview.as_ref(),
            _ => None,
        }
    }
}

/// The theme in place, as far as this client knows it.
struct InPlace {
    theme: Arc<Theme>,
    picture: Option<BackdropPicture>,
}

pub(super) fn view(
    model: &AppModel,
    server: ServerId,
    states: &dyn ServerStates,
) -> Option<AdminThemeView> {
    let lang = model.lang();
    let announced = states.state(server)?.server_theme();
    let work = model.admin_themes.get(server);
    let step = work.map(|work| &work.step);
    let busy = step.is_some_and(Step::busy);
    let place = in_place(model, server, states, work);
    let name = place
        .as_ref()
        .map(|place| short_name(place.theme.name.as_str()));
    let offered = step.and_then(Step::offer);
    let choose = match announced {
        Some(_) => ServerThemeLabel::Replace.text(lang),
        None => ThemeLabel::Import.text(lang),
    };
    Some(AdminThemeView {
        server,
        named: name.is_some() && announced.is_some(),
        current: match (&name, announced) {
            (_, None) => ServerThemeLabel::NoTheme.text(lang).to_owned(),
            (Some(name), Some(_)) => ServerThemeText::Current(name).text(lang),
            (None, Some(_)) => match model.interface.server_themes {
                ServerThemes::Followed => ServerThemeLabel::Awaited.text(lang).to_owned(),
                ServerThemes::Ignored => ServerThemeLabel::Ignored.text(lang).to_owned(),
            },
        },
        preview: match offered {
            Some(offer) => Some(preview_of(offer, lang)),
            None => place.map(|place| ThemePreviewView {
                title: ThemeLabel::Preview.text(lang).to_owned(),
                theme: place.theme,
                picture: place.picture,
            }),
        },
        notice: work.and_then(|work| notice(work, announced.is_some(), lang)),
        choose: choose.to_owned(),
        choosable: !busy,
        remove: announced
            .filter(|_| !busy)
            .map(|id| trash(model, (server, id), name.as_deref())),
    })
}

/// The trash of the theme `id`, whose tooltip says what is lost.
fn trash(model: &AppModel, (server, id): (ServerId, ThemeId), name: Option<&str>) -> ConfirmView {
    let lang = model.lang();
    let hint = ServerThemeText::RemoveHint(name).text(lang);
    let remove = ServerThemeLabel::Remove.text(lang);
    let question = GestureLabel::DeleteQuestion.text(lang);
    model.confirm_view(
        ArmTarget::ServerTheme(server, id),
        (remove, question, &hint),
    )
}

/// The copy of the server's theme if it is that one, otherwise the theme this
/// client has just given.
fn in_place(
    model: &AppModel,
    server: ServerId,
    states: &dyn ServerStates,
    work: Option<&Work>,
) -> Option<InPlace> {
    let id = states.state(server)?.server_theme()?;
    let given = work.and_then(|work| work.given.as_ref());
    let given = given.filter(|given| given.is(id));
    let address = &model.slot(server)?.saved.address;
    let copies = &model.themes.servers;
    let copy = copies.get(address).filter(|copy| copy.id() == id);
    let theme = copy
        .map(|copy| copy.theme())
        .or_else(|| given.map(|given| given.theme.theme()))?;
    let held = copy.and_then(|_| copies.picture(address));
    let picture = held.or_else(|| given?.theme.picture.as_ref());
    Some(InPlace {
        theme: Arc::clone(theme),
        picture: picture.cloned(),
    })
}

fn preview_of(offer: &Offer, lang: Lang) -> ThemePreviewView {
    ThemePreviewView {
        title: ServerThemeLabel::NewPreview.text(lang).to_owned(),
        theme: Arc::clone(offer.theme.theme()),
        picture: offer.theme.picture.clone(),
    }
}

/// What the tab says; `replaces`: there is a theme in place.
fn notice(work: &Work, replaces: bool, lang: Lang) -> Option<ThemeNoticeView> {
    let plain = |text: String| ThemeNoticeView::new(ThemeNoticeTone::Plain, text);
    let failed = |text: String| ThemeNoticeView::report(ThemeNoticeTone::Failure, text, lang);
    let notice = match &work.step {
        Step::Idle => return None,
        Step::Preparing(_) => plain(ThemeLabel::Importing.text(lang).to_owned()),
        Step::Refused(refusal) => refused(refusal, lang),
        Step::Offered(offer) => offered(offer, replaces, lang),
        Step::Uploading(_) | Step::Setting(..) => {
            plain(ServerThemeLabel::Sending.text(lang).to_owned())
        }
        Step::Given => {
            let given = work.given.as_ref()?;
            let text = ServerThemeText::Given(&short_name(given.theme.name().as_str())).text(lang);
            ThemeNoticeView::report(ThemeNoticeTone::Plain, text, lang)
        }
        Step::Removing(..) => plain(ServerThemeLabel::Removing.text(lang).to_owned()),
        Step::NotRemoved(failure, _) => failed(match failure {
            Failure::NotDone(why) => ServerThemeText::NotRemoved(why).text(lang),
            Failure::Unanswered => ServerThemeText::Unanswered.text(lang),
        }),
    };
    Some(ThemeNoticeView {
        give_up: Intent::ServerTheme(ServerThemeIntent::Dismiss),
        ..notice
    })
}

/// "Give this theme?", with its texts that are hard to read (F501); or why the
/// server did not take it, and "Try again".
fn offered(offer: &Offer, replaces: bool, lang: Lang) -> ThemeNoticeView {
    let accept = |label: ServerThemeLabel| ThemeNoticeAccept {
        label: label.text(lang).to_owned(),
        intent: Intent::ServerTheme(ServerThemeIntent::Send),
    };
    if let Some(failure) = &offer.failure {
        let text = match failure {
            Failure::NotDone(why) => ServerThemeText::NotGiven(why).text(lang),
            Failure::Unanswered => ServerThemeText::Unanswered.text(lang),
        };
        return ThemeNoticeView {
            tone: ThemeNoticeTone::Failure,
            ..ThemeNoticeView::question(text, accept(ServerThemeLabel::Retry), lang)
        };
    }
    let warnings: Vec<_> = offer
        .theme
        .warnings
        .iter()
        .map(ThemeWarningView::of)
        .collect();
    let name = &short_name(offer.theme.name().as_str());
    let mut text = ServerThemeText::AskGive { name, replaces }.text(lang);
    if !warnings.is_empty() {
        text.push(' ');
        text.push_str(&ThemeText::HardToRead(warnings.len()).text(lang));
    }
    ThemeNoticeView {
        lines: warning_lines(&warnings, lang),
        ..ThemeNoticeView::question(text, accept(ServerThemeLabel::Give), lang)
    }
}
