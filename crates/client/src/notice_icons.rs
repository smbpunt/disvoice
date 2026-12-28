//! Icons of the information banner, one per kind (F559), of the Lucide set
//! like those of [`crate::icons`], embedded the same way.

use disvoice_client_core::i18n::NoticeKind;

const SUCCESS: &str = "notice/circle-check.svg";
const INFORMATION: &str = "notice/info.svg";
const FAILURE: &str = "notice/circle-x.svg";
const IMPORTANT: &str = "notice/triangle-alert.svg";

/// Embedded files, by path.
pub(crate) const EMBEDDED: [(&str, &[u8]); 4] = [
    (SUCCESS, include_bytes!("../assets/icons/circle-check.svg")),
    (INFORMATION, include_bytes!("../assets/icons/info.svg")),
    (FAILURE, include_bytes!("../assets/icons/circle-x.svg")),
    (
        IMPORTANT,
        include_bytes!("../assets/icons/triangle-alert.svg"),
    ),
];

/// Icon of a kind, for `gpui::svg`.
pub(crate) fn of(kind: NoticeKind) -> &'static str {
    match kind {
        NoticeKind::Success => SUCCESS,
        NoticeKind::Information => INFORMATION,
        NoticeKind::Failure => FAILURE,
        NoticeKind::Important => IMPORTANT,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use gpui::AssetSource as _;

    use super::*;
    use crate::icons::Assets;

    /// F559: one icon per kind, each found, an SVG in the current colour.
    #[test]
    fn each_kind_has_its_own_icon() {
        let kinds = [
            NoticeKind::Success,
            NoticeKind::Information,
            NoticeKind::Failure,
            NoticeKind::Important,
        ];
        let drawn: HashSet<_> = kinds
            .into_iter()
            .map(|kind| {
                let bytes = Assets.load(of(kind)).unwrap().expect("embedded");
                let svg = String::from_utf8(bytes.into_owned()).unwrap();
                assert!(svg.starts_with("<svg") && svg.contains("stroke=\"currentColor\""));
                svg
            })
            .collect();
        assert_eq!(drawn.len(), kinds.len());
    }
}
