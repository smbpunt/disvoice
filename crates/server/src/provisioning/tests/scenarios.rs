//! Scenarios of reading, plan and application, played on each
//! storage.

use disvoice_protocol::{
    BanExpiry, Bitrate, ChangeAction, ChannelAudience, ChannelId, ChannelKind, DeletionPolicy,
    HistoryMode, Role, ServerName, Timestamp,
};

use super::*;
use crate::config::{BanEntry, parse};
use crate::provisioning::backup::{KEPT_BACKUPS, back_up};
use crate::provisioning::{ProvisioningError, apply_text, current_config, plan_text, read_state};
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;

fn memory() -> MemoryStore {
    seeded(MemoryStore::default())
}

fn sqlite() -> SqliteStore {
    seeded(SqliteStore::open_in_memory().unwrap())
}

/// The rendered TOML describes the database: re-read, it gives the same document.
fn reads_the_state<S: Store>(store: S) {
    let (text, revision) = current_config(&store, &network()).unwrap();
    let document = read_state(&store, &network()).unwrap();
    assert_eq!(parse(text.as_str()).unwrap(), document);
    assert_eq!(ConfigRevision::of(&parse(&base_toml()).unwrap()), revision);
    assert!(text.as_str().starts_with('#'), "commented file");
}

/// Too many channels for the commented file: the configuration goes out without
/// comments rather than being refused.
fn large_state_drops_comments<S: Store>(mut store: S) {
    for index in 0..80 {
        let draft = crate::layout::ChannelDraft {
            category_id: None,
            name: disvoice_protocol::ChannelName::new(format!("canal-{index}")).unwrap(),
            kind: ChannelKind::Text,
            position: disvoice_protocol::Position(index + 1),
            history: HistoryMode::SinceJoin,
            audience: ChannelAudience::Everyone,
            formatting: disvoice_protocol::ChannelFormatting::Enabled,
            files: disvoice_protocol::FilePolicy::default(),
            keep_files: disvoice_protocol::Retention::default(),
            keep_messages: disvoice_protocol::Retention::default(),
        };
        store.insert_channel(&draft).unwrap();
    }
    let document = read_state(&store, &network()).unwrap();
    assert!(crate::config::render(&document).len() > disvoice_protocol::MAX_CONFIG_BYTES);
    let (text, _) = current_config(&store, &network()).unwrap();
    assert!(!text.as_str().starts_with('#'));
    assert_eq!(parse(text.as_str()).unwrap(), document);
}

#[test]
fn large_state_drops_comments_in_memory() {
    large_state_drops_comments(memory());
}

#[test]
fn large_state_drops_comments_in_sqlite() {
    large_state_drops_comments(sqlite());
}

#[test]
fn state_is_read_in_memory() {
    reads_the_state(memory());
}

#[test]
fn state_is_read_in_sqlite() {
    reads_the_state(sqlite());
}

/// The plan modifies nothing and counts the lost messages (F88).
fn plan_changes_nothing<S: Store>(store: S) {
    let before = revision(&store);
    let text = base_toml().replace(
        "[[categories.channels]]\nid = 3\nname = \"discussion\"\ntype = \"text\"\n",
        "",
    );
    let planned = plan_text(
        &store,
        (&network(), crate::files::TotalQuota::Settings),
        &text,
        before,
        Timestamp(0),
    )
    .unwrap();
    assert_eq!(WireRevision::from(planned.revision), before);
    assert_eq!(planned.changes.len(), 1);
    assert_eq!(planned.changes[0].action, ChangeAction::Delete);
    assert_eq!(
        planned.changes[0].summary.as_str(),
        "supprime #discussion et ses 2 messages"
    );
    assert_eq!(revision(&store), before);
}

#[test]
fn plan_changes_nothing_in_memory() {
    plan_changes_nothing(memory());
}

#[test]
fn plan_changes_nothing_in_sqlite() {
    plan_changes_nothing(sqlite());
}

