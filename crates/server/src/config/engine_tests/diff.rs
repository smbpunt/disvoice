//! Différence : renommage contre suppression et recréation, déplacements
//! minimaux, réglages, admins, bannissements.

use disvoice_protocol::{BanExpiry, CategoryId, Position, PublicKey};

use super::super::diff::{Change, Parent, diff};
use super::{FIXTURE, KEY_A, KEY_C, channel_id, doc, edited};

fn changes(after: &str) -> Vec<Change> {
    diff(&doc(FIXTURE), &doc(after))
}

#[test]
fn identical_documents_have_no_change() {
    assert!(changes(FIXTURE).is_empty());
}

#[test]
fn same_identifier_and_new_name_is_a_rename() {
    let after = edited("name = \"Partie\"", "name = \"Tournoi\"");
    let changes = changes(&after);
    assert!(
        matches!(changes.as_slice(), [Change::RenameChannel { id, from, to }]
            if *id == channel_id(4) && from.as_str() == "Partie" && to.as_str() == "Tournoi"),
        "{changes:?}"
    );
}

#[test]
fn removed_identifier_is_a_deletion_plus_a_creation() {
    let after = edited(
        "# Son id.\nid = 4\n# Son nom.\nname = \"Partie\"",
        "# Nom.\nname = \"Tournoi\"",
    );
    let changes = changes(&after);
    assert!(
        matches!(
            changes.as_slice(),
            [
                Change::CreateChannel { channel, parent: Parent::Category(category), position: Position(0) },
                Change::DeleteChannel { id, .. },
            ] if channel.id.is_none() && channel.name.as_str() == "Tournoi"
                && *category == CategoryId::new(2).unwrap() && *id == channel_id(4)
        ),
        "{changes:?}"
    );
    assert!(changes.iter().any(Change::is_deletion));
}

#[test]
fn swapping_two_channels_is_a_single_move() {
    let general = "# Le salon général.\n[[categories.channels]]\n# Son id.\nid = 2\n# Son nom.\nname = \"général\"\n# Son type.\ntype = \"text\"\n\n";
    let after = edited(general, "").replace("# Les jeux.", &format!("{general}# Les jeux."));
    let changes = changes(&after);
    assert!(
        matches!(
            changes.as_slice(),
            [Change::MoveChannel {
                position: Position(1),
                ..
            }] | [Change::MoveChannel {
                position: Position(0),
                ..
            }]
        ),
        "{changes:?}"
    );
}

#[test]
fn channel_moved_to_another_category_and_categories_reordered() {
    let party = "\n# La partie.\n[[categories.channels]]\n# Son id.\nid = 4\n# Son nom.\nname = \"Partie\"\n# Son type.\ntype = \"voice\"\n# Son débit.\nbitrate_kbps = 96\n";
    let games = "# Les jeux.\n[[categories]]\n# Son id.\nid = 2\n# Son nom.\nname = \"Jeux\"\n";
    let after = edited(party, "").replace(games, "").replace(
        "# La catégorie générale.",
        &format!("{games}{party}\n# La catégorie générale."),
    );
    let changes = changes(&after);
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert!(matches!(changes[0], Change::MoveCategory { .. }));

    let moved = edited(party, "").replace(
        "# Son débit.\nbitrate_kbps = 64\n",
        &format!("# Son débit.\nbitrate_kbps = 64\n{party}"),
    );
    let changes = super::super::diff::diff(&doc(FIXTURE), &doc(&moved));
    assert!(
        matches!(
            changes.as_slice(),
            [Change::MoveChannel { parent: Parent::Category(c), position: Position(2), .. }]
                if *c == CategoryId::new(1).unwrap()
        ),
        "{changes:?}"
    );
}

#[test]
fn settings_admins_and_bans_are_compared() {
    let after = edited("max_users = 50", "max_users = 80")
        .replace(KEY_A, KEY_C)
        .replace("expires = 2026-12-05T18:00:00Z", "# définitif");
    let changes = changes(&after);
    let key = |hex: &str| PublicKey::from_hex(hex).unwrap();
    assert!(matches!(changes[0], Change::SetMaxUsers { to, .. } if to.get() == 80));
    assert_eq!(changes[1], Change::RemoveAdmin(key(KEY_A)));
    assert_eq!(changes[2], Change::AddAdmin(key(KEY_C)));
    assert!(matches!(changes[3], Change::Ban(ban) if ban.expiry == BanExpiry::Permanent));
    assert_eq!(changes.len(), 4);
}

#[test]
fn element_without_identifier_in_the_start_document_is_ignored() {
    let pending = format!(
        "{FIXTURE}\n# Neuf.\n[[channels]]\n# Nom.\nname = \"neuf\"\n# Type.\ntype = \"text\"\n"
    );
    let with_id = pending.replace("name = \"neuf\"", "id = 9\nname = \"neuf\"");
    let changes = diff(&doc(&pending), &doc(&with_id));
    assert!(
        matches!(
            changes.as_slice(),
            [Change::CreateChannel { channel, parent: Parent::Root, .. }] if channel.id == Some(channel_id(9))
        ),
        "{changes:?}"
    );
}
