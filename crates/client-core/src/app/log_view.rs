//! Journaux affichés dans la page de réglages (F64) : analyse d'une ligne
//! du fichier, tampon borné des dernières lignes et filtre par niveau.
//! Rien ici ne lit le fichier : le moteur remet les lignes lues.

use std::collections::VecDeque;

use super::intent::LogLevelFilter;

/// Nombre de lignes gardées : les plus anciennes sont oubliées.
pub(crate) const MAX_LOG_LINES: usize = 500;

/// Niveau d'une ligne de journal, du moins au plus grave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LogLevel {
    /// Trace détaillée.
    Trace,
    /// Mise au point.
    Debug,
    /// Information.
    Info,
    /// Avertissement.
    Warn,
    /// Erreur.
    Error,
}

/// Ligne de journal telle qu'affichée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    /// Niveau ; une ligne de suite (message sur plusieurs lignes) prend
    /// celui de la ligne qui la précède, absent s'il est inconnu.
    pub level: Option<LogLevel>,
    /// Texte complet de la ligne.
    pub text: String,
}

/// Niveau écrit par `tracing` après la date : `2026-11-28T10:00:00Z  INFO
/// cible: message`. `None` pour une ligne d'une autre forme.
pub(crate) fn parse_level(line: &str) -> Option<LogLevel> {
    let mut words = line.split_whitespace();
    let _date = words.next()?;
    match words.next()? {
        "TRACE" => Some(LogLevel::Trace),
        "DEBUG" => Some(LogLevel::Debug),
        "INFO" => Some(LogLevel::Info),
        "WARN" => Some(LogLevel::Warn),
        "ERROR" => Some(LogLevel::Error),
        _ => None,
    }
}

impl LogLevelFilter {
    /// La ligne de ce niveau passe-t-elle le filtre ? Une ligne de niveau
    /// inconnu ne s'affiche qu'avec « Tout ».
    pub(crate) fn accepts(self, level: Option<LogLevel>) -> bool {
        let minimum = match self {
            LogLevelFilter::All => return true,
            LogLevelFilter::Info => LogLevel::Info,
            LogLevelFilter::Warn => LogLevel::Warn,
            LogLevelFilter::Error => LogLevel::Error,
        };
        level.is_some_and(|level| level >= minimum)
    }
}

/// Dernières lignes lues, au plus [`MAX_LOG_LINES`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LogBuffer {
    lines: VecDeque<LogLine>,
}

impl LogBuffer {
    /// Ajoute une ligne lue ; la plus ancienne part au-delà de la limite.
    pub(crate) fn push(&mut self, text: String) {
        let level = parse_level(&text).or_else(|| self.lines.back().and_then(|line| line.level));
        if self.lines.len() == MAX_LOG_LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(LogLine { level, text });
    }

    /// Lignes qui passent le filtre, de la plus récente à la plus ancienne.
    pub(crate) fn newest_first(&self, filter: LogLevelFilter) -> Vec<LogLine> {
        self.lines
            .iter()
            .rev()
            .filter(|line| filter.accepts(line.level))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: &str = "2026-11-28T10:00:00.123456Z  INFO disvoice_client: fenêtre ouverte";
    const WARN: &str = "2026-11-28T10:00:01.000000Z  WARN disvoice_client_core: audio : absent";
    const ERROR: &str = "2026-11-28T10:00:02.000000Z ERROR disvoice: échec";
    const DEBUG: &str = "2026-11-28T10:00:03.000000Z DEBUG disvoice: détail";

    /// F64 : le niveau se lit après la date ; une autre forme n'en a pas.
    #[test]
    fn level_is_read_after_the_date() {
        assert_eq!(parse_level(INFO), Some(LogLevel::Info));
        assert_eq!(parse_level(WARN), Some(LogLevel::Warn));
        assert_eq!(parse_level(ERROR), Some(LogLevel::Error));
        assert_eq!(parse_level(DEBUG), Some(LogLevel::Debug));
        assert_eq!(parse_level("2026 TRACE x"), Some(LogLevel::Trace));
        assert_eq!(parse_level("    suite du message"), None);
        assert_eq!(parse_level("INFO seul"), None);
        assert_eq!(parse_level(""), None);
    }

    /// F64 : chaque filtre garde son niveau et les plus graves.
    #[test]
    fn filter_keeps_the_level_and_above() {
        let levels = [
            None,
            Some(LogLevel::Trace),
            Some(LogLevel::Debug),
            Some(LogLevel::Info),
            Some(LogLevel::Warn),
            Some(LogLevel::Error),
        ];
        let kept = |filter: LogLevelFilter| {
            levels
                .iter()
                .filter(|level| filter.accepts(**level))
                .count()
        };
        assert_eq!(kept(LogLevelFilter::All), 6);
        assert_eq!(kept(LogLevelFilter::Info), 3);
        assert_eq!(kept(LogLevelFilter::Warn), 2);
        assert_eq!(kept(LogLevelFilter::Error), 1);
        assert!(!LogLevelFilter::Warn.accepts(Some(LogLevel::Info)));
        assert!(LogLevelFilter::Warn.accepts(Some(LogLevel::Error)));
    }

    /// F64 : une ligne de suite prend le niveau de la précédente, et le
    /// filtre s'applique aux lignes gardées, la plus récente en tête.
    #[test]
    fn continuation_lines_follow_their_message() {
        let mut buffer = LogBuffer::default();
        buffer.push("début sans date".to_owned());
        buffer.push(INFO.to_owned());
        buffer.push(ERROR.to_owned());
        buffer.push("  à la ligne".to_owned());
        let errors = buffer.newest_first(LogLevelFilter::Error);
        let texts: Vec<&str> = errors.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, ["  à la ligne", ERROR]);
        let all = buffer.newest_first(LogLevelFilter::All);
        assert_eq!(all.len(), 4);
        assert_eq!(all[3].level, None);
        assert_eq!(buffer.newest_first(LogLevelFilter::Info).len(), 3);
    }

    /// F64 : le tampon garde les 500 dernières lignes.
    #[test]
    fn buffer_keeps_the_last_lines() {
        let mut buffer = LogBuffer::default();
        for index in 0..MAX_LOG_LINES + 20 {
            buffer.push(format!("2026 INFO ligne {index}"));
        }
        let lines = buffer.newest_first(LogLevelFilter::All);
        assert_eq!(lines.len(), MAX_LOG_LINES);
        assert_eq!(
            lines.first().map(|line| line.text.as_str()),
            Some(format!("2026 INFO ligne {}", MAX_LOG_LINES + 19).as_str())
        );
        assert_eq!(
            lines.last().map(|line| line.text.as_str()),
            Some("2026 INFO ligne 20")
        );
    }
}
