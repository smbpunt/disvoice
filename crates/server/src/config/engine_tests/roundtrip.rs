//! Round trip text, document, text; generated commented file;
//! stable revision.

use disvoice_protocol::{
    BanExpiry, ChannelAudience, ChannelFormatting, ChannelKind, FilePolicy, HistoryMode, Timestamp,
};

use super::super::render::{canonical, render};
use super::super::revision::ConfigRevision;
use super::{FIXTURE, KEY_A, assert_fully_commented, doc, edited};

#[test]
fn fixture_is_read_with_defaults_and_order() {
    let document = doc(FIXTURE);
    assert_eq!(document.settings().name.as_str(), "Mon serveur");
    assert_eq!(document.settings().max_users.get(), 50);
    assert_eq!(document.admins()[0].to_hex(), KEY_A);
    assert_eq!(
        document.bans()[0].expiry,
        BanExpiry::Until {
            at: Timestamp(1_796_493_600_000)
        }
    );
    let welcome = &document.channels()[0];
    assert_eq!(welcome.settings.kind, ChannelKind::Text);
    assert_eq!(welcome.settings.history, HistoryMode::SinceJoin);
    assert_eq!(welcome.settings.audience, ChannelAudience::Everyone);
    assert_eq!(welcome.settings.formatting, ChannelFormatting::Enabled);
    assert_eq!(welcome.settings.files, FilePolicy::Everyone);
    // When absent, formatting is enabled and everyone sends files (F236).
    let general = &document.categories()[0].channels[0];
    assert_eq!(general.settings.formatting, ChannelFormatting::Enabled);
    assert_eq!(general.settings.files, FilePolicy::Everyone);
    let names: Vec<&str> = document
        .categories()
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names, ["Général", "Jeux"]);
    let general = &document.categories()[0].channels;
    assert_eq!(general[1].name.as_str(), "Salon vocal");
    assert!(
        matches!(general[1].settings.kind, ChannelKind::Voice { bitrate, .. } if bitrate.kbps() == 64)
    );
}

#[test]
fn text_document_text_round_trip() {
    let document = doc(FIXTURE);
    let rendered = render(&document);
    assert_eq!(doc(&rendered), document, "{rendered}");
    assert_eq!(render(&doc(&rendered)), rendered);
}

#[test]
fn round_trip_keeps_every_kind_of_value() {
    let text = edited(
        "type = \"text\"\n# Son historique.",
        "type = \"voice\"\n# Son historique.",
    )
    .replace(
        "history = \"since_join\"   # ou \"full\"",
        "history = \"full\"",
    )
    .replace(
        "audience = \"everyone\"    # ou \"admins\"",
        "audience = \"admins\"",
    )
    .replace(
        "formatting = \"enabled\"   # ou \"disabled\"",
        "formatting = \"disabled\"",
    )
    .replace(
        "files = \"everyone\"       # ou \"admins\", \"nobody\"",
        "files = \"nobody\"",
    )
    .replace(
        "audio_port = 7444",
        "audio_port = 7444\n# Publique.\npublic_audio_address = \"[2001:db8::1]:9000\"",
    )
    .replace(
        "expires = 2026-12-05T18:00:00Z",
        "expires = 2026-12-05T18:00:00.25Z",
    );
    let document = doc(&text);
    assert_eq!(doc(&render(&document)), document);
    let rendered = render(&document);
    assert!(rendered.contains("formatting = \"disabled\""));
    assert!(rendered.contains("files = \"nobody\""));
    assert_eq!(document.channels()[0].settings.files, FilePolicy::Nobody);
    assert_eq!(
        document.channels()[0].settings.formatting,
        ChannelFormatting::Disabled
    );
    assert!(rendered.contains("public_audio_address = \"[2001:db8::1]:9000\""));
    assert!(rendered.contains("expires = 2026-12-05T18:00:00.25Z"));
    assert!(
        rendered.contains("bitrate_kbps = 64"),
        "default bitrate written"
    );
}

#[test]
fn generated_file_is_fully_commented() {
    let rendered = render(&doc(FIXTURE));
    assert_fully_commented(&rendered);
    for needle in ["DISVOICE_INITIAL_PASSWORD", "SUPPRIMÉ", "id", "redémarrage"] {
        assert!(
            rendered.contains(needle),
            "{needle} missing from the header"
        );
    }
    let empty = doc(
        "config_version = 2\nname = \"x\"\nmax_users = 1\ndefault_bitrate_kbps = 64\n\
         [network]\nbind_address = \"::\"\nwebsocket_port = 1\naudio_port = 2\n",
    );
    assert_fully_commented(&render(&empty));
}

