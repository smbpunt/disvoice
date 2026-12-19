//! Card of a member as the interface draws it (F306 to F311): computed by
//! [`super`], drawn as is.

use disvoice_protocol::{LinkSite, Status, UserId};

use super::super::moderation::ModerationView;
use super::super::panel_types::SliderView;
use super::super::types::FieldView;
use super::place::CardPlacement;
use crate::app::intent::Intent;
use crate::app::model::photos::PhotoKey;
use crate::app::monogram::Monogram;

/// Floating card of a member, near the click (F306).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberCardView {
    /// Where it is drawn, whole inside the window.
    pub placement: CardPlacement,
    /// The member.
    pub user: UserId,
    /// Initials and tint, without a picture (F160).
    pub monogram: Monogram,
    /// The member's picture, once in memory (F300, F311).
    pub photo: Option<PhotoKey>,
    /// Current nickname.
    pub nickname: String,
    /// Status shown by the badge; `None`: offline, or Invisible seen by
    /// another (F309). Mine shows "Invisible" (F285).
    pub status: Option<Status>,
    /// Name of that status, or "Offline".
    pub status_label: String,
    /// Tagline, plain text (F293).
    pub tagline: Option<String>,
    /// Links, in the member's order (F295).
    pub links: Vec<CardLinkView>,
    /// "Member since…", role, "{n} messages" (F307); empty until the
    /// profile has come.
    pub facts: Vec<String>,
    /// Profile being read, or why it is not.
    pub loading: Option<String>,
    /// "Microphone cut by an admin", visible to all (F109).
    pub server_muted: Option<String>,
    /// Local volume, on another member's card (F24, F310).
    pub volume: Option<SliderView>,
    /// "Edit my profile", on my own card (F310).
    pub edit_mine: Option<CardButtonView>,
    /// "Send a direct message", on another's card (F378), greyed with
    /// its reason when the member refuses or is banned (F332, F339).
    pub direct: Option<CardDirectView>,
    /// « Bloquer » or « Débloquer », on another's card (F335).
    pub block: Option<CardButtonView>,
    /// Voice actions, for an admin, on a member in voice (F310).
    pub voice: Option<ModerationView>,
    /// Other admin actions, under their title (F310).
    pub admin: Option<CardAdminView>,
    /// Step in progress: link warning, nickname, kick, ban.
    pub step: Option<CardStepView>,
    /// The cross, with its tooltip.
    pub close: CardButtonView,
}

impl MemberCardView {
    /// The nickname input, while it is shown.
    pub fn nickname_field(&self) -> Option<&FieldView> {
        match &self.step {
            Some(CardStepView::Rename { field, .. }) => Some(field),
            Some(
                CardStepView::Link { .. } | CardStepView::Confirm { .. } | CardStepView::Ban { .. },
            )
            | None => None,
        }
    }
}

/// A link of the card: icon of its site and handle (F295).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardLinkView {
    /// Site, which gives the icon.
    pub site: LinkSite,
    /// Name of the site, for the tooltip.
    pub site_name: String,
    /// Handle on the site.
    pub handle: String,
    /// Click: the warning first.
    pub open: Intent,
    /// "Remove this link", for an admin (F296).
    pub remove: Option<CardButtonView>,
}

/// "Send a direct message" of a card (F378).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardDirectView {
    /// Label.
    pub label: String,
    /// Click action; `None` when greyed.
    pub intent: Option<Intent>,
    /// Why it is greyed: « {pseudo} n'accepte pas les messages privés. »
    /// or « Vous ne pouvez plus écrire à {pseudo}. ».
    pub why: Option<String>,
}

/// A button: its label and its action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardButtonView {
    /// Label, or tooltip of an icon.
    pub label: String,
    /// Click action.
    pub intent: Intent,
}

/// Admin actions other than the voice ones (F310).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardAdminView {
    /// Title of the part.
    pub title: String,
    /// Kick, ban, role, nickname, tagline, picture, in this order.
    pub buttons: Vec<CardButtonView>,
}

/// Step in progress inside the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardStepView {
    /// "Open this link in your browser?" with the whole address (F295).
    Link {
        /// Question.
        question: String,
        /// Address rebuilt from the site and the handle, handed to the
        /// system browser by "Open".
        address: String,
        /// "Open".
        open: CardButtonView,
        /// "Cancel".
        cancel: CardButtonView,
    },
    /// New nickname typed by an admin (F283).
    Rename {
        /// Input of [`crate::app::intent::Field::MemberNickname`].
        field: FieldView,
        /// Placeholder of the input.
        placeholder: String,
        /// "Rename".
        confirm: CardButtonView,
        /// "Cancel".
        cancel: CardButtonView,
    },
    /// Kick or ban to confirm.
    Confirm {
        /// Question.
        question: String,
        /// "Kick" or "Ban", in red.
        confirm: CardButtonView,
        /// "Cancel".
        cancel: CardButtonView,
    },
    /// Ban duration to choose.
    Ban {
        /// Question.
        question: String,
        /// One button per duration.
        choices: Vec<CardButtonView>,
        /// "Cancel".
        cancel: CardButtonView,
    },
}
