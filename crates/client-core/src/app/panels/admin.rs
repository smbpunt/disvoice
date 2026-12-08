//! Menu d'administration (F13, F26, F40, F41, F57, F73, F119) : état des
//! formulaires et règles pures (pas du débit, durée de bannissement,
//! positions, réglages d'un canal). Les requêtes sont construites par le
//! modèle ; le serveur reste seul juge.

use disvoice_protocol::{
    BanDuration, BanSeconds, Bitrate, CategoryId, CategoryInfo, ChannelAudience, HistoryMode,
    MAX_BITRATE_KBPS, MIN_BITRATE_KBPS, Position, ServerName, SharePolicy, UserId,
};

use super::super::field_text::{Changes, FieldText, Revisions};
use super::super::focus::{BanEntry, Form, Renaming};
use super::super::intent::{AdminTab, AdminTarget, BanChoice, Field, Step};
use super::super::view::ChannelKindView;
use crate::i18n::{AdminLabel, Translated};
use crate::servers::ServerId;

/// Pas du débit d'un canal vocal, en kbit/s (F26).
const BITRATE_STEP: u32 = 16;

/// Bannissement en préparation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BanDraft {
    pub(crate) user: UserId,
    pub(crate) choice: BanChoice,
    pub(crate) custom: FieldText,
    pub(crate) error: Option<Translated>,
}

/// Action destructrice en attente de confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pending {
    Delete(AdminTarget),
    Kick(UserId),
}

/// Menu d'administration d'un serveur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AdminPanel {
    pub(crate) server: ServerId,
    pub(crate) tab: AdminTab,
    pub(crate) new_category: FieldText,
    pub(crate) new_channel: FieldText,
    pub(crate) new_kind: ChannelKindView,
    pub(crate) new_parent: Option<CategoryId>,
    pub(crate) rename: Option<(AdminTarget, FieldText)>,
    pub(crate) server_name: FieldText,
    pub(crate) server_password: FieldText,
    pub(crate) ban: Option<BanDraft>,
    pub(crate) pending: Option<Pending>,
    /// Dernier refus du serveur ou erreur de saisie, rendu dans la langue
    /// affichée.
    pub(crate) error: Option<Translated>,
}

/// Champs du menu d'administration.
pub(crate) fn owns(field: Field) -> bool {
    match field {
        Field::NewCategory
        | Field::NewChannel
        | Field::Rename
        | Field::ServerName
        | Field::ServerPassword
        | Field::BanDuration => true,
        Field::Host
        | Field::Port
        | Field::Nickname
        | Field::Password
        | Field::PromptPassword
        | Field::Composer
        | Field::IdentityPath
        | Field::AdminToken
        | Field::FolderName => false,
    }
}

impl AdminPanel {
    pub(crate) fn new(server: ServerId, name: &ServerName, revisions: &mut Revisions) -> Self {
        Self {
            server,
            tab: AdminTab::Channels,
            new_category: FieldText::written("", revisions),
            new_channel: FieldText::written("", revisions),
            new_kind: ChannelKindView::Text,
            new_parent: None,
            rename: None,
            server_name: FieldText::written(name.as_str(), revisions),
            server_password: FieldText::written("", revisions),
            ban: None,
            pending: None,
            error: None,
        }
    }

    /// Champ édité du menu, s'il existe en ce moment.
    pub(crate) fn field_mut(&mut self, field: Field) -> Option<&mut FieldText> {
        match field {
            Field::NewCategory => Some(&mut self.new_category),
            Field::NewChannel => Some(&mut self.new_channel),
            Field::Rename => self.rename.as_mut().map(|(_, text)| text),
            Field::ServerName => Some(&mut self.server_name),
            Field::ServerPassword => Some(&mut self.server_password),
            Field::BanDuration => self.ban.as_mut().map(|ban| &mut ban.custom),
            Field::Host
            | Field::Port
            | Field::Nickname
            | Field::Password
            | Field::PromptPassword
            | Field::Composer
            | Field::IdentityPath
            | Field::AdminToken
            | Field::FolderName => None,
        }
    }

    /// Échap : annule la confirmation, le bannissement ou le renommage en
    /// cours ; `false` s'il n'y avait rien (le menu se ferme alors).
    pub(crate) fn cancel(&mut self) -> bool {
        self.error = None;
        if self.pending.take().is_some() || self.ban.take().is_some() {
            return true;
        }
        self.rename.take().is_some()
    }

    /// Le menu a-t-il une saisie en cours (F68) : champ modifié, renommage,
    /// bannissement ou confirmation ouverts ? Le type et la catégorie du
    /// prochain canal n'en sont pas : ils restent choisis après une
    /// création, et se rechoisissent d'un clic.
    pub(crate) fn changes(&self) -> Changes {
        let in_progress = self.rename.is_some() || self.ban.is_some() || self.pending.is_some();
        [
            &self.new_category,
            &self.new_channel,
            &self.server_name,
            &self.server_password,
        ]
        .into_iter()
        .fold(Changes::when(in_progress), |changes, field| {
            changes.or(field.changes())
        })
    }