#[test]
fn canonical_form_has_no_comment() {
    let canonical = canonical(&doc(FIXTURE));
    assert!(!canonical.contains('#'), "{canonical}");
}

#[test]
fn revision_is_stable_and_follows_content() {
    let document = doc(FIXTURE);
    let revision = ConfigRevision::of(&document);
    assert_eq!(ConfigRevision::of(&doc(FIXTURE)), revision);
    assert_eq!(ConfigRevision::of(&doc(&render(&document))), revision);
    let reformatted = FIXTURE
        .replace("# Le nom.\n", "")
        .replace("name = \"Mon", "name   =   \"Mon");
    assert_eq!(ConfigRevision::of(&doc(&reformatted)), revision);
    let renamed = doc(&edited("name = \"Partie\"", "name = \"Tournoi\""));
    assert_ne!(ConfigRevision::of(&renamed), revision);
    assert_eq!(revision.to_hex().len(), 64);
    assert_eq!(revision.to_string(), revision.to_hex());
}

/// F258, F259: retention and storage limits are read, defaulted and
/// rendered back; a size set in bytes stays exact.
#[test]
fn storage_and_retention_round_trip() {
    use disvoice_protocol::Retention;
    let text = format!(
        "{}\n[storage]\nmax_file_mb = 1.25\nmember_quota_mb = 3\n",
        edited(
            "files = \"everyone\"",
            "keep_files = 30\nkeep_messages = 365\nfiles = \"everyone\""
        )
    );
    let document = doc(&text);
    let welcome = &document.channels()[0].settings;
    assert_eq!(
        (welcome.keep_files, welcome.keep_messages),
        (Retention::Days30, Retention::Days365)
    );
    let general = &document.categories()[0].channels[0].settings;
    assert_eq!(general.keep_messages, Retention::Forever);
    let storage = document.settings().storage;
    assert_eq!(storage.max_file_bytes.get(), 1_310_720);
    assert_eq!(
        storage.member_quota_bytes.map(|q| q.get()),
        Some(3 * 1024 * 1024)
    );
    assert_eq!(storage.total_quota_bytes, None);
    let rendered = render(&document);
    assert_eq!(doc(&rendered), document, "{rendered}");
    assert_fully_commented(&rendered);
    assert_eq!(
        doc(FIXTURE).settings().storage,
        crate::files::default_limits()
    );
    for refused in ["keep_files = 8", "keep_files = \"30\""] {
        let bad = edited(
            "files = \"everyone\"",
            &format!("{refused}\nfiles = \"everyone\""),
        );
        assert!(super::super::parse::parse(&bad).is_err(), "{refused}");
    }
    for refused in [
        "max_file_mb = 0.5",
        "max_file_mb = 2000",
        "total_quota_mb = 0",
        "max_file_mb = 1.0000001",
    ] {
        let bad = format!("{FIXTURE}\n[storage]\n{refused}\n");
        assert!(super::super::parse::parse(&bad).is_err(), "{refused}");
    }
}

/// F259: the database holds 2^63 - 1 bytes, 8796093022207 Mio at most; one
/// more is refused with the field.
#[test]
fn a_quota_beyond_the_database_is_refused() {
    // The database holds 2^63 - 1 bytes: 8796093022207 Mio at most.
    let most = doc(&format!(
        "{FIXTURE}\n[storage]\ntotal_quota_mb = 8796093022207\n"
    ));
    let quota = most.settings().storage.total_quota_bytes.map(|q| q.get());
    assert_eq!(quota, Some(8_796_093_022_207 * 1024 * 1024));
    let above = format!("{FIXTURE}\n[storage]\ntotal_quota_mb = 8796093022208\n");
    let error = super::super::parse::parse(&above).unwrap_err();
    let expected = super::super::parse::Problem::InvalidValue {
        field: "total_quota_mb",
        reason: "8796093022207 Mio au plus".to_owned(),
    };
    assert_eq!(error.problem, expected);
    let above = format!("{FIXTURE}\n[storage]\nmember_quota_mb = 8796093022208\n");
    assert!(super::super::parse::parse(&above).is_err());
}
