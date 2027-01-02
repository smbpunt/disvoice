//! Limits and alert seen by an admin (F259, F260, F267, F271): limits
//! typed only from the current ones, checked then sent, alert threshold
//! typed, total quota read-only when the environment sets it; banner shown
//! to the admins of the server near its limit only.

use crate::state::Role;
use disvoice_protocol::{
    ClientMessage, FileRequest, MaxFileSize, NearLimit, Percent, QuotaBytes, QuotaSource,
    ServerMessage, StorageAlert, StorageLimits, StorageReport,
};

use super::Harness;
use super::storage::{A, GIB, asked, figures, panel, read_tab, reply, sent, storage, storage_tab};
use crate::app::intent::{Field, Intent, StorageIntent};
use crate::app::model::storage::StorageAsk;
use crate::app::view::TotalQuotaView;
use crate::i18n::{Lang, LanguageChoice, StorageLabel};
use crate::servers::ServerId;

/// F259: before the current limits are read there is no form and
/// nothing is sent: an empty field would remove a quota.
#[test]
fn limits_wait_for_the_current_ones() {
    let (mut harness, _) = storage_tab();
    assert!(panel(&harness).storage.unwrap().limits.is_none());
    harness.intent(Intent::Edit(Field::StorageMaxFile, "25 Mo".into()));
    assert!(
        harness
            .intent(storage(StorageIntent::SaveLimits))
            .is_empty()
    );
    assert!(
        harness
            .intent(Intent::Submit(Field::StorageMaxFile))
            .is_empty()
    );
}

/// F259: limits typed wrong are refused in the menu; right, they are sent
/// with the untouched ones as read, and the figures read again.
#[test]
fn limits_are_checked_then_sent() {
    let mut harness = read_tab();
    harness.intent(Intent::Edit(Field::StorageMaxFile, "2 Go".into()));
    assert!(
        harness
            .intent(storage(StorageIntent::SaveLimits))
            .is_empty()
    );
    assert_eq!(
        panel(&harness).error.as_deref(),
        Some(StorageLabel::MaxFileRule.text(Lang::Fr))
    );
    harness.intent(Intent::Edit(Field::StorageMaxFile, "25 Mo".into()));
    harness.intent(Intent::Edit(Field::StorageMemberQuota, "1,5 Go".into()));
    let commands = harness.intent(Intent::Submit(Field::StorageMemberQuota));
    let limits = StorageLimits {
        max_file_bytes: MaxFileSize::new(25 << 20).unwrap(),
        total_quota_bytes: Some(QuotaBytes::new(10 << 30).unwrap()),
        member_quota_bytes: Some(QuotaBytes::new(3 << 29).unwrap()),
        // The threshold as read, untouched (F267).
        alert_percent: disvoice_protocol::AlertPercent::new(90).unwrap(),
    };
    assert_eq!(
        sent(&commands),
        Some(ClientMessage::Files(FileRequest::SetStorageLimits(
            limits.into()
        )))
    );
    assert!(matches!(
        asked(&commands),
        Some((_, StorageAsk::Figures(_)))
    ));
}

/// Limits sent by a save, after `typed` is typed in `field`.
fn saved(harness: &mut Harness, field: Field, typed: &str) -> Option<StorageLimits> {
    harness.intent(Intent::Edit(field, typed.into()));
    match sent(&harness.intent(Intent::Submit(field))) {
        Some(ClientMessage::Files(FileRequest::SetStorageLimits(limits))) => {
            let whole = limits.applied_to(StorageLimits {
                max_file_bytes: MaxFileSize::new(1 << 20).unwrap(),
                total_quota_bytes: None,
                member_quota_bytes: None,
                alert_percent: disvoice_protocol::AlertPercent::DEFAULT,
            });
            assert_eq!(limits, whole.into(), "every limit at once");
            Some(whole)
        }
        _ => None,
    }
}

/// F267: the alert threshold is shown as read and sent as typed, from 1 to
/// 100 %; just outside, it is refused in the menu.
#[test]
fn the_alert_threshold_is_typed_from_1_to_100() {
    let mut harness = read_tab();
    let tab = panel(&harness).storage.unwrap();
    assert_eq!(tab.limits.unwrap().alert_percent.text, "90");
    for refused in ["0", "101", "quatre-vingts", ""] {
        assert_eq!(
            saved(&mut harness, Field::StorageAlertPercent, refused),
            None
        );
        assert_eq!(
            panel(&harness).error.as_deref(),
            Some(StorageLabel::AlertRule.text(Lang::Fr)),
            "{refused:?}"
        );
    }
    for (typed, percent) in [("1", 1), ("100 %", 100), ("75%", 75)] {
        let limits = saved(&mut harness, Field::StorageAlertPercent, typed).expect(typed);
        assert_eq!(limits.alert_percent.get(), percent);
    }
}

