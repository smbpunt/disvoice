//! Ce qu'un demandeur peut chercher (F223) : les mêmes messages que ceux
//! qu'il peut lire (`can_read_message`), décrits pour être appliqués dans
//! la requête de recherche, avant la limite d'une page.

use disvoice_protocol::{ChannelId, ChannelInfo, HistoryMode, MessageId};

use super::{ChannelPolicy, Denied, HistoryFloor, Viewer, authorize, can_read_chat, chat_action};

/// Messages qu'une recherche peut rendre : tous ceux des canaux `full`, et
/// ceux des canaux `since_join` postérieurs au plancher `floor` (F54).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Searchable {
    /// Canaux lus en entier.
    pub(crate) full: Vec<ChannelId>,
    /// Canaux en « depuis l'arrivée ».
    pub(crate) since_join: Vec<ChannelId>,
    /// Plancher du demandeur, pour les canaux `since_join`.
    pub(crate) floor: HistoryFloor,
}

impl Searchable {
    /// Canaux lisibles par `viewer`, rangés selon leur historique.
    fn of(viewer: Viewer, channels: impl IntoIterator<Item = (ChannelId, ChannelPolicy)>) -> Self {
        let mut searchable = Self {
            full: Vec::new(),
            since_join: Vec::new(),
            floor: viewer.history_floor,
        };
        for (channel, policy) in channels {
            match policy.history {
                HistoryMode::Full => searchable.full.push(channel),
                HistoryMode::SinceJoin => searchable.since_join.push(channel),
            }
        }
        searchable
    }

    /// Aucun canal à parcourir.
    pub(crate) fn is_empty(&self) -> bool {
        self.full.is_empty() && self.since_join.is_empty()
    }

    /// Le message `id` du canal `channel` peut-il être rendu ? Même réponse
    /// que `can_read_message` pour un canal lisible.
    pub(crate) fn admits(&self, channel: ChannelId, id: MessageId) -> bool {
        self.full.contains(&channel)
            || (self.since_join.contains(&channel) && self.floor.admits(id))
    }

    /// Plancher commun à tous les canaux parcourus : quand il n'y a que des
    /// canaux « depuis l'arrivée », aucun message à ou sous `floor` n'est
    /// lisible ; `None` sinon.
    pub(crate) fn common_floor(&self) -> Option<HistoryFloor> {
        self.full.is_empty().then_some(self.floor)
    }
}

/// Recherche dans un canal (« Ce canal ») : mêmes droits que l'historique
/// (`fetch_history`). Un canal réservé est refusé à un membre comme
/// inexistant (`not_found`), à l'invité de son vocal par `forbidden` (F110).
pub(crate) fn search_in_channel(
    viewer: Viewer,
    channel: ChannelId,
    policy: ChannelPolicy,
) -> Result<Searchable, Denied> {
    authorize(viewer.role, chat_action(viewer, channel, policy))?;
    Ok(Searchable::of(viewer, [(channel, policy)]))
}

/// Recherche dans tout le serveur : les canaux dont `viewer` lit le chat,
/// sans le canal réservé où il n'est qu'invité au vocal (F110, F223).
pub(crate) fn search_on_server(viewer: Viewer, channels: &[ChannelInfo]) -> Searchable {
    let readable = channels
        .iter()
        .map(|channel| (channel.id, ChannelPolicy::of(channel)))
        .filter(|(_, policy)| can_read_chat(viewer, *policy));
    Searchable::of(viewer, readable)
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{
        ChannelAudience, ChannelFormatting, ChannelKind, ChannelName, ErrorCode, Position, Role,
    };

    use super::super::can_read_message;
    use super::*;

    fn id<M>(value: u64) -> disvoice_protocol::Id<M> {
        disvoice_protocol::Id::new(value).unwrap()
    }

    fn channel(n: u64, history: HistoryMode, audience: ChannelAudience) -> ChannelInfo {
        ChannelInfo {
            id: id(n),
            category_id: None,
            name: ChannelName::new(format!("c{n}")).unwrap(),
            kind: ChannelKind::Text,
            position: Position(0),
            history,
            audience,
            formatting: ChannelFormatting::Enabled,
        }
    }

    /// Un canal de chaque sorte : complet, « depuis l'arrivée », réservé
    /// complet, réservé « depuis l'arrivée ».
    fn channels() -> Vec<ChannelInfo> {
        let (full, since) = (HistoryMode::Full, HistoryMode::SinceJoin);
        let (all, admins) = (ChannelAudience::Everyone, ChannelAudience::Admins);
        vec![
            channel(1, full, all),
            channel(2, since, all),
            channel(3, full, admins),
            channel(4, since, admins),
        ]
    }

    fn viewers() -> Vec<Viewer> {
        let floor = HistoryFloor::new(5);
        let guest = Viewer {
            guest: Some(id(3)),
            ..Viewer::new(Role::Member, floor)
        };
        vec![
            Viewer::new(Role::Member, floor),
            Viewer::new(Role::Admin, floor),
            guest,
        ]
    }

    /// F223 : « tout le serveur » admet exactement les messages que le
    /// demandeur peut lire, membre, admin ou invité.
    #[test]
    fn the_server_scope_admits_what_the_viewer_reads() {
        for viewer in viewers() {
            let searchable = search_on_server(viewer, &channels());
            for channel in channels() {
                let policy = ChannelPolicy::of(&channel);
                for message in 1..=9 {
                    let readable = can_read_message(viewer, policy, id(message));
                    let admitted = searchable.admits(channel.id, id(message));
                    assert_eq!(admitted, readable, "{viewer:?} {channel:?} {message}");
                }
            }
        }
    }

    /// F223, F110 : « ce canal » suit l'historique : canal réservé refusé
    /// au membre comme inexistant, à l'invité par `forbidden`.
    #[test]
    fn the_channel_scope_follows_history_rights() {
        let [member, admin, guest] = viewers()[..] else {
            unreachable!()
        };
        let reserved = ChannelPolicy::of(&channels()[2]);
        let refused = |viewer| {
            let denied = search_in_channel(viewer, id(3), reserved).unwrap_err();
            ErrorCode::from(denied)
        };
        assert_eq!(refused(member), ErrorCode::NotFound);
        assert_eq!(refused(guest), ErrorCode::Forbidden);
        let searchable = search_in_channel(admin, id(3), reserved).unwrap();
        assert_eq!(searchable.full, [id(3)]);
        assert!(searchable.since_join.is_empty());
        let since = ChannelPolicy::of(&channels()[1]);
        let searchable = search_in_channel(member, id(2), since).unwrap();
        assert_eq!(searchable.since_join, [id(2)]);
        assert_eq!(searchable.common_floor(), Some(HistoryFloor::new(5)));
        assert!(!searchable.admits(id(2), id(5)));
        assert!(searchable.admits(id(2), id(6)));
        assert!(!searchable.admits(id(1), id(6)), "autre canal");
    }

    /// Le plancher commun ne vaut que sans canal complet ; un invité sans
    /// autre canal lisible n'a rien à parcourir.
    #[test]
    fn common_floor_and_emptiness() {
        let [member, _, guest] = viewers()[..] else {
            unreachable!()
        };
        assert_eq!(search_on_server(member, &channels()).common_floor(), None);
        let reserved_only = &channels()[2..];
        assert!(search_on_server(guest, reserved_only).is_empty());
        assert!(search_on_server(member, &[]).is_empty());
    }
}
