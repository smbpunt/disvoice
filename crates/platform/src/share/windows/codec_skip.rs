//! Règle de saut des tests de codec (fonction pure, tests seulement) :
//! une machine sans encodeur H.264 logiciel (Windows Server sans Media
//! Foundation, édition N) saute ces tests, sauf en CI où un saut est un
//! échec, à moins que le job ne l'autorise explicitement.

/// Variable posée par les services de CI (GitHub Actions compris).
pub(super) const CI_VARIABLE: &str = "CI";

/// Variable qu'un job de CI pose pour autoriser le saut.
pub(super) const ALLOW_VARIABLE: &str = "DISVOICE_ALLOW_CODEC_SKIP";

/// Que faire quand le codec manque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SkipVerdict {
    /// Sauter le test en le disant dans la sortie.
    Skip,
    /// Faire échouer le test.
    Fail,
}

/// Verdict selon la machine : en CI (`on_ci`), échec sauf autorisation.
pub(super) fn skip_verdict(on_ci: bool, allowed: bool) -> SkipVerdict {
    if on_ci && !allowed {
        SkipVerdict::Fail
    } else {
        SkipVerdict::Skip
    }
}

/// Une variable d'environnement posée et ni vide ni `false` ni `0`.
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
