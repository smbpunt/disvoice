use super::*;

fn count(messages: u64, files: u64, bytes: u64) -> CleanupCount {
    CleanupCount {
        messages,
        files,
        bytes,
    }
}

/// F256: the preview reads like the specification, « 312 fichiers,
/// 1,4 Go », in bytes, Ko, Mo and Go, in French and in English.
#[test]
fn amounts_read_like_the_specification() {
    let go = 1_503_238_554; // 1.4 GiB
    assert_eq!(amount(count(0, 312, go), Lang::Fr), "312 fichiers, 1,4 Go");
    assert_eq!(amount(count(0, 312, go), Lang::En), "312 files, 1.4 GB");
    assert_eq!(amount(count(0, 1, 700), Lang::Fr), "1 fichier, 700 o");
    assert_eq!(amount(count(0, 1, 700), Lang::En), "1 file, 700 B");
    assert_eq!(
        amount(count(0, 2, 812 * 1024), Lang::Fr),
        "2 fichiers, 812 Ko"
    );
    assert_eq!(
        amount(count(0, 2, 5 * 1024 * 1024 + 512 * 1024), Lang::En),
        "2 files, 5.5 MB"
    );
    assert_eq!(
        amount(count(1240, 85, 3 << 20), Lang::Fr),
        "1\u{202f}240 messages, 85 fichiers, 3 Mo"
    );
    assert_eq!(amount(count(1240, 0, 0), Lang::En), "1,240 messages");
    assert_eq!(amount(count(0, 0, 0), Lang::Fr), "rien");
    assert_eq!(amount(count(0, 0, 0), Lang::En), "nothing");
}

#[test]
fn previews_name_what_leaves() {
    let preview = |removed, renewed| StorageText::Preview {
        removed,
        count: count(0, 312, 1_503_238_554),
        renewed,
    };
    assert_eq!(
        preview(Removed::ChannelFiles("général".into()), false).text(Lang::Fr),
        "Supprimer les fichiers de #général : 312 fichiers, 1,4 Go. Les messages avec du texte restent."
    );
    assert_eq!(
        preview(Removed::OlderThan(30), true).text(Lang::En),
        "Delete the files older than 30 days: 312 files, 1.4 GB. \
         Preview worked out again: check before confirming."
    );
    assert!(
        preview(Removed::OlderThan(1), false)
            .text(Lang::Fr)
            .starts_with("Supprimer les fichiers de plus de 1 jour : ")
    );
    assert!(
        preview(Removed::OlderThan(1), false)
            .text(Lang::En)
            .starts_with("Delete the files older than 1 day: ")
    );
    assert_eq!(
        StorageText::Outcome(count(2, 3, 4096)).text(Lang::Fr),
        "Supprimé : 2 messages, 3 fichiers, 4 Ko."
    );
}

#[test]
fn quotas_and_disk_read_plainly() {
    let gib = 1 << 30;
    let used = StorageText::QuotaUse {
        used: gib,
        quota: Some(10 * gib),
    };
    assert_eq!(used.text(Lang::Fr), "1 Go utilisés sur 10 Go (10 %)");
    assert_eq!(used.text(Lang::En), "1 GB used of 10 GB (10%)");
    let none = StorageText::QuotaUse {
        used: gib,
        quota: None,
    };
    assert_eq!(none.text(Lang::Fr), "aucun");
    let disk = StorageText::Disk { free: 0, total: 0 };
    assert_eq!(disk.text(Lang::En), "free space unknown");
}

/// F260: the banner and its link, word for word.
#[test]
fn the_alert_keeps_the_specification_words() {
    assert_eq!(
        StorageLabel::Alert.text(Lang::Fr),
        "Le stockage du serveur est presque plein."
    );
    assert_eq!(StorageLabel::ViewStorage.text(Lang::Fr), "Voir le stockage");
    assert_eq!(StorageLabel::Tab.text(Lang::Fr), "Stockage");
}

/// F270: "forever" for both files and messages reads as no automatic
/// cleanup, in French and in English; any other choice names both.
#[test]
fn forever_twice_reads_as_no_automatic_cleanup() {
    let setting = |files, messages| StorageText::RetentionSetting { files, messages };
    let never = setting(Retention::Forever, Retention::Forever);
    assert_eq!(
        never.text(Lang::Fr),
        "Rétention : aucun nettoyage automatique"
    );
    assert_eq!(never.text(Lang::En), "Retention: no automatic cleanup");
    assert_eq!(
        setting(Retention::Forever, Retention::Days7).text(Lang::Fr),
        "Rétention : fichiers toujours, messages 7 jours"
    );
    assert_eq!(
        setting(Retention::Days30, Retention::Forever).text(Lang::En),
        "Retention: files 30 days, messages forever"
    );
}
