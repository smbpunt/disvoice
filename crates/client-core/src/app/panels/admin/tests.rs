//! Tests of the admin menu.

use super::*;

/// F41: permanent, proposed or typed duration.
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

/// F68: the menu is modified as soon as an input or a choice is in
/// progress, and becomes untouched again when the input is sent.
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
    // The type of the next channel stays chosen after a creation.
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