/// Target document of the complete application: renamings, settings,
/// admin and ban added, category and channel created, category
/// moved, channel set, #discussion deleted.
pub(super) fn full_target() -> String {
    format!(
        "config_version = 2\nname = \"Après\"\nserver_photo = false\nmax_users = 3\n\
         default_bitrate_kbps = 96\n\
         admins = [\"{admin}\", \"{other}\"]\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n\
         [[bans]]\npublic_key = \"{banned}\"\n\
         [[channels]]\nid = 1\nname = \"bienvenue\"\ntype = \"text\"\nhistory = \"full\"\n\
         [[categories]]\nname = \"Jeux\"\n\
         [[categories.channels]]\nname = \"partie\"\ntype = \"voice\"\n\
         [[categories]]\nid = 1\nname = \"Général\"\n\
         [[categories.channels]]\nid = 2\nname = \"salon\"\ntype = \"voice\"\n\
         bitrate_kbps = 64\naudience = \"admins\"\n",
        admin = admin().to_hex(),
        other = other().to_hex(),
        banned = banned().to_hex(),
    )
}

fn applies_everything<S: Store>(mut store: S) {
    let backups = tempfile::tempdir().unwrap();
    let mut asked = request(full_target(), revision(&store), DeletionPolicy::Allow);
    asked.backup_dir = backups.path().to_path_buf();
    let outcome = apply_text(&mut store, &network(), &asked).unwrap();
    assert_eq!(outcome.revision, current(&store));
    assert!(
        outcome
            .summary
            .contains("supprime #discussion et ses 2 messages")
    );
    let state = read_state(&store, &network()).unwrap();
    let settings = state.settings();
    assert_eq!(settings.name.as_str(), "Après");
    assert_eq!(settings.max_users.value(), 3);
    assert_eq!(settings.default_bitrate.kbps(), 96);
    assert_eq!(
        settings.server_photo,
        disvoice_protocol::FeatureState::Disabled
    );
    assert_eq!(state.admins(), [admin(), other()]);
    let ban = BanEntry {
        public_key: banned(),
        expiry: BanExpiry::Permanent,
    };
    assert_eq!(state.bans(), [ban]);
    let root = &state.channels()[0];
    assert_eq!(
        (root.id, root.name.as_str()),
        (ChannelId::new(1).ok(), "bienvenue")
    );
    assert_eq!(root.settings.history, HistoryMode::Full);
    let names: Vec<&str> = state.categories().iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Jeux", "Général"]);
    let created = &state.categories()[0].channels[0];
    assert_eq!(created.name.as_str(), "partie");
    let voice_96 = ChannelKind::Voice {
        playback: disvoice_protocol::PlaybackPolicy::default(),
        share: disvoice_protocol::SharePolicy::Everyone,
        bitrate: Bitrate::from_kbps(96).unwrap(),
        webcam: disvoice_protocol::SharePolicy::Everyone,
    };
    assert_eq!(created.settings.kind, voice_96);
    let salon = &state.categories()[1].channels;
    assert_eq!(salon.len(), 1);
    assert_eq!(salon[0].settings.audience, ChannelAudience::Admins);
    // The renaming keeps the history, the deletion prevails.
    let one = ChannelId::new(1).unwrap();
    assert_eq!(store.message_counts().unwrap(), [(one, 1)]);
    check_effects(&outcome.effects);
    assert_eq!(std::fs::read_dir(backups.path()).unwrap().count(), 1);
}

fn check_effects(effects: &super::super::Effects) {
    assert_eq!(effects.server_name, ServerName::new("Après").ok());
    assert_eq!(effects.max_users.map(|max| max.value()), Some(3));
    assert_eq!(effects.default_bitrate, Bitrate::from_kbps(96).ok());
    assert_eq!(effects.roles, [(other(), Role::Admin)]);
    assert_eq!(effects.bans.len(), 1);
    let layout = effects.layout.as_ref().expect("layout changed");
    let ids: Vec<u64> = layout.after.channels.iter().map(|c| c.id.get()).collect();
    assert_eq!(ids, [1, 4, 2]);
    assert_eq!(layout.before.channels.len(), 3);
}

#[test]
fn everything_is_applied_in_memory() {
    applies_everything(memory());
}

#[test]
fn everything_is_applied_in_sqlite() {
    applies_everything(sqlite());
}

/// Without authorization, a deletion (channel or admin) refuses the whole plan
/// and nothing is written, not even a backup (F89).
fn deletions_need_allow<S: Store>(mut store: S) {
    let backups = tempfile::tempdir().unwrap();
    store.add_admin_key(&other(), Timestamp(0)).unwrap();
    let before = revision(&store);
    // `base_toml` has only one admin: the other is removed.
    for text in [base_toml(), full_target()] {
        let mut asked = request(text, before, DeletionPolicy::Refuse);
        asked.backup_dir = backups.path().join("backups");
        let refused = apply_text(&mut store, &network(), &asked);
        assert!(
            matches!(refused, Err(ProvisioningError::DeletionsNotAllowed)),
            "{refused:?}"
        );
        assert_eq!(revision(&store), before);
        assert!(!asked.backup_dir.exists());
    }
}