    /// Formulaire de l'onglet affiché, pour le clavier (F71).
    pub(crate) fn form(&self) -> Form {
        match self.tab {
            AdminTab::Channels => Form::AdminChannels(match self.rename {
                None => Renaming::Nothing,
                Some((AdminTarget::Category(_), _)) => Renaming::Category,
                Some((AdminTarget::Channel(_), _)) => Renaming::Channel,
            }),
            AdminTab::Members => Form::AdminMembers(match &self.ban {
                Some(ban) if ban.choice == BanChoice::Custom => BanEntry::Shown,
                Some(_) | None => BanEntry::Hidden,
            }),
            AdminTab::Server => Form::AdminServer,
        }
    }

    /// Prépare le bannissement d'un utilisateur.
    pub(crate) fn start_ban(&mut self, user: UserId, revisions: &mut Revisions) {
        self.pending = None;
        self.ban = Some(BanDraft {
            user,
            choice: BanChoice::Day,
            custom: FieldText::written("", revisions),
            error: None,
        });
    }
}

/// Débit suivant d'un canal vocal, par pas de 16 kbit/s dans 32–128 (F26) ;
/// `None` en butée.
pub(crate) fn step_bitrate(current: Bitrate, step: Step) -> Option<Bitrate> {
    let kbps = current.kbps();
    let next = match step {
        Step::Up => (kbps / BITRATE_STEP + 1) * BITRATE_STEP,
        Step::Down => kbps.div_ceil(BITRATE_STEP).saturating_sub(1) * BITRATE_STEP,
    };
    let next = next.clamp(MIN_BITRATE_KBPS, MAX_BITRATE_KBPS);
    (next != kbps)
        .then(|| Bitrate::from_kbps(next).ok())
        .flatten()
}

/// Historique proposé par le bouton d'un canal : l'autre réglage (F57).
pub(crate) fn other_history(current: HistoryMode) -> HistoryMode {
    match current {
        HistoryMode::Full => HistoryMode::SinceJoin,
        HistoryMode::SinceJoin => HistoryMode::Full,
    }
}

/// Accès proposé par le bouton d'un canal : l'autre réglage (F73).
pub(crate) fn other_audience(current: ChannelAudience) -> ChannelAudience {
    match current {
        ChannelAudience::Everyone => ChannelAudience::Admins,
        ChannelAudience::Admins => ChannelAudience::Everyone,
    }
}

/// Droit de partager proposé par le bouton d'un canal vocal : le réglage
/// suivant, « tout le monde » après « personne » (F119).
pub(crate) fn next_share(current: SharePolicy) -> SharePolicy {
    match current {
        SharePolicy::Everyone => SharePolicy::Admins,
        SharePolicy::Admins => SharePolicy::Nobody,
        SharePolicy::Nobody => SharePolicy::Everyone,
    }
}

/// Durée du bannissement choisi (F41).
pub(crate) fn ban_duration(choice: BanChoice, custom: &str) -> Result<BanDuration, AdminLabel> {
    let seconds = match choice {
        BanChoice::Permanent => return Ok(BanDuration::Permanent),
        BanChoice::Hour => 3_600,
        BanChoice::Day => 86_400,
        BanChoice::Week => 7 * 86_400,
        BanChoice::Month => 30 * 86_400,
        BanChoice::Custom => parse_duration(custom)?,
    };
    BanSeconds::new(seconds)
        .map(|seconds| BanDuration::Temporary { seconds })
        .map_err(|_| AdminLabel::DurationTooLong)
}

/// Durée saisie : un nombre suivi de `m` (minutes), `h` (heures), `j` ou `d`
/// (jours), par exemple « 45m », « 2h », « 3j » ou « 3d ».
pub(crate) fn parse_duration(text: &str) -> Result<u64, AdminLabel> {
    let invalid = || AdminLabel::DurationInvalid;
    let text = text.trim().to_lowercase();
    let unit = text.chars().last().ok_or_else(invalid)?;
    let factor = match unit {
        'm' => 60,
        'h' => 3_600,
        'j' | 'd' => 86_400,
        _ => return Err(invalid()),
    };
    let count: u64 = text[..text.len() - unit.len_utf8()]
        .trim()
        .parse()
        .map_err(|_| invalid())?;
    match count.checked_mul(factor) {
        Some(0) | None => Err(invalid()),
        Some(seconds) => Ok(seconds),
    }
}

/// Nouvelle position d'un élément d'index `index` parmi `count` voisins ;
/// `None` en butée.
pub(crate) fn moved(index: usize, count: usize, step: Step) -> Option<Position> {
    let target = match step {
        Step::Down => index.checked_sub(1)?,
        Step::Up => index + 1,
    };
    if target >= count {
        return None;
    }
    u32::try_from(target).ok().map(Position)
}

