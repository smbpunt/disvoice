//! Cleanup asked by the LLM: a kind and the one field it needs, validated
//! into a protocol [`CleanupAction`]. A field that the kind does not use is
//! refused rather than ignored: the LLM learns what it got wrong.

use disvoice_protocol::{CleanupAction, Days, Id, MAX_CLEANUP_DAYS};

use super::arguments::CleanupKind;

/// Fields shared by the arguments of `plan_cleanup` and `apply_cleanup`.
pub(crate) struct CleanupFields {
    pub(crate) kind: CleanupKind,
    pub(crate) channel_id: Option<u64>,
    pub(crate) days: Option<u64>,
    pub(crate) file_id: Option<u64>,
}

/// Validated cleanup; the error says which field is wrong.
pub(crate) fn cleanup_action(fields: CleanupFields) -> Result<CleanupAction, String> {
    let (needed, kind) = match fields.kind {
        CleanupKind::ChannelMessages => ("channel_id", "channel_messages"),
        CleanupKind::ChannelFiles => ("channel_id", "channel_files"),
        CleanupKind::FilesOlderThan => ("days", "files_older_than"),
        CleanupKind::File => ("file_id", "file"),
        CleanupKind::DirectMessagesOlderThan => ("days", "direct_messages_older_than"),
    };
    let given = [
        ("channel_id", fields.channel_id),
        ("days", fields.days),
        ("file_id", fields.file_id),
    ];
    if let Some((extra, _)) = given
        .iter()
        .find(|(name, value)| *name != needed && value.is_some())
    {
        return Err(format!("{extra} : sans objet pour {kind}"));
    }
    let value = given
        .iter()
        .find_map(|(name, value)| (*name == needed).then_some(*value))
        .flatten()
        .ok_or_else(|| format!("{needed} : obligatoire pour {kind}"))?;
    let invalid = |_| identifier_error(needed);
    let days =
        |value| Days::new(value).map_err(|_| format!("days : de 1 à {MAX_CLEANUP_DAYS} jours"));
    match fields.kind {
        CleanupKind::ChannelMessages => Ok(CleanupAction::ChannelMessages {
            channel_id: Id::new(value).map_err(invalid)?,
        }),
        CleanupKind::ChannelFiles => Ok(CleanupAction::ChannelFiles {
            channel_id: Id::new(value).map_err(invalid)?,
        }),
        CleanupKind::FilesOlderThan => Ok(CleanupAction::FilesOlderThan { days: days(value)? }),
        CleanupKind::File => Ok(CleanupAction::File {
            file_id: Id::new(value).map_err(invalid)?,
        }),
        CleanupKind::DirectMessagesOlderThan => {
            Ok(CleanupAction::DirectMessagesOlderThan { days: days(value)? })
        }
    }
}

/// An identifier refused (zero), in plain words.
pub(crate) fn identifier_error(field: &str) -> String {
    format!("{field} : identifiant invalide, un entier à partir de 1 est attendu")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(kind: CleanupKind, channel: Option<u64>, days: Option<u64>) -> CleanupFields {
        CleanupFields {
            kind,
            channel_id: channel,
            days,
            file_id: None,
        }
    }

    #[test]
    fn each_kind_takes_its_own_field() {
        let channel = cleanup_action(fields(CleanupKind::ChannelMessages, Some(3), None));
        assert_eq!(
            channel,
            Ok(CleanupAction::ChannelMessages {
                channel_id: Id::new(3).unwrap()
            })
        );
        let old = cleanup_action(fields(CleanupKind::FilesOlderThan, None, Some(30)));
        assert_eq!(
            old,
            Ok(CleanupAction::FilesOlderThan {
                days: Days::new(30).unwrap()
            })
        );
        let file = CleanupFields {
            file_id: Some(9),
            ..fields(CleanupKind::File, None, None)
        };
        assert_eq!(
            cleanup_action(file),
            Ok(CleanupAction::File {
                file_id: Id::new(9).unwrap()
            })
        );
        let direct = cleanup_action(fields(CleanupKind::DirectMessagesOlderThan, None, Some(7)));
        assert_eq!(
            direct,
            Ok(CleanupAction::DirectMessagesOlderThan {
                days: Days::new(7).unwrap()
            })
        );
    }

    /// F370: the purge of the direct messages takes days only, within the
    /// same bounds as the files; no channel and no file can aim at a
    /// conversation through it.
    #[test]
    fn the_direct_message_purge_takes_days_only() {
        let kind = CleanupKind::DirectMessagesOlderThan;
        assert_eq!(
            cleanup_action(fields(kind, None, None)),
            Err("days : obligatoire pour direct_messages_older_than".into())
        );
        assert_eq!(
            cleanup_action(fields(kind, Some(3), Some(7))),
            Err("channel_id : sans objet pour direct_messages_older_than".into())
        );
        let file = CleanupFields {
            file_id: Some(9),
            ..fields(kind, None, Some(7))
        };
        assert_eq!(
            cleanup_action(file),
            Err("file_id : sans objet pour direct_messages_older_than".into())
        );
        for days in [0, MAX_CLEANUP_DAYS + 1] {
            let refused = cleanup_action(fields(kind, None, Some(days)));
            assert_eq!(refused, Err("days : de 1 à 3650 jours".into()), "{days}");
        }
        for days in [1, MAX_CLEANUP_DAYS] {
            assert!(
                cleanup_action(fields(kind, None, Some(days))).is_ok(),
                "{days}"
            );
        }
    }

    #[test]
    fn missing_extra_or_out_of_range_fields_are_refused() {
        let missing = cleanup_action(fields(CleanupKind::ChannelFiles, None, None));
        assert_eq!(
            missing,
            Err("channel_id : obligatoire pour channel_files".into())
        );
        let extra = cleanup_action(fields(CleanupKind::ChannelFiles, Some(2), Some(7)));
        assert_eq!(extra, Err("days : sans objet pour channel_files".into()));
        let zero = cleanup_action(fields(CleanupKind::ChannelMessages, Some(0), None));
        assert_eq!(
            zero,
            Err("channel_id : identifiant invalide, un entier à partir de 1 est attendu".into())
        );
        for days in [0, MAX_CLEANUP_DAYS + 1] {
            let refused = cleanup_action(fields(CleanupKind::FilesOlderThan, None, Some(days)));
            assert_eq!(refused, Err("days : de 1 à 3650 jours".into()), "{days}");
        }
        for days in [1, MAX_CLEANUP_DAYS] {
            let accepted = cleanup_action(fields(CleanupKind::FilesOlderThan, None, Some(days)));
            assert!(accepted.is_ok(), "{days}");
        }
    }
}
