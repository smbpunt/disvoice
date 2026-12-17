//! Limits and alert seen by an admin (F259, F260): limits typed only from
//! the current ones, checked then sent; banner shown to the admins of the
//! server near its limit only.

use disvoice_protocol::{
    ClientMessage, FileRequest, MaxFileSize, NearLimit, Percent, QuotaBytes, Role, ServerMessage,
    StorageAlert, StorageLimits,
};

use super::Harness;
use super::storage::{A, asked, panel, read_tab, sent, storage, storage_tab};
use crate::app::intent::{Field, Intent, StorageIntent};
use crate::app::model::storage::StorageAsk;
use crate::i18n::{Lang, StorageLabel};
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
        // The threshold of the figures is kept (F267).
        alert_percent: disvoice_protocol::AlertPercent::new(90).unwrap(),
    };
    assert_eq!(
        sent(&commands),
        Some(ClientMessage::Files(FileRequest::SetStorageLimits(limits)))
    );
    assert!(matches!(
        asked(&commands),
        Some((_, StorageAsk::Figures(_)))
    ));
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