/// Catégorie suivante d'un canal : la première après la sienne, puis hors
/// catégorie, puis la première.
pub(crate) fn next_category(
    current: Option<CategoryId>,
    categories: &[CategoryInfo],
) -> Option<CategoryId> {
    match current {
        None => categories.first().map(|category| category.id),
        Some(current) => categories
            .iter()
            .skip_while(|category| category.id != current)
            .nth(1)
            .map(|category| category.id),
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::CategoryName;

    use super::*;

    fn kbps(value: u32) -> Bitrate {
        Bitrate::from_kbps(value).unwrap()
    }

    /// F26 : 32 à 128 kbit/s, par pas de 16.
    #[test]
    fn bitrate_steps_stay_between_32_and_128() {
        assert_eq!(step_bitrate(kbps(64), Step::Up), Some(kbps(80)));
        assert_eq!(step_bitrate(kbps(64), Step::Down), Some(kbps(48)));
        assert_eq!(step_bitrate(kbps(70), Step::Down), Some(kbps(64)));
        assert_eq!(step_bitrate(kbps(70), Step::Up), Some(kbps(80)));
        assert_eq!(step_bitrate(kbps(128), Step::Up), None);
        assert_eq!(step_bitrate(kbps(32), Step::Down), None);
        assert_eq!(step_bitrate(kbps(40), Step::Down), Some(kbps(32)));
    }

    /// F41 : définitif, durée proposée ou saisie.
    #[test]
    fn ban_durations() {
        assert_eq!(
            ban_duration(BanChoice::Permanent, ""),
            Ok(BanDuration::Permanent)
        );
        let hour = BanDuration::Temporary {
            seconds: BanSeconds::new(3_600).unwrap(),
        };
        assert_eq!(ban_duration(BanChoice::Hour, "ignoré"), Ok(hour));
        assert_eq!(ban_duration(BanChoice::Custom, " 60M "), Ok(hour));
        assert_eq!(parse_duration("3j"), Ok(3 * 86_400));
        assert_eq!(parse_duration("3d"), Ok(3 * 86_400));
        assert_eq!(parse_duration("2h"), Ok(7_200));
        for bad in ["", "h", "0h", "2", "deux h", "5s"] {
            assert!(parse_duration(bad).is_err(), "{bad}");
        }
        assert!(ban_duration(BanChoice::Custom, "5000j").is_err());
    }

    /// F57, F73 : le bouton d'un canal propose l'autre réglage.
    #[test]
    fn channel_settings_toggle() {
        assert_eq!(other_history(HistoryMode::SinceJoin), HistoryMode::Full);
        assert_eq!(other_history(HistoryMode::Full), HistoryMode::SinceJoin);
        assert_eq!(
            other_audience(ChannelAudience::Everyone),
            ChannelAudience::Admins
        );
        assert_eq!(
            other_audience(ChannelAudience::Admins),
            ChannelAudience::Everyone
        );
        // F119 : les trois droits de partager, à tour de rôle.
        let mut share = SharePolicy::default();
        let mut seen = Vec::new();
        for _ in 0..3 {
            share = next_share(share);
            seen.push(share);
        }
        assert_eq!(
            seen,
            [
                SharePolicy::Admins,
                SharePolicy::Nobody,
                SharePolicy::Everyone
            ]
        );
    }

    /// F68 : le menu est modifié dès qu'une saisie ou un choix est en
    /// cours, et redevient intact quand la saisie est envoyée.
    #[test]
    fn admin_panel_changes() {
        let mut revisions = Revisions::default();
        let name = ServerName::new("Chez nous").unwrap();
        let mut panel = AdminPanel::new(ServerId(1), &name, &mut revisions);
        assert_eq!(panel.changes(), Changes::Untouched);
        panel.server_name.edited("Repaire".to_owned());
        assert_eq!(panel.changes(), Changes::Modified);
        panel.server_name.accept();
        assert_eq!(panel.changes(), Changes::Untouched);
        // Le type du prochain canal reste choisi après une création.
        panel.new_kind = ChannelKindView::Voice;
        assert_eq!(panel.changes(), Changes::Untouched);
        panel.start_ban(UserId::new(2).unwrap(), &mut revisions);
        assert_eq!(panel.changes(), Changes::Modified);
    }

    #[test]
    fn moves_stop_at_the_ends() {
        assert_eq!(moved(0, 3, Step::Down), None);
        assert_eq!(moved(0, 3, Step::Up), Some(Position(1)));
        assert_eq!(moved(2, 3, Step::Up), None);
        assert_eq!(moved(2, 3, Step::Down), Some(Position(1)));
    }

    #[test]
    fn next_category_cycles_through_none() {
        let category = |id| CategoryInfo {
            id: CategoryId::new(id).unwrap(),
            name: CategoryName::new("c").unwrap(),
            position: Position(0),
        };
        let categories = [category(1), category(2)];
        let id = |value| Some(CategoryId::new(value).unwrap());
        assert_eq!(next_category(None, &categories), id(1));
        assert_eq!(next_category(id(1), &categories), id(2));
        assert_eq!(next_category(id(2), &categories), None);
    }
}
