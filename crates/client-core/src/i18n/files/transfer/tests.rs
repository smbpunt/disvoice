//! Refusals of the server said with their reason.

use disvoice_protocol::MaxFileSize;

use super::*;

/// A refusal of the server is said with its reason (F233, F237).
#[test]
fn a_refusal_says_its_reason() {
    let max = MaxFileSize::new(10 * 1024 * 1024).expect("size");
    let text = TransferText::SendFailed {
        name: "film.mkv".into(),
        why: TransferWhy::Refused(ErrorCode::FileTooLarge { max_bytes: max }),
    };
    assert_eq!(
        text.text(Lang::Fr),
        "« film.mkv » n'est pas parti : Fichier trop volumineux (maximum 10 Mo). \
         Le message est revenu dans la saisie."
    );
    let quota = TransferWhy::Refused(ErrorCode::StorageQuotaReached {
        scope: QuotaScope::Member,
    });
    assert_eq!(
        quota.text(Lang::En),
        "You have reached your file quota on this server"
    );
    let other = TransferWhy::Refused(ErrorCode::InvalidState);
    assert_eq!(
        other.text(Lang::Fr),
        "refusé par le serveur (invalid_state)"
    );
    // F605: the right taken away on the way.
    let forbidden = TransferWhy::Refused(ErrorCode::Forbidden);
    assert_eq!(forbidden.text(Lang::Fr), "vous n'en avez pas le droit");
}

/// F259: the two refusals of a quota, in the words of the specification.
#[test]
fn a_quota_refusal_keeps_the_specification_words() {
    let refused = |scope| TransferText::SendFailed {
        name: "notes.pdf".into(),
        why: TransferWhy::Refused(ErrorCode::StorageQuotaReached { scope }),
    };
    assert_eq!(
        refused(QuotaScope::Server).text(Lang::Fr),
        "« notes.pdf » n'est pas parti : Le serveur n'a plus de place pour les fichiers. \
         Le message est revenu dans la saisie."
    );
    assert_eq!(
        refused(QuotaScope::Member).text(Lang::Fr),
        "« notes.pdf » n'est pas parti : Vous avez atteint votre quota de fichiers \
         sur ce serveur. Le message est revenu dans la saisie."
    );
    assert_eq!(
        refused(QuotaScope::Server).text(Lang::En),
        "“notes.pdf” was not sent: The server has no more room for files. \
         The message is back in the composer."
    );
    assert_eq!(
        refused(QuotaScope::Member).text(Lang::En),
        "“notes.pdf” was not sent: You have reached your file quota on this server. \
         The message is back in the composer."
    );
    let member = TransferWhy::Refused(ErrorCode::StorageQuotaReached {
        scope: QuotaScope::Member,
    });
    assert_eq!(
        member.text(Lang::Fr),
        "Vous avez atteint votre quota de fichiers sur ce serveur"
    );
    let server = TransferWhy::Refused(ErrorCode::StorageQuotaReached {
        scope: QuotaScope::Server,
    });
    assert_eq!(
        server.text(Lang::En),
        "The server has no more room for files"
    );
}
