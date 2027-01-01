//! Changes of the channels by the admins and by those who only manage them
//! (F599, F611, F613).

use disvoice_protocol::{
    AdminToken, Bitrate, CategoryId, CategoryName, ChannelAction, ChannelId, ChannelName,
    ChannelType, HistoryMode, ImpactKind, Nickname, Position, PublicKey, RoleId, RoleIds,
    ServerName, ServerRight, SettingKey, SettingsScope, Timestamp,
};

mod agreement;

use super::*;
use crate::auth::login::UserWriter;
use crate::bootstrap::{BootstrapStore, InitialLayout, InitialSettings};
use crate::channel_settings::fixtures::{lists, reserved};
use crate::channel_settings::{Inherited, OwnSettings};
use crate::moderation::AdminKeys;
use crate::rights::OwnRights;
use crate::rights::fixtures::{ADMIN, EVERYONE, MEMBER, VISITOR, id};
use crate::roles::{NewRole, RolesReader, RolesWriter};
use crate::server_info::{LayoutStore, StoredChannel};

/// Writes this change, as an admin's request does.
pub(crate) fn write(store: &mut SqliteStore, edit: LayoutEdit) {
    apply(store, edit, |_| Ok(())).unwrap();
}

const VIEW: ChannelAction = ChannelAction::View;

/// Two users, one an admin, the other a member who manages the channels, and
/// these, in the order of the server: channel 1, which follows; category 1,
/// seen by the members (channels 2, which follows, and 3, whose own list is
/// that of the members); category 2, for everyone (channel 4); category 3,
/// for the admins (channel 5).
struct Server {
    store: SqliteStore,
    admin: UserId,
    manager: UserId,
    role: RoleId,
}

impl Server {
    fn new() -> Self {
        let mut store = SqliteStore::open_in_memory().unwrap();
        let settings = InitialSettings {
            name: ServerName::new("Serveur").unwrap(),
            password: None,
            admin_token: AdminToken::from_bytes([2; 16]),
            now: Timestamp(0),
        };
        store
            .initialize(&settings, &InitialLayout::default())
            .unwrap();
        let key = |n| PublicKey::from_bytes([n; 32]);
        let mut user = |n: u8| {
            let nickname = Nickname::new(format!("user{n}")).unwrap();
            let created = store.create_user(&key(n), &nickname, Timestamp(0));
            created.unwrap().id
        };
        let (admin, manager) = (user(1), user(2));
        store.add_admin_key(&key(1), Timestamp(0)).unwrap();
        let role = store
            .insert_role(&NewRole {
                name: disvoice_protocol::RoleName::new("intendants").unwrap(),
                color: disvoice_protocol::RoleColor::Blue,
                parent: id(MEMBER),
            })
            .unwrap();
        let mut list = store.roles_now().unwrap().list().to_vec();
        for known in list.iter_mut().filter(|known| known.id == role) {
            known.rights = OwnRights::of(&[ServerRight::ManageChannels]);
        }
        store.save_roles(&list).unwrap();
        store.add_holder(&key(2), role, Timestamp(0)).unwrap();
        let mut server = Self {
            store,
            admin,
            manager,
            role,
        };
        server.fill();
        server
    }

    fn fill(&mut self) {
        for name in ["membres", "tous", "admins"] {
            let name = CategoryName::new(name).unwrap();
            write(&mut self.store, LayoutEdit::CreateCategory { name });
        }
        for (n, parent) in [
            (1, None),
            (2, Some(1)),
            (3, Some(1)),
            (4, Some(2)),
            (5, Some(3)),
        ] {
            write(&mut self.store, create(&format!("c{n}"), parent));
        }
        let mut layout = self.store.layout().unwrap();
        layout.categories[0].own = lists(&[(VIEW, &[MEMBER])]);
        layout.categories[1].own = lists(&[(VIEW, &[EVERYONE])]);
        layout.categories[2].own = reserved();
        self.store.save_categories(&layout.categories).unwrap();
        self.set_own(3, lists(&[(VIEW, &[MEMBER])]));
    }

    fn set_own(&mut self, channel: u64, own: OwnSettings) {
        let stored = self.channel(channel).unwrap();
        let changed = StoredChannel { own, ..stored };
        self.store.save_channels(&[changed]).unwrap();
    }

    fn channel(&self, channel: u64) -> Option<StoredChannel> {
        let layout = self.store.layout().unwrap();
        layout.channels.into_iter().find(|c| c.id == chan(channel))
    }

    fn ask(&mut self, by: UserId, edit: LayoutEdit) -> Result<(), ErrorCode> {
        self.ask_with(by, edit, None)
    }

    fn ask_with(
        &mut self,
        by: UserId,
        edit: LayoutEdit,
        confirmed: Option<ImpactId>,
    ) -> Result<(), ErrorCode> {
        let done = run(&mut self.store, by, edit, confirmed);
        done.map(|_| ()).map_err(ErrorCode::from)
    }

