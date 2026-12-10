//! Rule for skipping codec tests (pure function, tests only):
//! a machine without a software H.264 encoder (Windows Server without Media
//! Foundation, N edition) skips these tests, except on CI where a skip is a
//! failure, unless the job explicitly allows it.

/// Variable set by CI services (GitHub Actions included).
pub(super) const CI_VARIABLE: &str = "CI";

/// Variable that a CI job sets to allow the skip.
pub(super) const ALLOW_VARIABLE: &str = "DISVOICE_ALLOW_CODEC_SKIP";

/// What to do when the codec is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SkipVerdict {
    /// Skip the test, saying so in the output.
    Skip,
    /// Fail the test.
    Fail,
}

/// Verdict depending on the machine: on CI (`on_ci`), failure unless allowed.
pub(super) fn skip_verdict(on_ci: bool, allowed: bool) -> SkipVerdict {
    if on_ci && !allowed {
        SkipVerdict::Fail
    } else {
        SkipVerdict::Skip
    }
}

/// An environment variable that is set and neither empty nor `false` nor `0`.
pub(super) fn is_set(value: Option<&str>) -> bool {
    value.is_some_and(|value| !matches!(value.trim(), "" | "0" | "false"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_codec_fails_on_ci_unless_allowed() {
        assert_eq!(skip_verdict(true, false), SkipVerdict::Fail);
        assert_eq!(skip_verdict(true, true), SkipVerdict::Skip);
        assert_eq!(skip_verdict(false, false), SkipVerdict::Skip);
        assert!(is_set(Some("true")) && is_set(Some("1")));
        assert!(!is_set(None) && !is_set(Some("")) && !is_set(Some("false")) && !is_set(Some("0")));
    }
}
