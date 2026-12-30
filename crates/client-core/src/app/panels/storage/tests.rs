use super::*;

const MIB: u64 = 1 << 20;

#[test]
fn sizes_are_typed_in_french_or_english_units() {
    assert_eq!(parse_size("10"), Some(10 * MIB));
    assert_eq!(parse_size("10 Mo"), Some(10 * MIB));
    assert_eq!(parse_size("10mb"), Some(10 * MIB));
    assert_eq!(parse_size("1,5 Go"), Some(3 << 29));
    assert_eq!(parse_size("1.5 GB"), Some(3 << 29));
    assert_eq!(parse_size("512 Ko"), Some(512 << 10));
    assert_eq!(parse_size("2 To"), Some(2 << 40));
    assert_eq!(parse_size("700 o"), Some(700));
    assert_eq!(parse_size("10 Mio"), Some(10 * MIB));
    assert_eq!(parse_size("1,5 Gio"), Some(3 << 29));
    assert_eq!(parse_size("512 KiB"), Some(512 << 10));
    assert_eq!(parse_size(",5 Go"), Some(1 << 29));
    for wrong in [
        "",
        "Mo",
        ",",
        ", Go",
        "1,2345 Mo",
        "10 Mioo",
        "-3",
        "1,5,2 Go",
        "12 pommes",
    ] {
        assert_eq!(parse_size(wrong), None, "{wrong:?}");
    }
}

#[test]
fn a_size_written_back_reads_the_same() {
    for bytes in [10 * MIB, 3 << 29, 1 << 30, 512 << 10, 700, 2 << 40, MIB + 1] {
        for lang in [Lang::Fr, Lang::En] {
            assert_eq!(parse_size(&typed_size(bytes, lang)), Some(bytes), "{bytes}");
        }
    }
    assert_eq!(typed_size(10 * MIB, Lang::Fr), "10 Mo");
    assert_eq!(typed_size(3 << 29, Lang::Fr), "1,5 Go");
    assert_eq!(typed_size(3 << 29, Lang::En), "1.5 GB");
    assert_eq!(typed_size(700, Lang::En), "700 B");
}

/// F259: 1 Mo to 1 Go per file, a quota of at least one byte or none;
/// just inside and just outside each bound.
#[test]
fn limits_follow_the_protocol_bounds() {
    let limits = parse_limits("1 Mo", "", " ").unwrap();
    assert_eq!(limits.max_file_bytes.get(), MIB);
    assert_eq!(limits.total_quota_bytes, None);
    assert_eq!(limits.member_quota_bytes, None);
    assert!(parse_limits("1024 Mo", "1 o", "8 To").is_ok());
    assert_eq!(
        parse_limits("1023 Ko", "", "").err(),
        Some(StorageLabel::MaxFileRule)
    );
    assert_eq!(
        parse_limits("1025 Mo", "", "").err(),
        Some(StorageLabel::MaxFileRule)
    );
    assert_eq!(
        parse_limits("10", "0", "").err(),
        Some(StorageLabel::QuotaRule)
    );
    assert_eq!(
        parse_limits("10", "", "beaucoup").err(),
        Some(StorageLabel::QuotaRule)
    );
    assert_eq!(
        parse_limits("10", "9000000 To", "").err(),
        Some(StorageLabel::QuotaRule)
    );
}

#[test]
fn days_go_from_one_to_ten_years() {
    assert_eq!(parse_days(" 1 ").map(Days::get), Ok(1));
    assert_eq!(parse_days("3650").map(Days::get), Ok(3650));
    for wrong in ["0", "3651", "", "trente"] {
        assert_eq!(parse_days(wrong), Err(StorageLabel::DaysRule), "{wrong:?}");
    }
}

/// F258: only a shorter retention removes something at once.
#[test]
fn forever_keeps_the_most() {
    use super::retention::shortens;
    use disvoice_protocol::Retention::{Days7, Days30, Days365, Forever};
    assert!(shortens(Forever, Days365));
    assert!(shortens(Days30, Days7));
    assert!(!shortens(Days7, Days30));
    assert!(!shortens(Days365, Forever));
    assert!(!shortens(Days30, Days30));
    assert!(!shortens(Forever, Forever));
}

#[test]
fn a_preview_grows_old_or_outdated() {
    let at = Instant::now();
    let preview = Preview::new(CleanupCount::default(), at, None);
    assert!(!preview.renewed && preview.accepts(at));
    assert!(!preview.is_stale(at + PREVIEW_FRESH_FOR - Duration::from_millis(1)));
    assert!(preview.is_stale(at + PREVIEW_FRESH_FOR));
    let outdated = Preview {
        outdated: true,
        ..preview
    };
    assert!(outdated.is_stale(at));
}

/// A renewed preview is taken at once if its count did not change, after
/// [`READ_HOLD`] if it did.
#[test]
fn a_changed_renewed_preview_is_held() {
    let at = Instant::now();
    let before = CleanupCount {
        messages: 0,
        files: 3,
        bytes: 10,
    };
    let same = Preview::new(before, at, Some(before));
    assert!(same.renewed && same.accepts(at));
    let changed = Preview::new(CleanupCount { files: 4, ..before }, at, Some(before));
    assert!(changed.renewed && !changed.accepts(at + READ_HOLD - Duration::from_millis(1)));
    assert!(changed.accepts(at + READ_HOLD));
}

/// F259: the largest quota the server stores is accepted, one byte more
/// is refused.
#[test]
fn the_largest_quota_is_accepted() {
    let limits = parse_limits("10", "9223372036854775807 o", "").unwrap();
    assert_eq!(
        limits.total_quota_bytes.map(|quota| quota.get()),
        Some(i64::MAX as u64)
    );
    assert_eq!(
        parse_limits("10", "9223372036854775808 o", ""),
        Err(StorageLabel::QuotaRule)
    );
}