    /// Refused first with what it would do, without any trace; then the same
    /// change goes through with this agreement.
    fn agrees(&mut self, by: UserId, edit: LayoutEdit) -> ImpactKind {
        let before = self.store.layout().unwrap();
        let asked = self.ask(by, edit.clone());
        let Err(ErrorCode::ConfirmationRequired { impact }) = asked else {
            panic!("{edit:?}: {asked:?}");
        };
        assert_eq!(self.store.layout().unwrap(), before, "{edit:?}");
        let agreed = self.ask_with(by, edit.clone(), Some(impact.id));
        assert_eq!(agreed, Ok(()), "{edit:?}");
        impact.kind
    }

    /// Refused to whoever manages the channels, without any trace, and allowed
    /// to an admin, who agrees first to what opens a channel (F599, F609).
    fn is_for_admins(&mut self, edit: LayoutEdit, expected: &ErrorCode) {
        let before = self.store.layout().unwrap();
        let refused = self.ask(self.manager, edit.clone());
        assert_eq!(refused.as_ref(), Err(expected), "{edit:?}");
        assert_eq!(self.store.layout().unwrap(), before, "{edit:?}");
        let opens = [ErrorCode::ChannelWouldOpen, ErrorCode::HoldsHiddenChannel];
        if opens.contains(expected) {
            self.agrees(self.admin, edit);
        } else {
            assert_eq!(self.ask(self.admin, edit.clone()), Ok(()), "{edit:?}");
        }
    }
}

fn chan(channel: u64) -> ChannelId {
    ChannelId::new(channel).unwrap()
}

fn cat(category: u64) -> CategoryId {
    CategoryId::new(category).unwrap()
}

fn create(name: &str, category: Option<u64>) -> LayoutEdit {
    LayoutEdit::CreateChannel {
        category_id: category.map(cat),
        name: ChannelName::new(name).unwrap(),
        channel_type: ChannelType::Voice,
    }
}

fn moved(channel: u64, category: Option<u64>) -> LayoutEdit {
    LayoutEdit::MoveChannel {
        channel_id: chan(channel),
        category_id: category.map(cat),
        position: Position(0),
    }
}

fn deleted(category: u64) -> LayoutEdit {
    LayoutEdit::DeleteCategory {
        category_id: cat(category),
    }
}

fn listed(action: ChannelAction, roles: &[u64]) -> SettingValue {
    let roles = RoleIds::new(roles.iter().copied().map(id).collect()).unwrap();
    SettingValue::Allowed { action, roles }
}

fn of_server(value: SettingValue) -> LayoutEdit {
    LayoutEdit::SetSetting {
        scope: SettingsScope::Server,
        value,
    }
}

/// F599: whoever manages the channels creates, renames, moves and deletes, as
/// long as nobody more sees a channel.
#[test]
fn a_manager_changes_what_opens_nothing() {
    let mut server = Server::new();
    let manager = server.manager;
    for edit in [
        create("nouveau", None),
        create("nouveau vocal", Some(2)),
        LayoutEdit::CreateCategory {
            name: CategoryName::new("nouvelle").unwrap(),
        },
        LayoutEdit::RenameChannel {
            channel_id: chan(2),
            name: ChannelName::new("autre").unwrap(),
        },
        // From the members to the members, and from everyone to fewer.
        moved(2, None),
        moved(2, Some(1)),
        moved(4, Some(1)),
        // Its own list goes with it: nobody more sees it.
        moved(3, Some(2)),
        deleted(1),
        LayoutEdit::DeleteChannel {
            channel_id: chan(3),
        },
    ] {
        assert_eq!(server.ask(manager, edit.clone()), Ok(()), "{edit:?}");
    }
}

/// F599: entering a category, leaving one or deleting one that hid a channel
/// from some role is refused to them, with the reason; an admin may.
#[test]
fn a_manager_opens_no_channel() {
    let opens = &ErrorCode::ChannelWouldOpen;
    Server::new().is_for_admins(moved(2, Some(2)), opens);
    Server::new().is_for_admins(moved(1, Some(2)), opens);

    // Category 1 hides its channels from the members but not from the manager.
    let hidden_from_members = || {
        let mut server = Server::new();
        let mut layout = server.store.layout().unwrap();
        layout.categories[0].own = lists(&[(VIEW, &[server.role.get()])]);
        server.store.save_categories(&layout.categories).unwrap();
        server
    };
    hidden_from_members().is_for_admins(moved(2, None), opens);
    hidden_from_members().is_for_admins(deleted(1), opens);

    // With a list of its own, the channel takes nothing from its new place.
    let mut server = hidden_from_members();
    let own = lists(&[(VIEW, &[server.role.get()])]);
    for channel in [2, 3] {
        server.set_own(channel, own.clone());
    }
    assert_eq!(server.ask(server.manager, moved(2, Some(2))), Ok(()));
    assert_eq!(server.ask(server.manager, deleted(1)), Ok(()));
}