/// Figures of a server whose total quota is set by its environment.
fn locked_figures() -> ServerMessage {
    match figures(GIB) {
        ServerMessage::Storage(report) => ServerMessage::Storage(StorageReport {
            total_quota_source: QuotaSource::Environment,
            ..report
        }),
        other => other,
    }
}

/// F271: a total quota set by the environment is shown without a field,
/// left out of the keyboard order, and sent back unchanged with the other
/// limits.
#[test]
fn a_total_quota_set_by_the_environment_is_read_only() {
    let (mut harness, number) = storage_tab();
    reply(&mut harness, StorageAsk::Figures(number), locked_figures());
    let tab = panel(&harness).storage.unwrap();
    assert_eq!(
        tab.limits.as_ref().unwrap().total_quota,
        TotalQuotaView::Locked {
            value: "10 Go".into(),
            note: "défini par l'environnement du serveur".into(),
        }
    );
    assert_eq!(tab.field(Field::StorageTotalQuota), None);
    harness.model.interface.language = LanguageChoice::En;
    assert_eq!(
        panel(&harness).storage.unwrap().limits.unwrap().total_quota,
        TotalQuotaView::Locked {
            value: "10 GB".into(),
            note: "set by the server environment".into(),
        }
    );
    harness.intent(Intent::Edit(Field::StorageTotalQuota, "1 Go".into()));
    let limits = saved(&mut harness, Field::StorageMemberQuota, "2 Go").expect("sent");
    assert_eq!(limits.total_quota_bytes, QuotaBytes::new(10 * GIB).ok());
    assert_eq!(limits.member_quota_bytes, QuotaBytes::new(2 * GIB).ok());
    let form = harness.model.keyboard_form().expect("storage form");
    assert!(!crate::app::focus::fields(form).contains(&Field::StorageTotalQuota));
}

/// F271: a total quota set by the admins keeps its field.
#[test]
fn a_total_quota_set_by_the_admins_is_typed() {
    let mut harness = read_tab();
    let tab = panel(&harness).storage.unwrap();
    assert!(matches!(
        tab.limits.unwrap().total_quota,
        TotalQuotaView::Typed(_)
    ));
    let limits = saved(&mut harness, Field::StorageTotalQuota, "").expect("sent");
    assert_eq!(limits.total_quota_bytes, None);
}

fn near_limit() -> ServerMessage {
    ServerMessage::StorageAlert {
        alert: StorageAlert::NearLimit(
            NearLimit::new(
                Some(Percent::new(85).unwrap()),
                None,
                disvoice_protocol::AlertPercent::DEFAULT,
            )
            .unwrap(),
        ),
    }
}

/// F260: the banner is shown to admins only, and goes away under the
/// threshold; its link opens the "Storage" tab and reads the figures.
#[test]
fn the_alert_banner_is_for_admins_only() {
    let mut admin = Harness::new();
    admin.connect(1, "Alpha", Role::Admin);
    assert_eq!(admin.server_view().storage_alert, None);
    admin.message(A, near_limit());
    let alert = admin.server_view().storage_alert.expect("banner");
    assert_eq!(alert.text, "Le stockage du serveur est presque plein.");
    assert_eq!(alert.link, "Voir le stockage");
    let commands = admin.intent(alert.action);
    assert!(matches!(
        asked(&commands),
        Some((_, StorageAsk::Figures(_)))
    ));
    assert!(panel(&admin).storage.is_some());
    admin.message(
        A,
        ServerMessage::StorageAlert {
            alert: StorageAlert::None,
        },
    );
    assert_eq!(admin.server_view().storage_alert, None);

    let mut member = Harness::new();
    member.connect(1, "Alpha", Role::Member);
    member.message(A, near_limit());
    assert_eq!(member.server_view().storage_alert, None);
    assert!(
        member
            .intent(storage(StorageIntent::OpenFromAlert))
            .is_empty()
    );
    assert_eq!(member.view().modal, None);
}

/// F260: with two servers, the banner follows the displayed one; the
/// link opens the menu of the server displayed.
#[test]
fn the_alert_banner_follows_its_server() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Admin);
    harness.connect(2, "Beta", Role::Admin);
    harness.message(ServerId(2), near_limit());
    assert_eq!(harness.server_view().storage_alert, None);
    harness.intent(Intent::SelectServer(ServerId(2)));
    let alert = harness.server_view().storage_alert.expect("banner of Beta");
    harness.intent(alert.action);
    assert_eq!(panel(&harness).title, "Beta");
    harness.intent(Intent::Cancel);
    harness.intent(Intent::SelectServer(A));
    assert_eq!(harness.server_view().storage_alert, None);
}
