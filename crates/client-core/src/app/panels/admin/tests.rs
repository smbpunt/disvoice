//! Tests du menu d'administration.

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
    assert_eq!(
        other_formatting(ChannelFormatting::Enabled),
        ChannelFormatting::Disabled
    );
    assert_eq!(
        other_formatting(ChannelFormatting::Disabled),
        ChannelFormatting::Enabled
    );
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