#[test]
fn deletions_need_allow_in_memory() {
    deletions_need_allow(memory());
}

#[test]
fn deletions_need_allow_in_sqlite() {
    deletions_need_allow(sqlite());
}

/// Stale revision, modified network, unknown identifier: refused before
/// any write.
fn refusals_before_writing<S: Store>(mut store: S) {
    let current = current(&store);
    let stale = request(
        base_toml(),
        WireRevision::from_bytes([0; 32]),
        DeletionPolicy::Allow,
    );
    match apply_text(&mut store, &network(), &stale) {
        Err(ProvisioningError::Conflict(revision)) => assert_eq!(revision, current),
        other => panic!("conflict expected: {other:?}"),
    }
    let port = base_toml().replace("audio_port = 0", "audio_port = 9000");
    let moved = request(port, current.into(), DeletionPolicy::Allow);
    match apply_text(&mut store, &network(), &moved) {
        Err(ProvisioningError::Invalid { message, .. }) => assert!(message.contains("[network]")),
        other => panic!("network refusal expected: {other:?}"),
    }
    let unknown = base_toml().replace("id = 3", "id = 99");
    let unknown = request(unknown, current.into(), DeletionPolicy::Allow);
    match apply_text(&mut store, &network(), &unknown) {
        Err(ProvisioningError::Invalid { line, .. }) => assert_eq!(line, Some(22)),
        other => panic!("unknown identifier expected: {other:?}"),
    }
    let broken = request(
        "config_version = 2\nname =".to_owned(),
        current.into(),
        DeletionPolicy::Allow,
    );
    match apply_text(&mut store, &network(), &broken) {
        Err(ProvisioningError::Invalid { line, .. }) => assert_eq!(line, Some(2)),
        other => panic!("invalid TOML expected: {other:?}"),
    }
    assert_eq!(super::current(&store), current);
}

#[test]
fn refusals_happen_before_writing_in_memory() {
    refusals_before_writing(memory());
}

#[test]
fn refusals_happen_before_writing_in_sqlite() {
    refusals_before_writing(sqlite());
}

/// An application without deletion does not back up the database.
fn no_backup_without_deletion<S: Store>(mut store: S) {
    let backups = tempfile::tempdir().unwrap();
    let text = base_toml().replace("name = \"accueil\"", "name = \"bienvenue\"");
    let mut asked = request(text, revision(&store), DeletionPolicy::Refuse);
    asked.backup_dir = backups.path().join("backups");
    let outcome = apply_text(&mut store, &network(), &asked).unwrap();
    assert_eq!(outcome.changes.len(), 1);
    assert_eq!(outcome.changes[0].action, ChangeAction::Modify);
    assert!(!asked.backup_dir.exists());
    // Replaying the same TOML no longer changes anything.
    let mut again = asked.clone();
    again.base = outcome.revision.into();
    let outcome = apply_text(&mut store, &network(), &again).unwrap();
    assert!(outcome.changes.is_empty());
    assert_eq!(outcome.effects, super::super::Effects::default());
}

#[test]
fn no_backup_without_deletion_in_memory() {
    no_backup_without_deletion(memory());
}

#[test]
fn no_backup_without_deletion_in_sqlite() {
    no_backup_without_deletion(sqlite());
}

/// Twelve backups, two of them within the same millisecond: ten kept,
/// the most recent (F84).
fn ten_backups_are_kept<S: Store>(store: S) {
    let dir = tempfile::tempdir().unwrap();
    let mut last = None;
    for second in 0..11 {
        last = Some(back_up(&store, dir.path(), Timestamp(second * 1000)).unwrap());
    }
    let same_instant = back_up(&store, dir.path(), Timestamp(10_000)).unwrap();
    assert_ne!(Some(&same_instant), last.as_ref());
    let mut names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names.len(), KEPT_BACKUPS);
    assert!(names[0].contains("T000002.000Z"), "{names:?}");
    assert!(
        names
            .iter()
            .all(|name| std::fs::metadata(dir.path().join(name)).unwrap().len() > 0)
    );
}

#[test]
fn ten_backups_are_kept_in_memory() {
    ten_backups_are_kept(memory());
}

#[test]
fn ten_backups_are_kept_in_sqlite() {
    ten_backups_are_kept(sqlite());
}