/// F599: what is hidden from them does not exist; a category that holds some of
/// it is not deleted, and they create nothing that they would not see.
#[test]
fn a_manager_reaches_nothing_hidden() {
    let mut server = Server::new();
    let manager = server.manager;
    for edit in [
        moved(5, None),
        LayoutEdit::DeleteChannel {
            channel_id: chan(5),
        },
        deleted(3),
        moved(2, Some(3)),
        create("nouveau", Some(3)),
    ] {
        let refused = server.ask(manager, edit.clone());
        assert_eq!(refused, Err(ErrorCode::NotFound), "{edit:?}");
    }
    // Channel 4 stays shown in category 3, which hides channel 5.
    server.set_own(4, lists(&[(VIEW, &[EVERYONE])]));
    assert_eq!(server.ask(server.admin, moved(4, Some(3))), Ok(()));
    server.is_for_admins(create("nouveau", Some(3)), &ErrorCode::ChannelWouldBeHidden);
    server.is_for_admins(deleted(3), &ErrorCode::HoldsHiddenChannel);

    let mut closed = Server::new();
    let view = listed(VIEW, &[]);
    assert_eq!(closed.ask(closed.admin, of_server(view)), Ok(()));
    closed.is_for_admins(create("nouveau", None), &ErrorCode::ChannelWouldBeHidden);
    let name = CategoryName::new("nouvelle").unwrap();
    closed.is_for_admins(
        LayoutEdit::CreateCategory { name },
        &ErrorCode::ChannelWouldBeHidden,
    );
}

/// F599: managing the channels is not setting who does what there; nor is being
/// a member managing them.
#[test]
fn only_an_admin_sets_the_channels() {
    let server = Server::new();
    let roles = server.store.roles_now().unwrap();
    let (admin, manager) = (server.admin, server.manager);
    let may = |user, edit: &LayoutEdit| {
        let powers = roles.powers_of(user).unwrap();
        authorize(powers, edit.action()).is_ok()
    };
    let (scope, key) = (SettingsScope::Server, SettingKey::History);
    for edit in [
        of_server(listed(VIEW, &[EVERYONE])),
        LayoutEdit::ResetSetting { scope, key },
        LayoutEdit::ResetSettings { scope },
    ] {
        assert!(may(admin, &edit) && !may(manager, &edit), "{edit:?}");
    }
    assert!(may(admin, &deleted(1)) && may(manager, &deleted(1)));
}

/// X194: neither the admins nor the visitors are in a list, nor a role that
/// does not exist.
#[test]
fn a_list_names_only_the_roles_that_it_may() {
    let mut server = Server::new();
    let admin = server.admin;
    for (roles, expected) in [
        (&[ADMIN][..], Err(ErrorCode::InvalidState)),
        (&[MEMBER, VISITOR], Err(ErrorCode::InvalidState)),
        (&[99], Err(ErrorCode::NotFound)),
        (&[EVERYONE, MEMBER], Ok(())),
        (&[], Ok(())),
    ] {
        let edit = of_server(listed(ChannelAction::Control, roles));
        assert_eq!(server.ask(admin, edit), expected, "{roles:?}");
    }
}

/// F613: moved, a channel keeps what it has of its own, and takes the rest from
/// where it comes.
#[test]
fn a_moved_channel_takes_what_it_follows_from_its_new_place() {
    let mut server = Server::new();
    let mut layout = server.store.layout().unwrap();
    let (loud, louder) = (Bitrate::from_kbps(96), Bitrate::from_kbps(128));
    layout.categories[0].own.bitrate = Inherited::Own(loud.unwrap());
    layout.categories[1].own.bitrate = Inherited::Own(louder.unwrap());
    layout.categories[1].own.history = Inherited::Own(HistoryMode::Full);
    server.store.save_categories(&layout.categories).unwrap();
    let own = OwnSettings {
        history: Inherited::Own(HistoryMode::SinceJoin),
        ..OwnSettings::default()
    };
    server.set_own(2, own.clone());
    let applied = |server: &Server| {
        let channels = server.store.channels_now().unwrap();
        let rules = channels.rules(chan(2)).unwrap();
        (rules.bitrate.kbps(), rules.policy.history)
    };
    assert_eq!(applied(&server), (96, HistoryMode::SinceJoin));
    let admin = server.admin;
    // Only the first one shows it to more people.
    let opening = moved(2, Some(2));
    server.agrees(admin, opening);
    for (place, bitrate) in [(Some(2), 128), (None, 64), (Some(1), 96)] {
        server.ask(admin, moved(2, place)).unwrap();
        assert_eq!(applied(&server), (bitrate, HistoryMode::SinceJoin));
        assert_eq!(server.channel(2).unwrap().own, own, "{place:?}");
    }
}
