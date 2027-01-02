//! Why a capture that the system stopped is over (pure rules, F555).

use disvoice_client_core::media::SourceEnd;
use disvoice_protocol::ShareSource;
use screencapturekit::error::SCStreamErrorCode;

/// Does a stream that became inactive (macOS 15.2) end its source? The
/// system says so when every window it shows has closed: the end of a
/// shared window (F452), but not that of a screen left without windows.
pub(super) fn ends_when_inactive(kind: ShareSource) -> bool {
    match kind {
        ShareSource::Window => true,
        ShareSource::Screen | ShareSource::Unknown => false,
    }
}

/// Why a stream that the system stopped is over: a window with nothing left to
/// capture closed (F555). The rest is not of the source, the "Stop sharing" of
/// the system included.
pub(super) fn end_on_error(kind: ShareSource, code: Option<SCStreamErrorCode>) -> SourceEnd {
    match (kind, code) {
        (ShareSource::Window, Some(SCStreamErrorCode::NoCaptureSource)) => SourceEnd::Closed,
        (ShareSource::Window | ShareSource::Screen | ShareSource::Unknown, _) => {
            SourceEnd::Interrupted
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_window_ends_the_share_an_empty_screen_does_not() {
        assert!(ends_when_inactive(ShareSource::Window));
        assert!(!ends_when_inactive(ShareSource::Screen));
    }

    #[test]
    fn only_a_window_without_a_source_is_said_closed() {
        let gone = Some(SCStreamErrorCode::NoCaptureSource);
        assert_eq!(end_on_error(ShareSource::Window, gone), SourceEnd::Closed);
        let other = [
            (ShareSource::Screen, gone),
            // "Stop sharing", in the menu of the system: wanted by the sharer.
            (ShareSource::Window, Some(SCStreamErrorCode::UserStopped)),
            (ShareSource::Window, None),
        ];
        for (kind, code) in other {
            assert_eq!(end_on_error(kind, code), SourceEnd::Interrupted);
        }
    }
}
